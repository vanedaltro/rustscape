//! Parameters from the numbers of data sheets.

use std::f64::consts::PI;
use std::fmt::Write as _;

use crate::bench::{Bench, try_compile};
use crate::near;

/// A bench that shows the results of a function.
fn calling(function: &str, arguments: &str, units: &[&str]) -> String {
    let names: Vec<String> = (1..=units.len()).map(|k| format!("p{k}")).collect();
    let left = if names.len() == 1 { names[0].clone() } else { format!("[{}]", names.join(", ")) };
    let mut text = format!(
        "parameters\n{left} = piping.data_sheets.{function}({arguments});\nend\nvariables\n"
    );
    for name in &names {
        let _ = writeln!(text, "x{name} = 0;");
    }
    text += "end\nequations\n";
    for (name, unit) in names.iter().zip(units) {
        let _ = writeln!(text, "x{name} == value({name}, '{unit}');");
    }
    text + "end"
}

#[track_caller]
fn gives(function: &str, arguments: &str, wanted: &[(&str, f64)], share: f64) {
    let units: Vec<&str> = wanted.iter().map(|(unit, _)| *unit).collect();
    let mut run = Bench::new("piping", &calling(function, arguments, &units));
    run.to(1e-9);
    for (k, (_, value)) in wanted.iter().enumerate() {
        near(run.value(&format!("xp{}", k + 1)), *value, share);
    }
}

#[track_caller]
fn refuses(function: &str, arguments: &str, units: &[&str], message: &str) {
    match try_compile("piping", &calling(function, arguments, units)) {
        Ok(_) => panic!("`{function}({arguments})` was accepted"),
        Err(errors) => assert!(errors.contains(message), "{function}({arguments}): {errors}"),
    }
}

const CURVE: [&str; 3] = ["m", "m/(m^3/hr)", "m/(m^3/hr)^2"];

#[test]
fn curves_of_pumps_are_found_from_points() {
    let wanted = |zero, slope, bend| [(CURVE[0], zero), (CURVE[1], slope), (CURVE[2], bend)];
    // H = 7 + 0.4 V - 0.3 V^2 at three and at five points
    gives(
        "pump_curve",
        "{[1, 3, 4], 'm^3/hr'}, {[7.1, 5.5, 3.8], 'm'}",
        &wanted(7.0, 0.4, 0.3),
        1e-9,
    );
    gives(
        "pump_curve",
        "{[0, 1, 2, 3, 4], 'm^3/hr'}, {[7, 7.1, 6.6, 5.5, 3.8], 'm'}",
        &wanted(7.0, 0.4, 0.3),
        1e-9,
    );
    // Errors of a point that fit no parabola are shared: moved by 0.05, -0.15, 0.15 and -0.05
    // the points at 0, 1, 2 and 3 give the same parabola.
    gives(
        "pump_curve",
        "{[0, 1, 2, 3], 'm^3/hr'}, {[7.05, 6.95, 6.75, 5.45], 'm'}",
        &wanted(7.0, 0.4, 0.3),
        1e-9,
    );
    for (arguments, message) in [
        ("{[0, 1], 'm^3/hr'}, {[7, 6], 'm'}", "three or more points"),
        ("{[0, 2, 1], 'm^3/hr'}, {[7, 6, 5], 'm'}", "three or more points"),
        ("{[0, 1, 2], 'm^3/hr'}, {[7, 5, 4], 'm'}", "must bend downwards"),
        ("{[0, 1, 2, 3], 'm^3/hr'}, {[7, 4, 7, 2], 'm'}", "do not lie near a parabola"),
    ] {
        refuses("pump_curve", arguments, &CURVE, message);
    }
}

#[test]
fn a_line_of_power_is_found_from_points() {
    let units = ["W", "W/(m^3/hr)"];
    let wanted = [(units[0], 30.0), (units[1], 8.0)];
    gives("power_curve", "{[0, 2, 4], 'm^3/hr'}, {[31, 44, 63], 'W'}", &wanted, 1e-9);
    refuses("power_curve", "{[0, 2, 4], 'm^3/hr'}, {[30, 90, 60], 'W'}", &units, "straight line");
    refuses("power_curve", "{[2, 1], 'm^3/hr'}, {[30, 90], 'W'}", &units, "rising flows");
}

