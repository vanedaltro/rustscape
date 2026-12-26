//! `rustscape cad`: mechanisms from the assemblies in STEP files. The arm is that
//! of the scenario that all languages share.

mod common;

use std::f64::consts::PI;

use common::{Directory, repository};
use rustscape::session::{CompileOptions, Options, Project};
use serde_json::Value;

/// The arm before and after a change, and a motor for it.
fn arm() -> Directory {
    let here = Directory::new();
    let folder = repository().join("bindings/scenario/robot");
    for name in ["arm.step", "arm_new.step", "drive.scape", "driven.scape"] {
        here.write(name, std::fs::read(folder.join(name)).unwrap());
    }
    here
}

fn close(found: &Value, expected: f64) {
    let found = found.as_f64().unwrap();
    assert!((found - expected).abs() <= 1e-9 * expected.abs(), "{found}, not {expected}");
}

fn json(text: &str) -> Value {
    let own: Value = serde_json::from_str(text).unwrap();
    assert_eq!(own["version"], 1);
    own
}

const ACCEPTED: [&str; 11] = [
    "cad",
    "joints",
    "arm.step",
    "arm.scape",
    "--accept",
    "1=shoulder",
    "--accept",
    "2:fixed",
    "--accept",
    "3:fixed=far_seat",
    "--base=stand",
];

/// A text in `arm.scape` of the arm on its hinge, with both weights fast.
fn hinged() -> Directory {
    let here = arm();
    let done = here.run(&[
        "cad",
        "write",
        "arm.step",
        "--density",
        "2.7 g/cm^3",
        "--mass",
        "weight#1=5 g",
        "-o",
        "arm.scape",
    ]);
    assert_eq!(done.with(0).output, "arm.scape\n");
    let done = here.run(&[&ACCEPTED[..], &["--overwrite"]].concat()).with(0);
    assert_eq!(done.output, "arm.scape\n");
    here
}

#[test]
fn parts_have_masses_and_features() {
    let here = arm();
    // A plate of 60 x 40 x 10 mm with a hole that has a radius of 5 mm.
    let volume = 1e-9 * (24000.0 - 250.0 * PI);
    let by_hand = "arm=0.8 kg; [20 0 0] mm; [2 3 4] kg*cm^2";
    let options = ["--density", "7850 kg/m^3", "--mass", by_hand, "--format", "json"];
    let done = here.run(&[&["cad", "parts", "arm.step"], &options[..]].concat()).with(0);
    let found = json(&done.output);
    let parts = found["parts"].as_array().unwrap();
    assert_eq!(parts.len(), 4);
    assert_eq!(found["diagnostics"].as_array().unwrap().len(), 0);
    close(&parts[0]["volume"], volume);
    close(&parts[0]["mass"], 7850.0 * volume);
    assert_eq!(parts[0]["features"][0]["kind"], "hole");
    close(&parts[0]["features"][0]["radius"], 0.005);
    close(&parts[1]["mass"], 0.8);
    close(&parts[1]["inertia"][2][2], 4e-4);
    assert_eq!(parts[2]["name"], "weight#1");
    assert_eq!(parts[2]["bodies"][0], "near");

    let done = here.run(&["cad", "parts", "arm.step", "stand"]).with(0);
    assert!(done.output.starts_with("stand: 1 solid\n  volume   23.2146 cm^3\n"));
    assert!(done.output.contains("hole     radius 5 mm, 10 mm long at [20 20 5] mm"));
    assert!(!done.output.contains("mass") && !done.output.contains("arm:"), "{}", done.output);
}

