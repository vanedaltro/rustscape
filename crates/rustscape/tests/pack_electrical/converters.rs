//! Converters: averages against pulses, and where the losses go.

use rustscape::solver::Settings;

use crate::bench::{Bench, Run, along, close};

/// Tables of devices without losses.
pub const PERFECT: &str = "V_switch = {zeros(6, 2), 'V'}, V_diode = {zeros(6, 2), 'V'}, \
     E_on = {zeros(6, 2), 'J'}, E_off = {zeros(6, 2), 'J'}, E_rec = {zeros(6, 2), 'J'}";

fn quick() -> Settings {
    Settings { relative_tolerance: 1e-6, absolute_tolerance: 1e-8, ..Settings::default() }
}

/// An inverter with an inductive load at 100 degC, whose impedance is the same
/// at every frequency `hertz`. The components at this frequency of the voltage
/// of phase 1, the energies and the heat are added up.
fn inverter(part: &str, model: &str, hertz: f64) -> Bench {
    let middle = if part == "three_level" { "connect(b.o, top.n);" } else { "" };
    Bench::new(&format!(
        "components
           top = dc_voltage(v0 = {{300, 'V'}});
           low = dc_voltage(v0 = {{300, 'V'}});
           b = {part}(model = fidelity.{model}, f_sw = {{5, 'kHz'}});
           u = three_phase_sine(amp = 0.8, frequency = {{{hertz}, 'Hz'}});
           m = power_meter;
           load = three_phase_star_load(R = {{4, 'Ohm'}}, L = {{{}, 'mH'}});
           h = constant_temperature(T0 = {{100, 'degC'}});
         end
         variables
           e_in = {{value = {{0, 'J'}}, priority = priority.high}};
           e_out = {{value = {{0, 'J'}}, priority = priority.high}};
           heat = {{value = {{0, 'J'}}, priority = priority.high}};
           sine = {{value = {{0, 'V*s'}}, priority = priority.high}};
           cosine = {{value = {{0, 'V*s'}}, priority = priority.high}};
         end
         connections
           connect(u.y, b.u); connect(b.a, m.p); connect(m.n, load.p);
           connect(top.p, b.p); connect(top.n, low.p, *); connect(h.A, *); connect(low.n, b.n);
           connect(h.B, b.H);
           {middle}
         end
         equations
           der(e_in) == -top.v*top.i - low.v*low.i;
           der(e_out) == m.P;
           der(heat) == -h.Q;
           der(sine) == load.V(1)*sin({{2*{hertz}*pi, 'rad/s'}}*time);
           der(cosine) == load.V(1)*cos({{2*{hertz}*pi, 'rad/s'}}*time);
         end",
        400.0 / hertz
    ))
}

const SUMS: [&str; 5] = ["sine", "cosine", "e_in", "e_out", "heat"];

/// Over the second period, when the load has forgotten its start: the
/// amplitude, input, output and heat.
fn over_a_period(part: &str, model: &str, hertz: f64) -> [f64; 4] {
    let bench = inverter(part, model, hertz);
    let mut run = bench.start_metered(quick());
    let state = |run: &Run| SUMS.map(|name| run.value(name));
    let before = state(run.to(1.0 / hertz));
    let after = state(run.to(2.0 / hertz));
    run.energy();
    let [sine, cosine, input, output, heat] = [0, 1, 2, 3, 4].map(|k| after[k] - before[k]);
    [sine.hypot(cosine) * 2.0 * hertz, input, output, heat]
}

#[test]
fn averages_and_pulses_give_the_same_inverter() {
    for part in ["two_level", "three_level"] {
        let [smooth, _, smooth_output, smooth_heat] = over_a_period(part, "averaged", 50.0);
        let [pulsed, input, output, heat] = over_a_period(part, "switching", 50.0);
        // Without losses the peak would be 0.8 of half the direct voltage.
        assert!(smooth < 240.0 && smooth > 0.97 * 240.0, "{smooth}");
        close(pulsed, smooth, 0.02);
        close(output, smooth_output, 0.02);
        close(heat, smooth_heat, 0.02);
        // What the filter of the load stores is the same after a period.
        close(heat, input - output, 0.01);
    }
}

