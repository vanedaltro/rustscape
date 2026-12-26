//! Converters between modules, batteries and the grid.

use std::f64::consts::PI;

use crate::bench::{text, try_compile};
use crate::{PACKS, amplitudes, bench, full, near, quick, root};

/// The loss of a converter for the power that it gives.
fn loss(watts: f64, nominal: f64, [k_0, k_1, k_2]: [f64; 3]) -> f64 {
    let x = watts / nominal;
    nominal * (k_0 + k_1 * x.abs() + k_2 * x * x)
}

/// What is left of a power behind a converter.
fn behind(watts: f64, nominal: f64, k: [f64; 3]) -> f64 {
    root(-0.1 * nominal, 2.0 * nominal, |out| out + loss(out, nominal, k) - watts)
}

const STAGE: [f64; 3] = [0.001, 0.012, 0.012];

/// A module, a stage that holds 31 V, and a battery of 52 V.
fn stage(light: f64) -> String {
    format!(
        "components
           panel = energy.solar.module;
           x = energy.converters.voltage_stage;
           battery = ES.dc_voltage(v0 = {{52, 'V'}});
           sun = SS.constant(c = {{{light}, 'W/m^2'}});
           wanted = SS.constant(c = {{31, 'V'}});
         end
         connections
           connect(sun.y, panel.E); connect(panel.p, x.p); connect(wanted.y, x.v_ref); connect(x.o, battery.p);
           connect(panel.n, x.n, battery.n, *);
         end"
    )
}

#[test]
fn a_stage_holds_the_voltage_and_loses_what_its_efficiency_says() {
    let mut run = bench(&stage(1000.0));
    run.to(1.0);
    run.is("panel.v", 31.0, 1e-9);
    let watts = -31.0 * run.value("panel.i");
    assert!((255.0..265.0).contains(&watts), "{watts}");
    let out = behind(watts, 3000.0, STAGE);
    near(run.value("x.P_out"), out, 1e-9);
    near(run.value("battery.i"), out / 52.0, 1e-9);
    run.audit(&["panel.group(1)", "panel.group(2)", "panel.group(3)", "battery"]);
}

#[test]
fn a_stage_opens_at_night_and_takes_its_own_loss_from_the_battery() {
    let mut run = bench(&stage(0.0));
    run.to(1.0);
    run.is("x.i", 0.0, 1e-12).is("panel.v", 0.0, 1e-3);
    let out = behind(0.0, 3000.0, STAGE);
    assert!(out < -2.9);
    near(run.value("x.P_out"), out, 1e-9);
    near(run.value("x.heat"), -out, 1e-9);
}

#[test]
fn a_stage_wakes_up_in_the_morning() {
    let mut run = bench(
        "components
           panel = energy.solar.module;
           x = energy.converters.voltage_stage;
           battery = ES.dc_voltage(v0 = {52, 'V'});
           sun = SS.time_table(t_table = {[0, 1, 11, 12, 20], 's'}, y_table = {[0, 0, 500, 0, 0], 'W/m^2'});
           wanted = SS.constant(c = {31, 'V'});
         end
         connections
           connect(sun.y, panel.E); connect(panel.p, x.p); connect(wanted.y, x.v_ref); connect(x.o, battery.p);
           connect(panel.n, x.n, battery.n, *);
         end",
    );
    run.to(0.5).is("x.i", 0.0, 1e-12);
    run.to(6.0).is("panel.v", 31.0, 1e-9);
    assert!(run.value("x.i") > 1.0);
    run.to(15.0).is("x.i", 0.0, 1e-12);
}

/// A module of 60 default cells and the converter at a battery.
fn tracking(light: &str, shares: &str) -> String {
    format!(
        "components
           panel = energy.solar.module;
           x = energy.converters.solar_converter(P_n = {{300, 'W'}}, T = {{0.1, 's'}}, v_begin = {{25, 'V'}}, ...
               v_step = {{0.2, 'V'}}, v_min = {{5, 'V'}}, v_max = {{45, 'V'}});
           battery = ES.dc_voltage(v0 = {{52, 'V'}});
           sun = {light};
           shadow = SS.constant(c = {shares});
         end
         connections
           connect(sun.y, panel.E); connect(shadow.y, panel.light);
           connect(panel.p, x.p); connect(x.o, battery.p); connect(panel.n, x.n, battery.n, *);
         end"
    )
}

