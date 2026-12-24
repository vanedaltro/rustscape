//! Motions as glTF.

mod common;

use std::path::PathBuf;

use common::{advance, assembled, near, precise, simulator, state};
use rustscape_multibody::{
    Assembled, BodyId, Contact, Frame, Joint, MassProperties, Mechanism, Shape, State,
};
use serde_json::{Value, json};

/// A tumbling body with all kinds of shapes over a floor, and a double pendulum
/// without any.
fn scene() -> Mechanism {
    let mut m = Mechanism::new("scene");
    m.show(BodyId::GROUND, Shape::Plane, [0.8, 0.8, 0.8, 0.5]);
    let thing = m.body("thing", MassProperties::block(1.0, [0.3, 0.2, 0.1]));
    let start = [0.0, 0.0, 1.0, 1.0, 0.0, 0.0, 0.0];
    let free = Joint::free().starting_at(&start).moving_at(&[0.5, 0.0, 3.0, 9.0, 1.0, 0.5]);
    m.joint("free", BodyId::GROUND, thing, free);
    let corners = vec![[0.0, 0.0, 0.0], [0.1, 0.0, 0.0], [0.0, 0.1, 0.0], [0.0, 0.0, 0.1]];
    let shapes = [
        Shape::Block { size: [0.3, 0.2, 0.1] },
        Shape::Sphere { radius: 0.08 },
        Shape::Cylinder { radius: 0.05, height: 0.4 },
        Shape::Capsule { radius: 0.03, height: 0.4 },
        Shape::Hull { corners },
    ];
    for (k, shape) in (0_u8..).zip(shapes) {
        let place = Frame::at([0.1 * f64::from(k), 0.0, 0.1]).turned([1.0, 0.0, 0.0], 0.4);
        m.show(thing, shape.at(place), [0.2 * f64::from(k), 0.3, 0.7, 1.0]);
    }
    let rod = MassProperties::cylinder(1.0, 0.02, 0.5).placed(&Frame::at([0.0, 0.0, -0.25]));
    let (upper, lower) = (m.body("upper", rod), m.body("lower", rod));
    let hinge = Joint::revolute([0.0, 1.0, 0.0]).starting_at(&[2.0]);
    m.joint("shoulder", BodyId::GROUND, upper, hinge.clone().on_parent(Frame::at([1.0, 0.0, 1.0])));
    m.joint("elbow", upper, lower, hinge.on_parent(Frame::at([0.0, 0.0, -0.5])));
    let ball = m.body("ball", MassProperties::sphere(1.0, 0.1));
    m.joint(
        "ball_free",
        BodyId::GROUND,
        ball,
        Joint::free().starting_at(&[-1.0, 0.0, 0.5, 1.0, 0.0, 0.0, 0.0]),
    );
    let floor = (BodyId::GROUND, Shape::Plane);
    m.contact("bounce", floor, (ball, Shape::Sphere { radius: 0.1 }), Contact::default());
    m
}

/// A film of 25 pictures a second, and the states in it.
fn film(own: &Assembled) -> (Vec<u8>, Vec<(f64, State)>) {
    let mut run = simulator(own, precise(1e-7));
    let (mut film, mut states) = (own.record(), Vec::new());
    for step in 0..=50 {
        let time = 0.04 * f64::from(step);
        advance(&mut run, time);
        let now = state(own, &run);
        film.add(time, &now).unwrap();
        states.push((time, now));
    }
    (film.to_glb().unwrap(), states)
}

fn json_of(glb: &[u8]) -> (Value, &[u8]) {
    let size = |at: usize| u32::from_le_bytes(glb[at..at + 4].try_into().unwrap()) as usize;
    assert_eq!((&glb[..4], size(4), size(8)), (&b"glTF"[..], 2, glb.len()));
    let end = 20 + size(12);
    assert_eq!(&glb[16..20], b"JSON");
    assert_eq!((&glb[end + 4..end + 8], size(end)), (&b"BIN\0"[..], glb.len() - end - 8));
    (serde_json::from_slice(&glb[20..end]).unwrap(), &glb[end + 8..])
}