#[test]
fn single_devices_differ_by_their_dead_time() {
    for part in ["two_level", "three_level"] {
        let [pulsed, ..] = over_a_period(part, "switching", 250.0);
        let [single, input, output, heat] = over_a_period(part, "detailed", 250.0);
        close(heat, input - output, 0.01);
        // For 1 us in each period of 200 us the voltage is wrong, against the
        // current: a rectangular wave with the first harmonic 4/pi. Only half of
        // the direct voltage is switched with three levels. The tail currents and
        // the ripple change it a little.
        let step = if part == "two_level" { 600.0 } else { 300.0 };
        let dead = 4.0 / std::f64::consts::PI * step * 1e-6 * 5e3;
        // The current lags by atan(0.8 pi/4), and only that share counts.
        let lag = f64::atan(100.0 * std::f64::consts::PI * 8e-3 / 4.0);
        close(single, pulsed - dead * lag.cos(), 0.006);
        assert!(single < pulsed - 0.5 * dead * lag.cos(), "{single} {pulsed}");
    }
}

#[test]
fn a_full_bridge_works_in_both_directions() {
    // With single devices, each half bridge loses its voltage for 1 us in 100 us.
    for (model, dead, tolerance) in
        [("averaged", 0.0, 1e-6), ("switching", 0.0, 2e-3), ("detailed", 12.0, 5e-3)]
    {
        for sign in [1.0, -1.0] {
            let bench = Bench::new(&format!(
                "components
                   s = dc_voltage(v0 = {{600, 'V'}});
                   u = foundation.signal.sources.constant(c = {});
                   b = full_bridge(model = fidelity.{model});
                   l = inductor(l = {{2, 'mH'}});
                   r = resistor(R = {{4, 'Ohm'}});
                   h = constant_temperature(T0 = {{25, 'degC'}});
                 end
                 variables
                   sum = {{value = {{0, 'C'}}, priority = priority.high}};
                 end
                 connections
                   connect(u.y, b.u); connect(h.B, b.H);
                   connect(s.p, b.p); connect(s.n, b.n, *); connect(h.A, *);
                   connect(b.a, l.p); connect(l.n, r.p); connect(r.n, b.b);
                 end
                 equations
                   der(sum) == r.i;
                 end",
                0.6 * sign
            ));
            let mut run = bench.start_metered(quick());
            let before = run.to(10e-3).value("sum");
            let mean = (run.to(12e-3).value("sum") - before) / 2e-3;
            // The current that solves 360 V = 4 Ohm i + what the devices take:
            // a switch for 0.8 and a diode for 0.2 of the time, twice.
            let devices = |i: f64| {
                let switch = 1.15 + 0.2 * (i - 50.0) / 50.0;
                let diode = 1.2 + 0.25 * (i - 50.0) / 50.0;
                2.0 * (0.8 * switch + 0.2 * diode)
            };
            let mut wanted = 90.0;
            for _ in 0..50 {
                wanted = (360.0 - dead - devices(wanted)) / 4.0;
            }
            close(mean, sign * wanted, tolerance);
            run.energy();
        }
    }
}

#[test]
fn a_share_of_one_does_not_switch() {
    for model in ["averaged", "switching"] {
        for (share, wanted) in [(0.0, 0.0), (1.0, 600.0), (-0.2, 0.0), (1.3, 600.0)] {
            let bench = Bench::new(&format!(
                "components
                   s = dc_voltage(v0 = {{600, 'V'}});
                   d = foundation.signal.sources.constant(c = {share});
                   b = {model}_half_bridge({PERFECT});
                   r = resistor(R = {{100, 'Ohm'}});
                   h = constant_temperature(T0 = {{25, 'degC'}});
                 end
                 connections
                   connect(d.y, b.d); connect(h.B, b.H);
                   connect(s.p, b.p); connect(b.a, r.p); connect(s.n, b.n, r.n, *); connect(h.A, *);
                 end"
            ));
            let mut run = bench.start(quick());
            for time in [0.23e-3, 0.71e-3] {
                let voltage = run.to(time).value("r.v");
                assert!((voltage - wanted).abs() < 1e-6, "{model} {share}: {voltage}");
            }
        }
    }
}

