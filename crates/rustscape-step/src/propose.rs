//! Joints that the geometry of an assembly suggests.

use std::fmt::{self, Write as _};

use rustscape_ir::Diagnostic;
use rustscape_multibody::Frame;

use crate::contacts::{Pair, Pieces, Shaft, Touch, across, pairs, parallel};
use crate::vector::{Axes, Vector, cross, distance, dot, length, scale, sub, unit};
use crate::{Assembly, Feature, Part};

/// A gap between pin and hole, relative to the radius, from which it is more
/// than the usual play.
const WIDE: f64 = 0.03;

/// The most notes about pairs of parts.
const NOTES: usize = 100;

/// A kind of joint that can be proposed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum JointKind {
    /// A hinge.
    Revolute,
    /// A slide.
    Prismatic,
    /// A sleeve that slides and turns.
    Cylindrical,
    /// No motion at all.
    Fixed,
}

impl JointKind {
    /// The word for it in texts.
    #[must_use]
    pub fn word(self) -> &'static str {
        match self {
            Self::Revolute => "revolute",
            Self::Prismatic => "prismatic",
            Self::Cylindrical => "cylindrical",
            Self::Fixed => "fixed",
        }
    }

    /// What people call it.
    #[must_use]
    pub fn name(self) -> &'static str {
        match self {
            Self::Revolute => "hinge",
            Self::Prismatic => "slide",
            Self::Cylindrical => "sleeve",
            Self::Fixed => "seat",
        }
    }
}

/// How much speaks for a joint.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Confidence {
    /// Something speaks for it, and something for another joint.
    Low,
    /// The parts permit this motion, and one more in one direction.
    Medium,
    /// The parts permit this motion only.
    High,
}

impl Confidence {
    /// The word for it.
    #[must_use]
    pub fn word(self) -> &'static str {
        match self {
            Self::Low => "low",
            Self::Medium => "medium",
            Self::High => "high",
        }
    }
}

impl fmt::Display for Confidence {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.word())
    }
}

/// One of the two bodies of a proposed joint.
#[derive(Debug, Clone, PartialEq)]
pub struct Side {
    /// Its place in the list of [bodies](Assembly::bodies).
    pub body: usize,
    /// What the joint is on: a round face, or two flat ones along whose common
    /// edge the body slides.
    pub features: Vec<Feature>,
    /// The frame that these features give, as the part sees it. The joint turns
    /// about its axis z or slides along it.
    pub frame: Frame,
}

/// A joint that two parts suggest. It does nothing until it is
/// [accepted](Assembly::accept).
#[derive(Debug, Clone, PartialEq)]
#[non_exhaustive]
pub struct Proposal {
    /// What it probably is.
    pub kind: JointKind,
    /// What else the parts permit.
    pub others: Vec<JointKind>,
    /// How much speaks for it.
    pub confidence: Confidence,
    /// Why, in one or two sentences.
    pub reason: String,
    /// The two bodies, in the order of the file.
    pub sides: [Side; 2],
    /// Whether nothing speaks against accepting it without a look: the
    /// confidence is high, no other joint is proposed for the two bodies, and it
    /// is not a pin that turns in several parts.
    pub clear: bool,
}

/// What the geometry of an assembly suggests.
#[derive(Debug, Clone, Default)]
#[non_exhaustive]
pub struct Proposals {
    /// The joints, those with the highest confidence first.
    pub proposals: Vec<Proposal>,
    /// What is not certain or not possible, and which parts have no joint.
    pub notes: Vec<Diagnostic>,
}

/// The frame of a joint on a part.
pub(crate) fn seat(part: &Part, name: &str, features: &[Feature]) -> Result<Frame, Diagnostic> {
    match features {
        [axis] => part.frame(name, axis),
        [first, second] => {
            let [a, b] = [part.frame(name, first)?, part.frame(name, second)?];
            let [x, y] = [a, b].map(|own| own.rotation.map(|row| row[2]));
            let along = cross(x, y);
            if length(along) < 1e-3 {
                let text = format!(
                    "the two faces of the part `{}` for the frame `{name}` are parallel now, so \
                     they give no direction",
                    part.name()
                );
                return Err(Diagnostic::error("no-feature", text));
            }
            Ok(crate::shapes::frame(&Axes::new(a.position, unit(along), Some(x))))
        }
        _ => {
            let text = format!("the frame `{name}` needs one axis or two faces");
            Err(Diagnostic::error("invalid-argument", text))
        }
    }
}

