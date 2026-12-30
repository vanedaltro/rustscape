//! Why a run did what it did, asked as the model editor does.
#![cfg(feature = "why")]

use rustscape::session::{CompileOptions, Explanation, Options, Project, Simulation, read_changes};
use rustscape_web::Engine;
use serde_json::{Value, json};

/// The models of the guide, in their order.
fn guide(number: usize) -> String {
    let page = std::fs::read_to_string("../../docs/why.md").unwrap();
    let mut all = page.split("```scape\n").skip(1);
    all.nth(number).unwrap().split("```").next().unwrap().to_owned()
}

/// A heater that somebody switches while the run goes on.
const SWITCHED: &str = "component heater
  inputs
    power = {100, 'W'};
  end
  variables
    T = {value = {20, 'degC'}, priority = priority.high};
  end
  variables (Event = true)
    on = 1;
  end
  events
    when edge(T > {23, 'degC'})
      on = 0;
    elsewhen edge(T < {21, 'degC'})
      on = 1;
    end
  end
  equations
    {100, 'J/K'}*der(T) == on*power - {5, 'W/K'}*(T - {290, 'K'});
  end
end
";

/// A variable, or none for a slow stretch, with two times.
type Asked = (Option<&'static str>, f64, f64);

fn ask(engine: &mut Engine, action: &Value) -> Value {
    let request = json!({"do": "why", "action": action});
    serde_json::from_slice(&engine.answer(request.to_string().as_bytes())).unwrap()
}

/// Asks, goes on in parts, and says how many there were.
fn answer(engine: &mut Engine, question: &Value, steps: usize) -> (Value, usize) {
    let begun = ask(engine, question);
    assert_eq!(begun["ok"], true, "{begun}");
    let mut last = 0.0;
    for count in 1.. {
        let answer = ask(engine, &json!({"act": "advance", "steps": steps}));
        if answer["done"] != false {
            return (answer, count);
        }
        let time = answer["time"].as_f64().unwrap();
        assert!(time > last, "{answer}");
        last = time;
    }
    unreachable!()
}

fn question(plan: &Value, name: Option<&str>, from: f64, to: f64) -> Value {
    json!({"act": "ask", "plan": plan, "name": name, "from": from, "to": to})
}

/// The same run without the engine of the page, up to its end.
fn run(text: &str, stop: f64, changes: &str) -> Simulation {
    let name = text.split_whitespace().nth(1).unwrap();
    let model = Project::from_text(&format!("{name}.scape"), text).model(None, &[]).unwrap();
    let compiled = model.compile(&CompileOptions::default()).unwrap();
    let mut run = compiled.simulate(&Options::until(stop)).unwrap();
    run.repeat(&read_changes(changes).unwrap()).unwrap();
    run.run().unwrap();
    run
}

fn explained(run: &Simulation, name: Option<&str>, from: f64, to: f64) -> Explanation {
    match name {
        Some(name) if from == to => (&run.explain_value(name, to).unwrap()).into(),
        Some(name) => (&run.explain_change(name, from, to).unwrap()).into(),
        None => (&run.explain_slow(from, to).unwrap()).into(),
    }
}

/// The lines of the page have the reasons of all languages, each kind in the same
/// order, with the same bits, places and next questions. All together, they have the
/// numbers that the command line writes, in its order.
fn compare(answer: &Value, expected: &Explanation) {
    assert_eq!(answer["ok"], true, "{answer}");
    let lines = answer["lines"].as_array().unwrap();
    let mut kinds: Vec<&str> = expected.reasons.iter().map(|own| own.kind.as_str()).collect();
    kinds.sort_unstable();
    kinds.dedup();
    // The title has these.
    kinds.retain(|own| !["work", "variable"].contains(own));
    assert!(!kinds.is_empty(), "{expected:?}");
    for kind in kinds {
        let own: Vec<&Value> = lines.iter().filter(|own| own["kind"] == kind).collect();
        let wanted: Vec<_> = expected.reasons.iter().filter(|own| own.kind == kind).collect();
        assert_eq!(own.len(), wanted.len(), "{kind} in {answer}");
        for (line, reason) in own.into_iter().zip(wanted) {
            if let Some(value) = line["value"].as_f64() {
                assert_eq!(value.to_bits(), reason.value.to_bits(), "{line}");
            }
            if reason.line > 0 && kind != "condition" {
                let place = (&line["place"]["file"], &line["place"]["line"]);
                assert_eq!(place, (&json!(reason.file), &json!(reason.line)), "{line}");
            }
            // What a rate comes from follows below it.
            if !reason.variables.is_empty() && kind != "rate" {
                assert_eq!(line["next"], json!(reason.variables), "{line}");
            }
        }
    }
    let mut rest = expected.text.as_str();
    let amounts = lines.iter().filter_map(|own| own["amount"].as_str());
    for amount in amounts.filter(|own| !own.is_empty()) {
        let place = rest.find(amount);
        rest = &rest[place.unwrap_or_else(|| panic!("{amount} in {}", expected.text))..];
    }
}

#[test]
fn the_faults_of_the_guide_are_found_as_on_the_command_line() {
    let mut engine = Engine::new();
    let cases: [(usize, f64, &[Asked]); 4] = [
        (0, 7200.0, &[(Some("T"), 7200.0, 7200.0), (Some("loss"), 7200.0, 7200.0)]),
        (1, 1.0, &[(Some("supply.i"), 1.0, 1.0), (Some("upper.i"), 1.0, 1.0)]),
        (2, 1.0, &[(Some("w"), 0.4, 1.0), (Some("w"), 1.0, 1.0), (Some("i"), 1.0, 1.0)]),
        (3, 2.0, &[(None, 0.6, 2.0)]),
    ];
    for (number, stop, questions) in cases {
        let text = guide(number);
        let plan = json!({"text": text, "stop": stop.to_string(), "watch": true});
        let run = run(&text, stop, "time,value,name\n");
        for (name, from, to) in questions {
            let (found, _) = answer(&mut engine, &question(&plan, *name, *from, *to), 1000);
            compare(&found, &explained(&run, *name, *from, *to));
        }
    }
}

#[test]
fn a_run_that_somebody_steered_is_made_again_in_parts() {
    let mut engine = Engine::new();
    let changes = "time,value,name\n30,200,power\n61.5,150,power\n";
    let mut plan = json!({"text": SWITCHED, "stop": "200 s"});
    let other = run(SWITCHED, 200.0, changes);
    for (name, from, to) in [
        (Some("T"), 50.0, 100.0),
        (Some("T"), 77.7, 77.7),
        (Some("on"), 150.0, 150.0),
        (None, 20.0, 180.0),
    ] {
        let expected = explained(&other, name, from, to);
        let mut asked = question(&plan, name, from, to);
        asked["changes"] = json!(changes);
        let (whole, _) = answer(&mut engine, &asked, 1_000_000);
        let (parts, count) = answer(&mut engine, &asked, 3);
        assert!(count > 5, "{count}");
        assert_eq!(whole, parts, "the parts do not matter");
        if name != Some("on") {
            compare(&whole, &expected);
        }
    }
    // The first value of an input that the plan has belongs to the run too.
    plan["inputs"] = json!([["power", 50.0, "W"]]);
    let (own, _) = answer(&mut engine, &question(&plan, Some("power"), 10.0, 10.0), 100);
    assert!(own["title"].as_str().unwrap().contains("50 W"), "{own}");
    assert!(own["note"].as_str().unwrap().contains("input"), "{own}");
}

#[test]
fn times_at_the_ends_and_at_events_have_the_same_answers() {
    let mut engine = Engine::new();
    // Something changes at the same moments at which the questions begin and end.
    let changes = "time,value,name\n0,120,power\n30,200,power\n60,80,power\n";
    let plan = json!({"text": SWITCHED, "stop": "90 s", "interval": "0.7 s", "energy": true});
    let other = run(SWITCHED, 90.0, changes);
    for (name, from, to) in [
        (Some("T"), 0.0, 0.0),
        (Some("T"), 30.0, 30.0),
        (Some("T"), 90.0, 90.0),
        (Some("T"), 0.0, 90.0),
        (Some("T"), 30.0, 60.0),
        (Some("T"), 0.3, 0.7),
        (None, 0.0, 90.0),
        (None, 30.0, 60.0),
    ] {
        let mut asked = question(&plan, name, from, to);
        asked["changes"] = json!(changes);
        let (found, _) = answer(&mut engine, &asked, 7);
        compare(&found, &explained(&other, name, from, to));
    }
}

#[test]
fn a_question_without_an_answer_says_why() {
    let mut engine = Engine::new();
    let plan = json!({"text": SWITCHED, "stop": "10 s"});
    let said = |answer: Value| {
        assert_eq!(answer["ok"], false, "{answer}");
        answer["messages"][0]["text"].as_str().unwrap().to_owned()
    };
    let none = ask(&mut engine, &json!({"act": "advance", "steps": 1}));
    assert!(said(none).contains("nothing was asked"));
    for (name, from, to, part) in [
        (Some("nobody"), 1.0, 1.0, "nobody"),
        (Some("T"), 1.0, 11.0, "ends at 10 s"),
        (Some("T"), 2.0, 1.0, "go forward"),
        (None, 2.0, 2.0, "go forward"),
    ] {
        let text = said(ask(&mut engine, &question(&plan, name, from, to)));
        assert!(text.contains(part), "{text}");
    }
    let wrong = json!({"text": "component a\n variables\n x = 1\n", "stop": "1"});
    said(ask(&mut engine, &question(&wrong, Some("x"), 1.0, 1.0)));
}

#[test]
fn faults_and_other_values_belong_to_the_run() {
    let mut engine = Engine::new();
    let mut plan = json!({"text": guide(1), "stop": "1 s"});
    let at_end = |plan: &Value, name| question(plan, Some(name), 1.0, 1.0);
    let value = |answer: &Value| answer["title"].as_str().unwrap().to_owned();
    let (healthy, _) = answer(&mut engine, &at_end(&plan, "upper.i"), 1000);
    assert_eq!(value(&healthy), "`upper.i` is 1 A at 1 s");
    plan["faults"] = json!(["upper.open(from = 0.5 s)"]);
    let (faulty, _) = answer(&mut engine, &at_end(&plan, "supply.i"), 1000);
    // An open part still has a megohm.
    assert_eq!(value(&faulty), "`supply.i` is -0.0242518 A at 1 s");
    let (change, _) = answer(&mut engine, &question(&plan, Some("supply.i"), 0.2, 1.0), 1000);
    let first = &change["lines"][0];
    assert!((first["value"].as_f64().unwrap() - 1.0).abs() < 1e-3, "{change}");
}
