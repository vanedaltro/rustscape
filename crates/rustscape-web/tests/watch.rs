//! Runs that somebody watches, as the worker of a page does it.

use rustscape_web::Engine;
use serde_json::{Value, json};

const DRIVEN: &str = "component driven
  inputs
    torque = {0, 'N*m'};
  end
  components
    robot = arm;
    source = foundation.mechanical.sources.torque;
    frame = foundation.mechanical.rotational.reference;
  end
  connections
    connect(torque, source.S);
    connect(source.R, robot.motor);
    connect(source.C, frame.W);
  end
end";
const ARM: &str = "mechanism arm
  nodes
    motor = foundation.mechanical.rotational.rotational;
  end
  bodies
    rod = block({1, 'kg'}, {[0.5 0.05 0.05], 'm'}, at = {[0.25 0 0], 'm'});
  end
  joints
    hinge = revolute(ground, rod, [0 -1 0], damping = {0.1, 'N*m*s/rad'});
  end
  ports
    motor = joint(hinge);
  end
end";

fn ask(engine: &mut Engine, request: &Value) -> Value {
    serde_json::from_slice(&engine.answer(request.to_string().as_bytes())).unwrap()
}

#[track_caller]
fn good(engine: &mut Engine, request: &Value) -> Value {
    let answer = ask(engine, request);
    assert_eq!(answer["ok"], true, "{answer}");
    answer
}

fn start(engine: &mut Engine, more: &Value) {
    let mut plan =
        json!({"do": "start", "text": DRIVEN, "files": {"arm.scape": ARM}, "stop": "3 s"});
    for (name, value) in more.as_object().unwrap() {
        plan[name] = value.clone();
    }
    good(engine, &plan);
}

/// Everything that a run gave.
fn table(engine: &mut Engine) -> Vec<u8> {
    engine.answer(b"{\"do\":\"table\"}")
}

#[test]
fn a_page_follows_a_run_without_changing_it() {
    let mut engine = Engine::new();
    start(&mut engine, &json!({}));
    while good(&mut engine, &json!({"do": "advance", "steps": 7}))["done"] == false {}
    let alone = table(&mut engine);

    start(&mut engine, &json!({"watch": true, "pace": 10.0}));
    let open = good(&mut engine, &json!({"do": "open"}));
    let columns = open["columns"].as_array().unwrap();
    let angle = 1 + columns.iter().position(|own| own["name"] == "robot.hinge.q").unwrap();
    assert_eq!(open["inputs"], json!([{"name": "torque", "unit": "N*m", "last": 0.0}]));
    let bodies: Value = serde_json::from_str(open["bodies"].as_str().unwrap()).unwrap();
    assert_eq!(bodies["bodies"].as_array().unwrap().len(), 2);

    let (mut now, mut last, mut times, mut values) = (5.0, -1.0, Vec::new(), Vec::new());
    loop {
        let own =
            good(&mut engine, &json!({"do": "advance", "steps": 5, "now": now, "look": true}));
        if let Some(picture) = own["picture"].as_str() {
            let picture: Value = serde_json::from_str(picture).unwrap();
            let time = picture["time"].as_f64().unwrap();
            assert!(time > last && time <= 10.0 * (now - 5.0) + 1e-9, "{time} at {now}");
            last = time;
            times.extend(engine.tail(0, times.len()).unwrap());
            values.extend(engine.tail(angle, values.len()).unwrap());
            assert!(times.len() == values.len() && times.iter().all(|own| *own < time));
        }
        if own["done"] == true {
            break;
        }
        now += own["wait"].as_f64().unwrap_or(0.0).max(0.001);
    }
    assert!(now >= 5.3 && last == 3.0, "{now} {last}");
    assert!(table(&mut engine) == alone);
    // What was shown early is what the results have.
    let whole = [0, angle].map(|own| engine.column(own).unwrap());
    assert!(times.len() > 10 && whole[0].starts_with(&times) && whole[1].starts_with(&values));
    assert_eq!(good(&mut engine, &json!({"do": "results"}))["steered"], Value::Null);
}

#[test]
fn a_page_steers_a_run() {
    let mut engine = Engine::new();
    start(&mut engine, &json!({"watch": true, "pace": 1.0}));
    let mut now = 0.0;
    let mut until = |engine: &mut Engine, end: f64| {
        let mut state = String::new();
        while now < end {
            let request = json!({"do": "advance", "steps": 100, "now": now, "look": true});
            let own = good(engine, &request);
            if let Some(picture) = own["picture"].as_str() {
                state = serde_json::from_str::<Value>(picture).unwrap()["state"].to_string();
            }
            if own["done"] == true {
                break;
            }
            now += own["wait"].as_f64().unwrap_or(0.001).clamp(0.001, 0.05);
        }
        (state, now)
    };
    until(&mut engine, 0.5);
    good(&mut engine, &json!({"do": "steer", "input": ["torque", 3.0]}));
    until(&mut engine, 1.0);
    good(&mut engine, &json!({"do": "steer", "paused": true}));
    assert_eq!(until(&mut engine, 4.0).0, "\"paused\"");
    good(&mut engine, &json!({"do": "steer", "paused": false, "pace": 0}));
    // Without a pace, the rest needs no time of the page.
    assert!(until(&mut engine, 100.0).1 < 5.0);

    let steered = good(&mut engine, &json!({"do": "results"}))["steered"].clone();
    let steered = steered.as_str().unwrap();
    assert_eq!(steered.lines().count(), 2, "{steered}");
    let time: f64 = steered.lines().last().unwrap().split(',').next().unwrap().parse().unwrap();
    assert!((time - 0.5).abs() < 0.06 && steered.ends_with(",3.0,torque\n"), "{steered}");
}

#[test]
fn wishes_that_cannot_be_done_are_explained() {
    let mut engine = Engine::new();
    let bad = |engine: &mut Engine, request: Value| {
        let answer = ask(engine, &request);
        assert_eq!(answer["ok"], false, "{answer}");
        assert_ne!(answer["messages"][0]["text"], "");
    };
    bad(&mut engine, json!({"do": "steer", "paused": true}));
    assert_eq!(engine.tail(0, 0), None);
    start(&mut engine, &json!({}));
    bad(&mut engine, json!({"do": "steer", "paused": true}));
    start(&mut engine, &json!({"watch": true}));
    bad(&mut engine, json!({"do": "steer", "input": ["nothing", 1.0]}));
    bad(&mut engine, json!({"do": "steer", "pace": -1.0}));
    assert_eq!((engine.tail(0, 0), engine.tail(1000, 0)), (Some(Vec::new()), None));
    bad(
        &mut engine,
        json!({"do": "start", "text": DRIVEN, "files": {"arm.scape": ARM}, "watch": true, "pace": 0.0}),
    );
}