/// Largest power of the module between two voltages, from a sweep in the given light.
fn most(light: f64, shares: &str, from: f64, to: f64) -> (f64, f64) {
    let mut run = bench(&format!(
        "components
           panel = energy.solar.module;
           s = ES.controlled_voltage;
           ramp = SS.time_table(t_table = {{[0, 1], 's'}}, y_table = {{[{from}, {to}], 'V'}});
           sun = SS.constant(c = {{{light}, 'W/m^2'}});
           shadow = SS.constant(c = {shares});
         end
         connections
           connect(sun.y, panel.E); connect(shadow.y, panel.light); connect(ramp.y, s.vT);
           connect(s.p, panel.p); connect(s.n, panel.n, *);
         end"
    ));
    let mut best = (0.0, 0.0);
    for step in 0..=500 {
        run.to(f64::from(step) / 500.0);
        let (volts, watts) = (run.value("panel.v"), -run.value("panel.v") * run.value("panel.i"));
        if watts > best.1 {
            best = (volts, watts);
        }
    }
    best
}

#[test]
fn tracking_finds_the_point_of_most_power() {
    for light in [1000.0, 300.0] {
        let (volts, watts) = most(light, "[1, 1, 1]", 20.0, 40.0);
        let mut run =
            quick(&tracking(&format!("SS.constant(c = {{{light}, 'W/m^2'}})"), "[1, 1, 1]"));
        run.to(12.0);
        let mut mean = 0.0;
        for step in 1..=80 {
            run.to(12.0 + 0.1 * f64::from(step) - 0.05);
            // Two steps to each side, and the raster of the sweep
            let error = (run.value("panel.v") - volts).abs();
            assert!(error < 0.45, "{error} V beside the best voltage of {volts} V");
            mean -= run.value("panel.v") * run.value("panel.i") / 80.0;
        }
        assert!(mean > 0.999 * watts && mean < 1.0001 * watts, "{mean} W of {watts} W");
    }
}

#[test]
fn tracking_is_not_misled_by_light_that_changes_evenly() {
    // The light rises by 40 W/m^2 every second, twenty times what the voltage steps change. A search that
    // does not subtract the drift walks on in one direction.
    let light = "SS.time_table(t_table = {[0, 5, 20], 's'}, y_table = {[400, 400, 1000], 'W/m^2'})";
    let mut run = quick(&tracking(light, "[1, 1, 1]"));
    run.to(19.95);
    let (_, watts) = most(998.0, "[1, 1, 1]", 20.0, 40.0);
    let power = -run.value("panel.v") * run.value("panel.i");
    assert!(power > 0.998 * watts && power < 1.0001 * watts, "{power} W of {watts} W");
}

#[test]
fn tracking_stays_at_the_first_maximum_under_partial_shade() {
    // The power has a minimum near 25.4 V. From below, the search climbs to the higher maximum at the left, and
    // from above to the lower one at the right.
    let shares = "[1, 0.3, 1]";
    let (left, right) = (most(1000.0, shares, 12.0, 25.0), most(1000.0, shares, 26.0, 38.0));
    assert!(left.1 > 1.3 * right.1, "{left:?} {right:?}");
    for (begin, nearest) in [(22, left), (28, right)] {
        let sections = tracking("SS.constant(c = {1000, 'W/m^2'})", shares)
            .replace("v_begin = {25, 'V'}", &format!("v_begin = {{{begin}, 'V'}}"));
        let mut run = quick(&sections);
        run.to(20.0);
        let volts = run.value("panel.v");
        assert!((volts - nearest.0).abs() < 0.45, "{volts} V from {begin} V, not {nearest:?}");
    }
}

#[test]
fn tracking_leaves_a_limit_when_the_best_voltage_moves_away() {
    // With a current of a - v 1 A/V, the power is largest at a/2: first at 40 V, above v_max, then at 25 V. The
    // power does not change at all while the voltage rests at the limit. The step comes in both halves of a cycle.
    for step in [20.05, 20.15] {
        let mut run = quick(&format!(
            "components
               x = energy.converters.perturb_observe(T = {{0.1, 's'}}, v_begin = {{28, 'V'}}, v_step = {{0.2, 'V'}}, ...
                   v_min = {{15, 'V'}}, v_max = {{32, 'V'}});
               a = SS.step(before = {{80, 'A'}}, after = {{50, 'A'}}, t_step = {{{step}, 's'}});
               slope = foundation.signal.arithmetic.gain(K = {{1, 'A/V'}});
               less = foundation.signal.arithmetic.subtract;
             end
             connections
               connect(x.v_ref, x.v, slope.u); connect(a.y, less.u1); connect(slope.y, less.u2); connect(less.y, x.i);
             end"
        ));
        run.to(20.0);
        assert!(run.value("x.v_ref") > 31.7, "{}", run.value("x.v_ref"));
        run.to(40.0).is("x.v_ref", 25.0, 0.45);
    }
}