/// A length in mm for messages.
pub(crate) fn mm(x: f64) -> String {
    format!("{} mm", (x * 1e6).round() / 1e3 + 0.0)
}

/// What a pair of bodies suggests.
struct Idea {
    kind: JointKind,
    others: Vec<JointKind>,
    confidence: Confidence,
    reason: String,
    features: [Vec<Feature>; 2],
    /// The direction of its axis in the assembly.
    along: Vector,
}

/// Which directions along an axis are closed: what is held against moving to
/// its end or to its start.
fn stops(touches: &[Touch], along: Vector) -> [bool; 2] {
    [1.0, -1.0].map(|sign| {
        touches.iter().any(|own| parallel(own.normal, along) && sign * dot(own.normal, along) > 0.0)
    })
}

/// Whether a flat face beside an axis keeps a body from turning in both ways.
fn keeps_from_turning(touch: &Touch, middle: Vector, along: Vector) -> bool {
    if !across(touch.normal, along) {
        return false;
    }
    let way = cross(along, touch.normal);
    let at = touch.corners.iter().map(|own| dot(sub(*own, middle), way));
    let (low, high) =
        at.fold((f64::INFINITY, f64::NEG_INFINITY), |(low, high), x| (low.min(x), high.max(x)));
    let small = 0.05 * (high - low);
    low < -small && high > small
}