#[test]
fn a_motor_turns_the_arm_before_and_after_a_change() {
    let here = hinged();
    let run = ["run", ".", "drive", "--stop", "0.3", "--record", "arm.shoulder.w"];
    let before = here.run(&run).with(0).last("arm.shoulder.w [rad/s]");
    // The library gives the same number to the last bit, as do the other languages.
    let model = Project::open(&here.0).unwrap().model(Some("drive"), &[]).unwrap();
    let options =
        Options { stop: 0.3, record: vec!["arm.shoulder.w".into()], ..Options::default() };
    let mut own = model.compile(&CompileOptions::default()).unwrap().simulate(&options).unwrap();
    own.run().unwrap();
    assert_eq!(own.value("arm.shoulder.w", None).unwrap().to_bits(), before.to_bits());
    // `crates/rustscape/tests/scenario.rs` has the closed form.
    let after = |inertia: f64| 120.0 * (1.0 - (-0.3 / (200.0 * inertia)).exp());
    let inertia = |found: f64| -0.3 / (200.0 * (1.0 - found / 120.0).ln());
    assert!((after(inertia(before)) - before).abs() < 1e-9);

    // The file changes, and the numbers of the weights with it.
    here.write("arm.step", here.read("arm_new.step"));
    let done = here.run(&["check", "."]).with(0);
    assert!(done.output.contains("warning[other-part]"), "{}", done.output);
    let old = here.read("arm.scape");
    let done = here.run(&["cad", "update", "arm.step", "arm.scape"]).with(0);
    assert!(done.errors.starts_with("`near` moved by 3 mm"), "{}", done.errors);
    assert_eq!(here.read("arm.scape"), old);
    let new = done.output;
    let done = here.run(&["cad", "update", "arm.step", "arm.scape", "--overwrite"]).with(0);
    assert_eq!(done.output, "arm.scape\n");
    assert_eq!(here.read("arm.scape"), new);
    let done = here.run(&["check", "."]).with(0);
    assert!(!done.output.contains("other-part"), "{}", done.output);
    // The weight still has 5 g at the same distance, and nearly the same moment.
    let later = here.run(&run).with(0).last("arm.shoulder.w [rad/s]");
    assert!((inertia(later) - inertia(before)).abs() < 1e-8, "{later}, {before}");

    let done = here.run(&["cad", "update", "arm.step", "arm.scape", "--overwrite"]).with(0);
    assert_eq!(done.output, "");
    assert!(done.errors.contains("nothing is to be changed"), "{}", done.errors);
    // The text says the mass of the arm, and the option is not lost in silence.
    let heavy = ["cad", "update", "arm.step", "arm.scape", "--mass", "arm=9 kg"];
    let done = here.run(&heavy).with(0);
    assert!(done.errors.contains("warning[unused-mass]"), "{}", done.errors);
    let last = ["cad", "update", "arm.step", "arm.scape", "--format", "json"];
    let found = json(&here.run(&last).with(0).output);
    assert_eq!(found["changed"], false);
    assert_eq!(found["written"], Value::Null);
}

#[test]
fn no_file_is_written_without_being_asked() {
    let here = arm();
    let write = ["cad", "write", "arm.step", "--density", "2700 kg/m^3"];
    let text = here.run(&write).with(0).output;
    assert!(text.starts_with("mechanism arm\n") && text.contains("'arm.step#weight#2'"));
    assert!(!here.0.join("arm.scape").exists());
    here.write("arm.scape", "mine");
    let output = [&write[..], &["--output", "arm.scape"]].concat();
    let done = here.run(&output).with(2);
    assert!(done.errors.contains("`arm.scape` exists already"), "{}", done.errors);
    assert_eq!(here.read("arm.scape"), "mine");
    here.run(&[&output[..], &["--overwrite"]].concat()).with(0);
    assert_eq!(here.read("arm.scape"), text);

    let done = here.run(&ACCEPTED).with(0);
    assert!(done.output.contains("shoulder = revolute(stand, arm"), "{}", done.output);
    assert_eq!(here.read("arm.scape"), text);
    let done = here.run(&[&ACCEPTED[..], &["-o", "hinged.scape", "--format=json"]].concat());
    let found = json(&done.with(0).output);
    assert_eq!(found["written"], "hinged.scape");
    assert_eq!(found["changed"], true);
    assert_eq!(found["text"], here.read("hinged.scape"));
    // Only texts are written.
    here.run(&[&write[..], &["-o", "arm.step", "--overwrite"]].concat()).with(2);
}

