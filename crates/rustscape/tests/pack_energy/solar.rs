//! Solar cells, modules and arrays.

use crate::bench::Bench;
use crate::{K_Q, bench, near, root};

/// The sheet of a module with 60 cells: 38 V, 9 A, 31 V and 8.4 A.
const SHEET: &str = "parameters
       [I_ph, I_01, n_1, R_s, R_sh] = energy.data_sheets.solar_module({38, 'V'}, {9, 'A'}, {31, 'V'}, {8.4, 'A'}, {4.5, 'mA/K'}, {-118, 'mV/K'}, 60);
     end";
const VALUES: &str = "I_ph = I_ph, I_01 = I_01, n_1 = n_1, R_s = R_s, R_sh = R_sh";

/// A module at a source for direct voltage, in the given light and at the given temperature.
#[track_caller]
fn at(part: &str, volts: f64, light: f64, kelvins: f64) -> Bench {
    let mut run = bench(&format!(
        "{SHEET}
         components
           x = energy.solar.{part};
           s = ES.dc_voltage(v0 = {{{volts}, 'V'}});
           sun = SS.constant(c = {{{light}, 'W/m^2'}});
           warm = SS.constant(c = {{{kelvins}, 'K'}});
         end
         connections
           connect(s.p, x.p); connect(s.n, x.n, *); connect(sun.y, x.E); connect(warm.y, x.T);
         end"
    ));
    run.to(1e-3);
    run
}

fn power(part: &str, volts: f64, light: f64, kelvins: f64) -> f64 {
    at(part, volts, light, kelvins).value("x.power")
}

#[test]
fn a_module_meets_the_numbers_of_its_data_sheet() {
    for part in [format!("cell(series = 60, {VALUES})"), format!("module({VALUES})")] {
        // Seen from the module, a bypass diode takes some microamperes.
        let small = 2e-5;
        at(&part, 38.0, 1000.0, 298.15).is("s.i", 0.0, small);
        at(&part, 0.0, 1000.0, 298.15).is("s.i", 9.0, small);
        let most = power(&part, 31.0, 1000.0, 298.15);
        near(most, 31.0 * 8.4, 3e-6);
        assert!(power(&part, 30.9, 1000.0, 298.15) < most);
        assert!(power(&part, 31.1, 1000.0, 298.15) < most);
        // At 26 degC the open voltage is 0.118 V lower; its curvature is far below 1 mV.
        let slope = 1.0 / (at(&part, 37.8, 1000.0, 298.15).value("s.i") / 0.2);
        let left = at(&part, 38.0 - 0.118, 1000.0, 299.15).value("s.i");
        assert!((left * slope).abs() < 1e-3, "{left} A at {slope} Ohm");
    }
}

#[test]
fn an_array_multiplies_voltage_and_current() {
    let small = 1e-4;
    for part in [
        format!("module(series = 3, parallel = 4, {VALUES})"),
        format!("array(modules = 3, strings = 4, {VALUES})"),
    ] {
        at(&part, 114.0, 1000.0, 298.15).is("s.i", 0.0, small);
        at(&part, 0.0, 1000.0, 298.15).is("s.i", 36.0, small);
        near(power(&part, 93.0, 1000.0, 298.15), 12.0 * 260.4, 3e-6);
    }
}

