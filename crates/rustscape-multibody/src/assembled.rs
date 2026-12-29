//! A mechanism that has been put together.

use std::ops::Range;

use rustscape_ir::Diagnostic;

use crate::assemble::{Closed, assemble, smallest_solution, solve_positive};
use crate::contact::{Shape, Way};
use crate::dynamics::{self, Unnamed, frames, poses, velocities};
use crate::jet::Jet;
use crate::joint::Motion;
use crate::layout::Layout;
use crate::lines::{hang, hanging_at_start};
use crate::loops::{Condition, Loop, slopes};
use crate::math::{Frame, Spatial, Vector, is_turn, length};
use crate::mechanism::{BodyId, Closing, JointId, Mechanism, PortKind, invalid};
use crate::sea::{Stream, flows, remembering, streams};
use crate::water::{floating_energy, negative, still, tilted};
use crate::world;

/// The positions and velocities of all motions of a mechanism, in the order in
/// which its joints were added and then in that of [`Joint`](crate::Joint).
#[derive(Debug, Clone, PartialEq)]
pub struct State {
    /// Angles in rad, lengths in m, and quaternions with the real part first.
    pub positions: Vec<f64>,
    /// Velocities in rad/s and m/s.
    pub velocities: Vec<f64>,
}

/// A force that keeps a loop closed.
#[derive(Debug, Clone, PartialEq)]
pub struct Reaction {
    /// The closing joint, rod or gear.
    pub name: String,
    /// The direction: `fx`, `fy`, `fz`, `tx`, `ty`, `tz`, or `load` for a gear.
    /// The axes are those of the joint on the first body, with z along the axis
    /// of the joint. For a rod, `fx` is along the rod.
    pub direction: &'static str,
    /// The force in N or the torque in N*m on the second body.
    pub value: f64,
    /// Whether the motion would be the same without this condition.
    pub redundant: bool,
}

/// A mechanism whose bodies are ordered and whose loops are closed.
///
/// It answers questions about single moments, and
/// [`component`](Self::component) turns it into equations that run together
/// with other models.
#[derive(Debug, Clone)]
pub struct Assembled {
    pub(crate) mechanism: Mechanism,
    pub(crate) layout: Layout,
    pub(crate) loops: Vec<Loop>,
    /// Which velocities do not follow from the others and the loops.
    pub(crate) leading: Vec<bool>,
    pub(crate) needed: Vec<(usize, usize)>,
    redundant: Vec<(usize, usize)>,
    start: State,
    /// A typical length in m.
    pub(crate) size: f64,
    warnings: Vec<Diagnostic>,
    /// The states of all memories of water.
    pub(crate) remembered: Vec<f64>,
    /// How the water moves where each of its items rests.
    pub(crate) streams: Vec<Stream>,
    /// The time in s for questions about single moments.
    time: f64,
}

/// A typical length of a mechanism.
fn typical_size(mechanism: &Mechanism) -> f64 {
    let joints = mechanism.joints.iter().map(|own| &own.joint);
    let closings = mechanism.closings.iter().filter_map(|closing| match closing {
        Closing::Joint(own) => Some(&own.joint),
        _ => None,
    });
    let rods = mechanism.closings.iter().flat_map(|closing| match closing {
        Closing::Rod { ends, length: own, .. } => {
            vec![length(&ends[0].1), length(&ends[1].1), *own]
        }
        Closing::Cable { cable, .. } => vec![cable.extent()],
        _ => Vec::new(),
    });
    let places = joints.chain(closings).flat_map(|joint| {
        let curve = joint.curve.as_ref().map_or(0.0, |curve| curve.extent());
        [length(&joint.on_parent.position), length(&joint.on_child.position), curve]
    });
    let bodies = mechanism.bodies.iter().map(|body| body.mass.extent());
    let beams = mechanism.beams.iter().map(|own| own.beam.length);
    let largest = places.chain(rods).chain(bodies).chain(beams).fold(0.0_f64, f64::max);
    if largest > 0.0 { largest } else { 1.0 }
}

/// A length for closing loops, which also covers how far bodies start from
/// their joints.
fn closing_size(mechanism: &Mechanism, size: f64) -> f64 {
    let slides = |joint: usize| {
        let motions = mechanism.joints[joint].joint.kind.motions();
        matches!(motions[..], [motion] if motion.shifts())
    };
    let offsets = mechanism.closings.iter().map(|closing| match closing {
        Closing::Gear { motions: [(driven, _), _], offset, .. } if slides(*driven) => offset.abs(),
        _ => 0.0,
    });
    let starts = mechanism.joints.iter().flat_map(|own| {
        let mut given = own.joint.position.iter().flatten();
        let mut found = Vec::new();
        for motion in own.joint.kind.motions() {
            let first = given.next().map_or(0.0, |x| x.abs());
            match motion {
                Motion::Slide(_) | Motion::Track => found.push(first),
                Motion::Turn(_) | Motion::Still => {}
                Motion::Ball => break,
            }
        }
        found
    });
    offsets.chain(starts).fold(size, f64::max)
}