struct Judge<'a> {
    names: [&'a str; 2],
    pieces: [&'a Pieces; 2],
    pair: &'a Pair,
}

impl Judge<'_> {
    /// The features for a pin and its hole, on both bodies.
    fn axis(&self, shaft: &Shaft) -> [Vec<Feature>; 2] {
        [0, 1].map(|k| {
            let rod = &self.pieces[k].rods[shaft.rods[k]];
            vec![Feature::axis(rod.middle).radius(rod.radius)]
        })
    }

    fn pin(&self, shaft: &Shaft) -> String {
        let [pin, hole] = shaft.radii;
        format!(
            "a pin of `{}` with a radius of {} is {} deep in a hole of `{}` with a radius of {}",
            self.names[shaft.pin],
            mm(pin),
            mm(shaft.depth),
            self.names[1 - shaft.pin],
            mm(hole)
        )
    }

    /// The joint, or why there is none.
    fn idea(&self) -> Result<Vec<Idea>, String> {
        let shafts = &self.pair.shafts;
        // The pin that guides best stands for all around one axis.
        let best =
            shafts.iter().max_by(|a, b| (a.depth * a.radii[0]).total_cmp(&(b.depth * b.radii[0])));
        match best {
            Some(main) => self.on_axis(main).map(|own| vec![own]),
            None => self.on_faces(),
        }
    }

    fn on_axis(&self, main: &Shaft) -> Result<Idea, String> {
        let Shaft { along, middle, radii: [pin, hole], depth, .. } = *main;
        let [a, b] = self.names;
        let mut beside = None;
        for own in &self.pair.shafts {
            if !parallel(own.along, along) {
                return Err(format!(
                    "`{a}` and `{b}` are held by pins in several directions, so nothing can move"
                ));
            }
            let way = sub(own.middle, middle);
            let off = length(sub(way, scale(along, dot(way, along))));
            if off > 0.1 * pin && beside.is_none_or(|far| off > far) {
                beside = Some(off);
            }
        }
        let ends = stops(&self.pair.touches, along);
        let closed = ends.iter().filter(|own| **own).count();
        let flat = self.pair.touches.iter().any(|own| keeps_from_turning(own, middle, along));
        let mut reason = self.pin(main);
        let mut confidence = match closed {
            2 => Confidence::High,
            1 => Confidence::Medium,
            _ => Confidence::Low,
        };
        let (kind, mut others);
        if beside.is_some() || flat {
            if closed == 2 {
                return Err(format!(
                    "{reason}, but `{a}` and `{b}` can neither turn nor slide there"
                ));
            }
            // A slide that is open at both ends is the certain one.
            confidence = if closed == 0 { Confidence::High } else { Confidence::Medium };
            let _ = match beside {
                Some(far) => {
                    write!(reason, "; another one {} beside it keeps it from turning", mm(far))
                }
                None => write!(reason, "; a flat face beside the axis keeps it from turning"),
            };
            if closed == 1 {
                reason += "; faces stop it in one direction along the axis";
            }
            kind = JointKind::Prismatic;
            others = if closed == 1 { vec![JointKind::Fixed] } else { Vec::new() };
        } else {
            reason += match closed {
                2 => "; faces on both sides keep it from sliding",
                1 => "; faces keep it from sliding in one direction only",
                _ => "; nothing keeps it from sliding, so it may be a sleeve or a slide",
            };
            kind = JointKind::Revolute;
            others = match closed {
                2 => Vec::new(),
                1 => vec![JointKind::Cylindrical],
                _ => vec![JointKind::Cylindrical, JointKind::Prismatic],
            };
        }
        let room = hole - pin;
        if room > WIDE * hole {
            confidence = Confidence::Low;
            let _ = write!(reason, "; the hole is {} wider, which is much for a bearing", mm(room));
        } else if room < -1e-4 * hole {
            confidence = Confidence::Low;
            reason += "; the pin is wider than the hole, so it may be pressed in";
        }
        let sleeve = closed == 0 && kind == JointKind::Revolute;
        if (room < -1e-4 * hole || sleeve) && !others.contains(&JointKind::Fixed) {
            others.push(JointKind::Fixed);
        }
        if depth < 0.5 * pin {
            confidence = confidence.min(Confidence::Medium);
            reason += "; it is not deep";
        }
        Ok(Idea { kind, others, confidence, reason, features: self.axis(main), along })
    }

    fn on_faces(&self) -> Result<Vec<Idea>, String> {
        let [a, b] = self.names;
        let touches = &self.pair.touches;
        let mut lines: Vec<Vector> = Vec::new();
        for own in touches {
            if !lines.iter().any(|line| parallel(*line, own.normal)) {
                lines.push(own.normal);
            }
        }
        if lines.len() == 1 {
            return Err(format!("`{a}` and `{b}` only lie on each other with flat faces"));
        }
        // Each edge between two faces is a direction in which it might slide.
        let mut ways: Vec<Vector> = Vec::new();
        for (k, first) in lines.iter().enumerate().take(12) {
            for second in lines.iter().take(12).skip(k + 1) {
                let Some(way) = unit(cross(*first, *second)) else { continue };
                if !ways.iter().any(|own| parallel(*own, way)) {
                    ways.push(way);
                }
            }
        }
        let mut found = Vec::new();
        for way in ways {
            // Faces that are neither along it nor across it hold it.
            let odd = |own: &&Vector| !across(**own, way) && !parallel(**own, way);
            let ends = stops(touches, way);
            if lines.iter().any(|own| odd(&own)) || ends == [true; 2] {
                continue;
            }
            let guides: Vec<&Touch> =
                touches.iter().filter(|own| across(own.normal, way)).collect();
            let closed = lines.iter().filter(|own| across(**own, way));
            let closed = closed.filter(|own| stops(touches, **own) == [true; 2]).count();
            // The largest face, and the largest one in another direction.
            let largest = |own: &&&Touch, other: &&&Touch| own.area.total_cmp(&other.area);
            let Some(first) = guides.iter().max_by(largest) else { continue };
            let second = guides.iter().filter(|own| !parallel(own.normal, first.normal));
            let Some(second) = second.max_by(largest) else { continue };
            let open = ends == [false; 2];
            let confidence = match (closed, open) {
                (2.., true) => Confidence::High,
                (2.., false) | (1, true) => Confidence::Medium,
                _ => Confidence::Low,
            };
            let gap = guides.iter().map(|own| own.gap).fold(0.0, f64::max);
            let mut reason = format!(
                "{} flat faces of `{a}` guide `{b}` along one direction, with gaps up to {}",
                guides.len(),
                mm(gap)
            );
            reason += match closed {
                0 => "; it is held from one side only in all other directions",
                1 => "; it can be lifted out to one side",
                _ => "",
            };
            if !open {
                reason += "; faces stop it at one end";
            }
            let features = [0, 1].map(|k| {
                [first, second]
                    .map(|own| Feature::face(self.pieces[k].flats[own.flats[k]].point))
                    .to_vec()
            });
            let kind = JointKind::Prismatic;
            let others = if closed > 1 && open { vec![] } else { vec![JointKind::Fixed] };
            found.push(Idea { kind, others, confidence, reason, features, along: way });
        }
        if found.is_empty() {
            return Err(format!("flat faces hold `{b}` in `{a}` on all sides"));
        }
        if found.len() > 1 {
            // Only what is clearly better than all others stays certain.
            let best = found.iter().map(|own| own.confidence).max();
            let single = found.iter().filter(|own| Some(own.confidence) == best).count() == 1;
            for own in &mut found {
                if !single || Some(own.confidence) != best {
                    own.confidence = Confidence::Low;
                }
                own.reason += "; the faces also permit a slide in another direction";
            }
        }
        Ok(found)
    }
}