/// Reads the file back by the rules of the format.
#[test]
fn a_recording_has_the_motion_at_the_right_times() {
    let own = assembled(&scene());
    let (glb, states) = film(&own);
    let (root, data) = json_of(&glb);
    let numbers = |accessor: &Value| -> Vec<f32> {
        let accessor = &root["accessors"][usize::try_from(accessor.as_u64().unwrap()).unwrap()];
        let view = &root["bufferViews"]
            [usize::try_from(accessor["bufferView"].as_u64().unwrap()).unwrap()];
        let at = |name: &str| usize::try_from(view[name].as_u64().unwrap()).unwrap();
        let bytes = &data[at("byteOffset")..at("byteOffset") + at("byteLength")];
        bytes.chunks(4).map(|x| f32::from_le_bytes(x.try_into().unwrap())).collect()
    };
    let animation = &root["animations"][0];
    let node = |name: &str| {
        let nodes = root["nodes"].as_array().unwrap();
        nodes.iter().position(|node| node["name"] == name).unwrap()
    };
    let track = |body: &str, path: &str| {
        let channels = animation["channels"].as_array().unwrap();
        let channel = channels
            .iter()
            .find(|c| c["target"]["path"] == path && c["target"]["node"] == node(body))
            .unwrap();
        let sampler =
            &animation["samplers"][usize::try_from(channel["sampler"].as_u64().unwrap()).unwrap()];
        (numbers(&sampler["input"]), numbers(&sampler["output"]))
    };
    let (times, places) = track("lower", "translation");
    assert_eq!(times.len(), 51);
    near(f64::from(times[50]), 2.0, 1e-6);
    let lower = own.mechanism().find_body("lower").unwrap();
    for (k, (_, state)) in states.iter().enumerate() {
        let pose = own.pose(state, lower).unwrap();
        for axis in 0..3 {
            near(f64::from(places[3 * k + axis]), pose.position[axis], 1e-6);
        }
    }
    // Neighbouring quaternions never point to opposite sides.
    let (_, turns) = track("thing", "rotation");
    for (a, b) in turns.chunks(4).zip(turns.chunks(4).skip(1)) {
        assert!(a.iter().zip(b).map(|(a, b)| a * b).sum::<f32>() > 0.0);
    }
}

#[test]
fn recordings_refuse_what_no_viewer_can_show() {
    let own = assembled(&scene());
    let mut film = own.record();
    assert!(film.is_empty() && film.to_glb().is_err());
    film.add(1.0, &own.start()).unwrap();
    assert!(film.add(1.0, &own.start()).is_err());
    assert!(film.add(f64::NAN, &own.start()).is_err());
    assert!(film.add(2.0, &State { positions: vec![], velocities: vec![] }).is_err());
    assert_eq!(film.len(), 1);
    // One moment is a picture without motion.
    let glb = film.to_glb().unwrap();
    assert!(json_of(&glb).0.get("animations").is_none());
}

/// Needs node and the packages named in play.mjs.
#[test]
#[ignore = "needs a validator and a viewer, see tests/gltf/play.mjs"]
fn a_validator_accepts_it_and_a_viewer_plays_it() {
    let packages = std::env::var_os("RUSTSCAPE_VIEWER").expect("the directory with node_modules");
    let own = assembled(&scene());
    let (glb, states) = film(&own);
    let mut poses = Vec::new();
    for (time, state) in &states {
        for (body, name, _) in own.mechanism().bodies() {
            let pose = own.pose(state, body).unwrap();
            let [w, x, y, z] = pose.quaternion();
            let (position, rotation) = (pose.position, [x, y, z, w]);
            poses.push(json!({
                "time": time, "body": name, "position": position, "rotation": rotation
            }));
        }
    }
    let place = PathBuf::from(env!("CARGO_TARGET_TMPDIR"));
    let (film, list) = (place.join("scene.glb"), place.join("poses.json"));
    std::fs::write(&film, glb).unwrap();
    std::fs::write(&list, json!(poses).to_string()).unwrap();
    let script = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/gltf/play.mjs");
    let done = std::process::Command::new("node")
        .arg(script)
        .args([PathBuf::from(packages), film, list])
        .output()
        .unwrap();
    let text = |bytes: &[u8]| String::from_utf8_lossy(bytes).into_owned();
    println!("{}", text(&done.stdout));
    assert!(done.status.success(), "{}{}", text(&done.stdout), text(&done.stderr));
}