/// Below this braking in s/m, the forces between two solids can add more energy
/// than they take.
const LITTLE: f64 = 0.1;

impl Mechanism {
    /// Orders the bodies, closes all loops and finds conditions that depend on
    /// each other.
    ///
    /// # Errors
    ///
    /// All mistakes in the description, or the loop that cannot be closed with
    /// the gap that remains.
    pub fn assemble(&self) -> Result<Assembled, Vec<Diagnostic>> {
        let mistakes = self.mistakes();
        if !mistakes.is_empty() {
            return Err(mistakes);
        }
        let mut own = self.clone();
        own.hang_beams();
        let mut notes = own.places_beside_beams();
        notes.extend(own.prepare_contacts()?);
        own.put_together(notes)
    }

    /// Finds out how the shapes of all contacts touch.
    fn prepare_contacts(&mut self) -> Result<Vec<Diagnostic>, Vec<Diagnostic>> {
        let (mut notes, mut errors) = (Vec::new(), Vec::new());
        for touch in &mut self.touches {
            let shapes = [0, 1].map(|k| &touch.solids[k].shape);
            let [a, b] = shapes.map(Shape::name);
            let later = touch.bodies[0] > touch.bodies[1];
            let Some((way, lost)) = Way::in_order(shapes[0], shapes[1], later) else {
                let text = format!("contact between a {a} and a {b} is not possible here");
                let help = if a == "plane" && b == "plane" {
                    "one of the two needs a solid shape"
                } else {
                    "the corners of a hull lie in one plane; give it some thickness"
                };
                let error = Diagnostic::error("unsupported-contact", text)
                    .at(&touch.origin, format!("needed for `{}`", touch.name));
                errors.push(error.help(help));
                continue;
            };
            if matches!(way, Way::Pair(..)) && touch.contact.braking < LITTLE {
                let text = format!(
                    "the contact `{}` between two solids brakes so little that it can add energy",
                    touch.name
                );
                let help = "a `braking` from 0.1 s/m prevents this for impacts at some m/s; \
                    slower ones need more, up to the usual 100 s/m";
                notes.push(
                    Diagnostic::warning("little-braking", text)
                        .at(&touch.origin, "given here")
                        .help(help),
                );
            }
            touch.way = Some(way);
            if lost > 0.0 {
                let text = format!(
                    "a shape of `{}` has more than {} corners; the others stand out by up to \
                     {lost:.1e} m and do not touch",
                    touch.name,
                    crate::convex::TOUCHING
                );
                notes.push(
                    Diagnostic::warning("simplified-hull", text)
                        .at(&touch.origin, "given here")
                        .help("a simple shape, or several, can come closer"),
                );
            }
        }
        if errors.is_empty() { Ok(notes) } else { Err(errors) }
    }

    fn put_together(self, mut warnings: Vec<Diagnostic>) -> Result<Assembled, Vec<Diagnostic>> {
        warnings.splice(0..0, self.warnings.iter().cloned());
        let layout = Layout::new(&self)?;
        if let Some(error) = negative(&self, &layout) {
            return Err(vec![error]);
        }
        let remembered = self.memories().flat_map(|(_, own)| vec![0.0; own.states()]).collect();
        let loops = Loop::all(&self, &layout);
        if let Some(own) = loops.iter().find(|own| own.is_crowded()) {
            let text = format!("the cable `{}` finds no way past its pulleys", own.name);
            let help = "at the start, an end is inside a pulley, or two pulleys overlap between \
                which it changes sides";
            return Err(vec![invalid(&text, &own.origin).help(help)]);
        }
        let size = typical_size(&self);
        let closed = assemble(&self, &layout, &loops, closing_size(&self, size))
            .map_err(|error| vec![error])?;
        let Closed { mut positions, velocities, leading, needed, redundant, notes } = closed;
        let uneven =
            loops.iter().find(|own| own.unevenness(&frames(&layout, &positions)) > 1e-6 * size);
        if let Some(own) = uneven {
            let text = format!("the pulleys of `{}` are not in one plane", own.name);
            let help = "the ends count as well; give `in_plane`, or `normal` in a file, \
                the right direction";
            return Err(vec![invalid(&text, &own.origin).help(help)]);
        }
        let places = poses(&layout, &frames(&layout, &positions));
        if let Some(error) = tilted(&self, &layout, &places) {
            return Err(vec![error]);
        }
        let (hung, loose) = hang(&self, &layout, &places, &mut positions);
        warnings.extend(loose);
        let places = poses(&layout, &frames(&layout, &positions));
        let streams = streams(&self, &layout, &places, hung).map_err(|error| vec![error])?;
        let mut assembled = Assembled {
            mechanism: self,
            layout,
            loops,
            leading,
            needed,
            redundant,
            start: State { positions, velocities },
            size,
            warnings,
            remembered,
            streams,
            time: 0.0,
        };
        assembled.warnings.extend(notes);
        assembled.warnings.extend(assembled.redundancy());
        assembled.check_masses()?;
        Ok(assembled)
    }
}

