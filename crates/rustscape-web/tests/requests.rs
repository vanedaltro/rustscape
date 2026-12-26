//! Requests of the page, answered on this computer.

use rustscape_web::Engine;
use serde_json::{Value, json};

/// A charged capacitor that empties through a resistor: 1 mF and 2 kOhm.
const DISCHARGE: &str = "component discharge
  parameters
    R = {2, 'kOhm'};
    C = {1, 'mF'};
  end
  variables
    v = {value = {10, 'V'}, priority = priority.high};
    i = {0, 'mA'};
  end
  equations
    v == R*i;
    C*der(v) == -i;
  end
end
";

fn ask(engine: &mut Engine, request: &Value) -> Value {
    serde_json::from_slice(&engine.answer(request.to_string().as_bytes())).unwrap()
}

/// Runs a text to its end, in parts of so many steps.
fn run(engine: &mut Engine, plan: &Value, steps: u32) -> Value {
    let mut request = plan.clone();
    request["do"] = json!("start");
    let started = ask(engine, &request);
    assert_eq!(started["ok"], true, "{started}");
    loop {
        let answer = ask(engine, &json!({"do": "advance", "steps": steps}));
        assert_eq!(answer["ok"], true, "{answer}");
        if answer["done"] == true {
            return started;
        }
    }
}

/// The place of a variable among the columns; the times are at 0.
fn place(results: &Value, name: &str) -> usize {
    let columns = results["columns"].as_array().unwrap();
    1 + columns.iter().position(|own| own["name"] == name).unwrap()
}

#[test]
fn a_run_follows_the_closed_form_in_declared_units() {
    let mut engine = Engine::new();
    let plan = json!({"text": DISCHARGE, "stop": "4.0 s", "rtol": 1e-8, "atol": 1e-10});
    let started = run(&mut engine, &plan, 10);
    assert_eq!((&started["name"], &started["moves"]), (&json!("discharge"), &json!(false)));

    let results = ask(&mut engine, &json!({"do": "results"}));
    assert_eq!(results["time"], 4.0);
    let times = engine.column(0).unwrap();
    assert_eq!(results["rows"], times.len());
    let (v, i) = (place(&results, "v"), place(&results, "i"));
    assert_eq!(results["columns"][i - 1]["unit"], "mA");
    let (volts, amps) = (engine.column(v).unwrap(), engine.column(i).unwrap());
    for ((time, volts), amps) in times.iter().zip(volts).zip(amps) {
        let exact = 10.0 * (-time / 2.0).exp();
        assert!((volts - exact).abs() < 1e-5, "{volts} V, not {exact} V, at {time} s");
        assert!((amps - exact / 2.0).abs() < 1e-5, "{amps} mA at {time} s");
    }
    let last = results["columns"][v - 1]["last"].as_f64().unwrap();
    assert!((last - 10.0 * (-2.0_f64).exp()).abs() < 1e-5, "{last}");
    assert_eq!(engine.column(99), None);
}

#[test]
fn pauses_between_steps_change_nothing() {
    let (mut whole, mut parts) = (Engine::new(), Engine::new());
    let plan = json!({"text": DISCHARGE, "stop": "4.0 s"});
    run(&mut whole, &plan, u32::MAX);
    run(&mut parts, &plan, 1);
    let table = br#"{"do":"table"}"#;
    let text = String::from_utf8(whole.answer(table)).unwrap();
    assert!(text.starts_with("time [s],"), "{text}");
    assert_eq!(text.as_bytes(), parts.answer(table));
}

#[test]
fn methods_and_steps_can_be_chosen() {
    let mut engine = Engine::new();
    let last = |engine: &mut Engine, more: Value| {
        let mut plan = json!({"text": DISCHARGE, "stop": "1.0 s"});
        plan.as_object_mut().unwrap().extend(more.as_object().unwrap().clone());
        run(engine, &plan, 1000);
        let results = ask(engine, &json!({"do": "results"}));
        let times = engine.column(0).unwrap();
        let longest = times.windows(2).map(|own| own[1] - own[0]).fold(0.0, f64::max);
        (results["columns"][place(&results, "v") - 1]["last"].as_f64().unwrap(), longest)
    };
    // Ten steps of the backward Euler rule, each of which divides by 1 + 0.1/2.
    let plan = json!({"method": "backward-euler", "fixed_step": "100 ms"});
    let (volts, longest) = last(&mut engine, plan);
    assert!((volts - 10.0 / 1.05_f64.powi(10)).abs() < 1e-9, "{volts}");
    assert!((longest - 0.1).abs() < 1e-9, "{longest}");
    let (volts, longest) = last(&mut engine, json!({"max_step": "2 ms"}));
    assert!((volts - 10.0 * (-0.5_f64).exp()).abs() < 1e-4, "{volts}");
    assert!(longest < 2.1e-3, "{longest}");
}

