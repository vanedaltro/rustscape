//! Searches for the best design in steps, answered on this computer.
#![cfg(feature = "analyses")]

use rustscape_web::Engine;
use serde_json::{Value, json};

/// A load that a spring pulls to its place, with a damper.
const POSITIONER: &str = "component positioner
  parameters
    damping = {2, 'N*s/m'};
    count = 1;
  end
  inputs
    push = {0, 'N'};
  end
  variables
    x = {value = {0, 'm'}, priority = priority.high};
    v = {value = {0, 'm/s'}, priority = priority.high};
    many = {ones(1,count), 'mm'};
  end
  equations
    der(x) == v;
    {1, 'kg'}*der(v) == {100, 'N/m'}*({1, 'm'} - x) - damping*v + push;
    many == ones(1,count)*{1, 'mm'};
  end
end
";

const PROBLEM: &str = r#"{
  "vary": ["damping = 1 .. 40 N*s/m"],
  "goals": ["smallest reaches(x, 0.9 m)"],
  "limits": ["max(x) <= 1.05 m"]
}"#;

fn ask(engine: &mut Engine, action: &Value) -> Value {
    let request = json!({"do": "design", "action": action});
    serde_json::from_slice(&engine.answer(request.to_string().as_bytes())).unwrap()
}

fn begin(engine: &mut Engine, problem: &str) -> Value {
    let plan = json!({"text": POSITIONER, "stop": "3 s"});
    ask(engine, &json!({"act": "begin", "plan": plan, "problem": problem, "threads": 1}))
}

/// Goes on in steps, and says how many there were.
fn end(engine: &mut Engine, runs: usize) -> (Value, usize) {
    for count in 1.. {
        let answer = ask(engine, &json!({"act": "advance", "runs": runs}));
        assert_eq!(answer["ok"], true, "{answer}");
        if answer["done"] == true {
            return (serde_json::from_str(answer["answer"].as_str().unwrap()).unwrap(), count);
        }
    }
    unreachable!()
}

#[test]
fn a_search_goes_on_in_steps() {
    let mut engine = Engine::new();
    let begun = begin(&mut engine, PROBLEM);
    assert_eq!(begun["units"]["parameters"], json!(["N*s/m"]), "{begun}");
    let first = ask(&mut engine, &json!({"act": "advance", "runs": 5}));
    assert_eq!((&first["done"], first["design"].as_array().unwrap().len()), (&json!(false), 1));
    let (found, steps) = end(&mut engine, 5);
    assert!(steps > 3, "{steps}");
    // An overshoot of 5 % belongs to a damping ratio of 0.690.
    let best = &found["designs"][0]["parameters"][0];
    assert!((best["value"].as_f64().unwrap() / 20.0 - 0.690).abs() < 1e-3, "{best}");
    // In one step, all bits are the same.
    begin(&mut engine, PROBLEM);
    assert_eq!(end(&mut engine, 1_000_000), (found, 1));
    let none = ask(&mut engine, &json!({"act": "advance", "runs": 5}));
    assert_eq!(none["ok"], false);
}

#[test]
fn a_search_ends_early_with_its_best_design() {
    let mut engine = Engine::new();
    begin(&mut engine, PROBLEM);
    ask(&mut engine, &json!({"act": "advance", "runs": 10}));
    let answer = ask(&mut engine, &json!({"act": "advance", "runs": 1, "finish": true}));
    let found: Value = serde_json::from_str(answer["answer"].as_str().unwrap()).unwrap();
    assert_eq!(found["ending"], "stopped");
}

#[test]
fn a_question_is_checked_line_by_line() {
    let mut engine = Engine::new();
    let problem = json!({
        "vary": ["damping = 1 .. 40 N*s/m", "damping = 1 .. 40 kg", "nothing = 1, 2 m"],
        "goals": ["smallest reaches(x, 0.9 m) in heavy"],
        "limits": ["max(x) <= 3", "max(x) <= 3 m in heavy", "max(x)"],
        "cases": ["heavy: push = 3 N", "light: push = 3 V"]
    });
    let answer = ask(&mut engine, &json!({"act": "check", "text": POSITIONER, "problem": problem}));
    let none = Value::Null;
    assert_eq!((&answer["vary"][0], &answer["goals"][0]), (&none, &none), "{answer}");
    assert_eq!((&answer["limits"][1], &answer["cases"][0]), (&none, &none), "{answer}");
    let has = |list: &str, row: usize, words: &str| {
        let text = answer[list][row].as_str().unwrap();
        assert!(text.contains(words), "{text}");
    };
    has("vary", 1, "cannot be converted");
    has("vary", 2, "no parameter, input or variable");
    has("limits", 0, "needs a unit");
    has("limits", 2, "is no limit");
    has("cases", 1, "cannot be converted");
    let refused = begin(&mut engine, r#"{"vary": ["damping = 1"], "gaols": []}"#);
    assert_eq!(refused["messages"][0]["code"], "invalid-question", "{refused}");
}

#[test]
fn names_come_with_their_units_and_values() {
    let answer = ask(&mut Engine::new(), &json!({"act": "names", "text": POSITIONER}));
    let own = &answer["parameters"];
    let damping = json!({"name": "damping", "unit": "N*s/m", "value": 2.0, "built": false});
    let count = json!({"name": "count", "unit": "1", "value": null, "built": true});
    let all = own.as_array().unwrap();
    assert!(all.contains(&damping) && all.contains(&count), "{answer}");
    assert_eq!(answer["inputs"][0]["name"], "push");
    let variables = answer["variables"].as_array().unwrap();
    assert!(variables.iter().any(|own| own["name"] == "x" && own["unit"] == "m"), "{answer}");
    assert!(variables.iter().all(|own| own["name"] != "push"), "{answer}");
}

#[test]
fn a_run_takes_the_values_of_a_design() {
    let mut engine = Engine::new();
    let values = json!([["damping", "13.5 N*s/m"]]);
    let inputs = json!([["push", 0.003, "kN"]]);
    let request = json!({"do": "start", "text": POSITIONER, "stop": "3 s", "parameters": values,
        "inputs": inputs});
    let started: Value =
        serde_json::from_slice(&engine.answer(request.to_string().as_bytes())).unwrap();
    assert_eq!(started["ok"], true, "{started}");
    let done = engine.answer(br#"{"do": "advance", "steps": 1000000}"#);
    assert_eq!(serde_json::from_slice::<Value>(&done).unwrap()["done"], true);
    let results: Value = serde_json::from_slice(&engine.answer(br#"{"do": "results"}"#)).unwrap();
    let x = results["columns"].as_array().unwrap().iter().find(|own| own["name"] == "x").unwrap();
    assert!((x["last"].as_f64().unwrap() - 1.03).abs() < 1e-3, "{x}");
}
