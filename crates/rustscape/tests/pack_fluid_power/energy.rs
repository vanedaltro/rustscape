//! The account of every part between reservoirs: what a hydraulic part takes out of the
//! liquid is its heat, and a pneumatic one passes on mass and enthalpy.

use rustscape::session::{CompileOptions, Options, Project};

use crate::oil::work;
use crate::{ATM, BAR, held};

/// Names and pressures of ports, as [`held`] reads them.
fn ports(text: &str) -> Vec<(String, f64)> {
    let pairs = text.split_whitespace().filter_map(|word| word.split_once('='));
    pairs.map(|(name, bar)| (name.to_owned(), ATM + bar.parse::<f64>().unwrap() * BAR)).collect()
}

#[test]
fn hydraulic_parts_turn_what_the_oil_loses_into_heat() {
    for (part, text) in [
        ("valves.throttle", "A=50 B=3 s:0.3"),
        ("valves.check_valve", "A=50 B=3"),
        ("valves.valve_2_2", "A=50 B=3 s:0.8"),
        ("valves.valve_3_2", "P=50 A=10 T=0 s:0.1"),
        ("valves.valve_4_2", "P=50 A=10 B=20 T=0 s:0.8"),
        ("valves.valve_4_3", "P=50 A=10 B=20 T=0 s:-0.6"),
        ("valves.relief_valve", "A=210 B=2"),
        ("valves.reducing_valve", "P=150 A=57 T=1"),
        ("valves.reducing_valve", "P=150 A=66 T=1"),
        ("valves.sequence_valve", "A=85 B=30 Y=1"),
        ("valves.sequence_valve", "A=10 B=30 Y=1"),
        ("valves.counterbalance_valve", "A=150 B=2 X=30"),
        ("valves.counterbalance_valve", "A=10 B=20 X=0"),
        ("valves.pilot_check_valve", "A=2 B=60 X=30"),
        ("valves.flow_control_valve", "A=90 B=5 s:0.7"),
        ("valves.throttle_check_valve", "A=50 B=3 s:0.5"),
        ("valves.throttle_check_valve", "A=3 B=50 s:0.5"),
        ("storage.filter", "A=1 B=0.2 clogging:0.3"),
        ("storage.filter", "A=4 B=0.2 clogging:0.3"),
    ] {
        let mut run = held("liquid", part, text);
        run.to(0.3);
        let (mut mass, mut power, mut size) = (0.0, 0.0, 0.0_f64);
        for (name, p) in ports(text) {
            let flow = run.value(&format!("at_{name}.mdot"));
            mass += flow;
            power -= flow * work(ATM, p);
            size = size.max(flow.abs());
        }
        let heat = run.value("x.heat");
        assert!(size > 1e-3 && mass.abs() < 1e-9 * size, "{part}: {mass} of {size}");
        assert!(heat > 0.0 && (heat - power).abs() < 1e-6 * heat, "{part}: {heat}, not {power}");
    }
}

#[test]
fn pneumatic_parts_pass_on_mass_and_enthalpy() {
    for (part, text) in [
        ("throttle", "A=5 B=3 s:0.3"),
        ("check_valve", "A=5 B=3"),
        ("valve_3_2", "P=6 A=4 R=0 s:0.9"),
        ("valve_5_2", "P=6 A=4 B=3 RA=0 RB=0.5 s:0.1"),
        ("speed_controller", "A=5 B=3 s:0.4"),
        ("speed_controller", "A=3 B=5 s:0.4"),
        ("quick_exhaust", "P=3 A=4 R=0"),
        ("regulator", "P=8 A=5.4 R=0"),
        ("regulator", "P=8 A=6.6 R=0"),
        ("ejector", "P=5 V=-0.4 R=0"),
        ("ejector", "P=2 V=-0.4 R=0"),
    ] {
        let mut run = held("gas", &format!("pneumatics.{part}"), text);
        run.to(0.3);
        for quantity in ["mdot", "Phi"] {
            let flows = ports(text)
                .into_iter()
                .map(|(name, _)| run.value(&format!("at_{name}.{quantity}")));
            let flows: Vec<f64> = flows.collect();
            let size = flows.iter().fold(0.0_f64, |size, flow| size.max(flow.abs()));
            let sum: f64 = flows.iter().sum();
            assert!(size > 1e-6 && sum.abs() < 1e-9 * size, "{part}: {quantity} {flows:?}");
        }
    }
}

/// The examples of the package with an isothermal liquid: every part is resolved, no
/// statement is doubted, nothing is left out, and only drives give energy.
#[test]
fn every_hydraulic_example_accounts_for_its_oil() {
    for (name, until, givers) in [
        ("charged_accumulator", 0.5, &["pump"][..]),
        ("held_load", 0.9, &[]),
        ("hydrostatic_drive", 4.0, &["shaft", "boost"]),
        ("lifting", 2.0, &["circuit.motor"]),
        ("pressure_valves", 2.0, &["motor"]),
        ("steady_flow", 1.0, &["pump"]),
        ("switched_cylinder", 2.5, &["supply", "battery"]),
    ] {
        let packs = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../packs");
        let example = packs.join(format!("fluid_power/examples/{name}.scape"));
        let mut project = Project::open(example).unwrap();
        project.add_library(packs.join("fluid_power/models")).unwrap();
        let compiled = project.model(None, &[]).unwrap();
        let compiled = compiled.compile(&CompileOptions::default()).unwrap();
        let options = Options { energy: true, ..Options::until(until) };
        let mut run = compiled.simulate(&options).unwrap();
        run.run().unwrap();
        assert!(run.warnings().is_empty(), "{name}: {:?}", run.warnings());
        let report = run.energy().unwrap();
        assert!(report.left_out.is_empty(), "{name}\n{report}");
        let most = report.accounts.iter().map(|own| own.exchanged).fold(0.0, f64::max);
        for own in &report.accounts {
            assert!(own.resolved, "{name}: `{}`\n{report}", own.component);
            let gives = givers.contains(&own.component.as_str());
            let much = own.supplied > 1e-6 * most;
            assert_eq!(much, gives, "{name}: `{}`\n{report}", own.component);
        }
        assert!(report.imbalance().abs() < 1e-9 * most, "{name}\n{report}");
    }
}
