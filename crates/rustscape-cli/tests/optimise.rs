//! `rustscape optimise`.

mod common;

#[path = "../../rustscape/examples/scenario.rs"]
mod scenario;

use std::fmt::Write;

use common::{Directory, check_page, repository};
use serde_json::Value;

/// A voltage that follows another one: `x` is `u (1 - exp(-t/tau))`.
const RELAX: &str = "component relax
  inputs
    u = {4, 'V'};
  end
  parameters
    tau = {2, 's'};
    room = {293.15, 'K'};
  end
  variables
    x = {value = {0, 'V'}, priority = priority.high};
    P = {0, 'kW'};
    T = {293.15, 'K'};
  end
  equations
    tau*der(x) == u - x;
    P == {1, 'kW'};
    T == room + x*{1, 'K/V'};
  end
end
";

#[test]
fn the_guide_shows_what_the_command_prints() {
    let here = Directory::new();
    check_page("command-line.md", 2, &here, &here.0);
}

/// Writes an answer as the scenario of all languages has it.
fn lines(answer: &Value, limits: &[&str]) -> String {
    let mut text = String::new();
    let mut line = |own: String| writeln!(text, "{own}").unwrap();
    let list = |own: &Value| own.as_array().unwrap().clone();
    let word = |own: &Value| match own {
        Value::Null => "-".to_owned(),
        Value::String(text) if text.is_empty() => "-".to_owned(),
        Value::String(text) => text.clone(),
        other => other.to_string(),
    };
    let bits = |own: &Value| format!("{:016x}", own.as_f64().unwrap_or(-1.0).to_bits());
    let column = |name: &str, values: &[Value]| {
        let rows: Vec<String> = values.iter().map(bits).collect();
        [vec![format!("column {name} {}", values.len())], rows].concat().join("\n")
    };
    let readings = |own: &Value| {
        let all = list(&own["readings"]);
        let all: Vec<Value> =
            all.iter().flat_map(|own| [own["value"].clone(), own["time"].clone()]).collect();
        column("readings", &all)
    };
    let kept = |own: &Value| if own["kept"] == true { "kept" } else { "missed" };
    let count = answer["coverage"]["count"].as_u64().unwrap_or(0);
    let fields = ["starts", "reached", "runs", "failed"].map(|name| word(&answer[name])).join(" ");
    let (ending, kind) = (word(&answer["ending"]), word(&answer["coverage"]["kind"]));
    line(format!("text found {ending} {kind} {count} {fields}"));
    for own in list(&answer["conflict"]) {
        line(format!("text conflict {own}"));
    }
    for design in list(&answer["designs"]) {
        line(format!("text design {}", kept(&design)));
        for own in list(&design["parameters"]) {
            let names = ["name", "unit", "part", "at"].map(|name| word(&own[name])).join(" ");
            line(format!("text parameter {names}"));
            line(format!("value value {}", bits(&own["value"])));
            line(column("slopes", &list(&own["slopes"])));
            for other in list(&own["neighbours"]) {
                line(format!("text neighbour {} {}", word(&other["part"]), kept(&other)));
                line(format!("value value {}", bits(&other["value"])));
                line(column("goals", &list(&other["goals"])));
            }
        }
        for own in list(&design["goals"]) {
            let case = own["case"].as_u64().map_or("mean".to_owned(), |own| own.to_string());
            line(format!("text goal {case}"));
            line(format!("value value {}", bits(&own["value"])));
            line(readings(&own));
        }
        for (own, words) in list(&design["limits"]).iter().zip(limits) {
            line(format!("text limit {words}"));
            let decides = if own["decides"] == true { "decides" } else { "-" };
            line(format!("text state {} {decides} {}", kept(own), own["case"]));
            line(format!("value margin {}", bits(&own["margin"])));
            line(format!("value price {}", bits(&own["price"])));
            line(readings(own));
        }
    }
    for own in list(&answer["failures"]) {
        line(format!("text failure {} {}", own["case"], word(&own["errors"][0]["code"])));
        line(column("values", &list(&own["values"])));
    }
    for own in list(&answer["notes"]) {
        line(format!("text note {}", word(&own["code"])));
    }
    text
}