#[test]
fn bends_agree_with_the_table_of_idelchik() {
    // 90 degrees: 0.21 at a radius of one diameter, 0.15 at two; 45 degrees has 0.64 of it.
    gives("bend_loss", "{90, 'deg'}, 1", &[("1", 0.21)], 1e-9);
    gives("bend_loss", "{90, 'deg'}, 2", &[("1", 0.15)], 2e-2);
    gives("bend_loss", "{45, 'deg'}, 1", &[("1", 0.21 * 0.63)], 2e-2);
    gives("bend_loss", "{180, 'deg'}, 1", &[("1", 0.21 * 1.4)], 1e-9);
    refuses("bend_loss", "{90, 'deg'}, 0.4", &["1"], "at least half the diameter");
    refuses("bend_loss", "{200, 'deg'}, 1", &["1"], "at most 180");
}

#[test]
fn waves_are_slower_in_pipes_that_stretch() {
    // From the balance of mass: 1/c^2 = rho (1/K + D/(E e)), as compliances that add up
    let arguments = "{0.2, 'm'}, {5, 'mm'}, {210, 'GPa'}, {2.18, 'GPa'}, {998, 'kg/m^3'}";
    let c = 1.0 / (998.0_f64 * (1.0 / 2.18e9 + 0.2 / (210e9 * 5e-3))).sqrt();
    gives("wave_speed", arguments, &[("m/s", c)], 1e-9);
    let stiff = arguments.replace("210", "1e9");
    gives("wave_speed", &stiff, &[("m/s", 1478.0)], 1e-3);
    refuses("wave_speed", &arguments.replace("5, 'mm'", "0, 'mm'"), &["m/s"], "greater than 0");
}

#[test]
fn a_flow_coefficient_is_found_from_a_flow() {
    gives("kv_from_flow", "{3, 'm^3/hr'}, {0.25, 'bar'}, {1000, 'kg/m^3'}", &[("1", 6.0)], 1e-9);
    refuses(
        "kv_from_flow",
        "{3, 'm^3/hr'}, {0, 'bar'}, {1000, 'kg/m^3'}",
        &["1"],
        "must be greater than 0",
    );
}

#[test]
fn a_radiator_is_found_from_two_points() {
    let units = ["W", "1"];
    let second = 1500.0 * 0.6_f64.powf(1.3);
    let arguments =
        format!("{{1500, 'W'}}, {{50, 'K'}}, {{{second}, 'W'}}, {{30, 'K'}}, {{60, 'K'}}");
    let wanted = [(units[0], 1500.0 * 1.2_f64.powf(1.3)), (units[1], 1.3)];
    gives("radiator", &arguments, &wanted, 1e-9);
    refuses(
        "radiator",
        "{1500, 'W'}, {50, 'K'}, {1400, 'W'}, {30, 'K'}, {50, 'K'}",
        &units,
        "contradict",
    );
}

#[test]
fn an_expansion_vessel_holds_the_water_that_expands() {
    // 200 l from 10 to 80 degC, 3 l of reserve, gas at 1 bar and an end at 2.5 bar
    let arguments = "{200, 'l'}, {999.7, 'kg/m^3'}, {971.8, 'kg/m^3'}, {1, 'bar'}, {2.5, 'bar'}, {1, 'bar'}, {3, 'l'}";
    let water = 200.0 * (999.7 / 971.8 - 1.0) + 3.0;
    let volume = water * 3.5 / 1.5;
    gives("expansion_vessel", arguments, &[("l", volume)], 1e-9);
    // In that vessel, the gas has the end pressure when all of the water is in it.
    near(volume * 2.0 / (volume - water), 3.5, 1e-9);
    refuses("expansion_vessel", &arguments.replace("2.5", "0.9"), &["l"], "p_end above p_gas");
}

#[test]
fn a_floor_is_found_from_its_heat_flow() {
    let surface = (60.0_f64 / 8.92).powf(1.0 / 1.1);
    let arguments =
        format!("{{60, 'W/m^2'}}, {{{}, 'K'}}, {{0.02, 'm^2*K/W'}}", surface + 60.0 * 0.09);
    gives("floor_resistance", &arguments, &[("m^2*K/W", 0.07)], 1e-8);
    refuses(
        "floor_resistance",
        "{100, 'W/m^2'}, {9, 'K'}, {0.02, 'm^2*K/W'}",
        &["m^2*K/W"],
        "nothing is left",
    );
}

#[test]
fn slopes_do_not_depend_on_units() {
    gives("bend_loss", &format!("{{{}, 'rad'}}, 1", PI / 2.0), &[("1", 0.21)], 1e-9);
}
