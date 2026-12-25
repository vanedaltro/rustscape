//! Putting closed mechanisms together.

use rustscape_ir::Diagnostic;

use crate::dynamics::frames;
use crate::joint::Motion;
use crate::layout::{Layout, Segment};
use crate::loops::{Loop, Measure, independent, slopes};
use crate::math::{Frame, normalised, quaternion_product};
use crate::mechanism::{Drive, Mechanism, Port, PortKind};

/// Distances relative to the size of the mechanism, and angles in rad, below
/// which a loop counts as closed.
const CLOSED: f64 = 1e-11;

/// How much less a joint moves whose position was asked for.
const RELUCTANT: f64 = 0.03;

/// Conditions depend on each other if this is left of one, relatively.
const DEPENDENT: f64 = 1e-7;

/// Other beginnings that are tried if the first one leads nowhere.
const BEGINNINGS: usize = 40;

/// A fixed sequence of numbers between -1 and 1.
pub(crate) struct Sequence(u64);

impl Sequence {
    pub fn new() -> Self {
        Self(0x9e37_79b9_7f4a_7c15)
    }

    pub fn next(&mut self) -> f64 {
        // The multiplier of P. L'Ecuyer, Math. Comput. 68, 249 (1999).
        self.0 = self.0.wrapping_mul(2_862_933_555_777_941_757).wrapping_add(3_037_000_493);
        let high = u32::try_from(self.0 >> 32).unwrap_or(0);
        2.0 * f64::from(high) / f64::from(u32::MAX) - 1.0
    }
}

/// A closed mechanism.
pub(crate) struct Closed {
    pub positions: Vec<f64>,
    pub velocities: Vec<f64>,
    /// Which velocities do not follow from the others and the loops.
    pub leading: Vec<bool>,
    /// Loop and condition of those that determine the motion.
    pub needed: Vec<(usize, usize)>,
    /// The others, which follow from them.
    pub redundant: Vec<(usize, usize)>,
    pub notes: Vec<Diagnostic>,
}

/// Positions after a small motion.
pub(crate) fn moved(layout: &Layout, positions: &[f64], step: &[f64]) -> Vec<f64> {
    let mut found = positions.to_vec();
    for segment in &layout.segments {
        let (at, v) = (segment.position, segment.velocity);
        if segment.motion == Motion::Still {
            continue;
        }
        if segment.motion == Motion::Ball {
            let turn = [step[v], step[v + 1], step[v + 2]];
            let angle = crate::math::length(&turn);
            let factor = if angle > 1e-9 { (0.5 * angle).sin() / angle } else { 0.5 };
            let own = [positions[at], positions[at + 1], positions[at + 2], positions[at + 3]];
            let joined =
                [(0.5 * angle).cos(), turn[0] * factor, turn[1] * factor, turn[2] * factor];
            let turned = quaternion_product(&own, &joined);
            found[at..at + 4].copy_from_slice(&normalised(turned));
        } else {
            found[at] += step[v];
        }
    }
    found
}

/// Solves `m x = b` for a symmetric positive matrix, or `None` if it is not.
pub(crate) fn solve_positive(mut m: Vec<Vec<f64>>, mut b: Vec<f64>) -> Option<Vec<f64>> {
    let n = b.len();
    for k in 0..n {
        let pivot = m[k][k];
        if !(pivot > 0.0 && pivot.is_finite()) {
            return None;
        }
        let row = m[k].clone();
        for i in k + 1..n {
            let factor = m[i][k] / pivot;
            if factor != 0.0 {
                m[i].iter_mut().zip(&row).skip(k).for_each(|(a, b)| *a -= factor * b);
                b[i] -= factor * b[k];
            }
        }
    }
    for k in (0..n).rev() {
        let sum: f64 = (k + 1..n).map(|i| m[k][i] * b[i]).sum();
        b[k] = (b[k] - sum) / m[k][k];
    }
    b.iter().all(|x| x.is_finite()).then_some(b)
}

