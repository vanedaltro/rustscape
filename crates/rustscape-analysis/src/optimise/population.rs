//! The search without derivatives.
//!
//! A population of designs changes in rounds. Each design competes with one that
//! is mixed from others by their differences (differential evolution; Storn and
//! Price 1997), and the better one stays. Of two designs, one that keeps all
//! limits is better, then the one with the smaller violation, then the one with
//! the better goal (Deb 2000).
//!
//! All designs of a round are chosen before any of them is computed, and random
//! numbers belong to a design and not to a thread, so the result is the same for
//! every number of threads.

use std::collections::{BTreeMap, BTreeSet};

use super::search::{Axis, Plan, Record, Score};
use crate::random::Draws;

/// The best of a population.
pub(crate) struct Evolved {
    pub place: Vec<f64>,
    pub score: Score,
    /// Whether it ended because nothing became better any more.
    pub settled: bool,
}

/// Designs that were computed, by their places.
#[derive(Default)]
pub(crate) struct Archive {
    pub records: Vec<Record>,
    known: BTreeMap<Vec<u64>, Score>,
    /// How many designs were asked for that had to be computed.
    pub trials: usize,
}

fn key(place: &[f64]) -> Vec<u64> {
    place.iter().map(|value| value.to_bits()).collect()
}

impl Archive {
    /// The scores of designs, of which only new ones are computed. Returns
    /// nothing if the search was stopped.
    pub fn compute(&mut self, plan: &Plan, places: &[Vec<f64>]) -> Option<Vec<Score>> {
        let mut new: Vec<&Vec<f64>> = Vec::new();
        let mut keys = BTreeSet::new();
        for place in places {
            let own = key(place);
            if !self.known.contains_key(&own) && keys.insert(own) {
                new.push(place);
            }
        }
        self.trials += new.len();
        for (place, record) in new.iter().zip(plan.compute_all(&new)) {
            let score = record.as_ref().map_or(Score::FAILED, |record| record.score);
            self.known.insert(key(place), score);
            self.records.extend(record);
        }
        if plan.sweep.stop.is_stopped() {
            return None;
        }
        Some(places.iter().map(|place| self.known[&key(place)]).collect())
    }

    /// The best of all designs, of which the first one counts.
    pub fn best(&self) -> Option<&Record> {
        let mut best: Option<&Record> = None;
        for record in &self.records {
            if best.is_none_or(|best| record.score.is_better(&best.score)) {
                best = Some(record);
            }
        }
        best
    }
}

/// A random design.
pub(crate) fn scatter(axes: &[Axis], draws: &mut Draws) -> Vec<f64> {
    axes.iter().map(|axis| pick(*axis, draws)).collect()
}

fn pick(axis: Axis, draws: &mut Draws) -> f64 {
    let number = draws.number();
    match axis {
        Axis::Range => number,
        Axis::Steps(count) | Axis::Kinds(count) => (number * as_float(count)).floor(),
    }
}

pub(crate) fn as_float(value: usize) -> f64 {
    u32::try_from(value).map_or(f64::INFINITY, f64::from)
}

/// One of the numbers below `count`.
#[allow(clippy::cast_possible_truncation)] // It is below `count`.
fn below(count: usize, draws: &mut Draws) -> usize {
    (draws.bits() % count.max(1) as u64) as usize
}

/// Numbers of members that differ from each other and from `own`.
fn others(size: usize, own: usize, draws: &mut Draws) -> [usize; 3] {
    let mut found = [own; 3];
    for k in 0..3 {
        loop {
            let next = below(size, draws);
            if next != own && !found[..k].contains(&next) {
                found[k] = next;
                break;
            }
        }
    }
    found
}

