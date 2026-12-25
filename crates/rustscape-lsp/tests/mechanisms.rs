//! Mechanisms in an editor.

mod client;

use client::Client;
use serde_json::{Value, json};

fn code(message: &Value) -> &str {
    message["code"].as_str().unwrap_or_default()
}

const ARM: &str = "mechanism arm
  % An arm
  parameters
    long = {0.5, 'm'};   % How long it is
  end
  nodes
    motor = foundation.mechanical.rotational.rotational;
  end
  outputs
    height = {0, 'm'};
  end
  equations
    height == tip.z;
  end
  bodies
    upper = sphere({3, 'kg'}, {0.1, 'm'}, at = {[0.5 0 0], 'm'});
    lower = sphere({2, 'kg'}, {0.1, 'm'});
  end
  joints
    shoulder = revolute(ground, upper, [0 -1 0]);
    elbow = revolute(upper, lower, [0 -1 0], on_parent = long * [1 0 0], damping = {1, 'N*m*s/rad'});
  end
  contacts
    floor = touch(ground, lower, second_shape = sphere({0.1, 'm'}));
  end
  ports
    motor = joint(shoulder);
  end
  sensors
    tip = point(lower);
  end
end
";

fn labels(list: &Value) -> Vec<&str> {
    list.as_array().unwrap().iter().filter_map(|item| item["label"].as_str()).collect()
}

#[test]
fn an_editor_knows_the_parts_of_a_mechanism() {
    let mut client = Client::new("mechanism", &[("arm.scape", ARM)], json!({}));
    client.open("arm.scape");
    client.wait("arm.scape", |version, list| *version == 1 && list.is_empty());

    let mut hover = |word: &str, skip: usize| {
        let place = client.at("arm.scape", word, skip);
        let found = client.request("textDocument/hover", place);
        found["contents"]["value"].as_str().unwrap_or_default().to_owned()
    };
    assert!(hover("revolute", 0).contains("A hinge."));
    assert!(hover("damping", 0).contains("Viscous damping"));
    assert!(hover("sphere({0.1", 0).contains("A ball."));
    assert!(hover("elbow", 0).contains("joint elbow = revolute(upper"));
    assert!(hover("lower", 1).contains("body lower = sphere("));
    assert!(hover("z;", 0).contains("Place along z"));
    assert!(hover("arm", 0).contains("mechanism arm"));

    // Everywhere it is used, also in other sections.
    let mut place = client.at("arm.scape", "lower", 0);
    place["newName"] = "forearm".into();
    let edit = client.request("textDocument/rename", place);
    let text = edit.to_string();
    assert_eq!(text.matches("\"forearm\"").count(), 4, "{text}");
    let mut place = client.at("arm.scape", "motor", 1);
    place["newName"] = "drive".into();
    let edit = client.request("textDocument/rename", place);
    assert_eq!(edit.to_string().matches("\"drive\"").count(), 2, "{edit}");
}

#[test]
fn an_editor_proposes_the_parts_of_a_mechanism() {
    let mut client = Client::new("propose", &[("arm.scape", ARM)], json!({}));
    client.open("arm.scape");
    let mut version = 1;
    // The text before the cursor takes the place of a line.
    let mut propose = |line: &str, new: &str| {
        let text = ARM.replace(line, new);
        assert_ne!(text, ARM);
        version += 1;
        client.change("arm.scape", version, &text);
        let place = client.position("arm.scape", &text, text.find(new).unwrap() + new.len());
        labels(&client.request("textDocument/completion", place))
            .into_iter()
            .map(str::to_owned)
            .collect::<Vec<String>>()
    };
    let elbow = ARM.lines().find(|line| line.contains("elbow =")).unwrap();
    let has = |list: &[String], wanted: &[&str], unwanted: &[&str]| {
        for label in wanted {
            assert!(list.iter().any(|own| own == label), "no {label} in {list:?}");
        }
        for label in unwanted {
            assert!(!list.iter().any(|own| own == label), "{label} in {list:?}");
        }
    };
    let list = propose(elbow, "    elbow = ");
    has(&list, &["revolute", "prismatic", "screw", "curve"], &["sphere", "rod", "damping"]);
    let list = propose(elbow, "    elbow = revolute(upper, ");
    has(&list, &["damping", "on_parent", "lower", "ground", "long"], &["touch"]);
    let list = propose("second_shape = sphere({0.1, 'm'})", "second_shape = ");
    has(&list, &["sphere", "hull"], &["upper"]);
    let list = propose("  ports\n    motor = joint(shoulder);\n", "  ports\n    ");
    has(&list, &["motor"], &["upper"]);
    let list = propose("height == tip.z;", "height == tip.");
    has(&list, &["x", "vz"], &["q"]);
    let list =
        propose("  contacts\n", "  constraints\n    a = rod(upper, lower, long);\n  end\n  ");
    has(&list, &["sensors", "bodies", "parameters"], &["revolute"]);
}

#[test]
fn a_mistake_in_a_mechanism_is_shown() {
    let text = ARM.replace("revolute(upper, lower", "revolute(uper, lower");
    let mut client = Client::new("mistake", &[("arm.scape", &text)], json!({}));
    client.open("arm.scape");
    let found = client.wait("arm.scape", |_, list| !list.is_empty());
    assert_eq!(code(&found[0]), "unknown-name");
    assert_eq!(found[0]["range"]["start"], json!({ "line": 20, "character": 21 }));
}