impl Assembled {
    /// A note for each loop with conditions that others imply.
    fn redundancy(&self) -> Vec<Diagnostic> {
        let start = &self.start;
        let frames = frames(&self.layout, &start.positions);
        let mut notes = Vec::new();
        for (index, own) in self.loops.iter().enumerate() {
            let conditions = own.conditions(&frames, &start.positions);
            let extra: Vec<&str> = self
                .redundant
                .iter()
                .filter(|(k, _)| *k == index)
                .map(|(_, c)| conditions[*c].measure.name().1)
                .collect();
            if extra.is_empty() {
                continue;
            }
            let text = format!(
                "{} of the {} conditions of `{}` follow from the others: {}",
                extra.len(),
                conditions.len(),
                own.name,
                extra.join(", ")
            );
            let help = "the motion is the same, but these reactions are not unique; \
                `reactions` gives the smallest ones, and a joint with more freedom avoids this";
            notes.push(
                Diagnostic::note("redundant-constraint", text)
                    .at(&own.origin, "closes the loop")
                    .help(help),
            );
        }
        notes
    }

    /// Every motion without a port has to move some mass.
    fn check_masses(&self) -> Result<(), Vec<Diagnostic>> {
        let mechanism = &self.mechanism;
        // The other motions of a joint still need a mass.
        let driven = |segment: usize| {
            let is_own =
                |joint: usize, motion: usize| self.layout.joints[joint].start + motion == segment;
            mechanism.ports.iter().any(|port| {
                matches!(port.kind, PortKind::Joint { joint, motion } if is_own(joint, motion))
            }) || mechanism.drives.iter().any(|drive| is_own(drive.joint, drive.motion))
        };
        // Another joint can lend its mass through a loop.
        let (frames, conditions) = self.all_conditions(&self.start);
        let lent = |segment: usize| {
            let mut own = self.layout.segments[segment].velocities();
            let rows = self.needed.iter().map(|(k, c)| {
                slopes(&self.layout, (&frames, &self.start.positions), &conditions[*k][*c])
            });
            let rows: Vec<Vec<f64>> = rows.collect();
            own.any(|k| rows.iter().any(|row| row[k] != 0.0))
        };
        match self.tree_accelerations(&self.start, &vec![0.0; self.layout.velocities], &[]) {
            Err(dynamics::Weightless(segment)) if !driven(segment) && !lent(segment) => {
                let joint = &mechanism.joints[self.layout.segments[segment].joint];
                let text = format!("nothing with mass moves in the joint `{}`", joint.name);
                let help = "give the bodies behind it a mass and an inertia, or fix the joint";
                Err(vec![invalid(&text, &joint.origin).help(help)])
            }
            _ => Ok(()),
        }
    }

    /// The description that this was made from.
    #[must_use]
    pub fn mechanism(&self) -> &Mechanism {
        &self.mechanism
    }

    /// Positions and velocities at the start, with all loops closed.
    #[must_use]
    pub fn start(&self) -> State {
        self.start.clone()
    }

    /// What the user should know, such as redundant conditions of loops.
    #[must_use]
    pub fn warnings(&self) -> &[Diagnostic] {
        &self.warnings
    }

    /// How many independent motions the mechanism has, without those that
    /// follow a given one.
    #[must_use]
    pub fn degrees_of_freedom(&self) -> usize {
        self.layout.velocities - self.needed.len() - self.mechanism.drives.len()
    }

    /// How many conditions of loops follow from others.
    #[must_use]
    pub fn redundant_conditions(&self) -> usize {
        self.redundant.len()
    }