/// The smallest step, measured with `ease`, that changes gaps by `change`.
pub(crate) fn smallest_step(
    rows: &[Vec<f64>],
    change: &[f64],
    ease: &[f64],
    damping: f64,
) -> Option<Vec<f64>> {
    let scaled: Vec<Vec<f64>> =
        rows.iter().map(|row| row.iter().zip(ease).map(|(a, e)| a * e).collect()).collect();
    let product = |a: &[f64], b: &[f64]| -> f64 { a.iter().zip(b).map(|(a, b)| a * b).sum() };
    let mut matrix: Vec<Vec<f64>> =
        scaled.iter().map(|a| scaled.iter().map(|b| product(a, b)).collect()).collect();
    let size = (0..rows.len()).fold(0.0_f64, |most, k| most.max(matrix[k][k]));
    if size == 0.0 {
        return None;
    }
    for (k, row) in matrix.iter_mut().enumerate() {
        row[k] += size * damping.max(1e-13);
    }
    let factors = solve_positive(matrix, change.to_vec())?;
    let step = (0..ease.len())
        .map(|k| ease[k] * scaled.iter().zip(&factors).map(|(row, f)| row[k] * f).sum::<f64>());
    Some(step.collect())
}

/// Below this part of the largest row, a row counts as dependent on others.
const VANISHED: f64 = 1e-10;

/// The smallest solution of equations, measured with `ease`, and how many of
/// them are independent. At most `most` of them are met, the clearest first;
/// the others should follow from these. Rows are made orthogonal instead of
/// multiplied with each other, so that the result stays exact close to
/// positions where loops lock.
pub(crate) fn smallest_solution(
    rows: &[Vec<f64>],
    right: &[f64],
    ease: &[f64],
    most: usize,
) -> (Vec<f64>, usize) {
    let product = |a: &[f64], b: &[f64]| -> f64 { a.iter().zip(b).map(|(a, b)| a * b).sum() };
    let size = |row: &[f64]| product(row, row).sqrt();
    let mut open: Vec<(Vec<f64>, f64)> = rows
        .iter()
        .zip(right)
        .map(|(row, right)| (row.iter().zip(ease).map(|(a, e)| a * e).collect(), *right))
        .collect();
    let largest = open.iter().fold(0.0_f64, |most, (row, _)| most.max(size(row)));
    let mut done: Vec<(Vec<f64>, f64)> = Vec::new();
    let without = |(row, right): &mut (Vec<f64>, f64), (direction, along): &(Vec<f64>, f64)| {
        let part = product(row, direction);
        row.iter_mut().zip(direction).for_each(|(x, d)| *x -= part * d);
        *right -= part * along;
    };
    while done.len() < most {
        let best = (0..open.len()).max_by(|a, b| size(&open[*a].0).total_cmp(&size(&open[*b].0)));
        let Some(best) = best else { break };
        let mut own = open.swap_remove(best);
        // Once more, because rounding leaves something the first time.
        for known in &done {
            without(&mut own, known);
        }
        let left = size(&own.0);
        if left.is_nan() || left <= VANISHED * largest {
            break;
        }
        let found = (own.0.iter().map(|x| x / left).collect(), own.1 / left);
        for row in &mut open {
            without(row, &found);
        }
        done.push(found);
    }
    let along = |k: usize| done.iter().map(|(direction, along)| direction[k] * along).sum::<f64>();
    (ease.iter().enumerate().map(|(k, e)| e * along(k)).collect(), done.len())
}

/// The mechanism with its loops while they are being closed.
struct Closer<'a> {
    layout: &'a Layout,
    loops: &'a [Loop],
    /// A typical length.
    size: f64,
}