/// A leg between 0 V, 300 V and 600 V that gives a current to an inductor.
fn leg(part: &str, values: &str, signal: &str, amperes: f64) -> Bench {
    let (input, middle) =
        if part.ends_with("leg") { ("u", "connect(b.o, low.p);") } else { ("d", "") };
    Bench::new(&format!(
        "components
           top = dc_voltage(v0 = {{300, 'V'}});
           low = dc_voltage(v0 = {{300, 'V'}});
           signal = foundation.signal.sources.{signal};
           b = {part}({values});
           l = inductor(l = {{10, 'H'}}, i_L.value = {{{amperes}, 'A'}});
           h = constant_temperature(T0 = {{25, 'degC'}});
         end
         variables
           heat = {{value = {{0, 'J'}}, priority = priority.high}};
         end
         connections
           connect(signal.y, b.{input}); connect(h.B, b.H); connect(h.A, *); {middle}
           connect(top.p, b.p); connect(top.n, low.p); connect(low.n, b.n, l.n, *);
           connect(b.a, l.p);
         end
         equations
           der(heat) == -h.Q;
         end"
    ))
}

#[test]
fn a_signal_that_only_touches_its_carrier_costs_no_switching() {
    // For 150 A at 25 degC, a switch takes 1.525 V and a diode 1.625 V.
    let (switch, diode) = (1.525 * 150.0, 1.625 * 150.0);
    for (kind, signal, wanted) in [
        ("half_bridge", 0.0, diode),
        ("half_bridge", 1.0, switch),
        ("three_level_leg", -1.0, 2.0 * diode),
        ("three_level_leg", 0.0, switch + diode),
        ("three_level_leg", 1.0, 2.0 * switch),
    ] {
        // Devices that block heat the sink by up to 0.4 W with their leakage.
        for (model, tolerance) in [("averaged", 1e-3), ("switching", 1e-3), ("detailed", 3e-3)] {
            for shift in [0.0, 0.5] {
                let part = format!("{model}_{kind}");
                let signal = format!("constant(c = {signal})");
                let bench = leg(&part, &format!("shift = {shift}"), &signal, 150.0);
                let mut run = bench.start(quick());
                let heat = run.to(0.55e-3).value("heat") / 0.55e-3;
                assert!((heat - wanted).abs() < tolerance * wanted, "{part}, {signal}: {heat}");
            }
        }
    }
}

#[test]
fn edges_at_one_moment_all_cost_their_energy() {
    // For 150 A at 600 V: 9.5 mJ and 8.25 mJ for a rise, 12 mJ for a fall.
    let (rise, fall) = (17.75e-3, 12e-3);
    // The share jumps to a half when a period of 100 us ends. The two periods
    // until 400 us begin with a rise that only the first has at its very start.
    let step = "step(after = 0.5, before = 0, t_step = {200, 'us'})";
    let mut run = leg("switching_half_bridge", "", step, 150.0).start(quick());
    let heat = run.to(400e-6).value("heat");
    let conduction = 150.0 * (1.525 * 100e-6 + 1.625 * 300e-6);
    close(heat, conduction + 2.0 * rise + fall, 2e-3);
    // From p to n at once: a fall in both halves, each of them with 300 V.
    let step = "step(after = -1, before = 1, t_step = {225, 'us'})";
    let mut run = leg("switching_three_level_leg", "", step, 150.0).start(quick());
    let heat = run.to(400e-6).value("heat");
    let conduction = 300.0 * (1.525 * 225e-6 + 1.625 * 175e-6);
    close(heat, conduction + 2.0 * fall / 2.0, 2e-3);
}

