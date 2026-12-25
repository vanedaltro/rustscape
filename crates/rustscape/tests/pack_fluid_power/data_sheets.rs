//! Parameters from the numbers of data sheets.

use std::fmt::Write as _;

use crate::bench::try_compile;
use crate::oil::density;
use crate::{ATM, BAR, PACK, bench, held, near};

/// A bench that shows the results of a function in the given units.
fn calling(function: &str, arguments: &str, units: &[&str]) -> String {
    let names: Vec<String> = (1..=units.len()).map(|k| format!("p{k}")).collect();
    let mut text = format!(
        "parameters\n[{}] = fluid_power.data_sheets.{function}({arguments});\nend\nvariables\n",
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

/// Calls a function and returns its results in the given units.
#[track_caller]
fn results(function: &str, arguments: &str, units: &[&str]) -> Vec<f64> {
    let mut run = bench(&calling(function, arguments, units));
    run.to(1e-3);
    (1..=units.len()).map(|k| run.value(&format!("xp{k}"))).collect()
}

#[track_caller]
fn gives(function: &str, arguments: &str, wanted: &[(&str, f64)]) {
    let units: Vec<&str> = wanted.iter().map(|(unit, _)| *unit).collect();
    for (value, (_, wanted)) in results(function, arguments, &units).iter().zip(wanted) {
        near(*value, *wanted, 1e-9);
    }
}

#[track_caller]
fn refuses(function: &str, arguments: &str, units: &[&str], message: &str) {
    match try_compile(PACK, &calling(function, arguments, units)) {
        Ok(_) => panic!("`{function}({arguments})` was accepted"),
        Err(errors) => assert!(errors.contains(message), "{errors}"),
    }
}

#[test]
fn flow_coefficients_give_the_flow_of_oil() {
    // Kv = 1.5 passes 1.5 m^3/h of water at 1 bar, and oil at 200 bar in proportion to
    // sqrt(dp/density).
    let oil = |area: &str| {
        let part = format!("valves.throttle(area = fluid_power.data_sheets.{area})");
        let mut run = held("liquid", &part, "A=200 B=0 s:1");
        run.to(1e-3);
        run.value("x.mdot")
    };
    let rho = density(ATM + 100.0 * BAR);
    let flow = 1.5 / 3600.0 * (200.0 * 1000.0 / rho).sqrt() * rho;
    near(oil("area_from_kv(1.5, 0.64, {1e-3, 'm^2'})"), flow, 1e-5);
    // The definitions of Kv and Cv in SI units
    let cv = 1.5 / 3600.0 / BAR.sqrt() / (3.785_411_784e-3 / 60.0 / 6_894.757_293_168_f64.sqrt());
    near(cv, 1.5 * 1.156, 1e-3);
    near(oil(&format!("area_from_cv({cv}, 0.64, {{1e-3, 'm^2'}})")), flow, 1e-5);
    let same = "area_from_flow({40, 'lpm'}, {10, 'bar'}, {870, 'kg/m^3'}, 0.64, {1e-3, 'm^2'})";
    let flow = 40.0 / 60_000.0 * (200.0 * 870.0 / rho / 10.0).sqrt() * rho;
    near(oil(same), flow, 1e-5);

    let area = ["m^2"];
    refuses("area_from_kv", "0, 0.64, {1e-3, 'm^2'}", &area, "Kv must be greater than 0");
    refuses("area_from_cv", "-1, 0.64, {1e-3, 'm^2'}", &area, "Cv must be greater than 0");
    refuses("area_from_kv", "1, 1.2, {1e-3, 'm^2'}", &area, "Cd must be above 0");
    refuses(
        "area_from_flow",
        "{40, 'lpm'}, {0, 'bar'}, {870, 'kg/m^3'}, 0.64, {1e-3, 'm^2'}",
        &area,
        "q, dp, rho and port_area must be greater than 0",
    );
}

#[test]
fn an_oil_has_the_viscosity_of_its_two_points() {
    let nu = |t: f64| {
        let text = format!("{{46, 'mm^2/s'}}, {{6.8, 'mm^2/s'}}, {{{t}, 'K'}}");
        results("oil_viscosity", &text, &["mm^2/s"])[0]
    };
    near(nu(313.15), 46.0, 1e-9);
    near(nu(373.15), 6.8, 1e-9);
    // On paper with the axes of Walther's formula, the points lie on a line. Half way
    // between them is the geometric mean of the temperatures.
    let height = |nu: f64| (nu + 0.7).log10().log10();
    let middle = nu((313.15_f64 * 373.15).sqrt());
    near(height(middle), f64::midpoint(height(46.0), height(6.8)), 1e-9);
    let points = |a: f64, b: f64| format!("{{{a}, 'mm^2/s'}}, {{{b}, 'mm^2/s'}}, {{300, 'K'}}");
    refuses("oil_viscosity", &points(6.8, 46.0), &["mm^2/s"], "nu_40 and nu_100 contradict");
    refuses("oil_viscosity", &points(5.0, 1.0), &["mm^2/s"], "nu_100 must be 2");
}

#[test]
fn the_losses_of_machines_need_numbers_that_agree() {
    let numbers = "{45, 'cm^3/rev'}, {200, 'bar'}, {1500, 'rpm'}, {46, 'mm^2/s'}, {870, 'kg/m^3'}";
    let units = ["1", "1", "1"];
    // Without losses
    for function in ["pump_losses", "motor_losses"] {
        assert_eq!(results(function, &format!("{numbers}, 1, 1, 0.3"), &units), [0.0; 3]);
        refuses(
            function,
            &format!("{numbers}, 0.9, 0.95, 0.3"),
            &units,
            "efficiency_total and efficiency_volumetric contradict",
        );
        refuses(
            function,
            &format!("{numbers}, 1.1, 0.9, 0.3"),
            &units,
            "efficiency_volumetric must be",
        );
        refuses(function, &format!("{numbers}, 0.95, 0.9, 2"), &units, "viscous_share must be");
        let still = numbers.replace("1500", "0");
        refuses(function, &format!("{still}, 0.95, 0.9, 0.3"), &units, "must be greater than 0");
    }
}

#[test]
fn a_spool_comes_back_from_its_frequency_response() {
    // Where a system of second order falls to 1/sqrt(2)
    for damping in [0.5_f64, 0.8, 1.2] {
        let c = 1.0 - 2.0 * damping * damping;
        let amplitude = 40.0 * (c + (c * c + 1.0).sqrt()).sqrt();
        gives(
            "spool_dynamics",
            &format!("{{{amplitude}, 'Hz'}}, {{40, 'Hz'}}"),
            &[("Hz", 40.0), ("1", damping)],
        );
    }
    let units = ["Hz", "1"];
    refuses(
        "spool_dynamics",
        "{70, 'Hz'}, {40, 'Hz'}",
        &units,
        "f_amplitude and f_phase contradict",
    );
    refuses("spool_dynamics", "{0, 'Hz'}, {40, 'Hz'}", &units, "must be greater than 0");
}

#[test]
fn a_solenoid_comes_back_from_its_forces() {
    // i = 1.25 A at 24 V; the force is i^2/2 L g/(g + gap)^2.
    let (l, g) = (0.4_f64, 3e-3_f64);
    let force = |gap: f64| 1.25_f64.powi(2) / 2.0 * l * g / (g + gap).powi(2);
    let numbers = |start: f64, end: f64| {
        format!("{{24, 'V'}}, {{30, 'W'}}, {{{start}, 'N'}}, {{{end}, 'N'}}, {{3, 'mm'}}")
    };
    let units = ["Ohm", "H", "m"];
    gives("solenoid_coil", &numbers(force(g), force(0.0)), &[("Ohm", 19.2), ("H", l), ("m", g)]);
    refuses("solenoid_coil", &numbers(50.0, 40.0), &units, "F_start and F_end contradict");
    refuses("solenoid_coil", &numbers(0.0, 40.0), &units, "must be greater than 0");
}

#[test]
fn an_accumulator_is_as_large_as_needed() {
    // Boyle: 10 l at 90 bar take 9 l at 100 bar and 4.5 l at 200 bar.
    let numbers = |charge: f64, low: f64, high: f64, n: f64| {
        format!("{{4.5, 'l'}}, {{{charge}, 'bar'}}, {{{low}, 'bar'}}, {{{high}, 'bar'}}, {n}")
    };
    gives("accumulator_size", &numbers(90.0, 100.0, 200.0, 1.0), &[("l", 10.0)]);
    let quick = 4.5 / (0.9_f64.powf(1.0 / 1.4) - 0.45_f64.powf(1.0 / 1.4));
    gives("accumulator_size", &numbers(90.0, 100.0, 200.0, 1.4), &[("l", quick)]);
    let refused = |text: &str, message| refuses("accumulator_size", text, &["l"], message);
    refused(&numbers(110.0, 100.0, 200.0, 1.0), "p_gas and p_low contradict");
    refused(&numbers(90.0, 200.0, 200.0, 1.0), "p_high must be greater");
    refused(&numbers(90.0, 100.0, 200.0, 0.5), "exponent must be");
}

#[test]
fn a_pneumatic_valve_comes_back_from_two_flows() {
    // C = 2.5 l/(s*bar) and b = 0.35: 15 l/s leave freely from 6 bar, and from 7 bar to
    // 6 bar flow 17.5 sqrt(1 - ((6/7 - 0.35)/0.65)^2) l/s.
    let q = 17.5 * (1.0 - ((6.0_f64 / 7.0 - 0.35) / 0.65).powi(2)).sqrt();
    let numbers =
        |q: f64| format!("{{15, 'l/s'}}, {{6, 'bar'}}, {{{q}, 'l/s'}}, {{7, 'bar'}}, {{6, 'bar'}}");
    let units = ["l/(s*bar)", "1"];
    gives("pneumatic_flow", &numbers(q), &[(units[0], 2.5), (units[1], 0.35)]);
    refuses("pneumatic_flow", &numbers(18.0), &units, "q_free and q contradict");
    refuses("pneumatic_flow", &numbers(5.0), &units, "the two points contradict");
    refuses("pneumatic_flow", &numbers(-5.0), &units, "must be greater than 0");
}