#[test]
fn light_and_temperature_act_as_in_pvlib() {
    // pvsystem.calcparams_desoto and singlediode of pvlib 0.15.2, with the parameters of the module that
    // its fit_desoto finds for this data sheet. There, the resistance in parallel is infinite in the dark.
    let n_1 = 1.465_175_470_800_648 / (60.0 * K_Q * 298.15);
    let (r_s, r_sh) = (0.304_510_728_586_181_56 / 60.0, 175.467_145_491_428_74 / 60.0);
    let part = format!(
        "cell(series = 60, dark = 1e-12, I_ph = {{9.015618859121407, 'A'}}, I_01 = {{4.795222566839445e-11, 'A'}}, \
         n_1 = {n_1}, R_s = {{{r_s}, 'Ohm'}}, R_sh = {{{r_sh}, 'Ohm'}})"
    );
    for (light, celsius, open, short, volts, amperes) in [
        (1000.0, 25.0, 38.0, 9.0, 31.0, 8.4),
        (1000.0, 60.0, 33.845_598_43, 9.157_227_10, 26.739_268_84, 8.443_440_58),
        (400.0, 25.0, 36.658_745_57, 3.603_745_93, 31.110_043_20, 3.372_092_66),
        (200.0, 10.0, 37.526_842_28, 1.789_002_83, 32.565_572_68, 1.680_554_61),
    ] {
        let kelvins = celsius + 273.15;
        at(&part, open, light, kelvins).is("s.i", 0.0, 1e-6 * short);
        near(at(&part, 0.0, light, kelvins).value("s.i"), short, 1e-7);
        near(at(&part, volts, light, kelvins).value("s.i"), amperes, 1e-6);
    }
}

/// Current out of a cell at a voltage, by its own calculation.
fn cell(volts: f64, light: f64, kelvins: f64, second: f64) -> f64 {
    let (v_ref, v_t) = (K_Q * 298.15, K_Q * kelvins);
    let gap = 1.121 / v_ref - 1.121 * (1.0 - 2.677e-4 * (kelvins - 298.15)) / v_t;
    let one = 4.8e-11 * (kelvins / 298.15).powi(3) * gap.exp();
    let two = second * (kelvins / 298.15).powf(1.5) * (gap / 2.0).exp();
    let g = light / 1000.0;
    root(-200.0, 20.0, |amperes| {
        let u = volts + 5.1e-3 * amperes;
        g * (9.016 + 4.5e-3 * (kelvins - 298.15))
            - one * ((u / (0.95 * v_t)).min(300.0).exp() - 1.0)
            - two * ((u / (2.0 * v_t)).min(300.0).exp() - 1.0)
            - (0.05 + 0.95 * g) * u / 2.9
            - amperes
    })
}

#[test]
fn two_diodes_follow_their_equation() {
    for (volts, light, kelvins) in
        [(0.5, 1000.0, 298.15), (0.45, 1000.0, 340.0), (0.55, 300.0, 280.0), (-0.3, 100.0, 300.0)]
    {
        let expected = cell(volts, light, kelvins, 3e-6);
        let mut run = at("cell(I_02 = {3e-6, 'A'})", volts, light, kelvins);
        run.is("s.i", expected, 1e-7 * expected.abs());
    }
}

/// Current from p to n of a group of 20 cells with its bypass diode.
fn group(volts: f64, light: f64) -> f64 {
    let v_t = 1.05 * K_Q * 300.15;
    let bypass = if volts < 0.0 {
        root(0.0, 1000.0, |i| -volts - 5e-3 * i - v_t * (i / 1e-6 + 1.0).ln())
    } else {
        -1e-6 * (1.0 - (-volts / v_t).exp())
    };
    cell(volts / 20.0, light, 298.15, 0.0) + bypass
}

/// Voltage of three groups in a row that give a current in different light.
fn string(amperes: f64, lights: &[f64]) -> f64 {
    lights.iter().map(|light| root(-3.0, 14.0, |v| group(v, *light) - amperes)).sum()
}