/// The current `s*i` of a phase in the direct voltage is integrated if nothing
/// else can be, and jumps whenever the phase switches.
#[test]
fn a_battery_without_ground_sees_no_impulses() {
    let end = |model: &str| {
        let bench = Bench::new(&format!(
            "components
               s = foundation.electrical.sources.three_phase_voltage(amp = {{326.6, 'V'}});
               b = two_level(model = fidelity.{model}, f_sw = {{1, 'kHz'}});
               u = three_phase_sine(amp = 0.8);
               g = electrical.networks.line(len = {{1, 'km'}}, X = {{1, 'Ohm/km'}}, B = {{0, '1/(Ohm*km)'}});
               c = dc_voltage(v0 = {{600, 'V'}});
               h = constant_temperature(T0 = {{25, 'degC'}});
             end
             connections
               connect(u.y, b.u); connect(s.p, g.p); connect(g.n, b.a); connect(s.n, *);
               connect(c.p, b.p); connect(c.n, b.n); connect(h.A, *); connect(h.B, b.H);
             end"
        ));
        let mut run = bench.start(Settings::default());
        run.to(10e-3);
        let warnings = crate::bench::text(run.simulator.warnings());
        assert!(warnings.is_empty(), "{warnings}");
        [1, 2, 3].map(|k| run.value(&format!("g.I({k})")))
    };
    let (smooth, pulsed) = (end("averaged"), end("switching"));
    for (pulsed, smooth) in pulsed.into_iter().zip(smooth) {
        assert!((pulsed - smooth).abs() < 3.0, "{pulsed} A instead of {smooth} A");
    }
}

/// A rectifier with a capacitor that has no ground, at a grid with 3 mH.
#[test]
fn a_direct_voltage_needs_no_ground() {
    let end = |model: &str, ground: &str, until: f64| {
        let bench = Bench::new(&format!(
            "components
               s = foundation.electrical.sources.three_phase_voltage(amp = {{326.6, 'V'}});
               g = electrical.networks.line(len = {{1, 'km'}}, X = {{1, 'Ohm/km'}}, B = {{0, '1/(Ohm*km)'}});
               b = two_level(model = fidelity.{model}, f_sw = {{1, 'kHz'}});
               u = three_phase_sine(amp = 0.8);
               c = capacitor(c = {{1, 'mF'}}, vc = {{value = {{600, 'V'}}, priority = priority.high}});
               h = constant_temperature(T0 = {{25, 'degC'}});
               {ground}
             end
             connections
               connect(u.y, b.u); connect(s.p, g.p); connect(g.n, b.a); connect(s.n, *);
               connect(c.p, b.p); connect(c.n, b.n); connect(h.A, *); connect(h.B, b.H);
               {}
             end",
            if ground.is_empty() { "" } else { "connect(r.p, b.n); connect(r.n, *);" }
        ));
        let mut run = bench.start(quick());
        run.to(until);
        let warnings = crate::bench::text(run.simulator.warnings());
        assert!(warnings.is_empty(), "{warnings}");
        [run.value("c.vc"), run.value("g.I(1)"), run.value("g.I(2)")]
    };
    let (smooth, pulsed) = (end("averaged", "", 10e-3), end("switching", "", 10e-3));
    close(pulsed[0], smooth[0], 5e-3);
    close(pulsed[1], smooth[1], 0.02);
    close(pulsed[2], smooth[2], 0.02);
    let (single, pulsed) = (end("detailed", "", 3e-3), end("switching", "", 3e-3));
    close(single[0], pulsed[0], 5e-3);
    close(single[2], pulsed[2], 0.02);
    // A large resistance to ground takes less than a milliampere.
    let grounded = end("detailed", "r = resistor(R = {1, 'MOhm'});", 3e-3);
    single.into_iter().zip(grounded).for_each(|(own, other)| close(own, other, 1e-4));
}