    /// Which positions in a [`State`] belong to a joint. Empty for a joint of
    /// another mechanism.
    #[must_use]
    pub fn positions_of(&self, joint: JointId) -> Range<usize> {
        let own = self.layout.joints.get(joint.0).cloned().unwrap_or(0..0);
        let own = &self.layout.segments[own];
        match (own.first(), own.last()) {
            (Some(first), Some(last)) => first.position..last.positions().end,
            _ => 0..0,
        }
    }

    /// Which velocities in a [`State`] belong to a joint, and also which
    /// efforts and accelerations.
    #[must_use]
    pub fn velocities_of(&self, joint: JointId) -> Range<usize> {
        let own = self.layout.joints.get(joint.0).cloned().unwrap_or(0..0);
        let own = &self.layout.segments[own];
        match (own.first(), own.last()) {
            (Some(first), Some(last)) => first.velocity..last.velocities().end,
            _ => 0..0,
        }
    }

    /// Names of all positions, such as `elbow.q`. Those of
    /// [`component`](Self::component) are the same.
    #[must_use]
    pub fn position_names(&self) -> Vec<String> {
        self.names().0
    }

    /// Names of all velocities, such as `elbow.w`.
    #[must_use]
    pub fn velocity_names(&self) -> Vec<String> {
        self.names().1
    }

    /// The state in a simulation, from a function that knows the value of each
    /// variable of [`component`](Self::component) by its name.
    ///
    /// # Errors
    ///
    /// Names the first variable that has no value.
    pub fn state_with(&self, value: impl Fn(&str) -> Option<f64>) -> Result<State, Diagnostic> {
        let read = |name: String| {
            let missing = || Diagnostic::error("unknown-name", format!("`{name}` has no value"));
            value(&name).ok_or_else(missing)
        };
        let (positions, velocities) = self.names();
        Ok(State {
            positions: positions.into_iter().map(read).collect::<Result<_, _>>()?,
            velocities: velocities.into_iter().map(read).collect::<Result<_, _>>()?,
        })
    }

    pub(crate) fn names(&self) -> (Vec<String>, Vec<String>) {
        let (mut positions, mut velocities) = (
            vec![String::new(); self.layout.positions],
            vec![String::new(); self.layout.velocities],
        );
        for segment in &self.layout.segments {
            let joint = &self.mechanism.joints[segment.joint];
            let several = self.layout.joints[segment.joint].len() > 1;
            let number = if several { (segment.index + 1).to_string() } else { String::new() };
            let speed = match segment.motion {
                Motion::Turn(_) => "w",
                Motion::Slide(_) | Motion::Track => "v",
                Motion::Still => continue,
                Motion::Ball => {
                    for (k, place) in segment.positions().enumerate() {
                        positions[place] = format!("{}.Q{k}", joint.name);
                    }
                    for (place, axis) in segment.velocities().zip(["x", "y", "z"]) {
                        velocities[place] = format!("{}.w{axis}", joint.name);
                    }
                    continue;
                }
            };
            positions[segment.position] = format!("{}.q{number}", joint.name);
            velocities[segment.velocity] = format!("{}.{speed}{number}", joint.name);
        }
        (positions, velocities)
    }

    fn check(&self, state: &State) -> Result<(), Diagnostic> {
        let State { positions, velocities } = state;
        self.check_list(positions, self.layout.positions, "positions")?;
        self.check_list(velocities, self.layout.velocities, "velocities")?;
        for segment in self.layout.segments.iter().filter(|own| own.motion == Motion::Ball) {
            if !is_turn(&positions[segment.positions()]) {
                let joint = &self.mechanism.joints[segment.joint].name;
                let text = format!("the quaternion of `{joint}` has no usable length");
                return Err(Diagnostic::error("invalid-argument", text));
            }
        }
        Ok(())
    }

    fn check_list(&self, list: &[f64], count: usize, what: &str) -> Result<(), Diagnostic> {
        if list.len() == count && list.iter().all(|x| x.is_finite()) {
            return Ok(());
        }
        let name = &self.mechanism.name;
        let text = format!("`{name}` needs {count} finite {what}, not {}", list.len());
        Err(Diagnostic::error("invalid-argument", text))
    }

    /// The accelerations while loops are open, with everything that acts in
    /// joints and contacts.
    fn tree_accelerations(
        &self,
        state: &State,
        efforts: &[f64],
        reactions: &[(&Condition<f64>, f64)],
    ) -> Result<Vec<f64>, dynamics::Weightless> {
        let (mut sums, mut outside) = self.present(state);
        sums.iter_mut().zip(efforts).for_each(|(sum, own)| *sum += own);
        for (condition, value) in reactions {
            for (velocity, factor) in &condition.efforts {
                sums[*velocity] += factor * value;
            }
            for (segment, force) in &condition.forces {
                let own = force.to_array().map(|x| x * value);
                outside[*segment] = outside[*segment].plus(&Spatial::from_array(own));
            }
        }
        let gravity = &self.mechanism.gravity;
        let State { positions, velocities } = state;
        dynamics::forward(&self.layout, gravity, positions, velocities, &sums, &outside)
    }

