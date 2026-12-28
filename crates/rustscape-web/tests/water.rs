//! Bodies in water, which only the larger engine of the pages has.

use rustscape_web::Engine;
use serde_json::{Value, json};

const BUOY: &str = include_str!("../../../docs/examples/mechanisms/buoy.scape");

fn ask(engine: &mut Engine, request: &Value) -> Value {
    serde_json::from_slice(&engine.answer(request.to_string().as_bytes())).unwrap()
}

/// Everything is in one test, because an engine that lacks something says so
/// until its program ends, as the one in a page is replaced then.
#[test]
fn water_works_or_the_answer_says_that_it_is_missing() {
    let mut engine = Engine::new();
    let dry = BUOY.lines().filter(|line| !line.contains("added_mass"));
    let dry: String = dry.map(|line| format!("{line}\n")).collect();
    let (dry, _) = dry.split_once("    contacts").unwrap();
    let dry = format!("{dry}end\n");
    let answer = ask(&mut engine, &json!({"do": "check", "text": dry}));
    assert_eq!((&answer["ok"], &answer["lacks"]), (&json!(true), &Value::Null), "{answer}");

    // Words about water are known to every engine, also before it lacks any.
    let at = BUOY.find("added_mass").unwrap() + 2;
    let answer = ask(&mut engine, &json!({"do": "describe", "text": BUOY, "at": at}));
    assert!(answer["text"].as_str().unwrap().contains("have to accelerate"), "{answer}");

    let started = ask(&mut engine, &json!({"do": "start", "text": BUOY, "stop": "20 s"}));
    if started["lacks"] == "water" {
        assert!(!cfg!(feature = "water"));
        assert_eq!(started["ok"], false);
        assert_eq!(started["messages"][0]["code"], "not-in-this-build", "{started}");
        for request in ["check", "messages", "sheet"] {
            let answer = ask(&mut engine, &json!({"do": request, "text": BUOY}));
            assert_eq!(answer["lacks"], "water", "{answer}");
        }
        return;
    }
    assert_eq!(started["ok"], true, "{started}");
    let ended = ask(&mut engine, &json!({"do": "advance", "steps": 1_000_000}));
    assert_eq!((&ended["ok"], &ended["done"]), (&json!(true), &json!(true)), "{ended}");
    let results = ask(&mut engine, &json!({"do": "results"}));
    let columns = results["columns"].as_array().unwrap();
    assert!(columns.iter().any(|own| own["name"] == "wake.power"), "{results}");
}
