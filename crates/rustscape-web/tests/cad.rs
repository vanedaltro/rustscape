//! Requests about CAD files, answered on this computer without a disk.

use std::f64::consts::PI;

use rustscape_web::Engine;
use serde_json::{Value, json};

/// A wall, a bar that hangs on it, and a bob on the bar. What draws them is
/// `clock` in the tests of the crate `rustscape-step`.
const CLOCK: &[u8] = include_bytes!("../../../editor/check/files/clock.step");
const NEW: &[u8] = include_bytes!("../../../editor/check/files/clock_new.step");

/// How far the bar is from hanging down, in rad.
const SWING: f64 = 0.5;

fn ask(engine: &mut Engine, request: &Value) -> Value {
    serde_json::from_slice(&engine.answer(request.to_string().as_bytes())).unwrap()
}

/// Asks something about a file.
fn cad(engine: &mut Engine, path: &str, step: &str, more: Value) -> Value {
    let mut action = more;
    action["step"] = json!(step);
    ask(engine, &json!({"do": "cad", "path": path, "action": action}))
}

#[track_caller]
fn done(answer: Value) -> Value {
    assert_eq!(answer["ok"], true, "{answer}");
    answer
}

#[track_caller]
fn refused(answer: &Value, code: &str) -> String {
    assert_eq!(answer["ok"], false, "{answer}");
    assert_eq!(answer["messages"][0]["code"], code, "{answer}");
    answer["messages"][0]["full"].as_str().unwrap().to_owned()
}

#[track_caller]
fn near(found: &Value, expected: f64, tolerance: f64) {
    let found = found.as_f64().unwrap();
    assert!((found - expected).abs() <= tolerance, "{found} instead of {expected}");
}

fn engine() -> Engine {
    let mut engine = Engine::new();
    engine.file("cad/clock.step", Some(CLOCK.to_vec()));
    engine
}

fn aluminium() -> Value {
    json!({"density": "2.7 g/cm^3"})
}

/// The volumes in mm^3 from the sizes in the drawing.
fn volumes() -> [f64; 3] {
    let wall = 80.0 * 60.0 * 10.0 - PI * 25.0 * 10.0;
    let pins = 4.9_f64.powi(2) * 10.0 + 64.0 * 3.0 + 3.9_f64.powi(2) * 12.0 + 36.0 * 3.0;
    let bar = 126.0 * 12.0 * 4.0 + PI * pins;
    [wall, bar, 40.0 * 40.0 * 12.0 - PI * 16.0 * 12.0]
}

#[test]
fn parts_have_the_masses_of_the_drawing() {
    let mut engine = engine();
    let answer = done(cad(&mut engine, "cad/clock.step", "parts", json!({"matter": aluminium()})));
    let names = ["wall", "bar", "bob"];
    for ((part, volume), name) in
        answer["parts"].as_array().unwrap().iter().zip(volumes()).zip(names)
    {
        assert_eq!(part["name"], name);
        near(&part["mass"]["mass"], 2700.0 * volume * 1e-9, 1e-12);
    }
    // The hole takes away at 45 mm what the plate has around 30 mm.
    let [wall, ..] = volumes();
    let centre = (48_000.0 * 30.0 - PI * 250.0 * 45.0) / wall * 1e-3;
    near(&answer["parts"][0]["centre"][1], centre, 1e-12);
    let joints = answer["joints"].as_array().unwrap();
    let found: Vec<_> = joints.iter().map(|own| (&own["kind"], &own["bodies"])).collect();
    let revolute = json!("revolute");
    assert_eq!(found, [(&revolute, &json!(["wall", "bar"])), (&revolute, &json!(["bar", "bob"]))]);

    let own = json!({"matter": {"density": "2700", "masses": [["bob", "0.2 kg"]]}});
    let answer = done(cad(&mut engine, "cad/clock.step", "parts", own));
    near(&answer["parts"][2]["mass"]["mass"], 0.2, 1e-15);
    let wrong = json!({"matter": {"density": "heavy"}});
    refused(&cad(&mut engine, "cad/clock.step", "parts", wrong), "invalid-value");
}