#[test]
fn a_run_that_was_not_finished_has_results() {
    let mut engine = Engine::new();
    ask(&mut engine, &json!({"do": "start", "text": DISCHARGE, "stop": "4.0 s"}));
    let answer = ask(&mut engine, &json!({"do": "advance", "steps": 5}));
    assert_eq!(answer["done"], false);
    let time = answer["time"].as_f64().unwrap();
    assert!(time > 0.0 && time < 4.0, "{time}");
    assert_eq!(engine.column(0).unwrap().last(), Some(&time));
}

#[test]
fn mistakes_have_a_line_and_a_column() {
    let mut engine = Engine::new();
    let wrong = DISCHARGE.replace("v == R*i;", "v == R;");
    let answer = ask(&mut engine, &json!({"do": "check", "text": wrong}));
    assert_eq!(answer["ok"], false);
    let message = &answer["messages"][0];
    assert_eq!(message["severity"], "error");
    let place = &message["places"][0];
    assert_eq!((&place["file"], &place["line"]), (&json!("discharge.scape"), &json!(11)));
    assert_eq!(place["column"], 5);

    // Several mistakes of form are shown together.
    let wrong = DISCHARGE.replace("{2, 'kOhm'}", "").replace("== -i", "== ");
    let answer = ask(&mut engine, &json!({"do": "check", "text": wrong}));
    let lines: Vec<&Value> = answer["messages"]
        .as_array()
        .unwrap()
        .iter()
        .map(|own| &own["places"][0]["line"])
        .collect();
    assert!(lines.contains(&&json!(3)) && lines.contains(&&json!(12)), "{answer}");

    let answer = ask(&mut engine, &json!({"do": "check", "text": DISCHARGE}));
    assert_eq!((&answer["ok"], &answer["messages"]), (&json!(true), &json!([])));
}

#[test]
fn parameters_can_be_changed() {
    let mut engine = Engine::new();
    let plan = json!({"text": DISCHARGE, "stop": "1.0 s", "parameters": [["R", "1 kOhm"]]});
    run(&mut engine, &plan, 100);
    let results = ask(&mut engine, &json!({"do": "results"}));
    let last = results["columns"][place(&results, "v") - 1]["last"].as_f64().unwrap();
    assert!((last - 10.0 * (-1.0_f64).exp()).abs() < 1e-4, "{last}");

    let plan = json!({"do": "start", "text": DISCHARGE, "parameters": [["Q", "1"]]});
    let answer = ask(&mut engine, &plan);
    assert_eq!(answer["ok"], false);
    assert!(answer["messages"][0]["text"].as_str().unwrap().contains('Q'), "{answer}");
}

#[test]
fn accounts_and_a_diagram_come_with_a_circuit() {
    let text = "import foundation.electrical.elements.*;
component heater
  components
    battery = foundation.electrical.sources.dc_voltage(v0 = {12, 'V'});
    wire = resistor(R = {6, 'Ohm'});
    ground = reference;
  end
  connections
    connect(battery.p, wire.p);
    connect(battery.n, wire.n, ground.V);
  end
end";
    let mut engine = Engine::new();
    run(&mut engine, &json!({"text": text, "stop": "5.0 s", "energy": true}), 1000);
    let results = ask(&mut engine, &json!({"do": "results"}));
    let accounts = results["energy"]["accounts"].as_array().unwrap();
    let wire = accounts.iter().find(|own| own["name"] == "wire").unwrap();
    // 12 V on 6 Ohm for 5 s.
    assert!((wire["dissipated"].as_f64().unwrap() - 120.0).abs() < 1e-9, "{wire}");
    let diagram = ask(&mut engine, &json!({"do": "diagram"}));
    assert!(diagram["picture"].as_str().unwrap().starts_with("<svg"));
}

#[test]
fn parts_can_have_faults() {
    let text = "import foundation.electrical.elements.*;
component heater
  components
    battery = foundation.electrical.sources.dc_voltage(v0 = {12, 'V'});
    wire = resistor(R = {6, 'Ohm'});
    ground = reference;
  end
  connections
    connect(battery.p, wire.p);
    connect(battery.n, wire.n, ground.V);
  end
end";
    let mut engine = Engine::new();
    let answer = ask(&mut engine, &json!({"do": "faults", "text": text}));
    let faults = answer["faults"].as_array().unwrap();
    let open = faults.iter().find(|own| own["name"] == "wire.open").unwrap();
    assert!(!open["text"].as_str().unwrap().is_empty(), "{open}");

    let faults = json!(["wire.open(from = 1 s, until = 2 s)"]);
    run(&mut engine, &json!({"text": text, "stop": "3.0 s", "faults": faults}), 1000);
    let results = ask(&mut engine, &json!({"do": "results"}));
    let changes = results["changes"].as_array().unwrap();
    assert_eq!(changes.len(), 2, "{results}");
    for (change, (time, began)) in changes.iter().zip([(1.0, true), (2.0, false)]) {
        assert!((change["time"].as_f64().unwrap() - time).abs() < 1e-6, "{change}");
        assert_eq!((&change["fault"], &change["began"]), (&json!("wire.open"), &json!(began)));
    }
    let (times, amps) = (engine.column(0).unwrap(), engine.column(place(&results, "wire.i")));
    let during = times.iter().zip(amps.unwrap()).filter(|(time, _)| (1.1..1.9).contains(*time));
    assert!(during.into_iter().all(|(_, amps)| amps.abs() < 1e-3));

    for wrong in ["wire.lost", "wire.open(from = call)", "wire.open(from = 1 V)"] {
        let plan = json!({"do": "start", "text": text, "faults": [wrong]});
        assert_eq!(ask(&mut engine, &plan)["ok"], false, "{wrong}");
    }
}