    /// What springs, damping, friction, limits, contacts and water exert: along
    /// the motions, and on the segments.
    fn present(&self, state: &State) -> (Vec<f64>, Vec<Spatial>) {
        let State { positions, velocities: rates } = state;
        let layout = &self.layout;
        let efforts = world::efforts(&self.mechanism, layout, (positions, rates), &mut Unnamed);
        let mut outside = vec![Spatial::zero(); layout.segments.len()];
        if !(self.mechanism.touches.is_empty() && self.mechanism.waters.is_empty()) {
            let frames = frames(layout, positions);
            let speeds = velocities(layout, &frames, (positions, rates), &mut Unnamed);
            let needed = world::needed(&self.mechanism, layout);
            let moving = world::moving(layout, &frames, &speeds, &needed, &mut Unnamed);
            for (index, touch) in self.mechanism.touches.iter().enumerate() {
                for (segment, load) in world::touch(index, touch, layout, &moving, &mut Unnamed) {
                    outside[segment] = outside[segment].plus(&load);
                }
            }
            let mut loads = still(&self.mechanism, layout, &moving, &mut |x| x);
            let mut states = &self.remembered[..];
            for (_, memory, kept) in remembering(self) {
                let (own, rest) = states.split_at(memory.states());
                let place = (&self.mechanism, layout, kept);
                loads.extend(memory.act(place, (&speeds, &moving), own, &mut |x| x).loads);
                states = rest;
            }
            for felt in flows(self, &moving, &self.time, &mut |x| x) {
                loads.extend(felt.loads);
            }
            for (_, own) in hanging_at_start(self, &moving, self.time) {
                loads.extend(own.loads);
            }
            for (segment, load) in loads {
                outside[segment] = outside[segment].plus(&load);
            }
        }
        (efforts, outside)
    }

    fn all_conditions(&self, state: &State) -> (Vec<Frame>, Vec<Vec<Condition<f64>>>) {
        let frames = frames(&self.layout, &state.positions);
        let found =
            self.loops.iter().map(|own| own.conditions(&frames, &state.positions)).collect();
        (frames, found)
    }

    /// The second derivatives of the gaps of the needed conditions.
    fn gap_accelerations(&self, state: &State, changes: &[f64]) -> Vec<f64> {
        let mut positions: Vec<Jet> = state.positions.iter().map(|x| Jet::from(*x)).collect();
        for segment in &self.layout.segments {
            let (p, v) = (segment.position, segment.velocity);
            if segment.motion == Motion::Still {
                continue;
            }
            if segment.motion == Motion::Ball {
                // q' = q w / 2, differentiated once more.
                let q: [Jet; 4] = std::array::from_fn(|k| positions[p + k]);
                let rate = |own: &dyn Fn(usize) -> Jet| [Jet::from(0.0), own(0), own(1), own(2)];
                let half = Jet::from(0.5);
                let speed = rate(&|k| Jet::from(state.velocities[v + k]) * half);
                let change = rate(&|k| Jet::from(changes[v + k]) * half);
                let first = crate::math::quaternion_product(&q, &speed);
                let bent = crate::math::quaternion_product(&first, &speed);
                let second = crate::math::quaternion_product(&q, &change);
                for k in 0..4 {
                    positions[p + k] = Jet(q[k].0, first[k].0, bent[k].0 + second[k].0);
                }
            } else {
                positions[p] = Jet(state.positions[p], state.velocities[v], changes[v]);
            }
        }
        let frames = frames(&self.layout, &positions);
        let all: Vec<Vec<Condition<Jet>>> =
            self.loops.iter().map(|own| own.conditions(&frames, &positions)).collect();
        self.needed.iter().map(|(own, c)| all[*own][*c].gap.2).collect()
    }