#[test]
fn a_sweep_finds_the_highest_maximum_under_partial_shade() {
    // From 28 V the search alone stays at the lower maximum at the right, as the test above shows.
    let shares = "[1, 0.3, 1]";
    let left = most(1000.0, shares, 12.0, 25.0);
    let sections = tracking("SS.constant(c = {1000, 'W/m^2'})", shares)
        .replace("v_begin = {25, 'V'}", "v_begin = {28, 'V'}, T_sweep = {5, 's'}, points = 20");
    let mut run = quick(&sections);
    // The sweep needs 20 steps of 0.1 s and begins again after 5 s and 10 s.
    for time in [4.5, 9.5, 14.5] {
        run.to(time);
        let volts = run.value("panel.v");
        assert!((volts - left.0).abs() < 0.45, "{volts} V at {time} s, not {left:?}");
    }
}

#[test]
fn a_sweep_visits_equal_steps_of_the_whole_range() {
    let sections = tracking("SS.constant(c = {1000, 'W/m^2'})", "[1, 1, 1]")
        .replace("v_begin = {25, 'V'}", "v_begin = {25, 'V'}, T_sweep = {100, 's'}, points = 5");
    let mut run = quick(&sections);
    // The module gives more at 25 V than at 35 V, which is near its open voltage.
    let power = |volts: f64| most(1000.0, "[1, 1, 1]", volts, volts + 1e-6).1;
    assert!(power(25.0) > power(35.0) && power(25.0) > power(15.0));
    for (step, volts) in [5.0, 15.0, 25.0, 35.0, 45.0, 25.0].into_iter().enumerate() {
        run.to(0.05 + 0.1 * f64::from(u8::try_from(step).unwrap()));
        run.is("x.search.v_ref", volts, 1e-9);
    }
}

#[test]
fn a_converter_holds_power_back() {
    // The module could give 260 W. A limit of 100 W from 10 s to 15 s moves its voltage up.
    let sections = tracking("SS.constant(c = {1000, 'W/m^2'})", "[1, 1, 1]")
        .replace("v_max = {45, 'V'}", "v_max = {45, 'V'}, limited = true")
        .replace(
            "shadow = ",
            "most = SS.time_table(t_table = {[0, 10, 10.01, 15, 15.01, 30], 's'}, y_table = {[400, 400, 100, 100, 400, 400], 'W'});
             shadow = ",
        )
        .replace("connect(sun.y", "connect(most.y, x.P_max); connect(sun.y");
    let (volts, watts) = most(1000.0, "[1, 1, 1]", 20.0, 40.0);
    let best = behind(watts, 300.0, STAGE);
    let mut run = quick(&sections);
    run.to(9.95);
    near(run.value("x.P_out"), best, 2e-3);
    let held = run.value("x.search.v_ref");
    run.to(14.95).is("x.P_out", 100.0, 1e-3).is("x.search.v_ref", held, 0.5);
    assert!(run.value("panel.v") > volts + 3.0, "{}", run.value("panel.v"));
    run.to(17.0);
    near(run.value("x.P_out"), best, 2e-3);
}

#[test]
fn a_converter_at_an_empty_capacitor_names_its_output() {
    let sections = full(&tracking("SS.constant(c = {1000, 'W/m^2'})", "[1, 1, 1]").replace(
        "battery = ES.dc_voltage(v0 = {52, 'V'})",
        "battery = EE.capacitor(c = {1, 'F'}, vc = {value = {0, 'V'}, priority = priority.high})",
    ));
    let model = std::sync::Arc::new(try_compile(PACKS, &sections).unwrap());
    let errors = match rustscape::solver::Simulator::new(model, crate::usual()) {
        Ok(mut run) => run.advance(1.0).unwrap_err(),
        Err(errors) => errors,
    };
    let errors = text(&errors);
    assert!(errors.contains("the output o has no voltage"), "{errors}");
    assert!(!errors.contains("panel"), "{errors}");
}