impl Closer<'_> {
    fn frames(&self, positions: &[f64]) -> Vec<Frame> {
        frames(self.layout, positions)
    }

    /// The slopes of all conditions, with lengths relative to the typical one.
    fn rows(&self, positions: &[f64]) -> Vec<Vec<f64>> {
        let frames = self.frames(positions);
        let conditions = self.loops.iter().flat_map(|own| own.conditions(&frames, positions));
        conditions
            .map(|condition| {
                let row = slopes(self.layout, (&frames, positions), &condition);
                let scale = self.scale(condition.measure);
                let shift = |k: usize| if self.is_shift(k) { self.size } else { 1.0 };
                row.iter().enumerate().map(|(k, x)| x * shift(k) / scale).collect()
            })
            .collect()
    }

    fn scale(&self, measure: Measure) -> f64 {
        if measure.is_length() { self.size } else { 1.0 }
    }

    /// Whether a velocity is one of a shift.
    fn is_shift(&self, velocity: usize) -> bool {
        self.layout.segments.iter().any(|s| s.velocity == velocity && s.motion.shifts())
    }

    fn distances(&self, positions: &[f64]) -> Vec<f64> {
        let frames = self.frames(positions);
        let mut found = Vec::new();
        for own in self.loops {
            let measures = own.conditions(&frames, positions).into_iter().map(|c| c.measure);
            let distances = own.distances(&frames, positions);
            found.extend(distances.iter().zip(measures).map(|(d, m)| d / self.scale(m)));
        }
        found
    }

    /// A step of velocities from one in relative units.
    fn step(&self, step: &[f64], part: f64) -> Vec<f64> {
        let shift = |k: usize| if self.is_shift(k) { self.size } else { 1.0 };
        step.iter().enumerate().map(|(k, x)| x * part * shift(k)).collect()
    }

    /// Moves from a beginning until the loops are closed. Returns the last
    /// positions and the error that is left.
    fn close(&self, begin: &[f64], ease: &[f64]) -> (Vec<f64>, f64) {
        let size = |list: &[f64]| list.iter().map(|x| x * x).sum::<f64>().sqrt();
        let mut positions = begin.to_vec();
        let mut gaps = self.distances(&positions);
        let mut error = size(&gaps);
        let mut damping = 1e-3;
        for _ in 0..200 {
            if error < CLOSED {
                break;
            }
            let change: Vec<f64> = gaps.iter().map(|gap| -gap).collect();
            let Some(step) = smallest_step(&self.rows(&positions), &change, ease, damping) else {
                break;
            };
            // No joint turns by more than about a radian at once.
            let part = size(&step).max(1.0).recip();
            let next = moved(self.layout, &positions, &self.step(&step, part));
            let left = self.distances(&next);
            let after = size(&left);
            if after < error {
                (positions, gaps) = (next, left);
                let slow = after > 0.999 * error;
                error = after;
                damping = (damping * 0.1).max(1e-13);
                if slow && error > 1e-6 && damping <= 1e-12 {
                    break;
                }
            } else {
                damping *= 10.0;
                if damping > 1e6 {
                    break;
                }
            }
        }
        (positions, error)
    }

    /// Closes the loops from a beginning or, if that is a dead end, from others.
    fn search(&self, begin: &[f64], ease: &[f64]) -> Result<Vec<f64>, Vec<f64>> {
        let (first, error) = self.close(begin, ease);
        if error < 10.0 * CLOSED {
            return Ok(first);
        }
        let (mut best, mut least) = (first, error);
        let mut numbers = Sequence::new();
        for attempt in 1..=BEGINNINGS {
            let reach = 0.3 + 2.8 * crate::float(attempt) / crate::float(BEGINNINGS);
            let step: Vec<f64> =
                ease.iter().map(|e| if *e > 0.0 { reach * numbers.next() } else { 0.0 }).collect();
            let begin = moved(self.layout, begin, &self.step(&step, 1.0));
            let (found, error) = self.close(&begin, ease);
            if error < 10.0 * CLOSED {
                return Ok(found);
            }
            if error < least {
                (best, least) = (found, error);
            }
        }
        Err(best)
    }

    /// Conditions that suffice, and how many motions they prevent. A position
    /// in which more of them depend on each other than elsewhere is singular.
    fn needed(&self, positions: &[f64], ease: &[f64]) -> (Vec<usize>, bool) {
        let here = independent(&self.rows(positions), DEPENDENT);
        let mut best = here.clone();
        let mut numbers = Sequence::new();
        for _ in 0..4 {
            let step: Vec<f64> = ease.iter().map(|_| 0.05 * numbers.next()).collect();
            let near = moved(self.layout, positions, &self.step(&step, 1.0));
            let (near, error) = self.close(&near, &vec![1.0; ease.len()]);
            if error < 10.0 * CLOSED {
                let there = independent(&self.rows(&near), DEPENDENT);
                if there.len() > best.len() {
                    best = there;
                }
            }
        }
        let singular = best.len() > here.len();
        best.sort_unstable();
        (best, singular)
    }
}