/// A design that is mixed from others.
fn mix(
    axes: &[Axis],
    members: &[Vec<f64>],
    own: usize,
    best: usize,
    draws: &mut Draws,
) -> Vec<f64> {
    let [a, b, c] = others(members.len(), own, draws);
    let factor = 0.5 + 0.5 * draws.number();
    // Half of them go towards the best design, which is quick, and the others
    // go anywhere, which finds other places.
    let hurries = draws.number() < 0.5;
    let sure = below(axes.len(), draws);
    let mut place = members[own].clone();
    for (k, axis) in axes.iter().enumerate() {
        let (part, choice) = (draws.number(), draws.number());
        if k != sure && part > 0.9 {
            continue;
        }
        let at = |member: usize| members[member][k];
        let wished = if hurries {
            at(own) + factor * (at(best) - at(own)) + factor * (at(a) - at(b))
        } else {
            at(a) + factor * (at(b) - at(c))
        };
        place[k] = match axis {
            // What leaves the range lands between the old place and the end.
            Axis::Range if wished < 0.0 => 0.5 * at(own),
            Axis::Range if wished > 1.0 => f64::midpoint(at(own), 1.0),
            Axis::Range => wished,
            Axis::Steps(count) => {
                let last = as_float(count - 1);
                let near = if choice < 0.05 { -1.0 } else { f64::from(choice > 0.95) };
                // Zero must not get a sign, which would make it another place.
                (wished.round() + near).clamp(0.0, last) + 0.0
            }
            // Parts have no order, so differences mean nothing.
            Axis::Kinds(count) if choice < 0.1 => as_float(below(*count, draws)),
            Axis::Kinds(_) => at(if hurries { best } else { a }),
        };
    }
    place
}

/// Lets a population look for the best design. `number` tells populations apart,
/// and `seeds` are designs that belong to it from the begin.
pub(crate) fn evolve(
    plan: &Plan,
    number: u64,
    seeds: &[Vec<f64>],
    trials: usize,
    archive: &mut Archive,
) -> Option<Evolved> {
    let axes = &plan.axes;
    let size = (10 * axes.len()).clamp(20, 80);
    let first = archive.trials;
    // Other random numbers than those of the starts.
    let stream = |round: usize, member: usize| {
        Draws::new(plan.seed ^ 0x9e37, (number << 40) + (round * size + member) as u64)
    };
    let mut members: Vec<Vec<f64>> = seeds.iter().take(size / 2).cloned().collect();
    for k in members.len()..size {
        members.push(scatter(axes, &mut stream(0, k)));
    }
    let mut scores = archive.compute(plan, &members)?;
    let leader = |scores: &[Score]| {
        (1..scores.len())
            .fold(0, |best, k| if scores[k].is_better(&scores[best]) { k } else { best })
    };
    let mut best = leader(&scores);
    let patience = 20 + 10 * axes.len();
    let (mut calm, mut settled) = (0, false);
    for round in 1.. {
        if archive.trials - first >= trials || round >= 1_000_000 {
            break;
        }
        let new: Vec<Vec<f64>> =
            (0..size).map(|k| mix(axes, &members, k, best, &mut stream(round, k))).collect();
        let found = archive.compute(plan, &new)?;
        let before = scores[best];
        for (k, (place, score)) in new.into_iter().zip(found).enumerate() {
            if !scores[k].is_better(&score) {
                (members[k], scores[k]) = (place, score);
            }
        }
        best = leader(&scores);
        calm = if scores[best].is_clearly_better(&before) { 0 } else { calm + 1 };
        let same = |k: usize| {
            let near = if axes[k] == Axis::Range { plan.rules.tolerance } else { 0.0 };
            members.iter().all(|own| (own[k] - members[best][k]).abs() <= near)
        };
        if calm >= patience || (0..axes.len()).all(same) {
            settled = true;
            break;
        }
    }
    Some(Evolved { place: members[best].clone(), score: scores[best], settled })
}

/// Designs that differ from one in one place, or in two places by one step. Only
/// what has no continuous range changes.
pub(crate) fn neighbours(axes: &[Axis], place: &[f64], pairs: bool) -> Vec<Vec<f64>> {
    let steps = |k: usize| -> Vec<f64> {
        match axes[k] {
            Axis::Range => Vec::new(),
            Axis::Steps(count) => [place[k] - 1.0, place[k] + 1.0]
                .into_iter()
                .filter(|own| *own >= 0.0 && *own < as_float(count))
                .collect(),
            Axis::Kinds(count) => (0..count).map(as_float).filter(|own| *own != place[k]).collect(),
        }
    };
    let changed = |list: &[(usize, f64)]| {
        let mut other = place.to_vec();
        for (k, value) in list {
            other[*k] = *value;
        }
        other
    };
    let mut found = Vec::new();
    for a in 0..axes.len() {
        found.extend(steps(a).into_iter().map(|own| changed(&[(a, own)])));
    }
    let ordered = |k: &usize| matches!(axes[*k], Axis::Steps(_));
    for a in (0..axes.len()).filter(ordered).filter(|_| pairs) {
        for b in (a + 1..axes.len()).filter(ordered) {
            for first in steps(a) {
                found.extend(steps(b).into_iter().map(|own| changed(&[(a, first), (b, own)])));
            }
        }
    }
    found
}