#[test]
fn mechanisms_come_with_a_page() {
    let text = "mechanism pendulum
  bodies
    bob = sphere({1, 'kg'}, {0.1, 'm'}, at = {[0.5 0 0], 'm'});
  end
  joints
    hinge = revolute(ground, bob, [0 -1 0]);
  end
end";
    let mut engine = Engine::new();
    let started = run(&mut engine, &json!({"text": text, "stop": "1.0 s"}), 1000);
    assert_eq!(started["moves"], true);
    let motion = ask(&mut engine, &json!({"do": "motion"}));
    assert!(motion["page"].as_str().unwrap().starts_with("<!DOCTYPE html>"));

    // The same as data, for a program that draws the bodies itself.
    let scene = ask(&mut engine, &json!({"do": "scene"}));
    let motion: Value = serde_json::from_str(scene["motion"].as_str().unwrap()).unwrap();
    let size = |name: &str| motion[name].as_str().unwrap().trim_end_matches('=').len() * 3 / 4;
    let bodies = motion["bodies"].as_array().unwrap();
    assert!(bodies.iter().any(|own| own["name"] == "bob"), "{scene}");
    assert_eq!(size("poses") / 28 / bodies.len(), size("times") / 8);
}

#[test]
fn packages_give_parts_by_their_names() {
    let text = "component user
  components
    part = shelf.source;
  end
end";
    let mut engine = Engine::new();
    let answer = ask(&mut engine, &json!({"do": "check", "text": text}));
    assert_eq!(answer["messages"][0]["code"], "unknown-name");
    let part = "component source
  outputs
    y = 0;
  end
  equations
    y == 3;
  end
end";
    let files = json!({"shelf/source.scape": part});
    ask(&mut engine, &json!({"do": "package", "name": "shelf", "files": files}));
    run(&mut engine, &json!({"text": text, "stop": "1.0 s"}), 100);
    let results = ask(&mut engine, &json!({"do": "results"}));
    assert_eq!(results["columns"][place(&results, "part.y") - 1]["last"], 3.0);
}

#[test]
fn a_run_that_fails_says_when_and_keeps_its_results() {
    let text = "component limited
  variables
    x = {value = {1, 'm'}, priority = priority.high};
  end
  equations
    der(x) == {1, 'm/s'};
    assert(x < {2, 'm'}, 'too far');
  end
end";
    let mut engine = Engine::new();
    ask(&mut engine, &json!({"do": "start", "text": text, "stop": "3.0 s"}));
    let answer = ask(&mut engine, &json!({"do": "advance", "steps": 100_000}));
    assert_eq!(answer["ok"], false);
    assert!((answer["time"].as_f64().unwrap() - 1.0).abs() < 0.1, "{answer}");
    assert!(answer["messages"][0]["text"].as_str().unwrap().contains("too far"), "{answer}");
    assert!(engine.column(0).unwrap().len() > 1);
}

#[test]
fn nothing_that_is_asked_ends_the_engine() {
    let mut engine = Engine::new();
    let requests: [&[u8]; 9] = [
        b"",
        b"\xff\xfe",
        b"null",
        b"{\"do\":\"fly\"}",
        b"{\"do\":\"results\"}",
        b"{\"do\":\"table\"}",
        b"{\"do\":\"motion\"}",
        b"{\"do\":\"advance\",\"steps\":0}",
        b"{\"do\":\"start\",\"text\":\"\"}",
    ];
    for request in requests {
        let answer: Value = serde_json::from_slice(&engine.answer(request)).unwrap();
        assert_eq!(answer["ok"], false, "{answer}");
        assert!(!answer["messages"].as_array().unwrap().is_empty(), "{answer}");
    }
    assert_eq!(engine.column(0), None);
    let settings = [
        ("stop", json!("-1 s")),
        ("stop", json!("5 V")),
        ("stop", json!("inf")),
        ("rtol", json!(0.0)),
        ("atol", json!(-1.0)),
        ("interval", json!("0")),
        ("method", json!("euler")),
        ("max_step", json!("0 s")),
        ("fixed_step", json!("5 V")),
    ];
    for (name, value) in settings {
        let mut plan = json!({"do": "start", "text": DISCHARGE});
        plan[name] = value;
        let answer = ask(&mut engine, &plan);
        assert_eq!(answer["ok"], false, "{name}: {answer}");
    }
}