impl Assembly {
    /// Looks for pins in holes and for faces that guide each other, and says
    /// which joints they suggest, with the reason. Nothing is changed.
    ///
    /// Only what the shapes show in the place that the file has is known here.
    /// What is not certain has a lower confidence and lists what else is
    /// possible.
    #[must_use]
    pub fn propose(&self) -> Proposals {
        let mut found = Proposals::default();
        let mut pieces: Vec<Option<Pieces>> = Vec::new();
        pieces.resize_with(self.model().parts().len(), || None);
        for part in self.uses().into_keys() {
            let own = &self.model().parts()[part];
            match Pieces::new(own) {
                Ok(own) => pieces[part] = Some(own),
                Err(error) => found.notes.push(Diagnostic {
                    severity: rustscape_ir::Severity::Warning,
                    message: format!(
                        "no joints of the part `{}` can be proposed: {}",
                        own.name(),
                        error.message
                    ),
                    ..error
                }),
            }
        }
        let pairs = match pairs(self, &pieces) {
            Ok(pairs) => pairs,
            Err(error) => {
                let help = "the assembly is too large to look for joints; write them by hand";
                found
                    .notes
                    .push(Diagnostic::warning("step-limit", "no joints are proposed").help(help));
                drop(error);
                Vec::new()
            }
        };
        let mut unclear = Vec::new();
        for pair in &pairs {
            let own = pair.bodies.map(|k| &self.bodies()[k]);
            let [Some(a), Some(b)] = own.map(|own| pieces[own.part].as_ref()) else { continue };
            let names = own.map(|own| own.name.as_str());
            match (Judge { names, pieces: [a, b], pair }).idea() {
                Ok(ideas) => {
                    for idea in ideas {
                        match self.proposal(pair.bodies, idea) {
                            Ok(own) => found.proposals.push(own),
                            Err(text) => unclear.push(text),
                        }
                    }
                }
                Err(text) => unclear.push(text),
            }
        }
        found.proposals.sort_by(|a, b| {
            let bodies = |own: &Proposal| own.sides.each_ref().map(|own| own.body);
            b.confidence.cmp(&a.confidence).then(bodies(a).cmp(&bodies(b)))
        });
        let more = unclear.len().saturating_sub(NOTES);
        unclear.truncate(NOTES);
        if more > 0 {
            unclear.push(format!("{more} more pairs of parts suggest no joint"));
        }
        found.notes.extend(unclear.into_iter().map(|own| Diagnostic::note("no-joint", own)));
        let unsure = self.note_single(&mut found);
        let pairs: Vec<[usize; 2]> =
            found.proposals.iter().map(|own| own.sides.each_ref().map(|own| own.body)).collect();
        for (own, pair) in found.proposals.iter_mut().zip(&pairs) {
            let single = pairs.iter().filter(|other| *other == pair).count() == 1;
            let turns = own.kind == JointKind::Revolute;
            let unsure = turns && pair.iter().any(|body| unsure.contains(body));
            own.clear &= single && !unsure;
        }
        found
    }

