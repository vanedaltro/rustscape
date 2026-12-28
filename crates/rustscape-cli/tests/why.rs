//! `rustscape why`.

mod common;

#[path = "../../rustscape/examples/scenario.rs"]
mod scenario;

use std::fmt::Write;

use common::{Directory, RC, check_page, repository};
use serde_json::Value;

/// Two inputs drive a value apart; `y` shows only the switched one.
const VALVE: &str = "component valve
  variables
    level = {value = {0, 'm'}, priority = priority.high};
  end
  variables (Event = true)
    open = 0;
  end
  events
    when edge(level > {1.01, 'm'})
      open = 1;
    elsewhen edge(level < {0.99, 'm'})
      open = 0;
    end
  end
  equations
    der(level) == {1, 'm/s'} - open*{2, 'm/s'};
  end
end
";

#[test]
fn the_guide_shows_what_the_command_prints() {
    let here = Directory::new();
    check_page("why.md", 8, &here, &here.0);
}

/// Writes an answer as the scenario of all languages has it.
fn lines(answer: &Value) -> String {
    let mut text = String::new();
    let word = |own: &Value| match own.as_str() {
        Some("") => "-".to_owned(),
        Some(text) => text.to_owned(),
        None => own.to_string(),
    };
    let bits = |own: &Value| format!("{:016x}", own.as_f64().unwrap_or(-1.0).to_bits());
    let flag = |own: &Value| u8::from(own == &Value::Bool(true));
    let head = ["question", "determination"].map(|name| word(&answer[name])).join(" ");
    let (doubtful, solved) = (flag(&answer["doubtful"]), flag(&answer["solved"]));
    writeln!(text, "text answer {head} {doubtful} {solved}").unwrap();
    for name in ["from", "to", "before", "after", "remainder"] {
        writeln!(text, "value {name} {}", bits(&answer[name])).unwrap();
    }
    for own in answer["reasons"].as_array().unwrap() {
        let names = ["level", "kind", "count", "line", "column", "component", "name"];
        let names = names.map(|name| word(&own[name])).join(" ");
        writeln!(text, "text reason {names}").unwrap();
        for name in ["value", "time"] {
            writeln!(text, "value {name} {}", bits(&own[name])).unwrap();
        }
        for name in own["variables"].as_array().unwrap() {
            writeln!(text, "text variable {}", word(name)).unwrap();
        }
    }
    text
}

#[test]
fn the_command_answers_as_all_languages_do() {
    let folder = repository().join("bindings/scenario");
    let here = Directory::new();
    let changes = "time,value,name\n60,7,G\n120,400,draw\n";
    here.write("changes.csv", changes);
    // The first value of `draw` belongs to the model for the command.
    let model = std::fs::read_to_string(folder.join("boiler.scape")).unwrap();
    here.write("boiler.scape", model.replace("draw = {0, 'W'}", "draw = {1500, 'W'}"));
    let mut found = String::from("section why\n");
    for question in [
        &["--of", "T", "--at", "200"][..],
        &["--of", "loss", "--at", "100"],
        &["--of", "T", "--from", "50", "--to", "200"],
        &["--from", "100", "--to", "200"],
    ] {
        let base = ["why", "boiler.scape", "--stop", "200", "--rtol", "1e-7", "--atol", "1e-10"];
        let more = ["--max-step", "5", "--set", "C=8 kJ/K", "--tunable", "G"];
        let list = ["--changes", "changes.csv", "--format", "json"];
        let done = here.run(&[&base[..], &more, &list, question].concat()).with(0);
        found += &lines(&serde_json::from_str(&done.output).unwrap());
    }
    let expected = scenario::only_why(&folder, changes).unwrap();
    for (own, other) in found.lines().zip(expected.lines()) {
        assert_eq!(own, other);
    }
    assert_eq!(found, expected);
}

#[test]
fn a_question_can_leave_out_times() {
    let here = Directory::with(&[("rc.scape", RC), ("valve.scape", VALVE)]);
    let end = here.run(&["why", "rc.scape", "--of", "i", "--stop", "1 ms"]).with(0).output;
    let same = ["why", "rc.scape", "--of", "i", "--at", "1 ms", "--stop", "1 ms"];
    assert_eq!(end, here.run(&same).with(0).output);
    assert!(end.contains("`i` is") && end.contains("rc.scape:10:5"), "{end}");
    let start = here.run(&["why", "rc.scape", "--of", "v", "--at", "0", "--stop", "1 ms"]);
    assert!(start.with(0).output.starts_with("`v` is 1 V at 0 s"));
    let change = here.run(&["why", "rc.scape", "--of", "v", "--to", "1 ms"]).with(0).output;
    assert!(change.contains("from 1 V"), "{change}");
    // An event that comes again and again.
    let slow = here.run(&["why", "valve.scape", "--from", "2", "--to", "3"]).with(0).output;
    assert!(slow.contains("level > {1.01, 'm'}") || slow.contains("level > 1.01"), "{slow}");
}

#[test]
fn a_run_that_fails_is_explained_up_to_there() {
    let model = "component wall
  variables
    x = {value = {1, 'm'}, priority = priority.high};
  end
  equations
    assert(x > {0.5, 'm'}, 'too close');
    der(x) == {-1, 'm/s'};
  end
end
";
    let here = Directory::with(&[("wall.scape", model)]);
    let done = here.run(&["why", "wall.scape", "--from", "0", "--to", "2", "--stop", "2"]).with(1);
    assert!(done.errors.contains("too close") && !done.output.is_empty(), "{done:?}");
    let done = here.run(&["why", "wall.scape", "--of", "x", "--at", "0.2", "--stop", "2"]).with(1);
    assert!(done.output.starts_with("`x` is 0.8 m at 0.2 s"), "{done:?}");
    let done = here.run(&["why", "wall.scape", "--of", "x", "--at", "2", "--stop", "2"]).with(1);
    assert!(done.errors.contains("too close") && done.output.is_empty(), "{done:?}");
}

#[test]
fn mistakes_are_explained() {
    let here = Directory::with(&[("rc.scape", RC)]);
    for (code, more, part) in [
        (2, &[][..], "`--of`"),
        (2, &["--of", "v", "--at", "1", "--from", "0"], "choose one"),
        (2, &["--from", "2", "--to", "1"], "does not go forward"),
        (2, &["--at", "1"], "`--of`"),
        (2, &["--of", "v", "--format", "csv"], "`text` or `json`"),
        (2, &["--of", "v", "--changes", "missing.csv"], "cannot read"),
        (1, &["--of", "w"], "`w`"),
        (2, &["--of", "v", "--at", "1 V"], "`--at`"),
    ] {
        let done = here.run(&[&["why", "rc.scape", "--stop", "2"], more].concat()).with(code);
        assert!(done.output.is_empty() && done.errors.contains(part), "{more:?}: {done:?}");
    }
}
