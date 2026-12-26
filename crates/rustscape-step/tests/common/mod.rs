//! What the tests have in common.

#![allow(dead_code)]

use rustscape_ir::Diagnostic;
use rustscape_multibody::Frame;
use rustscape_step::{Model, Solid};

/// The own files, which are written by hand from closed forms.
pub const FILES: [(&str, &str); 8] = [
    ("ball", include_str!("../files/ball.step")),
    ("block", include_str!("../files/block.step")),
    ("cone", include_str!("../files/cone.step")),
    ("cylinder", include_str!("../files/cylinder.step")),
    ("cylinder-again", include_str!("../files/cylinder-again.step")),
    ("many", include_str!("../files/many.step")),
    ("pins", include_str!("../files/pins.step")),
    ("ring", include_str!("../files/ring.step")),
];

pub fn text(name: &str) -> &'static str {
    FILES.iter().find(|own| own.0 == name).unwrap().1
}

pub fn model(name: &str) -> Model {
    Model::read(name, text(name).as_bytes()).unwrap()
}

/// The only solid of a file.
pub fn solid(name: &str) -> Solid {
    only(&model(name))
}

pub fn only(model: &Model) -> Solid {
    assert_eq!((model.parts().len(), model.parts()[0].solids().len()), (1, 1));
    model.parts()[0].solids()[0].clone()
}

/// The file with one text in place of another, which it must have.
pub fn changed(name: &str, from: &str, to: &str) -> String {
    let own = text(name);
    assert!(own.contains(from), "{name} has no {from}");
    own.replace(from, to)
}

pub fn refused(text: &str) -> Diagnostic {
    Model::read("part.step", text.as_bytes()).unwrap_err()
}

#[track_caller]
pub fn coded<T: std::fmt::Debug>(own: Result<T, Diagnostic>, code: &str) -> Diagnostic {
    let own = own.unwrap_err();
    assert_eq!(own.code.as_deref(), Some(code), "{own:?}");
    own
}

#[track_caller]
pub fn near(found: f64, expected: f64, tolerance: f64) {
    assert!((found - expected).abs() <= tolerance, "{found} is not {expected}");
}

#[track_caller]
pub fn all_near(found: [f64; 3], expected: [f64; 3], tolerance: f64) {
    for (found, expected) in found.iter().zip(expected) {
        near(*found, expected, tolerance);
    }
}

/// Whether two frames are the same but for a small distance.
pub fn same(a: &Frame, b: &Frame, distance: f64) -> bool {
    let far =
        |a: &[f64; 3], b: &[f64; 3], most: f64| a.iter().zip(b).any(|(a, b)| (a - b).abs() > most);
    !far(&a.position, &b.position, distance)
        && !a.rotation.iter().zip(&b.rotation).any(|(a, b)| far(a, b, 1e-6))
}

/// A file in m with only these records, whose solid is `#100`.
pub fn alone(data: &str) -> String {
    let (head, rest) = text("ball").split_once("#7=").unwrap();
    let (_, tail) = rest.split_once("ENDSEC;").unwrap();
    format!("{head}#99=SHAPE_REPRESENTATION('own',(#100),#6);\n{data}\nENDSEC;{tail}")
}