    /// The frames on both parts, if their features can be found again.
    fn proposal(&self, bodies: [usize; 2], idea: Idea) -> Result<Proposal, String> {
        let Idea { kind, others, confidence, reason, features, along } = idea;
        let [first, second] = features;
        let side = |body: usize, features: Vec<Feature>| {
            let placement = &self.bodies()[body];
            let cannot = |why: &str| {
                format!("{reason}, but no frame can be placed on `{}`: {why}", placement.name)
            };
            let frame = seat(self.part(body), &placement.name, &features)
                .map_err(|error| cannot(&error.message))?;
            let z = placement.frame.direction(&frame.rotation.map(|row| row[2]));
            if !parallel(z, along) {
                return Err(cannot("the nearest feature is another one"));
            }
            Ok(Side { body, features, frame })
        };
        let sides = [side(bodies[0], first)?, side(bodies[1], second)?];
        let clear = confidence == Confidence::High;
        Ok(Proposal { kind, others, confidence, reason, sides, clear })
    }

    /// Says which bodies have no proposal, and which pins turn in several
    /// parts. Returns the bodies with these pins.
    fn note_single(&self, found: &mut Proposals) -> Vec<usize> {
        let mut partners: Vec<Vec<&Proposal>> = vec![Vec::new(); self.bodies().len()];
        for own in &found.proposals {
            for side in &own.sides {
                partners[side.body].push(own);
            }
        }
        let name = |k: usize| format!("`{}`", self.bodies()[k].name);
        let (mut notes, mut unsure) = (Vec::new(), Vec::new());
        for (k, own) in partners.iter().enumerate() {
            // A pin on its own that several parts turn on.
            let axis = |own: &Proposal| {
                let side = &own.sides[usize::from(own.sides[1].body == k)];
                (side.frame.rotation.map(|row| row[2]), side.frame.position)
            };
            let turning: Vec<&&Proposal> =
                own.iter().filter(|own| own.kind == JointKind::Revolute).collect();
            let Some(first) = turning.first().filter(|_| turning.len() > 1) else { continue };
            let (z, at) = axis(first);
            let same = turning.iter().all(|own| {
                let (other, place) = axis(own);
                let way = sub(place, at);
                parallel(z, other)
                    && distance(way, scale(z, dot(way, z))) < 1e-3 * self.part(k).solids()[0].size()
            });
            if same {
                unsure.push(k);
                let others: Vec<String> = turning
                    .iter()
                    .map(|own| name(own.sides[usize::from(own.sides[0].body == k)].body))
                    .collect();
                let text = format!(
                    "{} can turn about one axis in {}; the shapes do not say in which of them it \
                     is fixed",
                    name(k),
                    others.join(" and in ")
                );
                let help = "accept one of these joints as `fixed`, or it turns on its own";
                notes.push(Diagnostic::note("ambiguous-joint", text).help(help));
            }
        }
        let alone: Vec<String> =
            (0..partners.len()).filter(|k| partners[*k].is_empty()).map(name).collect();
        if !alone.is_empty() && self.bodies().len() > 1 {
            let more = alone.len().saturating_sub(20);
            let mut text = alone.iter().take(20).cloned().collect::<Vec<_>>().join(", ");
            if more > 0 {
                let _ = write!(text, " and {more} more");
            }
            let text = format!("no joint is suggested for {text}");
            notes.push(Diagnostic::note("no-joint", text).help("state their joints yourself"));
        }
        found.notes.extend(notes);
        unsure
    }
}
