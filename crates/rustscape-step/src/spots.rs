//! What is at a place that somebody points at, and joints between two of these.

use rustscape_ir::Diagnostic;
use rustscape_multibody::{Frame, Vector};

use crate::features::{self, FeatureKind};
use crate::propose::{mm, seat};
use crate::vector::{distance, dot, length, scale, sub};
use crate::{Assembly, Confidence, Feature, JointKind, Part, Proposal, Side};

/// A feature near a place, with the frame that it gives.
#[derive(Debug, Clone, PartialEq)]
#[non_exhaustive]
pub struct Spot {
    /// What finds it again on the part.
    pub feature: Feature,
    /// Its frame as the part sees it, as [`Part::frame`] gives it.
    pub frame: Frame,
    /// How far it is from the place in m.
    pub away: f64,
}

impl Part {
    /// The features at a place of the part, which are at most `within` m away:
    /// of each kind the nearest one, if it is clear which one that is. So a
    /// program can offer what is there when somebody points at a part.
    ///
    /// # Errors
    ///
    /// Fails if a number is not finite or the shape cannot be computed.
    pub fn spots(&self, near: Vector, within: f64) -> Result<Vec<Spot>, Diagnostic> {
        use FeatureKind::{Axis, Circle, Corner, Edge, Face};
        let mut spots = Vec::new();
        for kind in [Corner, Edge, Circle, Axis, Face] {
            let mut best: Option<Spot> = None;
            for solid in self.solids() {
                let wanted = Feature { kind, near, radius: None, within: Some(within) };
                let own = match features::nearest_of(solid, &wanted) {
                    Ok(own) => own,
                    Err(own) if own.code.as_deref() == Some("no-feature") => continue,
                    // Two of them at one place, such as both ends of a short edge.
                    Err(own) if own.code.as_deref() == Some("ambiguous-feature") => continue,
                    Err(own) => return Err(own),
                };
                if kind == Edge && features::is_seam(solid, own.frame.position)? {
                    continue;
                }
                if best.as_ref().is_none_or(|old| own.away < old.away) {
                    best = Some(own);
                }
            }
            // It must also be found among all solids, without the wide search.
            let found = best.filter(|own| {
                self.frame("spot", &own.feature).is_ok_and(|frame| same(&frame, &own.frame))
            });
            spots.extend(found);
        }
        Ok(spots)
    }
}

fn same(a: &Frame, b: &Frame) -> bool {
    let turned = a.rotation.iter().flatten().zip(b.rotation.iter().flatten());
    distance(a.position, b.position) < 1e-9 && turned.map(|(a, b)| (a - b).abs()).all(|x| x < 1e-9)
}

fn z(own: &Frame) -> Vector {
    own.rotation.map(|row| row[2])
}

impl Assembly {
    /// A joint between two bodies on features that somebody chose, for
    /// [`accept`](Self::accept). It turns about the axis z of their frames or
    /// slides along it.
    ///
    /// Each side is a place in the list of [`bodies`](Self::bodies) and a
    /// feature of that part.
    ///
    /// # Errors
    ///
    /// Fails if both sides are one body, if a feature is not there, or if the
    /// features are not in one line, so that the joint would not fit where the
    /// parts are in the file. For `fixed`, any two will do.
    pub fn between(
        &self,
        kind: JointKind,
        sides: [(usize, Feature); 2],
    ) -> Result<Proposal, Diagnostic> {
        let invalid = |text: String| Diagnostic::error("invalid-argument", text);
        let bodies = sides.each_ref().map(|own| own.0);
        if let Some(own) = bodies.iter().find(|own| **own >= self.bodies().len()) {
            return Err(invalid(format!("the assembly has no body {own}")));
        }
        if bodies[0] == bodies[1] {
            let name = &self.bodies()[bodies[0]].name;
            let help = "choose a feature on each of two parts";
            return Err(invalid(format!("both features are on `{name}`")).help(help));
        }
        let room = 0.15 * sides[0].1.radius.unwrap_or(0.0) + 1e-6;
        let side = |(body, feature): (usize, Feature)| {
            let features = vec![feature];
            let frame = seat(self.part(body), &self.bodies()[body].name, &features)?;
            Ok::<_, Diagnostic>(Side { body, features, frame })
        };
        let [first, second] = sides;
        let sides = [side(first)?, side(second)?];
        let [a, b] = sides.each_ref().map(|own| self.bodies()[own.body].frame.then(&own.frame));
        let names = bodies.map(|own| self.bodies()[own].name.as_str());
        let moves = kind != JointKind::Fixed;
        let apart = |text: String| {
            let help = "choose features that are in one line where the parts are in the file";
            Err(Diagnostic::error("apart", text).help(help))
        };
        if moves && dot(z(&a), z(&b)).abs() < 1.0 - 5e-7 {
            let angle = libm::acos(dot(z(&a), z(&b)).abs().min(1.0)).to_degrees();
            return apart(format!(
                "the features of `{}` and `{}` have different directions, {} degrees apart",
                names[0],
                names[1],
                (angle * 1e3).round() / 1e3
            ));
        }
        let way = sub(b.position, a.position);
        let off = length(sub(way, scale(z(&a), dot(way, z(&a)))));
        if matches!(kind, JointKind::Revolute | JointKind::Cylindrical) && off > room {
            return apart(format!(
                "the axes of `{}` and `{}` are {} apart",
                names[0],
                names[1],
                mm(off)
            ));
        }
        let reason = format!("chosen on `{}` and `{}`", names[0], names[1]);
        Ok(Proposal {
            kind,
            others: Vec::new(),
            confidence: Confidence::High,
            reason,
            sides,
            clear: true,
        })
    }
}