/// From the file to a motion, whose start is computed by hand.
#[test]
fn a_file_becomes_a_pendulum() {
    let mut engine = engine();
    let new = json!({"path": "clock.step", "matter": aluminium()});
    let text = done(cad(&mut engine, "cad/clock.step", "write", new))["text"].clone();
    // Nothing moves yet, but the parts can be seen.
    engine.file("clock.step", Some(CLOCK.to_vec()));
    done(ask(&mut engine, &json!({"do": "start", "text": text, "stop": "0.1 s"})));
    done(ask(&mut engine, &json!({"do": "advance", "steps": 100_000})));
    done(ask(&mut engine, &json!({"do": "scene"})));
    engine.file("clock.step", None);
    let accept = json!({"text": text, "base": "wall", "joints": [
        {"joint": 0, "name": "pivot"}, {"joint": 1, "kind": "fixed"}
    ]});
    let text = done(cad(&mut engine, "cad/clock.step", "accept", accept))["text"].clone();
    let open = done(cad(&mut engine, "cad/clock.step", "open", json!({"text": text})));
    assert_eq!(open["joints"], json!([]));

    // Without the file at its place, the text says what is missing.
    let plan =
        json!({"do": "start", "text": text, "stop": "0.001 s", "rtol": 1e-10, "atol": 1e-14});
    let missing = refused(&ask(&mut engine, &plan), "unreadable-file");
    assert!(missing.contains("the project has no file `clock.step`"), "{missing}");
    let messages = json!({"do": "messages", "text": text});
    let answer = done(ask(&mut engine, &messages));
    assert_eq!(answer["messages"][0]["code"], "unreadable-file");
    engine.file("clock.step", Some(CLOCK.to_vec()));
    let answer = done(ask(&mut engine, &messages));
    assert!(answer["messages"].as_array().unwrap().iter().all(|own| own["severity"] != "error"));

    let started = done(ask(&mut engine, &plan));
    assert_eq!(started["moves"], true);
    done(ask(&mut engine, &json!({"do": "advance", "steps": 100_000})));
    let results = done(ask(&mut engine, &json!({"do": "results"})));
    let columns = results["columns"].as_array().unwrap();
    let speed = columns.iter().find(|own| own["name"] == "pivot.w").unwrap();
    // Moments about the pin, with lengths in mm and masses per density.
    let block = |x: f64, y: f64, volume: f64| volume * (x * x + y * y) / 12.0;
    let round = |radius: f64, volume: f64| volume * radius * radius / 2.0;
    let disc = |radius: f64, height: f64| PI * radius * radius * height;
    let plate = 126.0 * 12.0 * 4.0;
    let far = disc(3.9, 12.0) + disc(6.0, 3.0);
    let [_, _, bob] = volumes();
    let first = plate * 57.0 + (far + bob) * 110.0;
    let second = block(126.0, 12.0, plate)
        + plate * 57.0 * 57.0
        + round(4.9, disc(4.9, 10.0))
        + round(8.0, disc(8.0, 3.0))
        + round(3.9, disc(3.9, 12.0))
        + round(6.0, disc(6.0, 3.0))
        + block(40.0, 40.0, 40.0 * 40.0 * 12.0)
        - round(4.0, disc(4.0, 12.0))
        + (far + bob) * 110.0 * 110.0;
    let turn = 9.80665 * 1e3 * first * SWING.sin() / second;
    // Meanwhile it has turned a little and the weight has a shorter lever.
    let expected = turn * 1e-3 * (1.0 - turn * 1e-6 / 6.0 / SWING.tan());
    near(&json!(speed["last"].as_f64().unwrap().abs()), expected, 1e-9 * expected);

    // The motion has the shapes of the file.
    let scene = done(ask(&mut engine, &json!({"do": "scene"})));
    let motion: Value = serde_json::from_str(scene["motion"].as_str().unwrap()).unwrap();
    let bodies = motion["bodies"].as_array().unwrap();
    let names: Vec<_> = bodies.iter().map(|own| own["name"].as_str().unwrap()).collect();
    assert_eq!(names, ["ground", "wall", "bar", "bob"]);
}

#[test]
fn a_place_gives_frames_and_joints() {
    let mut engine = engine();
    let path = "cad/clock.step";
    // The wall of the hole for the bob, 4 mm beside its axis.
    let axis = [0.04 + 0.11 * SWING.sin(), 0.045 - 0.11 * SWING.cos()];
    let place = [axis[0] + 0.004, -0.006, axis[1]];
    let spots = |engine: &mut Engine, body: usize, near: [f64; 3]| {
        let own = json!({"body": body, "near": near, "within": 1e-4});
        done(cad(engine, path, "spots", own))["spots"].as_array().unwrap().clone()
    };
    let hole = spots(&mut engine, 2, place);
    let kinds: Vec<_> = hole.iter().map(|own| own["feature"].as_str().unwrap()).collect();
    assert_eq!(kinds, ["axis", "face"]);
    for (k, expected) in [axis[0], -0.006, axis[1]].into_iter().enumerate() {
        near(&hole[0]["position"][k], expected, 1e-12);
        near(&hole[0]["axes"][2][k], if k == 1 { -1.0 } else { 0.0 }, 1e-12);
    }
    let pin = spots(&mut engine, 1, [axis[0] + 0.0039, -0.006, axis[1]]);
    let side = |body: usize, own: &Value| json!({"body": body, "feature": own["feature"], "near": own["near"], "radius": own["radius"]});
    let new = json!({"path": "clock.step", "matter": aluminium()});
    let text = done(cad(&mut engine, path, "write", new))["text"].clone();
    let places = json!([{"kind": "revolute", "name": "own", "sides":
        [side(1, &pin[0]), side(2, &hole[0])]}]);
    let own = json!({"text": text, "base": "wall", "clear": true, "places": places});
    // The two are joined already by the one that is clear.
    refused(&cad(&mut engine, path, "accept", own), "not-changeable");
    let first = json!({"text": text, "base": "wall", "joints": [{"joint": 0}], "places": places});
    let answer = done(cad(&mut engine, path, "accept", first));
    assert!(answer["text"].as_str().unwrap().contains("own = revolute(bar, bob"), "{answer}");
    refused(
        &cad(&mut engine, path, "spots", json!({"body": 9, "near": [0, 0, 0], "within": 1})),
        "invalid-request",
    );
}