/// Names the loop that stays open and how far.
fn open(mechanism: &Mechanism, closer: &Closer, positions: &[f64], released: bool) -> Diagnostic {
    let frames = closer.frames(positions);
    let rate = |own: &Loop| {
        let (distance, angle) = own.remaining(&frames, positions);
        (distance / closer.size).max(angle)
    };
    let worst = closer.loops.iter().max_by(|a, b| rate(a).total_cmp(&rate(b)));
    let Some(worst) = worst else {
        return Diagnostic::error("cannot-assemble", "the loops cannot be closed");
    };
    let (distance, angle) = worst.remaining(&frames, positions);
    let angle = angle.to_degrees();
    let turned = if angle > 1e-4 { format!(" and {angle:.3} deg") } else { String::new() };
    let distance = 1e3 * distance;
    let gap = if distance < 0.01 && distance > 0.0 {
        format!("{distance:.1e} mm{turned}")
    } else {
        format!("{distance:.4} mm{turned}")
    };
    let text = format!("the loop of `{}` cannot be closed: a gap of {gap} remains", worst.name);
    let error = Diagnostic::error("cannot-assemble", text).at(&worst.origin, "closes the loop");
    if !released {
        let help = "check the lengths of the bodies and the places of the joints";
        return error.help(if mechanism.beams.is_empty() {
            help.to_owned()
        } else {
            format!("{help}; beams are straight at the start")
        });
    }
    let exact = mechanism.joints.iter().filter(|joint| joint.joint.exact);
    exact
        .fold(error, |error, joint| {
            error.at(&joint.origin, format!("`{}` must start exactly as given", joint.name))
        })
        .help("the loops close if these joints may start elsewhere, without `exact`")
}

/// Why loops cannot be closed, with what prevents it: exact starts or motions
/// that are given.
fn why_open(
    mechanism: &Mechanism,
    closer: &Closer,
    (positions, stay): (&[f64], &[f64]),
    last: &[f64],
) -> Diagnostic {
    let mut free = stay.iter().map(|e| e.max(RELUCTANT)).collect::<Vec<_>>();
    let given = |(own, _): (&Segment, &Drive)| own.velocity;
    let given: Vec<usize> = mechanism.driven(closer.layout).map(given).collect();
    let straight: Vec<usize> = closer
        .layout
        .segments
        .iter()
        .filter(|own| mechanism.joints[own.joint].joint.elastic.is_some())
        .flat_map(Segment::velocities)
        .collect();
    for k in given.iter().chain(&straight) {
        free[*k] = 0.0;
    }
    let released = free != stay && closer.search(positions, &free).is_ok();
    let error = open(mechanism, closer, last, released);
    if released || given.is_empty() {
        return error;
    }
    for k in &given {
        free[*k] = RELUCTANT;
    }
    if closer.search(positions, &free).is_err() {
        return error;
    }
    let error = mechanism.drives.iter().fold(error, |error, drive| {
        let name = &mechanism.joints[drive.joint].name;
        error.at(&drive.origin, format!("`{name}` must start where its motion does"))
    });
    error.help("the loops close if a given motion starts elsewhere")
}

/// How willingly each velocity gives way. `chosen` tells for a joint whether
/// something was asked for, and whether that is exact.
fn ease(layout: &Layout, chosen: impl Fn(usize) -> (bool, bool)) -> Vec<f64> {
    let mut found = vec![1.0; layout.velocities];
    for segment in &layout.segments {
        let value = match chosen(segment.joint) {
            (_, true) => 0.0,
            (true, false) => RELUCTANT,
            (false, false) => 1.0,
        };
        segment.velocities().for_each(|k| found[k] = value);
    }
    found
}