#[test]
fn joints_have_numbers() {
    let here = arm();
    let done = here.run(&["cad", "joints", "arm.step"]).with(0);
    assert!(done.output.starts_with("1: revolute between stand and arm (confidence high, clear)"));
    let done = here.run(&["cad", "joints", "arm.step", "--format", "json"]).with(0);
    let found = json(&done.output);
    assert_eq!(found["joints"][2]["number"], 3);
    assert_eq!(found["joints"][2]["bodies"][1], "far");
    assert_eq!(found["joints"][2]["clear"], true);

    let write = ["cad", "write", "arm.step", "--density", "2700 kg/m^3", "-o", "arm.scape"];
    here.run(&write).with(0);
    let accept =
        |more: &[&str]| here.run(&[&["cad", "joints", "arm.step", "arm.scape"], more].concat());
    let done = accept(&["--accept", "2:fixed", "--accept-clear", "--base", "stand"]).with(0);
    let kinds = ["= revolute(stand, arm", "= fixed(arm, near", "= revolute(arm, far"];
    for joint in kinds {
        assert!(done.output.contains(joint), "{joint} is not in\n{}", done.output);
    }
    for wrong in [&["--accept", "4"][..], &["--accept", "0"], &["--accept", "x"], &[]] {
        accept(wrong).with(2);
    }
    accept(&["--accept", "1:welded", "--base", "stand"]).with(2);
    accept(&["--accept", "1", "--base", "bench"]).with(1);
    let done = accept(&["--accept", "1"]).with(1);
    assert!(done.errors.contains("error[ambiguous-joint]"), "{}", done.errors);
}

#[test]
fn a_text_names_files_below_its_folder() {
    let here = arm();
    here.write("parts/arm.step", here.read("arm.step"));
    let write = ["cad", "write", "parts/arm.step", "--density", "2700 kg/m^3"];
    here.run(&[&write[..], &["-o", "robot.scape"]].concat()).with(0);
    let text = here.read("robot.scape");
    assert!(text.starts_with("mechanism robot\n") && text.contains("'parts/arm.step#arm'"));
    here.run(&["check", "robot.scape"]).with(0);
    here.run(&["cad", "update", "parts/arm.step", "robot.scape", "--overwrite"]).with(0);
    assert_eq!(here.read("robot.scape"), text);

    here.write("models/note.txt", "");
    let outside = [&write[..], &["-o", "models/robot.scape"]].concat();
    let done = here.run(&outside).with(2);
    assert!(done.errors.contains("outside this folder"), "{}", done.errors);
    here.run(&[&outside[..], &["--file", "cad/arm.step"]].concat()).with(0);
    assert!(here.read("models/robot.scape").contains("'cad/arm.step#arm'"));
}

#[test]
fn mistakes_have_codes_and_places() {
    let here = arm();
    here.write("cut.step", &here.read("arm.step")[..9000]);
    here.write("text.step", "solid cube");
    here.write("broken.scape", "mechanism broken\n  bodies\n    a = (;\n  end\nend\n");
    here.write("rc.scape", common::RC);
    let fails = |code: i32, part: &str, arguments: &[&str]| {
        let done = here.run(&[&["cad"], arguments].concat()).with(code);
        assert!(done.errors.contains(part), "{part} is not in\n{}", done.errors);
        assert_eq!(done.output, "");
    };
    for action in ["parts", "write", "joints"] {
        let own: &[&str] = if action == "write" { &["--density=1 g/cm^3"] } else { &[] };
        fails(2, "missing.step", &[&[action, "missing.step"], own].concat());
        fails(1, "error[invalid-step]", &[&[action, "cut.step"], own].concat());
        fails(1, "error[invalid-step]", &[&[action, "text.step"], own].concat());
    }
    fails(1, "error[unknown-part]", &["parts", "arm.step", "bolt"]);
    fails(1, "error[ambiguous-part]", &["parts", "arm.step", "weight"]);
    fails(1, "error[unknown-part]", &["parts", "arm.step", "--mass", "bolt=1 kg"]);
    fails(2, "density", &["write", "arm.step"]);
    fails(2, "`--density`", &["joints", "arm.step", "--density", "1 g/cm^3"]);
    fails(2, "PART=MASS", &["parts", "arm.step", "--mass", "1 kg"]);
    fails(2, "", &["parts", "arm.step", "--density", "5 kg"]);
    fails(2, "", &["parts", "arm.step", "--mass", "arm=1 second"]);
    fails(2, "", &["parts", "arm.step", "--density", "-5 kg/m^3"]);
    fails(2, "`parts`, `write`, `joints` or `update`", &[]);
    fails(2, "there is no `list`", &["list", "arm.step"]);
    fails(2, "name a STEP file", &["parts"]);
    fails(2, "name the text", &["update", "arm.step"]);
    fails(2, "none.scape", &["update", "arm.step", "none.scape"]);
    fails(1, "broken.scape:3:", &["update", "arm.step", "broken.scape"]);
    fails(1, "broken.scape:3:", &["joints", "arm.step", "broken.scape", "--accept", "1"]);
    fails(1, "error[not-changeable]", &["update", "arm.step", "rc.scape"]);
}