/// The balances of all nodes of the converter add up to zero for the currents
/// of the grid, which no single one of them says.
#[test]
fn single_devices_between_coils_and_a_capacitor_need_no_ground() {
    let coils = |part: &str, more: &str| {
        Bench::new(&format!(
            "components
               s = foundation.electrical.sources.three_phase_voltage(amp = {{326.6, 'V'}});
               x = phase_splitter; y = phase_splitter;
               la = inductor(l = {{3, 'mH'}}); lb = inductor(l = {{3, 'mH'}}); lc = inductor(l = {{3, 'mH'}});
               b = {part}(model = fidelity.detailed, f_sw = {{1, 'kHz'}});
               u = three_phase_sine(amp = 0.8);
               c = capacitor(c = {{1, 'mF'}}, vc = {{value = {{300, 'V'}}, priority = priority.high}});
               e = capacitor(c = {{1, 'mF'}}, vc = {{value = {{300, 'V'}}, priority = priority.high}});
               h = constant_temperature(T0 = {{25, 'degC'}});
             end
             connections
               connect(u.y, b.u); connect(s.p, x.p); connect(s.n, *); connect(y.p, b.a);
               connect(x.a, la.p); connect(x.b, lb.p); connect(x.c, lc.p);
               connect(la.n, y.a); connect(lb.n, y.b); connect(lc.n, y.c);
               connect(b.p, c.p); connect(c.n, e.p); connect(e.n, b.n); {more}
               connect(h.A, *); connect(h.B, b.H);
             end"
        ))
    };
    for (part, more) in [("two_level", ""), ("three_level", "connect(b.o, c.n);")] {
        let mut run = coils(part, more).start_metered(quick());
        run.to(3e-3);
        let [a, b, c] = ["la.i", "lb.i", "lc.i"].map(|name| run.value(name));
        assert!(a.abs().max(b.abs()) > 10.0, "{part}: {a} A, {b} A");
        assert!((a + b + c).abs() < 1e-6, "{part}: {a} A, {b} A and {c} A");
        run.energy();
    }
}

#[test]
fn single_devices_start_with_any_given_current() {
    // At first the upper switch is on. It takes a current out of a, and its
    // diode one that flows into a.
    let points = [0.0, 10.0, 50.0, 100.0, 200.0, 400.0];
    let table = |values: [f64; 6], x| along(&points.into_iter().zip(values).collect::<Vec<_>>(), x);
    let forward = |i: f64| {
        if i > 0.0 {
            table([0.0, 0.85, 1.15, 1.35, 1.7, 2.3], i)
        } else {
            -table([0.0, 0.85, 1.2, 1.45, 1.8, 2.35], -i)
        }
    };
    for amperes in [1.0, 50.0, 150.0, 1000.0, -1.0, -50.0, -150.0, -1000.0] {
        let bench = Bench::new(&format!(
            "components
               s = dc_voltage(v0 = {{600, 'V'}});
               d = foundation.signal.sources.constant(c = 0.5);
               b = detailed_half_bridge;
               i = dc_current(i0 = {{{amperes}, 'A'}});
               h = constant_temperature(T0 = {{25, 'degC'}});
             end
             connections
               connect(d.y, b.d); connect(s.p, b.p); connect(b.a, i.p); connect(h.B, b.H);
               connect(s.n, b.n, i.n, *); connect(h.A, *);
             end"
        ));
        let mut run = bench.start_metered(quick());
        run.to(1e-9);
        let drop = 600.0 - run.value("i.v");
        assert!((drop - forward(amperes)).abs() < 1e-3, "{amperes} A: {drop} V");
        run.to(0.25e-3).energy();
    }
}

