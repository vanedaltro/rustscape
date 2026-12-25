//! Parameters from the numbers of data sheets.

use std::f64::consts::PI;
use std::fmt::Write as _;

use crate::bench::try_compile;
use crate::{PACKS, bench, near};

const MODULE: [&str; 5] = ["A", "A", "1", "Ohm", "Ohm"];
const TWO: [&str; 4] = ["A", "A", "A", "Ohm"];
const CURVE: [&str; 3] = ["1", "A/cm^2", "Ohm*cm^2"];
const STORE: [&str; 6] = ["F", "F/V", "Ohm", "F", "Ohm", "Ohm"];
const ONE: [&str; 3] = ["1", "1", "1"];

/// A bench that shows the results of a function.
fn calling(function: &str, arguments: &str, units: &[&str]) -> String {
    let names: Vec<String> = (1..=units.len()).map(|k| format!("p{k}")).collect();
    let mut text = format!(
        "parameters\n[{}] = energy.data_sheets.{function}({arguments});\nend\nvariables\n",
        names.join(", ")
    );
    for name in &names {
        let _ = writeln!(text, "x{name} = 0;");
    }
    text += "end\ncomponents\nr = foundation.electrical.elements.resistor;\nend\nconnections\nconnect(r.p, r.n, *);\nend\nequations\n";
    for (name, unit) in names.iter().zip(units) {
        let _ = writeln!(text, "x{name} == value({name}, '{unit}');");
    }
    text + "end"
}

/// Finds values and compares them with those that the numbers were made from.
#[track_caller]
fn gives(function: &str, arguments: &str, wanted: &[(&str, f64)], share: f64) {
    let units: Vec<&str> = wanted.iter().map(|(unit, _)| *unit).collect();
    let mut run = bench(&calling(function, arguments, &units));
    run.to(1e-3);
    for (k, (_, value)) in wanted.iter().enumerate() {
        near(run.value(&format!("xp{}", k + 1)), *value, share);
    }
}

#[track_caller]
fn refuses(function: &str, arguments: &str, units: &[&str], message: &str) {
    match try_compile(PACKS, &calling(function, arguments, units)) {
        Ok(_) => panic!("`{function}({arguments})` was accepted"),
        Err(errors) => assert!(errors.contains(message), "{function}({arguments}): {errors}"),
    }
}

#[test]
fn a_module_with_one_diode_agrees_with_the_fit_of_pvlib() {
    // fit_desoto of pvlib 0.15.2 for the same sheet. It takes beta between 25 and 27 degrees instead of at 25
    // degrees; the open voltage bends by about 1 % of beta there, which moves the resistance in parallel most.
    let mut run = bench(&calling(
        "solar_module",
        "{38, 'V'}, {9, 'A'}, {31, 'V'}, {8.4, 'A'}, {4.5, 'mA/K'}, {-118, 'mV/K'}, 60",
        &MODULE,
    ));
    run.to(1e-3);
    near(run.value("xp1"), 9.015_618_859, 1e-4);
    near(run.value("xp3"), 1.465_175_470_8 / (60.0 * crate::K_Q * 298.15), 5e-3);
    near(run.value("xp4"), 0.304_510_728_6 / 60.0, 1e-2);
    near(run.value("xp5"), 175.467_145_5 / 60.0, 5e-2);
}

#[test]
fn numbers_of_a_module_that_contradict_each_other_are_refused() {
    for (arguments, message) in [
        (
            "{38, 'V'}, {9, 'A'}, {39, 'V'}, {8.4, 'A'}, {4.5, 'mA/K'}, {-118, 'mV/K'}, 60",
            "less than V_oc",
        ),
        (
            "{38, 'V'}, {9, 'A'}, {31, 'V'}, {9.4, 'A'}, {4.5, 'mA/K'}, {-118, 'mV/K'}, 60",
            "less than I_sc",
        ),
        (
            "{38, 'V'}, {9, 'A'}, {31, 'V'}, {8.4, 'A'}, {4.5, 'mA/K'}, {118, 'mV/K'}, 60",
            "beta must be negative",
        ),
        (
            "{38, 'V'}, {9, 'A'}, {31, 'V'}, {8.4, 'A'}, {4.5, 'mA/K'}, {-118, 'mV/K'}, 60.5",
            "whole number",
        ),
        // No cell has such a square curve.
        (
            "{38, 'V'}, {9, 'A'}, {36.5, 'V'}, {8.9, 'A'}, {4.5, 'mA/K'}, {-118, 'mV/K'}, 60",
            "contradict each other",
        ),
        // 60 cells have about 0.63 V each, not 1.27 V.
        (
            "{38, 'V'}, {9, 'A'}, {31, 'V'}, {8.4, 'A'}, {4.5, 'mA/K'}, {-118, 'mV/K'}, 30",
            "V_oc and cells contradict",
        ),
        (
            "{38, 'V'}, {9, 'A'}, {31, 'V'}, {8.4, 'A'}, {4.5, 'mA/K'}, {-900, 'mV/K'}, 60",
            "contradict each other",
        ),
    ] {
        refuses("solar_module", arguments, &MODULE, message);
    }
}