    /// The accelerations and the reactions of the needed conditions.
    fn solve(&self, state: &State, efforts: &[f64]) -> Result<(Vec<f64>, Vec<f64>), Diagnostic> {
        self.check(state)?;
        self.check_list(efforts, self.layout.velocities, "efforts")?;
        let weightless = |dynamics::Weightless(segment)| {
            let joint = &self.mechanism.joints[self.layout.segments[segment].joint];
            let text = format!("nothing with mass moves in the joint `{}`", joint.name);
            invalid(&text, &joint.origin)
        };
        let free = self.tree_accelerations(state, efforts, &[]).map_err(weightless)?;
        if self.needed.is_empty() {
            return Ok((free, Vec::new()));
        }
        let (frames, conditions) = self.all_conditions(state);
        let conditions: Vec<&Condition<f64>> =
            self.needed.iter().map(|(own, c)| &conditions[*own][*c]).collect();
        let rows: Vec<Vec<f64>> = conditions
            .iter()
            .map(|own| slopes(&self.layout, (&frames, &state.positions), own))
            .collect();
        // Rounding would hide a matrix without an inverse.
        let ones = vec![1.0; self.layout.velocities];
        if smallest_solution(&rows, &vec![0.0; rows.len()], &ones, rows.len()).1 < rows.len() {
            return Err(self.locked());
        }
        let answers: Vec<Vec<f64>> = conditions
            .iter()
            .map(|own| {
                let moved = self.tree_accelerations(state, efforts, &[(own, 1.0)]);
                let moved = moved.map_err(weightless)?;
                Ok(moved.iter().zip(&free).map(|(a, b)| a - b).collect())
            })
            .collect::<Result<_, Diagnostic>>()?;
        let product = |a: &[f64], b: &[f64]| -> f64 { a.iter().zip(b).map(|(a, b)| a * b).sum() };
        let matrix = rows
            .iter()
            .map(|row| answers.iter().map(|answer| product(row, answer)).collect())
            .collect();
        let right = self.gap_accelerations(state, &free).into_iter().map(|x| -x).collect();
        let reactions = solve_positive(matrix, right).ok_or_else(|| self.locked())?;
        let mut found = free;
        for (answer, reaction) in answers.iter().zip(&reactions) {
            found.iter_mut().zip(answer).for_each(|(sum, own)| *sum += own * reaction);
        }
        Ok((found, reactions))
    }

    /// The accelerations of all motions for given efforts at the joints, in N*m
    /// and N. Springs, damping, friction, limits, contacts and closed loops act
    /// as well.
    ///
    /// # Errors
    ///
    /// Fails if the lists have the wrong length, or the loops lock.
    pub fn forward_dynamics(&self, state: &State, efforts: &[f64]) -> Result<Vec<f64>, Diagnostic> {
        self.solve(state, efforts).map(|(accelerations, _)| accelerations)
    }

    /// The efforts at the joints that give the wanted accelerations, in
    /// addition to springs, damping, friction, limits and contacts.
    ///
    /// If the mechanism has closed loops, only the accelerations of the
    /// [`independent_velocities`](Self::independent_velocities) count, and only
    /// these get efforts.
    ///
    /// # Errors
    ///
    /// Fails if the lists have the wrong length, or the loops lock.
    pub fn inverse_dynamics(
        &self,
        state: &State,
        accelerations: &[f64],
    ) -> Result<Vec<f64>, Diagnostic> {
        self.check(state)?;
        self.check_list(accelerations, self.layout.velocities, "accelerations")?;
        let (own, outside) = self.present(state);
        let (gravity, State { positions, velocities }) = (&self.mechanism.gravity, state);
        let efforts = |changes: &[f64]| -> Vec<f64> {
            let all =
                dynamics::inverse(&self.layout, gravity, positions, velocities, changes, &outside);
            all.iter().zip(&own).map(|(all, own)| all - own).collect()
        };
        if self.needed.is_empty() {
            return Ok(efforts(accelerations));
        }
        let (frames, conditions) = self.all_conditions(state);
        let rows: Vec<Vec<f64>> = self
            .needed
            .iter()
            .map(|(own, c)| {
                slopes(&self.layout, (&frames, &state.positions), &conditions[*own][*c])
            })
            .collect();
        let follows = |list: &[f64]| -> Vec<f64> {
            list.iter().zip(&self.leading).map(|(x, own)| if *own { 0.0 } else { *x }).collect()
        };
        let mut changes: Vec<f64> = accelerations.to_vec();
        changes.iter_mut().zip(&self.leading).for_each(|(x, own)| *x = if *own { *x } else { 0.0 });
        let missing: Vec<f64> =
            self.gap_accelerations(state, &changes).into_iter().map(|x| -x).collect();
        let following: Vec<Vec<f64>> = rows.iter().map(|row| follows(row)).collect();
        let count = rows.len();
        let (step, independent) =
            smallest_solution(&following, &missing, &vec![1.0; changes.len()], count);
        if independent < count {
            return Err(self.locked());
        }
        changes.iter_mut().zip(&step).for_each(|(x, step)| *x += step);
        let efforts = efforts(&changes);
        // The loops push with what the followers need.
        let columns: Vec<Vec<f64>> =
            (0..changes.len()).map(|k| following.iter().map(|row| row[k]).collect()).collect();
        let (pushes, _) = smallest_solution(&columns, &follows(&efforts), &vec![1.0; count], count);
        let rest = |k: usize| -> f64 {
            let own: f64 = rows.iter().zip(&pushes).map(|(row, push)| row[k] * push).sum();
            if self.leading[k] { efforts[k] - own } else { 0.0 }
        };
        Ok((0..changes.len()).map(rest).collect())
    }

