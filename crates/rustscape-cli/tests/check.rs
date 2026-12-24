//! `rustscape check`.

mod common;

use common::{Directory, RC};
use serde_json::Value;

const WRONG: &str = "component wrong
  parameters
    R = {1, 'kOhm'};
  end
  equations
    R == {1, 'V'};
  end
end
";

fn json(text: &str) -> Vec<Value> {
    let whole: Value = serde_json::from_str(text).unwrap();
    assert_eq!(whole["version"], 1);
    whole["diagnostics"].as_array().unwrap().clone()
}

#[test]
fn messages_show_the_code_the_place_and_the_line() {
    let here = Directory::with(&[("rc.scape", RC), ("wrong.scape", WRONG)]);
    let done = here.run(&["check", "rc.scape"]).with(0);
    assert!(done.output.is_empty() && done.errors == "1 file, 0 errors, 0 warnings or notes\n");
    let done = here.run(&["check"]).with(1);
    assert!(done.output.starts_with("error[unit-mismatch]: "), "{done:?}");
    assert!(done.output.contains("wrong.scape:6:"), "{done:?}");
    assert!(done.output.contains("    |     R == {1, 'V'};\n    |     ^\n"), "{done:?}");
    assert_eq!(done.errors, "2 files, 1 error, 0 warnings or notes\n");
}

#[test]
fn json_has_severity_code_message_and_places() {
    let here = Directory::with(&[("rc.scape", RC), ("wrong.scape", WRONG)]);
    let done = here.run(&["check", "rc.scape", "--format", "json"]).with(0);
    assert!(json(&done.output).is_empty() && done.errors.is_empty());
    let done = here.run(&["check", "wrong.scape", "--format=json"]).with(1);
    let found = json(&done.output);
    assert_eq!(found.len(), 1);
    let Value::Object(message) = &found[0] else { panic!() };
    let keys: Vec<&str> = message.keys().map(String::as_str).collect();
    assert_eq!(keys, ["code", "excerpt", "help", "labels", "message", "severity"]);
    assert_eq!(
        (&message["severity"], &message["code"]),
        (&"error".into(), &"unit-mismatch".into())
    );
    assert_ne!(message["message"].as_str().unwrap(), "");
    let label = &message["labels"][0];
    assert_eq!((&label["file"], &label["line"]), (&"wrong.scape".into(), &6.into()));
    assert!(label["column"].as_u64().unwrap() >= 5 && label["text"].is_string());
}

#[test]
fn files_that_cannot_be_read_are_reported_in_both_forms() {
    let here = Directory::new();
    here.write("latin.scape", b"component latin % caf\xe9\nend\n");
    here.write("broken.scape", "component broken\n");
    let done = here.run(&["check"]).with(1);
    assert!(done.output.contains("error[invalid-encoding]"), "{done:?}");
    assert!(done.output.contains("error[missing-end]"), "{done:?}");
    let found = json(&here.run(&["check", "--format", "json"]).with(1).output);
    let codes: Vec<&str> = found.iter().map(|message| message["code"].as_str().unwrap()).collect();
    assert!(codes.contains(&"invalid-encoding") && codes.contains(&"missing-end"), "{codes:?}");
}

#[test]
fn a_directory_without_models_is_refused() {
    let here = Directory::with(&[("notes.txt", "")]);
    assert!(here.run(&["check"]).with(2).errors.contains("no model files"));
    here.run(&["fmt"]).with(2);
    let done = here.run(&["check", "notes.txt"]).with(2);
    assert!(done.errors.contains("not a model file"));
}

const DOUBLE: &str = "component double < parts.base
  parameters
    k = 2;
  end
end
";

const BASE: &str = "component base
  parameters (Size = variable)
    a = 1;
  end
end
";

#[test]
fn libraries_supply_definitions_without_being_checked() {
    let here = Directory::with(&[("own/double.scape", DOUBLE), ("lib/parts/base.scape", BASE)]);
    let done = here.run(&["check", "own"]).with(1);
    assert!(done.output.contains("`parts`"), "{done:?}");
    let done = here.run(&["check", "own", "--library", "lib"]).with(0);
    assert!(done.output.is_empty(), "{done:?}");
    let done = here.run(&["check", "own", "lib"]).with(0);
    assert!(done.output.contains("warning[no-effect]") || done.output.contains("note[no-effect]"));
}

#[test]
fn a_whole_model_can_be_checked() {
    let open =
        "component open\n variables\n  x = 0;\n  y = 0;\n end\n equations\n  x == 1;\n end\nend\n";
    let here = Directory::with(&[("open.scape", open)]);
    here.run(&["check"]).with(0);
    let done = here.run(&["check", "--model", "open"]).with(1);
    assert!(done.output.contains("error[too-few-equations]: no equation determines `y`"));
    assert!(done.output.contains("help: add an equation or component"), "{done:?}");
    // The compiler does not know the text, but it is shown.
    assert!(done.output.contains("    |   y = 0;\n    |   ^"), "{done:?}");
    let done = here.run(&["check", "--model", "opne"]).with(1);
    assert!(done.output.contains("did you mean `open`?"));
}

#[test]
fn messages_appear_once() {
    let here = Directory::with(&[("wrong.scape", WRONG)]);
    let done = here.run(&["check", "wrong.scape", "wrong.scape"]).with(1);
    assert!(done.errors.starts_with("1 file, "), "{done:?}");
    assert_eq!(done.output.matches("error[unit-mismatch]").count(), 1, "{done:?}");
}

/// Paths that overlap are easy to write, for example with `*`.
#[test]
fn a_file_can_be_reached_in_several_ways() {
    let top = "component top\n components\n  part = rc;\n end\nend\n";
    let here = Directory::with(&[("m/rc.scape", RC), ("m/top.scape", top)]);
    let whole = here.0.join("m").display().to_string();
    for paths in [&["m", "./m"][..], &["m/top.scape", "m/rc.scape", "m"], &["m", &whole]] {
        let done = here.run(&[&["check"], paths].concat()).with(0);
        assert_eq!(done.output, "", "{paths:?}");
        assert!(done.errors.starts_with("2 files, 0 errors"), "{paths:?}: {done:?}");
    }
    here.run(&["run", "m/top.scape", "--library", "m", "--stop", "1 ms"]).with(0);
}

#[test]
fn an_error_after_many_notes_is_found() {
    let here = Directory::with(&[("wrong.scape", WRONG)]);
    for k in 0..501 {
        let text = format!("component c{k}\n parameters (Size = variable)\n  a = 1;\n end\nend\n");
        here.write(&format!("c{k}.scape"), text);
    }
    let done = here.run(&["check"]).with(1);
    assert!(done.output.contains("error[unit-mismatch]"), "{}", done.errors);
    assert!(done.output.contains("note[more-messages]"), "{}", done.errors);
}

/// Such a component can be a base of others, or hold constants.
#[test]
fn a_whole_model_may_have_no_variables() {
    let idle = "component idle\n  parameters\n    a = 1;\n  end\nend\n";
    let here = Directory::with(&[("idle.scape", idle)]);
    here.run(&["check", "idle.scape", "--model", "idle"]).with(0);
}