#[test]
fn a_changed_file_is_compared_with_the_text() {
    let mut engine = engine();
    let new = json!({"path": "clock.step", "matter": aluminium()});
    let text = done(cad(&mut engine, "cad/clock.step", "write", new))["text"].clone();
    let own = json!({"text": text, "base": "wall", "clear": true});
    let text = done(cad(&mut engine, "cad/clock.step", "accept", own))["text"].clone();
    engine.file("cad/clock.step", Some(NEW.to_vec()));
    let own = json!({"text": text, "matter": {}});
    let answer = done(cad(&mut engine, "cad/clock.step", "update", own));
    let changes = answer["changes"].as_array().unwrap();
    let changes: Vec<_> = changes.iter().map(|own| (&own["kind"], &own["bodies"])).collect();
    let (added, reshaped) = (json!("added"), json!("reshaped"));
    assert_eq!(changes, [(&reshaped, &json!(["bob"])), (&added, &json!(["hook"]))]);
}

/// The corner of a cube with edges of 60 mm.
const CORNER: &str = "v 0 0 0\nv 60 0 0\nv 0 60 0\nv 0 0 60\nf 1 3 2\nf 1 2 4\nf 2 3 4\nf 1 4 3\n";

#[test]
fn triangles_are_one_part() {
    let mut engine = Engine::new();
    engine.file("it's 1.obj", Some(CORNER.into()));
    let matter = json!({"density": "7850 kg/m^3", "scale": 0.001});
    let answer = done(cad(&mut engine, "it's 1.obj", "parts", json!({"matter": matter})));
    near(&answer["parts"][0]["mass"]["mass"], 7850.0 * 0.06_f64.powi(3) / 6.0, 1e-12);
    near(&answer["parts"][0]["centre"][2], 0.015, 1e-12);
    let picture = done(cad(&mut engine, "it's 1.obj", "picture", json!({"matter": matter})));
    let picture: Value = serde_json::from_str(picture["picture"].as_str().unwrap()).unwrap();
    assert_eq!(picture["bodies"][0]["faces"], json!([4]));
    let own = json!({"path": "it's 1.obj", "matter": matter});
    let text = done(cad(&mut engine, "it's 1.obj", "write", own))["text"].clone();
    let started = ask(&mut engine, &json!({"do": "check", "text": text}));
    done(started);
    let none = json!({"path": "it's 1.obj", "matter": {"scale": 0.001}});
    refused(&cad(&mut engine, "it's 1.obj", "write", none), "unknown-density");
    // Without one of its sides, it has no volume, but it can be seen.
    let open = CORNER.rsplit_once("f ").unwrap().0;
    engine.file("open.obj", Some(open.into()));
    let answer = done(cad(&mut engine, "open.obj", "parts", json!({"matter": matter})));
    assert_eq!(answer["parts"][0]["problem"][0]["code"], "open-mesh");
    done(cad(&mut engine, "open.obj", "picture", json!({})));
}

/// What is no CAD file gets a message and nothing else.
#[test]
fn damaged_files_are_refused() {
    let mut engine = Engine::new();
    for (name, bytes) in [
        ("half.step", &CLOCK[..CLOCK.len() / 2]),
        ("empty.step", b"".as_slice()),
        ("other.stp", b"\x00\xff\x13PK"),
        ("other.stl", b"solid nothing"),
        ("other.obj", b"f 1 2 3"),
        ("other.gltf", b"{}"),
        ("other.glb", b"glTF"),
        ("other.dwg", b"AC1027"),
    ] {
        engine.file(name, Some(bytes.to_vec()));
        for step in ["parts", "picture"] {
            let answer = cad(&mut engine, name, step, json!({}));
            assert_eq!(answer["ok"], false, "{name}: {answer}");
            assert_ne!(answer["messages"][0]["text"].as_str().unwrap(), "");
        }
        engine.file(name, None);
        refused(&cad(&mut engine, name, "parts", json!({})), "unreadable-file");
    }
}

#[test]
fn a_picture_shows_all_bodies_at_their_places() {
    let mut engine = engine();
    let answer = done(cad(&mut engine, "cad/clock.step", "picture", json!({})));
    assert_eq!(answer["messages"], json!([]));
    let picture: Value = serde_json::from_str(answer["picture"].as_str().unwrap()).unwrap();
    let bodies = picture["bodies"].as_array().unwrap();
    // The wall has six sides and a hole; the bar six and four for each pin.
    let faces: Vec<_> = bodies.iter().map(|own| own["faces"].as_array().unwrap().len()).collect();
    assert_eq!(faces, [7, 14, 7]);
    assert_eq!(picture["poses"].as_str().unwrap().trim_end_matches('=').len() * 3 / 4, 3 * 28);
}