    /// Which velocities can be chosen freely, as positions in a [`State`]. In a
    /// closed mechanism the others follow from them. Those of joints with ports
    /// come first, then those with a start.
    #[must_use]
    pub fn independent_velocities(&self) -> Vec<usize> {
        (0..self.leading.len()).filter(|k| self.leading[*k]).collect()
    }

    fn locked(&self) -> Diagnostic {
        let text =
            format!("the loops of `{}` lock or branch in this position", self.mechanism.name);
        Diagnostic::error("singular-start", text)
    }

    /// The forces that keep all loops closed. Where they are not unique, those
    /// with the smallest sum of squares, with torques divided by a typical
    /// length of the mechanism.
    ///
    /// # Errors
    ///
    /// As for [`forward_dynamics`](Self::forward_dynamics).
    pub fn reactions(&self, state: &State, efforts: &[f64]) -> Result<Vec<Reaction>, Diagnostic> {
        let (_, reactions) = self.solve(state, efforts)?;
        let (frames, conditions) = self.all_conditions(state);
        let all: Vec<(usize, usize, &Condition<f64>)> = conditions
            .iter()
            .enumerate()
            .flat_map(|(k, list)| list.iter().enumerate().map(move |(c, own)| (k, c, own)))
            .collect();
        let scale = |own: &Condition<f64>| {
            if let crate::loops::Measure::About(_) = own.measure { self.size } else { 1.0 }
        };
        let rows: Vec<Vec<f64>> = all
            .iter()
            .map(|(_, _, own)| {
                let row = slopes(&self.layout, (&frames, &state.positions), own);
                row.iter().map(|x| x * scale(own)).collect()
            })
            .collect();
        // What the known reactions do to the motions, made by all of them.
        let mut wanted = vec![0.0; self.layout.velocities];
        for ((own, c), value) in self.needed.iter().zip(&reactions) {
            let row = slopes(&self.layout, (&frames, &state.positions), &conditions[*own][*c]);
            wanted.iter_mut().zip(row).for_each(|(sum, x)| *sum += x * value);
        }
        let columns: Vec<Vec<f64>> =
            (0..self.layout.velocities).map(|k| rows.iter().map(|row| row[k]).collect()).collect();
        // A loop that is not quite closed must not make more of them count.
        let count = self.needed.len();
        let (values, _) = smallest_solution(&columns, &wanted, &vec![1.0; rows.len()], count);
        let entry =
            |((own, c, condition), value): (&(usize, usize, &Condition<f64>), f64)| Reaction {
                name: self.loops[*own].name.clone(),
                direction: condition.measure.name().0,
                value: value * scale(condition),
                redundant: self.redundant.contains(&(*own, *c)),
            };
        Ok(all.iter().zip(values).map(entry).collect())
    }

    /// The largest gap in m and the largest angle in rad by which loops are
    /// open.
    ///
    /// # Errors
    ///
    /// Fails if the state has the wrong length.
    pub fn loop_gap(&self, state: &State) -> Result<(f64, f64), Diagnostic> {
        self.check(state)?;
        let frames = frames(&self.layout, &state.positions);
        let gaps = self.loops.iter().map(|own| own.remaining(&frames, &state.positions));
        Ok(gaps.fold((0.0, 0.0), |most: (f64, f64), own| (most.0.max(own.0), most.1.max(own.1))))
    }

    /// Where all bodies are, beginning with the ground.
    ///
    /// # Errors
    ///
    /// Fails if the state has the wrong length.
    pub fn poses(&self, state: &State) -> Result<Vec<Frame>, Diagnostic> {
        self.check(state)?;
        Ok(self.poses_at(&state.positions))
    }