/// A grid without impedance, whose voltage is a share of 400 V.
fn follower(part: &str, active: &str, reactive: f64, share: f64) -> String {
    let peak = share * 400.0 * (2.0_f64 / 3.0).sqrt();
    let side = if part.contains("inverter") {
        "connect(x.p, battery.p); connect(x.n, battery.n, *);"
    } else {
        "connect(battery.p, load.p); connect(battery.n, load.n, *);"
    };
    format!(
        "components
           x = energy.converters.{part};
           grid = ES.three_phase_voltage(amp = {{{peak}, 'V'}}, frequency = {{50, 'Hz'}});
           battery = ES.dc_voltage(v0 = {{50, 'V'}});
           load = EE.resistor;
           P = {active};
           Q = SS.constant(c = {{{reactive}, 'var'}});
         end
         connections
           connect(P.y, x.P); connect(Q.y, x.Q); connect(x.a, grid.p); connect(grid.n, *); {side}
           {}
         end",
        if part.contains("inverter") { "connect(load.p, load.n, *);" } else { "" }
    )
}

/// Active and reactive power that enter at a, from the waves of the last period and the voltages.
fn powers(sections: &str, until: f64, share: f64) -> (f64, f64) {
    let mut run = quick(sections);
    let peak = share * 400.0 * (2.0_f64 / 3.0).sqrt();
    run.to(until - 0.02);
    let (mut p, mut q) = (0.0, 0.0);
    for step in 0..40 {
        let time = until - 0.02 + 0.0005 * (f64::from(step) + 0.5);
        run.to(time);
        for k in 0..3_u8 {
            let current = run.value(&format!("x.I({})", k + 1));
            let angle = 2.0 * PI * (50.0 * time - f64::from(k) / 3.0);
            p += peak * angle.sin() * current / 40.0;
            // A current that lags by a quarter of a period takes positive reactive power.
            q -= peak * angle.cos() * current / 40.0;
        }
    }
    (p, q)
}

#[test]
fn a_variable_load_takes_its_powers_at_any_voltage() {
    for share in [0.9, 1.0, 1.1] {
        let (p, q) = powers(
            &follower("variable_load", "SS.constant(c = {3, 'kW'})", 1200.0, share),
            0.5,
            share,
        );
        near(p, 3000.0, 1e-5);
        near(q, 1200.0, 1e-5);
    }
    // Below 280 V the currents do not grow further, so the power falls with the square of the voltage.
    let (p, _) =
        powers(&follower("variable_load", "SS.constant(c = {3, 'kW'})", 0.0, 0.5), 0.5, 0.5);
    near(p, 3000.0 * (200.0_f64 / 280.0).powi(2), 1e-5);
}

#[test]
fn an_inverter_gives_its_powers_and_takes_its_loss() {
    let k = [0.003, 0.012, 0.016];
    for (active, reactive) in [(4000.0, 1000.0), (-2500.0, 0.0), (0.0, 0.0)] {
        let sections =
            follower("inverter", &format!("SS.constant(c = {{{active}, 'W'}})"), reactive, 1.0);
        let (p, q) = powers(&sections, 0.5, 1.0);
        assert!((p + active).abs() < 0.05 && (q + reactive).abs() < 0.05, "{p} W and {q} var");
        let mut run = quick(&sections);
        run.to(0.5);
        near(run.value("x.i") * 50.0, active + loss(active, 5000.0, k), 1e-5);
        near(run.value("x.heat"), loss(active, 5000.0, k), 1e-5);
        run.audit(&["grid", "battery", "x"]);
    }
}

#[test]
fn an_inverter_follows_a_step_with_its_time_constant() {
    // The amplitudes follow like a lag of 5 ms.
    let sections = follower(
        "inverter",
        "SS.step(before = {0, 'W'}, after = {4, 'kW'}, t_step = {0.3, 's'})",
        0.0,
        1.0,
    );
    let mut run = amplitudes(&sections, &[], 1e-8);
    for (time, share) in
        [(0.305, 1.0 - (-1.0_f64).exp()), (0.315, 1.0 - (-3.0_f64).exp()), (0.4, 1.0)]
    {
        run.advance(time).unwrap();
        near(run.value("x.P_out").unwrap(), 4000.0 * share, 1e-5);
    }
}
