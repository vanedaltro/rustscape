//! Every example accounts for all energy, in regular and irregular waves.

use rustscape::session::{Options, Project};

use crate::{audit, root, run_with, stored, value, with_packages};

#[test]
fn every_example_accounts_for_its_energy() {
    for (name, until, take_off, givers) in [
        ("buoy_with_generator", 40.0, "generator", &["float"][..]),
        (
            "buoy_with_hydraulics",
            60.0,
            "hydraulics",
            &["float", "hydraulics.low", "hydraulics.high"],
        ),
        ("buoy_in_a_sea", 120.0, "hydraulics", &["float", "hydraulics.low", "hydraulics.high"]),
        ("reactive_buoy", 80.0, "take_off", &["float"]),
        ("latched_buoy", 80.0, "generator", &["float"]),
        ("flap_with_generator", 80.0, "generator", &["push"]),
        (
            "flap_with_hydraulics",
            80.0,
            "hydraulics",
            &["push", "hydraulics.low", "hydraulics.high"],
        ),
    ] {
        let path = root().join(format!("packs/marine/examples/{name}.scape"));
        let text = std::fs::read_to_string(path).unwrap();
        // What passes the take-off, counted from outside.
        let given = match take_off {
            "generator" => "meter.power".to_owned(),
            other => format!("{other}.delivered"),
        };
        let end = text.rfind("end").unwrap();
        let text = format!(
            "{}
             variables
               in = {{0, 'J'}}; out = {{0, 'J'}}; warm = {{0, 'J'}};
             end
             equations
               in == integ({take_off}.absorbed); out == integ({given}); warm == integ({take_off}.heat);
             end
             end",
            &text[..end]
        );
        let project = with_packages(Project::from_text(&format!("{name}.scape"), &text));
        let options = Options { rtol: 1e-7, atol: 1e-9, energy: true, ..Options::until(until) };
        let own = run_with(&project, name, &options);
        assert!(own.warnings().is_empty(), "{name}: {:?}", own.warnings());
        audit(&own, givers);
        let [taken, given, warm] = ["in", "out", "warm"].map(|name| value(&own, name));
        let left = taken - given - warm - stored(&own, &format!("{take_off}."));
        println!("{name}: absorbed {taken}, delivered {given}, lost {warm}, missing {left}");
        assert!(left.abs() < 1e-3 * taken && given > 0.5 * taken, "{name}: {left} of {taken}");
    }
}