    pub(crate) fn poses_at(&self, positions: &[f64]) -> Vec<Frame> {
        let poses = poses(&self.layout, &frames(&self.layout, positions));
        let seat = |seat: &crate::layout::Seat| {
            seat.segment.map_or(seat.frame, |segment| poses[segment].then(&seat.frame))
        };
        self.layout.seats.iter().map(seat).collect()
    }

    /// Where a body is. For a body of another mechanism, where the ground is.
    ///
    /// # Errors
    ///
    /// Fails if the state has the wrong length.
    pub fn pose(&self, state: &State, body: BodyId) -> Result<Frame, Diagnostic> {
        let poses = self.poses(state)?;
        Ok(poses.get(body.0).copied().unwrap_or_else(Frame::identity))
    }

    /// The velocity of a point of a body, along the axes of the ground.
    ///
    /// # Errors
    ///
    /// Fails if the state has the wrong length.
    pub fn velocity(
        &self,
        state: &State,
        body: BodyId,
        point: Vector,
    ) -> Result<Vector, Diagnostic> {
        self.check(state)?;
        let layout = &self.layout;
        let frames = frames(layout, &state.positions);
        let speeds =
            velocities(layout, &frames, (&state.positions, &state.velocities), &mut Unnamed);
        let all = vec![true; layout.segments.len()];
        let moving = world::moving(layout, &frames, &speeds, &all, &mut Unnamed);
        let seat = layout.seats.get(body.0);
        Ok(seat.map_or([0.0; 3], |seat| world::observed(&moving, seat, &point).1))
    }

    /// Kinetic energy in J, also of the water that bodies carry, and potential
    /// energy in the field of gravity, which is zero for a mass at the origin of
    /// the ground.
    ///
    /// # Errors
    ///
    /// Fails if the state has the wrong length.
    pub fn energy(&self, state: &State) -> Result<(f64, f64), Diagnostic> {
        self.check(state)?;
        let State { positions, velocities } = state;
        Ok(dynamics::energy(&self.layout, &self.mechanism.gravity, positions, velocities))
    }

    /// The energy in J that the strains of all beams hold.
    ///
    /// # Errors
    ///
    /// Fails if the state has the wrong length.
    pub fn strain_energy(&self, state: &State) -> Result<f64, Diagnostic> {
        self.check(state)?;
        Ok(world::strain_energy(&self.mechanism, &self.layout, &state.positions))
    }

    /// The energy in J that the buoyancy of all bodies holds, which is zero where
    /// they are at rest.
    ///
    /// # Errors
    ///
    /// Fails if the state has the wrong length.
    pub fn floating_energy(&self, state: &State) -> Result<f64, Diagnostic> {
        self.check(state)?;
        let poses = poses(&self.layout, &frames(&self.layout, &state.positions));
        Ok(floating_energy(&self.mechanism, &self.layout, &poses))
    }

    /// The names of the states that all memories of water have, such as
    /// `wake.x1`. Those of [`component`](Self::component) are the same.
    #[must_use]
    pub fn memory_names(&self) -> Vec<String> {
        let own = self.mechanism.memories();
        own.flat_map(|(own, memory)| (1..=memory.states()).map(|k| format!("{}.x{k}", own.name)))
            .collect()
    }

    /// Sets what the water remembers, in the order of
    /// [`memory_names`](Self::memory_names). Everything that is computed for a
    /// single moment uses it, and a run starts with it. Without this, the water
    /// was at rest before.
    ///
    /// # Errors
    ///
    /// Fails if the list has the wrong length.
    pub fn remember(&mut self, states: &[f64]) -> Result<(), Diagnostic> {
        self.check_list(states, self.remembered.len(), "states of its water")?;
        self.remembered = states.to_vec();
        Ok(())
    }

    /// Sets the time in s at which waves push in everything that is computed for a
    /// single moment. Without this, it is zero. A run has a time of its own.
    pub fn set_time(&mut self, time: f64) {
        self.time = time;
    }

    /// Whether a velocity belongs to a section of a beam.
    pub(crate) fn is_elastic(&self, velocity: usize) -> bool {
        let own = self.layout.segments.iter().find(|own| own.velocities().contains(&velocity));
        own.is_some_and(|own| self.mechanism.joints[own.joint].joint.elastic.is_some())
    }

    /// Angular momentum about the origin of the ground in kg*m^2/s, and
    /// momentum in kg*m/s, along the axes of the ground. That of the water which
    /// bodies carry is a part of it.
    ///
    /// # Errors
    ///
    /// Fails if the state has the wrong length.
    pub fn momentum(&self, state: &State) -> Result<Spatial, Diagnostic> {
        self.check(state)?;
        Ok(dynamics::momentum(&self.layout, &state.positions, &state.velocities))
    }
}