#[test]
fn the_command_finds_the_designs_of_all_languages() {
    let folder = repository().join("bindings/scenario");
    let here = Directory::new();
    let model = folder.join("lift.scape");
    let model = model.to_str().unwrap();
    let run = |more: &[&str], code: i32| -> Value {
        let base = ["optimise", model, "--stop", "1 s", "--rtol", "1e-8", "--atol", "1e-10"];
        let base = [&base[..], &["--threads", "2", "--si", "--format", "json"], more].concat();
        serde_json::from_str(&here.run(&base).with(code).output).unwrap()
    };
    here.write(
        "lift.json",
        r#"{
          "vary": ["damping = 1 .. 40 N*s/m from 10 N*s/m", "stiffness = 50, 100, 200 N/m"],
          "goals": ["smallest reaches(x, 0.9 m)"],
          "limits": [
            "max(x) <= 1.05 m", "v <= 0.2 m/s within 0.001 m/s in heavy",
            "integral(v) = 0.9 .. 1.1 m"
          ],
          "cases": ["light: load = 1 kg", "heavy: load = 1.5 kg"]
        }"#,
    );
    here.write(
        "curve.json",
        r#"{
          "vary": [
            "filters = whole 2 .. 3",
            "damping = 10, 15, 25 N*s/m",
            {
              "name": "motor",
              "parts": [
                { "name": "broken", "values": { "price": -1 } },
                { "name": "small", "values": { "price": 1, "strength": "1" } },
                { "name": "big", "values": { "price": 2, "strength": 2.5 } }
              ]
            }
          ],
          "goals": ["smallest cost", "smallest rises(x, 0.9 m)"],
          "limits": ["max(x) <= 1.05 m", "noise <= 1.5"]
        }"#,
    );
    let search = ["--starts", "2", "--seed", "3"];
    let words = [
        "the largest value of `x` <= 1.05",
        "`v` at the end <= 0.2 in the case `heavy`",
        "the integral of `v` from 0.9 to 1.1",
    ];
    let mut found = String::from("section design\n");
    found += &lines(&run(&[&search[..], &["--problem", "lift.json"]].concat(), 0), &words);
    found += "section design-curve\n";
    let curve = ["--problem", "curve.json", "--points", "4", "--set", "lag=4 ms"];
    found += &lines(&run(&curve, 0), &[words[0], "`noise` at the end <= 1.5"]);
    found += "section design-conflict\n";
    let options = [
        "--vary",
        "damping = 1 .. 3 N*s/m",
        "--goal",
        "largest mean(x) on average",
        "--limit",
        "max(x) <= 1.05 m",
        "--limit",
        "v <= 20 cm/s within 1 mm/s in heavy",
        "--limit",
        "integral(v) = 90 .. 110 cm",
        "--case",
        "light: load = 1 kg",
        "--case",
        "heavy: load = 1500 g",
    ];
    found += &lines(&run(&[&search[..], &options].concat(), 1), &words);
    let expected = scenario::only_designs(&folder).unwrap();
    for (own, other) in found.lines().zip(expected.lines()) {
        assert_eq!(own, other);
    }
    assert_eq!(found, expected);
}

#[test]
fn values_have_the_units_of_the_declarations() {
    let here = Directory::with(&[("relax.scape", RELAX)]);
    let base = ["optimise", "relax.scape", "--stop", "1 s", "--rtol", "1e-9", "--atol", "1e-12"];
    let run = |more: &[&str]| here.run(&[&base[..], more].concat());
    // T is 20 degC and x in kelvins.
    let hot = ["--goal", "smallest T", "--limit", "T >= 22 degC within 1 deltadegC"];
    let vary = ["--vary", "tau = 100 .. 5000 ms from 3 s"];
    let done = run(&[&vary[..], &hot, &["--format", "csv"]].concat()).with(0).output;
    let mut rows = done.lines();
    let title = "tau [s],smallest T [K],T >= 22 degC within 1 deltadegC [K],kept,decides";
    assert_eq!(rows.next(), Some(title));
    let fields: Vec<&str> = rows.next().unwrap().split(',').collect();
    let kelvins: f64 = fields[1].parse().unwrap();
    // The tolerance says when a limit counts as kept, also for the search.
    assert!((kelvins - 295.15).abs() < 1.001 && fields[3] == "true", "{done}");
    let text = run(&[&vary[..], &["--goal", "largest integral(P)"]].concat()).with(0).output;
    assert!(text.contains("largest integral(P): 1 kW*s"), "{text}");
    let power = ["--goal", "smallest x", "--limit", "integral(P) <= 2 kJ"];
    let json = run(&[&vary[..], &power, &["--format", "json", "--si"]].concat()).with(0).output;
    let json: Value = serde_json::from_str(&json).unwrap();
    let limit = &json["designs"][0]["limits"][0];
    assert!((limit["margin"].as_f64().unwrap() - 1000.0).abs() < 1e-6, "{limit}");
    assert_eq!(json["designs"][0]["parameters"][0]["at"], "highest");

    run(&[&vary[..], &power, &["-o", "answer.csv"]].concat()).with(0);
    assert!(here.read("answer.csv").starts_with("tau [s],smallest x [V],"));
}