#[test]
fn a_shadow_makes_a_second_maximum() {
    // One of three groups gets 30 % of the light. Below, its diode lets the current of the others
    // pass; above, all are held back to its current.
    let part = |volts: f64| {
        let mut run = bench(&format!(
            "components
               x = energy.solar.module;
               s = ES.dc_voltage(v0 = {{{volts}, 'V'}});
               sun = SS.constant(c = {{1000, 'W/m^2'}});
               shadow = SS.constant(c = [1, 0.3, 1]);
             end
             connections
               connect(s.p, x.p); connect(s.n, x.n, *); connect(sun.y, x.E); connect(shadow.y, x.light);
             end"
        ));
        run.to(1e-3);
        run
    };
    let expected = |volts: f64| root(0.0, 9.2, |i| string(i, &[1000.0, 300.0, 1000.0]) - volts);
    let mut watts = Vec::new();
    for volts in [5.0, 20.0, 27.0, 33.0] {
        let run = part(volts);
        let amperes = run.value("s.i");
        near(amperes, expected(volts), 1e-6);
        watts.push(volts * amperes);
        // What the cells give and the bypass diodes take
        let lost: f64 = (1..=3)
            .map(|k| {
                run.value(&format!("x.bypass({k}).v")) * run.value(&format!("x.bypass({k}).i"))
            })
            .sum();
        near(run.value("x.power") - lost, volts * amperes, 1e-9);
    }
    assert!(watts[1] > watts[2] && watts[3] > watts[2], "{watts:?}");
    // The diode of the shaded group carries what its cells do not.
    let run = part(20.0);
    assert!(run.value("x.bypass(2).i") > 5.0 && run.value("x.bypass(1).i").abs() < 1e-5);
}

#[test]
fn a_shaded_string_takes_current_unless_a_diode_blocks_it() {
    // Two strings of one module at 36 V, one of them in 5 % of the light
    let array = |blocking: bool| {
        let mut run = bench(&format!(
            "components
               x = energy.solar.array(modules = 1, strings = 2, blocking = {blocking});
               s = ES.dc_voltage(v0 = {{36, 'V'}});
               sun = SS.constant(c = {{1000, 'W/m^2'}});
               shadow = SS.constant(c = [1, 1, 1, 0.05, 0.05, 0.05]);
             end
             connections
               connect(s.p, x.p); connect(s.n, x.n, *); connect(sun.y, x.E); connect(shadow.y, x.light);
             end"
        ));
        run.to(1e-3);
        [run.value("s.i"), run.value("x.string(1).i"), run.value("x.string(2).i")]
    };
    let at = |light: f64| root(-2.0, 9.5, |i| string(i, &[light; 3]) - 36.0);
    let open = array(false);
    near(open[0], at(1000.0) + at(50.0), 1e-6);
    assert!(open[2] > 0.5, "the string in the shade should take current: {open:?}");
    let guarded = array(true);
    // The diode lets only its saturation current back.
    assert!((guarded[2] - 1e-6).abs() < 1e-7, "{guarded:?}");
}

#[test]
fn light_that_is_not_power_becomes_heat() {
    let mut run = bench(
        "components
           x = energy.solar.module(thermal_port = true);
           s = ES.dc_voltage(v0 = {28, 'V'});
           sun = SS.constant(c = {800, 'W/m^2'});
           back = TE.mass(mass = {10, 'kg'}, sp_heat = {900, 'J/(kg*K)'}, T = {300, 'K'});
           sum = foundation.signal.continuous.integrator;
         end
         connections
           connect(s.p, x.p); connect(s.n, x.n, *); connect(sun.y, x.E); connect(x.H, back.M);
           connect(x.power, sum.u);
         end",
    );
    run.to(600.0);
    let light = 0.9 * 60.0 * 0.0243 * 800.0 * 600.0;
    let warmed = 9000.0 * (run.value("back.T") - 300.0);
    near(warmed + run.value("sum.y"), light, 1e-7);
    // The panel became warmer by some 60 K, and its power fell.
    assert!(run.value("back.T") > 350.0);
    run.audit(&["x.group(1)", "x.group(2)", "x.group(3)"]);
}

#[test]
fn cells_are_warmer_than_the_air() {
    let mut run = bench(
        "components
           x = energy.solar.nominal_temperature(T_nominal = {{318.15, 'K'}});
           sun = SS.constant(c = {1000, 'W/m^2'});
           air = SS.constant(c = {283.15, 'K'});
         end
         connections
           connect(sun.y, x.E); connect(air.y, x.T_air);
         end"
        .replace("{{", "{")
        .replace("}}", "}")
        .as_str(),
    );
    run.to(1e-3).is("x.T", 283.15 + 25.0 * 1000.0 / 800.0, 1e-9);
}