#[test]
fn a_module_with_two_diodes_meets_its_three_points() {
    let sheet = "{38, 'V'}, {9, 'A'}, {31, 'V'}, {8.4, 'A'}, {400, 'Ohm'}, 60";
    let mut run = bench(&calling("solar_module_two_diodes", sheet, &TWO));
    run.to(1e-3);
    let [i_ph, i_1, i_2, r] = ["xp1", "xp2", "xp3", "xp4"].map(|name| run.value(name));
    assert!(i_1 > 0.0 && i_2 > 0.0 && r > 0.0);
    // What is missing in the equation of a cell at a voltage and a current
    let v_t = crate::K_Q * 298.15;
    let missing = |volts: f64, amperes: f64| {
        let u = volts / 60.0 + r * amperes;
        i_ph - i_1 * ((u / v_t).exp() - 1.0)
            - i_2 * ((u / (2.0 * v_t)).exp() - 1.0)
            - u / (400.0 / 60.0)
            - amperes
    };
    for (volts, amperes) in [(38.0, 0.0), (0.0, 9.0), (31.0, 8.4)] {
        assert!(missing(volts, amperes).abs() < 1e-8, "{volts} V");
    }
    // Beside the point of most power, a module that gave the same power would need more current than it has.
    for volts in [30.8, 31.2] {
        assert!(missing(volts, 260.4 / volts) < 0.0, "{volts} V");
    }
    refuses(
        "solar_module_two_diodes",
        "{38, 'V'}, {9, 'A'}, {31, 'V'}, {8.4, 'A'}, {100, 'Ohm'}, 60",
        &TWO,
        "contradict each other",
    );
    refuses(
        "solar_module_two_diodes",
        "{38, 'V'}, {9, 'A'}, {31, 'V'}, {8.4, 'A'}, {0, 'Ohm'}, 60",
        &TWO,
        "R_parallel must be",
    );
}

/// Voltages of a stack from its losses with alpha = 0.4, `j_0` = 3e-7 A/cm^2 and 0.2 Ohm*cm^2; `way` is -1 for a
/// fuel cell and 1 for an electrolyser, `air` the pressure of the oxygen in bar.
fn curve(cells: f64, area: f64, amperes: [f64; 3], way: f64, air: f64, limit: f64) -> String {
    let (faraday, gas, kelvins) = (96_485.332_12, 8.314_462_618, 343.15);
    let open = 1.229 - 0.846e-3 * 45.0 + gas * kelvins / (2.0 * faraday) * air.sqrt().ln();
    let volts = amperes.map(|amperes| {
        let c = amperes / area;
        let losses = gas * kelvins / (0.4 * faraday) * (c / 6e-7).asinh() + 0.2 * c
            - 0.04 * (1.0 - c / limit).ln();
        cells * (open + way * losses)
    });
    format!(
        "{cells}, {{{area}, 'cm^2'}}, {{[{}, {}, {}], 'A'}}, {{[{}, {}, {}], 'V'}}, {{{kelvins}, 'K'}}, {{1, 'bar'}}, {{{air}, 'bar'}}, {{{limit}, 'A/cm^2'}}",
        amperes[0], amperes[1], amperes[2], volts[0], volts[1], volts[2]
    )
}

const LOSSES: [(&str, f64); 3] = [(CURVE[0], 0.4), (CURVE[1], 3e-7), (CURVE[2], 0.2)];

#[test]
fn stacks_come_back_from_three_points_of_their_curves() {
    gives("fuel_cell", &curve(40.0, 200.0, [10.0, 80.0, 180.0], -1.0, 0.21, 1.4), &LOSSES, 1e-6);
    gives("electrolyser", &curve(30.0, 150.0, [15.0, 150.0, 300.0], 1.0, 5.0, 4.0), &LOSSES, 1e-6);
    let rest = "{333.15, 'K'}, {1, 'bar'}, {0.21, 'bar'}, {1.5, 'A/cm^2'}";
    for (points, message) in [
        // A voltage that rises with the current
        ("{[5, 40, 80], 'A'}, {[30, 35, 40], 'V'}", "contradict each other"),
        // One that bends the wrong way
        ("{[5, 40, 80], 'A'}, {[40, 39, 30], 'V'}", "contradict each other"),
        ("{[5, 80, 40], 'A'}, {[40, 35, 30], 'V'}", "I must rise"),
        ("{[5, 40], 'A'}, {[40, 35], 'V'}", "three values"),
        ("{[5, 40, 180], 'A'}, {[40, 35, 30], 'V'}", "j_lim and I contradict"),
    ] {
        refuses("fuel_cell", &format!("50, {{100, 'cm^2'}}, {points}, {rest}"), &CURVE, message);
    }
    refuses(
        "electrolyser",
        &format!("20, {{100, 'cm^2'}}, {{[5, 40, 80], 'A'}}, {{[40, 35, 30], 'V'}}, {rest}"),
        &CURVE,
        "contradict each other",
    );
}

