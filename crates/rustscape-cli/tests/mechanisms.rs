//! Mechanisms in files, with every command that reads models.

mod common;

use common::{Directory, repository};

const G: f64 = 9.80665;

fn example(name: &str) -> String {
    let path = repository().join("docs/examples/mechanisms").join(name);
    std::fs::read_to_string(path).unwrap()
}

fn files() -> Directory {
    let here = Directory::new();
    for name in ["arm.scape", "driven_arm.scape", "hoist.scape", "lift.scape", "moved_arm.scape"] {
        here.write(&format!("models/{name}"), example(name));
    }
    here
}

#[test]
fn a_mechanism_runs_from_its_file() {
    let here = files();
    here.run(&["check", "models"]).with(0);
    here.run(&["fmt", "--check", "models"]).with(0);
    let hoist = ["run", "models/hoist.scape", "--stop", "0.5 s"];
    let done = here.run(&[&hoist[..], &["--set", "heavy=5 kg"]].concat()).with(0);
    // Atwood: m (a - b) / (a + b) and 2 a b / (a + b).
    assert!((done.last("right.v [m/s]") - 1.5 / 7.0 * G).abs() < 1e-5, "{done:?}");
    assert!((done.last("rope.tension [N]") - 20.0 / 7.0 * G).abs() < 1e-5, "{done:?}");
    // A part of another component.
    let driven = ["run", "models", "driven_arm", "--stop", "1 s", "--record", "robot.**"];
    let done = here.run(&driven).with(0);
    assert!(done.last("robot.tip.z [m]") > -0.9, "{done:?}");
    assert!(done.last("robot.shoulder.q [rad]") > -1.0, "{done:?}");
}

#[test]
fn a_mistake_has_its_place() {
    let here = files();
    let text = example("arm.scape").replace("revolute(upper, lower", "revolute(uper, lower");
    here.write("models/arm.scape", text);
    let done = here.run(&["check", "models"]).with(1);
    assert!(done.output.contains("error[unknown-name]: there is no body `uper`"), "{done:?}");
    assert!(done.output.replace('\\', "/").contains("models/arm.scape:20:26"), "{done:?}");
    assert!(done.output.contains("the bodies are `ground`, `upper`, `lower`"), "{done:?}");
}

#[test]
fn pictures_and_pages_show_bodies_and_joints() {
    let here = files();
    let done = here.run(&["diagram", "models", "driven_arm", "--levels", "2"]).with(0);
    for shown in [">shoulder<", ">elbow<", ">upper<", ">ground<", ">machine<"] {
        assert!(done.output.contains(shown), "{shown}: {done:?}");
    }
    let done = here.run(&["diagram", "models", "driven_arm"]).with(0);
    assert!(done.output.contains(">robot<") && !done.output.contains(">elbow<"), "{done:?}");

    here.write("arms/rustscape.toml", "[package]\nname = \"arms\"\nversion = \"1.0.0\"\n");
    here.write("arms/models/arms/arm.scape", example("arm.scape"));
    here.run(&["doc", "arms"]).with(0);
    let page = here.read("arms/reference/arms.md");
    for shown in
        ["An arm with two links", "| `l1` | `0.5` | `m` |", "elbow = revolute(upper, lower"]
    {
        assert!(page.contains(shown), "{shown}: {page}");
    }
    here.run(&["doc", "arms", "--check"]).with(0);
}