#[test]
fn wrong_values_are_refused() {
    let bench = |values: &str| {
        Bench::attempt(&format!(
            "components
               s = dc_voltage(v0 = {{600, 'V'}});
               b = averaged_half_bridge({values});
               r = resistor(R = {{100, 'Ohm'}});
               h = constant_temperature;
             end
             connections
               connect(h.B, b.H);
               connect(s.p, b.p); connect(b.a, r.p); connect(s.n, b.n, r.n, *); connect(h.A, *);
             end"
        ))
        .map(|bench| {
            let compiled = rustscape::compiler::compile(
                &bench.model,
                &rustscape::compiler::Options::default(),
            );
            compiled.map(|_| ()).map_err(|errors| crate::bench::text(&errors))
        })
    };
    assert_eq!(bench(""), Ok(Ok(())));
    let error = |values: &str| match bench(values) {
        Err(message) | Ok(Err(message)) => message,
        Ok(Ok(())) => panic!("`{values}` was accepted"),
    };
    assert!(error("f_sw = {0, 'Hz'}").contains("f_sw must be greater than 0 Hz"));
    assert!(error("shift = 1").contains("shift must be 0 or more and less than 1"));
    assert!(error("V_data = {0, 'V'}").contains("V_data must be greater than 0 V"));
}

/// A small capacitor to ground lies in parallel to one half of the link, so
/// their given voltages of 0 V and 300 V contradict each other. Both share the
/// miss, and the other half, which has no part in the conflict, keeps its own.
/// Another conflict elsewhere, with a far smaller miss, changes nothing.
#[test]
fn single_devices_start_if_given_voltages_contradict_each_other() {
    for (ground, wish) in
        [("", 5.0), ("connect(s.n, *);", 5.0), ("", 5.1), ("connect(s.n, *);", 5.1)]
    {
        for (p, n) in [("b.n", "*"), ("*", "b.n")] {
            let bench = Bench::new(&format!(
                "components
                   s = foundation.electrical.sources.three_phase_voltage(amp = {{326.6, 'V'}});
                   x = line(len = {{1, 'km'}}, X = {{1, 'Ohm/km'}}, B = {{0, '1/(Ohm*km)'}});
                   b = three_level(model = fidelity.detailed, f_sw = {{1, 'kHz'}});
                   u = three_phase_sine(amp = 0.8);
                   c = capacitor(c = {{1, 'mF'}}, vc = {{value = {{300, 'V'}}, priority = priority.high}});
                   e = capacitor(c = {{1, 'mF'}}, vc = {{value = {{300, 'V'}}, priority = priority.high}});
                   stray = capacitor(c = {{10, 'nF'}}, vc = {{value = {{0, 'V'}}, priority = priority.high}});
                   h = constant_temperature(T0 = {{25, 'degC'}});
                   f = capacitor(vc = {{value = {{5, 'V'}}, priority = priority.high}});
                   g = capacitor(vc = {{value = {{{wish}, 'V'}}, priority = priority.high}});
                   leak = resistor(R = {{1, 'MOhm'}});
                 end
                 connections
                   connect(f.p, g.p, leak.p); connect(f.n, g.n, leak.n, *);
                   connect(s.p, x.p); connect(x.n, b.a); {ground} connect(u.y, b.u);
                   connect(b.p, c.p); connect(b.o, e.p, *); connect(c.n, e.p); connect(b.n, e.n);
                   connect(stray.p, {p}); connect(stray.n, {n});
                   connect(h.A, *); connect(h.B, b.H);
                 end"
            ));
            let mut run = bench.start(quick());
            run.to(1e-6);
            let warnings = crate::bench::text(run.simulator.warnings());
            assert!(warnings.contains("e.vc") && warnings.contains("stray.vc"), "{warnings}");
            assert!(!warnings.contains("`c.vc`"), "{warnings}");
            let sign = if p == "*" { 1.0 } else { -1.0 };
            for (name, volts) in [
                ("c.vc", 300.0),
                ("e.vc", 150.0),
                ("stray.vc", 150.0 * sign),
                ("f.vc", f64::midpoint(5.0, wish)),
            ] {
                close(run.value(name), volts, 1e-4);
            }
        }
    }
}