#[test]
fn a_supercapacitor_meets_its_data_sheet() {
    let sheet =
        "{2.7, 'V'}, {350, 'F'}, {1.276, 'kJ'}, {3.2, 'mOhm'}, {0.5, 'mA'}, 0.2, 0.1, {240, 's'}";
    let mut run = bench(&calling("supercapacitor", sheet, &STORE));
    run.to(1e-3);
    let [c_0, c_v, r_1, c_2, r_2, leak] =
        ["xp1", "xp2", "xp3", "xp4", "xp5", "xp6"].map(|name| run.value(name));
    // From 2.7 V to 1.35 V it gives the charge of 350 F.
    let charge = |v: f64| c_0 * v + c_v * v * v / 2.0;
    near(charge(2.7) - charge(1.35), 350.0 * 1.35, 1e-9);
    near(c_v * 0.75 * 2.7 / 350.0, 0.2, 1e-9);
    near(r_1, 3.2e-3, 1e-9);
    near(c_2, 35.0, 1e-9);
    near(r_2 * c_2, 240.0, 1e-9);
    near(leak, 5400.0, 1e-9);
    for (arguments, message) in [
        (
            "{2.7, 'V'}, {350, 'F'}, {2, 'kJ'}, {3.2, 'mOhm'}, {0.5, 'mA'}, 0.2, 0.1, {240, 's'}",
            "contradict each other",
        ),
        (
            "{2.7, 'V'}, {350, 'F'}, {1.276, 'kJ'}, {0, 'mOhm'}, {0.5, 'mA'}, 0.2, 0.1, {240, 's'}",
            "must be greater than 0",
        ),
        (
            "{2.7, 'V'}, {350, 'F'}, {1.276, 'kJ'}, {3.2, 'mOhm'}, {0.5, 'mA'}, 1.2, 0.1, {240, 's'}",
            "rising must be",
        ),
    ] {
        refuses("supercapacitor", arguments, &STORE, message);
    }
}

#[test]
fn a_wind_turbine_takes_no_more_than_betz_allows() {
    // 6 kW at 11 m/s with a rotor of 5.4 m at 250 rpm
    let rated = "{6, 'kW'}, {11, 'm/s'}, {5.4, 'm'}, {250, 'rpm'}, 0.85, {1.225, 'kg/m^3'}";
    let air = 1.225 / 2.0 * PI * 2.7 * 2.7 * 11.0_f64.powi(3);
    let wanted = [("1", 6000.0 / 0.85 / air), ("1", 250.0 * PI / 30.0 * 2.7 / 11.0)];
    gives("wind_turbine", rated, &wanted, 1e-9);
    refuses(
        "wind_turbine",
        "{12, 'kW'}, {11, 'm/s'}, {5.4, 'm'}, {250, 'rpm'}, 0.85, {1.225, 'kg/m^3'}",
        &ONE[..2],
        "contradict each other",
    );
}

#[test]
fn losses_come_back_from_three_efficiencies() {
    let share = |x: f64| x / (x + 0.004 + 0.01 * x + 0.02 * x * x);
    let three = format!("[0.1, 0.5, 1], [{}, {}, {}]", share(0.1), share(0.5), share(1.0));
    gives("converter_losses", &three, &[("1", 0.004), ("1", 0.01), ("1", 0.02)], 1e-6);
    // Parts of the loss that are absent come back as 0 and not as a hair less, which the converters refuse.
    for k in [[0.004, 0.0, 0.02], [0.0, 0.0, 0.03], [0.005, 0.0, 0.0], [0.0, 0.01, 0.02]] {
        for x in [[0.1, 0.5, 1.0], [0.2, 0.6, 1.0], [0.25, 0.5, 1.0]] {
            let good = x.map(|x| x / (x + k[0] + k[1] * x + k[2] * x * x));
            let mut run = bench(&calling("converter_losses", &format!("{x:?}, {good:?}"), &ONE));
            run.to(1e-3);
            for (name, wanted) in ["xp1", "xp2", "xp3"].iter().zip(k) {
                let found = run.value(name);
                assert!(found >= 0.0 && (found - wanted).abs() < 1e-12, "{found}, not {wanted}");
            }
        }
    }
    for (arguments, message) in [
        // Better at full power than at half: the loss would have to fall
        ("[0.1, 0.5, 1], [0.95, 0.9, 0.99]", "contradict each other"),
        ("[0.1, 0.5, 1], [0.95, 0.97, 1.02]", "below 1"),
        ("[0.5, 0.1, 1], [0.95, 0.97, 0.96]", "must rise"),
        ("[0.5, 1], [0.95, 0.97]", "three numbers"),
    ] {
        refuses("converter_losses", arguments, &ONE, message);
    }
}