#[test]
fn mistakes_are_explained() {
    let here = Directory::with(&[("relax.scape", RELAX), ("wrong.json", "{\"vry\": []}")]);
    let vary = ["--vary", "tau = 1 .. 5 s"];
    let goal = ["--goal", "smallest x"];
    let both = [&vary[..], &goal].concat();
    for (code, more, part) in [
        (2, vec!["--vary", "tau = 1 .. 5 s"], "one or two goals"),
        (2, goal.to_vec(), "what can be chosen"),
        (2, [&goal[..], &["--vary", "tau"]].concat(), "NAME = 1 .. 40 UNIT"),
        (2, [&goal[..], &["--vary", "tau = 1 .. 5"]].concat(), "needs a unit such as `s`"),
        (2, [&goal[..], &["--vary", "tau = whole 1 .. 2.5"]].concat(), "whole numbers"),
        // They would be SI units, also of something in milliseconds.
        (2, [&goal[..], &["--vary", "tau = whole 1 .. 2"]].concat(), "`tau = 1, 2, 3 s`"),
        (1, [&goal[..], &["--vary", "tau = 1 .. 5 V"]].concat(), "unit-mismatch"),
        (1, [&goal[..], &["--vary", "tua = 1 .. 5 s"]].concat(), "`tua`"),
        (1, [&goal[..], &["--vary", "tau = 5 .. 1 s"]].concat(), "`tau`"),
        (2, [&vary[..], &["--goal", "x"]].concat(), "is no goal"),
        (1, [&vary[..], &["--goal", "smallest max(y)"]].concat(), "`y`"),
        (2, [&vary[..], &["--goal", "smallest reaches(x)"]].concat(), "reaches(x, 3 m)"),
        (2, [&both[..], &["--limit", "x < 3 V"]].concat(), "is no limit"),
        (1, [&both[..], &["--limit", "x <= 3 V in heavy"]].concat(), "invalid-unit"),
        (2, [&both[..], &["--case", "heavy"]].concat(), "is no case"),
        (2, [&both[..], &["--problem", "wrong.json"]].concat(), "`vry` has no meaning"),
        (2, [&both[..], &["--problem", "missing.json"]].concat(), "cannot read"),
        (2, [&both[..], &["--starts", "many"]].concat(), "whole number"),
        (2, [&both[..], &["--format", "xml"]].concat(), "`text`, `csv` and `json`"),
    ] {
        let done = here.run(&[&["optimise", "relax.scape", "--stop", "1 s"], &more[..]].concat());
        let done = done.with(code);
        assert!(done.output.is_empty() && done.errors.contains(part), "{more:?}: {done:?}");
    }
    // Names in cases can have commas.
    let done = here.run(
        &[&["optimise", "relax.scape", "--stop", "1 s"], &both[..], &["--case", "a: k(1,2) = 1"]]
            .concat(),
    );
    assert!(done.with(1).errors.contains("`k(1,2)`"));
    // No design keeps the limit: this is an answer with a code of its own.
    let limit = ["--limit", "x >= 3.9 V"];
    let done =
        here.run(&[&["optimise", "relax.scape", "--stop", "1 s"], &both[..], &limit].concat());
    let done = done.with(1);
    assert!(done.output.starts_with("No design was found"), "{done:?}");
    assert!(done.output.contains("x >= 3.9 V: 2.5"), "{done:?}");
    assert!(done.errors.contains("no design was found"), "{done:?}");
}