/// Finds positions that close all loops, near those that were asked for.
pub(crate) fn assemble(
    mechanism: &Mechanism,
    layout: &Layout,
    loops: &[Loop],
    size: f64,
) -> Result<Closed, Diagnostic> {
    let (positions, velocities) = wanted(mechanism, layout);
    let mut notes = overruled(mechanism, layout);
    if loops.is_empty() {
        let (needed, redundant) = (Vec::new(), Vec::new());
        let leading = vec![true; velocities.len()];
        return Ok(Closed { positions, velocities, leading, needed, redundant, notes });
    }
    let closer = Closer { layout, loops, size };
    let given = |joint: usize| &mechanism.joints[joint].joint;
    let ease = |layout: &Layout, chosen: &dyn Fn(usize) -> (bool, bool)| {
        let mut found = ease(layout, chosen);
        mechanism.driven(layout).for_each(|(segment, _)| found[segment.velocity] = 0.0);
        found
    };
    // Beams start straight.
    let stay = ease(layout, &|joint| {
        let own = given(joint);
        (own.position.is_some(), own.exact || own.elastic.is_some())
    });
    let positions = match closer.search(&positions, &stay) {
        Ok(found) => found,
        Err(last) => {
            return Err(why_open(mechanism, &closer, (&positions, &stay), &last));
        }
    };
    let (needed, singular) = closer.needed(&positions, &stay);
    let rows = closer.rows(&positions);
    if singular {
        let text =
            format!("`{}` starts in a position where its loops lock or branch", mechanism.name);
        notes.push(
            Diagnostic::warning("singular-start", text)
                .at(&mechanism.origin, "belongs to this mechanism")
                .help("let a joint start a little beside it"),
        );
    }

    let relative: Vec<f64> = velocities
        .iter()
        .enumerate()
        .map(|(k, v)| if closer.is_shift(k) { v / size } else { *v })
        .collect();
    let speeds: Vec<f64> = rows
        .iter()
        .map(|row| -row.iter().zip(&relative).map(|(a, b)| a * b).sum::<f64>())
        .collect();
    let fast = speeds.iter().fold(0.0_f64, |most, x| most.max(x.abs()));
    let mut velocities = velocities;
    if fast > 0.0 {
        let hold = ease(layout, &|joint| (false, given(joint).velocity.is_some()));
        let loose = ease(layout, &|joint| (given(joint).velocity.is_some(), false));
        let mut done = false;
        for (exact, ease) in [(true, hold), (false, loose)] {
            let (step, independent) = smallest_solution(&rows, &speeds, &ease, needed.len());
            if independent == 0 {
                continue;
            }
            let left = rows.iter().zip(&speeds).fold(0.0_f64, |most, (row, speed)| {
                let made: f64 = row.iter().zip(&step).map(|(a, b)| a * b).sum();
                most.max((made - speed).abs())
            });
            if exact && left > 1e-8 * fast {
                continue;
            }
            let step = closer.step(&step, 1.0);
            velocities.iter_mut().zip(&step).for_each(|(v, s)| *v += s);
            if !exact {
                let text = "the velocities at the start do not fit the loops and were changed";
                notes.push(
                    Diagnostic::warning("start-not-met", text)
                        .at(&mechanism.origin, "belongs to this mechanism"),
                );
            }
            done = true;
            break;
        }
        if !done {
            velocities.fill(0.0);
        }
    }

    let frames = closer.frames(&positions);
    let places = loops
        .iter()
        .enumerate()
        .flat_map(|(k, own)| (0..own.conditions(&frames, &positions).len()).map(move |c| (k, c)));
    let (needed, redundant): (Vec<_>, Vec<_>) =
        places.enumerate().partition(|(row, _)| needed.binary_search(row).is_ok());
    // What the search left of numbers that are zero would look like a wish.
    let clean = |list: Vec<f64>| -> Vec<f64> {
        list.into_iter().map(|x| if x.abs() < 1e-11 { 0.0 } else { x }).collect()
    };
    let (positions, velocities) = (clean(positions), clean(velocities));
    let leading = leading(mechanism, layout, &rows, needed.iter().map(|(row, _)| *row));
    if let Some((_, drive)) = mechanism.driven(layout).find(|(own, _)| !leading[own.velocity]) {
        return Err(too_many(mechanism, drive));
    }
    let strip = |list: Vec<(usize, (usize, usize))>| list.into_iter().map(|(_, p)| p).collect();
    let (needed, redundant) = (strip(needed), strip(redundant));
    Ok(Closed { positions, velocities, leading, needed, redundant, notes })
}

/// The loops leave no freedom for a motion that is given.
fn too_many(mechanism: &Mechanism, drive: &Drive) -> Diagnostic {
    let name = &mechanism.joints[drive.joint].name;
    let text = format!("the loops do not let `{name}` follow a motion of its own");
    Diagnostic::error("over-driven", text)
        .at(&drive.origin, "is given here")
        .help("give fewer motions, or open a loop")
}

