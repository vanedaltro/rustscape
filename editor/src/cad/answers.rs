//! What the engine says about a CAD file. The questions are in `cad.rs` of the
//! crate `rustscape-web`.

use serde::{Deserialize, Serialize};

use crate::engine::Message;

/// An answer, or why there is none.
#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
#[serde(default)]
pub struct Answer {
    pub ok: bool,
    pub messages: Vec<Message>,
    pub parts: Vec<Part>,
    pub bodies: Vec<Body>,
    pub joints: Joints,
    /// The bodies as triangles, in the form of a motion.
    pub picture: String,
    pub spots: Vec<Spot>,
    /// A text that somebody can take.
    pub text: String,
    pub changes: Vec<Change>,
}

/// Proposals for joints, or the numbers of those that a text can still take.
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(untagged)]
pub enum Joints {
    Open(Vec<usize>),
    All(Vec<Joint>),
}

impl Default for Joints {
    fn default() -> Self {
        Self::Open(Vec::new())
    }
}

/// A part, which can be in the assembly several times.
#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct Part {
    pub name: String,
    /// The names of its bodies.
    pub bodies: Vec<String>,
    /// In m^3.
    pub volume: Option<f64>,
    /// In m, as the part sees it.
    pub centre: Option<[f64; 3]>,
    /// Without one, nobody has said what it is made of.
    pub mass: Option<Mass>,
    pub problem: Option<Vec<Message>>,
}

/// In kg.
#[derive(Clone, Copy, Debug, PartialEq, Deserialize)]
pub struct Mass {
    pub mass: f64,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct Body {
    pub name: String,
}

/// A joint that the shapes suggest.
#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct Joint {
    pub kind: String,
    /// The other kinds that the shapes allow.
    pub others: Vec<String>,
    pub confidence: String,
    /// Whether nothing speaks against it.
    pub clear: bool,
    pub reason: String,
    pub bodies: [String; 2],
    /// Where it is in the whole file, and its axis.
    pub position: [f64; 3],
    pub axis: [f64; 3],
}

/// A feature of a body that somebody points at, with its frame in the whole file.
#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct Spot {
    /// What it is, such as `axis`.
    pub feature: String,
    /// What finds it again on the part.
    pub near: [f64; 3],
    pub radius: Option<f64>,
    /// How far it is from the place in m.
    pub away: f64,
    pub position: [f64; 3],
    /// The directions x, y and z of the frame.
    pub axes: [[f64; 3]; 3],
}

/// What a newer file changes.
#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct Change {
    pub text: String,
}

/// A side of a joint that somebody has chosen.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Side {
    pub body: usize,
    pub feature: String,
    pub near: [f64; 3],
    pub radius: Option<f64>,
}

/// The one that somebody means who points at a place. Something small is meant if
/// it is within reach, and on a round face its axis.
pub fn meant(spots: &[Spot], within: f64) -> usize {
    let small = |own: &Spot| matches!(&*own.feature, "corner" | "edge" | "circle");
    // A corner ends the edges that lead to it, so it comes first.
    let near = spots.iter().position(|own| small(own) && own.away <= within);
    let round = || spots.iter().position(|own| own.feature == "axis");
    near.or_else(round).unwrap_or(spots.len().saturating_sub(1))
}

/// Why something was not done, with what helps.
pub fn reason(messages: &[Message]) -> String {
    let Some(own) = messages.first() else { return "The engine gave no reason".to_owned() };
    match &own.help {
        Some(help) => format!("{}. {help}", own.text),
        None => own.text.clone(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_is_small_is_meant_if_it_is_near() {
        let spot = |feature: &str, away: f64| Spot {
            feature: feature.to_owned(),
            near: [0.0; 3],
            radius: None,
            away,
            position: [0.0; 3],
            axes: [[0.0; 3]; 3],
        };
        let all = [spot("edge", 2.0), spot("circle", 1.0), spot("axis", 5.0), spot("face", 0.0)];
        assert_eq!([0.5, 1.5, 3.0].map(|own| meant(&all, own)), [2, 1, 0]);
        assert_eq!((meant(&all[3..], 0.5), meant(&[], 0.5)), (0, 0));
    }

    #[test]
    fn both_kinds_of_joints_are_read() {
        let read = |own: &str| serde_json::from_str::<Answer>(own).unwrap();
        assert_eq!(read(r#"{"ok":true,"joints":[2,5]}"#).joints, Joints::Open(vec![2, 5]));
        let all = r#"{"ok":true,"joints":[{"kind":"fixed","others":[],"confidence":"high",
            "clear":true,"reason":"r","bodies":["a","b"],"position":[0,0,0],"axis":[0,0,1]}]}"#;
        assert!(matches!(read(all).joints, Joints::All(own) if own[0].bodies[1] == "b"));
        let refused = read(r#"{"ok":false,"messages":[]}"#);
        assert_eq!(reason(&refused.messages), "The engine gave no reason");
    }
}