/// Which velocities can be chosen while the others follow from the loops. Those
/// with a port or a wish for the start come first.
fn leading(
    mechanism: &Mechanism,
    layout: &Layout,
    rows: &[Vec<f64>],
    needed: impl Iterator<Item = usize>,
) -> Vec<bool> {
    let needed: Vec<usize> = needed.collect();
    let mut columns = vec![Vec::new(); layout.velocities];
    let moved: Vec<usize> = mechanism.driven(layout).map(|(own, _)| own.velocity).collect();
    for segment in &layout.segments {
        let own = &mechanism.joints[segment.joint].joint;
        let asked = own.position.is_some() || own.velocity.is_some() || own.elastic.is_some();
        let is_driven = |port: &Port| matches!(port.kind, PortKind::Joint { joint, .. } if joint == segment.joint);
        let driven = mechanism.ports.iter().any(is_driven);
        let weight = if asked { 0.01 } else { 1.0 } * if driven { 1e-3 } else { 1.0 };
        for k in segment.velocities() {
            let weight = if moved.contains(&k) { 1e-6 } else { weight };
            columns[k] = needed.iter().map(|row| weight * rows[*row][k]).collect();
        }
    }
    let following = independent(&columns, 1e-10);
    (0..layout.velocities).map(|k| !following.contains(&k)).collect()
}

/// Warnings for joints that were asked to start where their given motion does
/// not. Among several motions, zero may only mean that nothing was said.
fn overruled(mechanism: &Mechanism, layout: &Layout) -> Vec<Diagnostic> {
    let (asked, _) = asked(mechanism, layout);
    let mut notes = Vec::new();
    for (segment, drive) in mechanism.driven(layout) {
        let own = &mechanism.joints[drive.joint];
        let (Some(list), Some([place, _])) = (&own.joint.position, drive.start) else { continue };
        let start = asked[segment.position];
        let said = list.len() == 1 || start != 0.0;
        if said && (start - place).abs() > 1e-6 * (1.0 + place.abs()) {
            let unit = if segment.motion.shifts() { "m" } else { "rad" };
            let text = format!(
                "`{}` starts where its given motion does, at {place} {unit}, and not at {start} {unit}",
                own.name
            );
            notes.push(
                Diagnostic::warning("start-not-met", text)
                    .at(&drive.origin, "is the motion")
                    .help("leave out the start, or let the motion begin there"),
            );
        }
    }
    notes
}

/// Positions and velocities at the start: those of given motions, and otherwise
/// as they were asked for, or zero.
pub(crate) fn wanted(mechanism: &Mechanism, layout: &Layout) -> (Vec<f64>, Vec<f64>) {
    let (mut positions, mut velocities) = asked(mechanism, layout);
    for (segment, drive) in mechanism.driven(layout) {
        if let Some([place, speed]) = drive.start {
            (positions[segment.position], velocities[segment.velocity]) = (place, speed);
        }
    }
    (positions, velocities)
}

/// Positions and velocities as they were asked for, or zero.
fn asked(mechanism: &Mechanism, layout: &Layout) -> (Vec<f64>, Vec<f64>) {
    let mut positions = vec![0.0; layout.positions];
    let mut velocities = vec![0.0; layout.velocities];
    for (joint, segments) in mechanism.joints.iter().zip(&layout.joints) {
        let own = &joint.joint;
        let (mut p, mut v) = (own.position.iter().flatten(), own.velocity.iter().flatten());
        for segment in &layout.segments[segments.clone()] {
            for k in segment.positions() {
                let resting = segment.motion == Motion::Ball && k == segment.position;
                positions[k] = p.next().copied().unwrap_or(f64::from(u8::from(resting)));
            }
            segment.velocities().for_each(|k| velocities[k] = v.next().copied().unwrap_or(0.0));
            if segment.motion == Motion::Ball {
                let first = segment.position;
                let own = std::array::from_fn(|k| positions[first + k]);
                positions[first..first + 4].copy_from_slice(&normalised(own));
            }
        }
    }
    (positions, velocities)
}
