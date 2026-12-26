//! The account of one component, step by step.

use std::sync::Arc;

use rustscape_ir::Origin;
use rustscape_solve::Sample;

use super::claim::{Board, Boards, Claim, Memory, Weights};
use super::leap::{Leap, corrections};
use super::offset::{self, Pulsations, Waves};
use super::ports::{Crossing, Extras, Flow, Moment, Swing};
use super::report::EnergyAccount;
use super::split::{Direct, Room, Split};

/// What is added up for each component, by position.
#[derive(Debug, Clone, Copy)]
pub(super) enum Slot {
    /// Energy received through the ports.
    Absorbed,
    /// Size of all energy that passed the ports in either direction.
    Exchanged,
    /// Increase of the stored energy.
    Stored,
    /// Energy lost in steps with a loss.
    Lost,
    /// Energy that came from nowhere in steps with a gain.
    Gained,
    /// The least energy received up to any moment.
    Lowest,
    /// Moments at which the split was not possible.
    Unknown,
    /// Difference to the loss that was declared, step by step.
    Mismatch,
    /// Size of all changes of the declared store and all declared losses.
    Varied,
    /// Largest size of the declared store. Not a sum.
    Level,
    /// The declared store at the end of the last step. Not a sum.
    Held,
    /// Whether there was a last step.
    Begun,
    /// Energy received as heat, which is a part of what was absorbed.
    Heat,
    /// How far the energies of steps of a fixed length can be wrong.
    Rough,
}

/// Number of slots. The last ones have what the oscillations of the power, of
/// the stored energy and of the heat had added at the end of the last step, and
/// whether there was one. Behind them come two for each [`Swing`]: the flow and
/// the across variable at the end of the last step.
pub(super) const SLOTS: usize = 14 + offset::ENDS;

/// A component with ports.
#[derive(Clone)]
pub(super) struct Part {
    pub path: String,
    pub origin: Origin,
    pub flows: Vec<Flow>,
    pub crossings: Vec<Crossing>,
    pub swings: Vec<Swing>,
    pub split: Arc<Split>,
    /// In radians per second, if the model has amplitudes.
    pub speed: f64,
    pub stored: Option<Claim>,
    pub lost: Option<Claim>,
    /// Where the model says what it stores and loses.
    pub stated: Option<Origin>,
    /// Whether it stands for a reference, which takes and gives any energy.
    pub reference: bool,
}

/// Memory that every step uses again.
#[derive(Default)]
pub(super) struct Workspace {
    weights: Weights,
    /// The values at each sample with those of [`Extras`].
    values: Vec<Vec<f64>>,
    memory: Memory,
    /// What the parts say themselves, at each sample.
    stored: Vec<Vec<f64>>,
    lost: Vec<Vec<f64>>,
    room: Room,
    /// One for each part.
    direct: Vec<Direct>,
    /// What each part takes up that jumps between two steps, and within the step.
    leaps: [Vec<Leap>; 2],
    changes: Vec<f64>,
    missed: Missed,
}

/// The memory that a part gets for one step.
struct Tools<'a> {
    room: &'a mut Room,
    direct: &'a mut Direct,
}

/// The samples of one step, and how to find rates from them.
struct Step<'a> {
    samples: &'a [Sample<'a>],
    extras: &'a Extras,
    weights: &'a Weights,
    /// What the parts say themselves, at each sample: the energy they store, not
    /// between the ends unless it oscillates, and the power they lose, not at the
    /// ends nor if something jumps.
    stored: &'a [Vec<f64>],
    lost: &'a [Vec<f64>],
    /// Whether something happens at once.
    jump: bool,
    /// What the solver missed, if it did not choose the length of the step for it.
    missed: Option<&'a Missed>,
}

/// What states missed in a step: a solver meets the equations at the ends of a step
/// only, so that a state does not change by the integral of its rate.
#[derive(Default)]
struct Missed {
    /// The values at the start with what was missed, and those at the end without.
    ends: [Vec<f64>; 2],
    /// What the parts would then store.
    stored: Vec<Vec<f64>>,
}

impl Missed {
    fn find(&mut self, samples: &[Sample], extras: &Extras) {
        let [first, .., last] = samples else { return };
        let [start, end] = &mut self.ends;
        for (list, sample) in [(&mut *start, first), (&mut *end, last)] {
            list.clear();
            list.extend_from_slice(sample.values);
        }
        for (state, rate) in &extras.states {
            let passed: f64 = samples.iter().map(|own| own.weight * own.values[*rate]).sum();
            let missed = last.values[*state] - first.values[*state] - passed;
            start[*state] += missed;
            end[*state] -= missed;
        }
    }

    /// The samples with other ends.
    fn samples<'a>(&'a self, samples: &[Sample<'a>]) -> Vec<Sample<'a>> {
        let mut samples = samples.to_vec();
        if let [first, .., last] = &mut samples[..] {
            (first.values, last.values) = (&self.ends[0], &self.ends[1]);
        }
        samples
    }

    fn evaluate(
        &mut self,
        (samples, weights): (&[Sample], &Weights),
        board: &Board,
        memory: &mut Memory,
    ) {
        let mut stored = std::mem::take(&mut self.stored);
        let (moved, end) = (self.samples(samples), samples.len().saturating_sub(1));
        board.evaluate((&moved, weights), |k| k == 0 || k == end, memory, &mut stored);
        self.stored = stored;
    }
}

/// Hands one step to all parts.
pub(super) fn add_step(
    (parts, networks): (&[Part], &[usize]),
    (extras, boards): (&Extras, &Boards),
    (samples, fixed): (&[Sample], bool),
    totals: &mut [f64],
    workspace: &mut Workspace,
) {
    let Workspace { weights, values, memory, stored, lost, room, direct, leaps, changes, missed } =
        workspace;
    direct.resize_with(parts.len(), Direct::default);
    let jump = matches!(samples, [first, .., last] if first.time >= last.time);
    if !extras.rates.is_empty() || boards.stored.has_rates() || boards.lost.has_rates() {
        weights.set(samples);
    }
    let more = extras.direct || !extras.rates.is_empty();
    let extended: Vec<Sample>;
    let samples = if more {
        values.resize_with(samples.len().max(values.len()), Vec::new);
        for (position, list) in values.iter_mut().enumerate().take(samples.len()) {
            extend(list, extras, (samples, weights), position, jump);
        }
        let pairs = samples.iter().zip(&*values);
        extended = pairs.map(|(own, values)| Sample { values, ..*own }).collect();
        &extended[..]
    } else {
        samples
    };
    let end = samples.len().saturating_sub(1);
    boards.stored.evaluate((samples, weights), |k| k == 0 || k == end, memory, stored);
    // A declared power says nothing about a sudden loss.
    boards.lost.evaluate((samples, weights), |k| !jump && samples[k].weight > 0.0, memory, lost);
    let missed = (fixed && !jump).then(|| {
        missed.find(samples, extras);
        missed.evaluate((samples, weights), &boards.stored, memory);
        &*missed
    });
    let step = Step { samples, extras, weights, stored, lost, jump, missed };
    leaps.iter_mut().for_each(Vec::clear);
    let mut rest = &mut *totals;
    for (part, direct) in parts.iter().zip(direct) {
        let Some((own, more)) = rest.split_at_mut_checked(part.slots()) else { return };
        let found = part.add(&step, own, &mut Tools { room, direct });
        leaps.iter_mut().zip(found).for_each(|(list, own)| list.push(own));
        rest = more;
    }
    for list in leaps {
        if list.iter().any(|own| own.closed && own.excess != 0.0) {
            corrections(list, networks, changes);
            correct(parts, (list, changes), totals);
        }
    }
    let mut rest = totals;
    for part in parts {
        let Some((own, more)) = rest.split_at_mut_checked(part.slots()) else { return };
        own[Slot::Lowest as usize] = own[Slot::Lowest as usize].min(own[Slot::Absorbed as usize]);
        rest = more;
    }
}

/// Adds what parts took up more than with the mean of both sides of a jump.
fn correct(parts: &[Part], (leaps, changes): (&[Leap], &[f64]), mut totals: &mut [f64]) {
    for ((part, leap), change) in parts.iter().zip(leaps).zip(changes) {
        let Some((own, rest)) = totals.split_at_mut_checked(part.slots()) else { return };
        totals = rest;
        let Some(own) = own.first_chunk_mut::<SLOTS>() else { return };
        if *change != 0.0 {
            own[Slot::Absorbed as usize] += change;
            own[Slot::Exchanged as usize] += (leap.energy + change).abs() - leap.energy.abs();
            let (before, after) = (leap.rest, leap.rest + change);
            own[Slot::Lost as usize] += after.max(0.0) - before.max(0.0);
            own[Slot::Gained as usize] += (-after).max(0.0) - (-before).max(0.0);
        }
    }
}

/// Lists the symbols at one sample, then the number one and the rates.
fn extend(
    list: &mut Vec<f64>,
    extras: &Extras,
    (samples, weights): (&[Sample], &Weights),
    position: usize,
    jump: bool,
) {
    let sample = &samples[position];
    list.clear();
    list.extend_from_slice(sample.values);
    list.push(1.0);
    let ends = (samples[0].values, samples[samples.len() - 1].values);
    list.extend(extras.rates.iter().map(|rate| {
        let own = rate.symbol;
        let change = if !jump {
            weights.rate(position, |k| samples[k].values[own])
        } else if sample.weight > 0.0 {
            (ends.1[own] - ends.0[own]) / sample.weight
        } else {
            0.0
        };
        rate.turned.map_or(change, |(other, by)| change + by * sample.values[other])
    }));
}

impl Moment {
    fn value(&self, values: &[f64], speed: f64, time: f64) -> f64 {
        let steady = self.steady.map_or(0.0, |k| values[k]);
        let wave = self.wave.map(|own| own.map(|k| values[k]));
        steady + wave.map_or(0.0, |pair| offset::present(pair, 1, speed, time))
    }
}

/// What enters during one step.
#[derive(Default)]
struct Sums {
    absorbed: f64,
    exchanged: f64,
    heat: f64,
    stored: f64,
    /// By declaration.
    lost: f64,
    varied: f64,
    pulsations: Pulsations,
}

impl Part {
    /// A component of which nothing else is known.
    pub fn new(path: String, origin: Origin, flows: Vec<Flow>, speed: f64) -> Self {
        Self {
            path,
            origin,
            flows,
            crossings: Vec::new(),
            swings: Vec::new(),
            split: Arc::new(Split::Memoryless),
            speed,
            stored: None,
            lost: None,
            stated: None,
            reference: false,
        }
    }

    /// How many totals it needs.
    pub fn slots(&self) -> usize {
        SLOTS + 2 * self.swings.len()
    }

    /// Whether it can give away energy that it holds at the start, because this
    /// has no natural zero, such as that of heat or of a fluid.
    pub fn is_full_at_start(&self, extras: &Extras) -> bool {
        self.flows.iter().any(|flow| flow.across == extras.one())
            && !matches!(&*self.split, Split::Memoryless)
    }

    /// Adds up what happens at the samples between the ends of a step.
    fn integrate(
        &self,
        step: &Step,
        unknown: &mut f64,
        swings: Option<&[Waves]>,
        Tools { room, direct }: &mut Tools,
    ) -> Sums {
        let mut sums = Sums::default();
        let samples = step.samples;
        let turning = self.speed != 0.0;
        let inner = samples.iter().enumerate().filter(|(_, sample)| sample.weight > 0.0);
        for (position, (place, sample)) in inner.enumerate() {
            let weight = sample.weight;
            let (mut power, mut size, mut heat) = (0.0, 0.0, 0.0);
            for flow in &self.flows {
                let own = flow.power(sample.values);
                power += own;
                size += own.abs();
                heat += if flow.heat { own } else { 0.0 };
            }
            sums.absorbed += weight * power;
            sums.exchanged += weight * size;
            sums.heat += weight * heat;
            let waves = |only_heat: bool| {
                let chosen = |heat: bool| heat || !only_heat;
                let own = || offset::waves(&self.flows, &self.crossings, sample.values, chosen);
                if turning { own() } else { Waves::default() }
            };
            let (all, hot) = (waves(false), waves(true));
            if let Some(lost) = self.lost.as_ref().filter(|_| !step.jump) {
                let power = weight * lost.evaluate(sample, &step.lost[place]);
                sums.lost += power;
                sums.varied += power.abs();
            }
            let mut kept = Waves::default();
            if let Some(swings) = swings.filter(|_| !step.jump) {
                let rate = [0, 1].map(|harmonic| {
                    [0, 1].map(|part| step.weights.rate(place, |k| swings[k][harmonic][part]))
                });
                kept = offset::power(swings[place], rate, self.speed);
            }
            match &*self.split {
                // One moment without an answer leaves the whole run without one,
                // so there is no need to ask again.
                _ if self.stored.is_some() || *unknown > 0.0 => {}
                Split::Memoryless => {}
                // What keeps its state in a jump, such as a stop that is hit,
                // stores nothing then.
                Split::Reversible(reversal) if step.jump && !reversal.moved(samples) => {}
                // Once in each step is often enough for the costly check.
                Split::Reversible(reversal) => {
                    let check = position == 0 && !step.jump;
                    match reversal.stored(sample, (power, all), check, (room, direct)) {
                        Some((power, waves)) => {
                            sums.stored += weight * power;
                            kept = waves;
                        }
                        None => *unknown += 1.0,
                    }
                }
                Split::Unknown => *unknown += 1.0,
            }
            if turning {
                sums.pulsations.add(sample, [all, kept, hot]);
            }
        }
        sums
    }

    /// Whether all it takes up when something jumps is what it says about its store.
    fn is_closed(&self, step: &Step) -> bool {
        let Some(lost) = self.lost.as_ref().filter(|_| self.stored.is_some()) else { return false };
        // A flow beside those that count by their rate can bring in more than the
        // values tell, unless the solver knows its impulse.
        let rates = || self.flows.iter().all(|own| step.extras.rate_at(own.through).is_some());
        lost.is_steady() && rates() || step.jump && lost.is_zero()
    }

    /// Adds one step to the totals of this component. Returns what it took up that
    /// jumped since the last step and within this one.
    fn add(&self, step: &Step, totals: &mut [f64], tools: &mut Tools) -> [Leap; 2] {
        let mut leaps = [Leap::default(); 2];
        let Some((totals, held)) = totals.split_first_chunk_mut::<SLOTS>() else { return leaps };
        let samples = step.samples;
        // What oscillates of a stated store, at each sample.
        let swings = self.stored.as_ref().filter(|_| self.speed != 0.0);
        let swings = swings.and_then(|own| own.waves(&step.stored[..samples.len()]));
        let unknown = &mut totals[Slot::Unknown as usize];
        let mut sums = self.integrate(step, unknown, swings.as_deref(), tools);
        // Between two steps, a signal or a discrete variable can change a flow or
        // a store without any motion of the states.
        let begun = totals[Slot::Begun as usize] > 0.0;
        let (mut sudden, mut size) = self.sudden(samples, held);
        if !begun {
            (sudden, size) = (0.0, 0.0);
        }
        let closed = (size != 0.0 || !self.swings.is_empty() || step.jump) && self.is_closed(step);
        leaps[0] = Leap { energy: sudden, rest: sudden, excess: 0.0, size, closed };
        let mut rounding = 0.0;
        if let (Some(store), [_, .., _]) = (&self.stored, samples) {
            let at = |k: usize| store.evaluate(&samples[k], &step.stored[k]);
            let (before, after) = (at(0), at(samples.len() - 1));
            sums.stored = after - before;
            // What oscillates counts here only if it jumps.
            let swing = |k: usize| {
                let own = swings.as_ref().map_or_else(Default::default, |own| own[k]);
                offset::now(own, self.speed, samples[k].time)
            };
            let swing = (swing(0), swing(samples.len() - 1));
            sums.varied += sums.stored.abs();
            let level = &mut totals[Slot::Level as usize];
            *level = level.max(before.abs()).max(after.abs());
            rounding = 4.0 * f64::EPSILON * (before.abs() + after.abs());
            if begun {
                let change = before + swing.0 - totals[Slot::Held as usize];
                totals[Slot::Stored as usize] += change;
                leaps[0].rest = sudden - change;
                leaps[0].excess = sudden - change;
            }
            totals[Slot::Held as usize] = after + swing.1;
        }
        settle(totals, leaps[0].rest);
        totals[Slot::Begun as usize] = 1.0;
        totals[Slot::Absorbed as usize] += sudden;
        totals[Slot::Exchanged as usize] += sudden.abs();
        let torn = self.torn(step);
        sums.absorbed += torn.map_or(0.0, |own| own.0);
        // The means must agree by themselves, whatever an offset adds to them.
        // Heat that leaves through a port is a part of what is lost.
        let excess = (sums.absorbed - sums.heat) - (sums.stored + sums.lost);
        let missing = excess.abs();
        let ends = totals.split_last_chunk_mut().expect("there are more slots").1;
        let [more, kept, hot] = sums.pulsations.offsets(samples, self.speed, ends);
        sums.absorbed += more;
        sums.stored += kept;
        sums.heat += hot;
        if step.jump
            && let Some(own) = &swings
        {
            let at = |k: usize| offset::now(own[k], self.speed, samples[k].time);
            sums.stored += at(samples.len() - 1) - at(0);
        }
        totals[Slot::Absorbed as usize] += sums.absorbed;
        totals[Slot::Exchanged as usize] += sums.exchanged;
        totals[Slot::Heat as usize] += sums.heat;
        totals[Slot::Stored as usize] += sums.stored;
        let rest = sums.absorbed - sums.stored;
        settle(totals, rest);
        let size = torn.map(|own| own.1).or_else(|| self.jumped(step));
        if let Some(size) = size {
            leaps[1] = Leap { energy: sums.absorbed, rest, excess, size, closed };
        }
        // Rates in a statement are as wrong as those of the flows.
        if self.lost.is_some() && !step.jump && torn.is_none() {
            // Not a number must stay one.
            totals[Slot::Mismatch as usize] += if missing <= rounding { 0.0 } else { missing };
            totals[Slot::Varied as usize] += sums.varied;
            if let Some(missed) = step.missed {
                let rough = self.roughness(step) + self.missed(step, missed);
                totals[Slot::Rough as usize] += rough;
            }
        }
        leaps
    }

    /// What the samples miss of the energy that rates bring in, if a signal jumps
    /// within the step. Events are found a little late, so the last values of a
    /// step can be those behind the jump. The time between them is so short that
    /// a power hardly counts, but a rate becomes as large as this time is short.
    ///
    /// The mean between neighbours times the change of the flow is rough, but
    /// right for a jump. In a step without one, which gives `None`, both agree far
    /// better than here. The second value is the sum of the products of both changes.
    fn torn(&self, step: &Step) -> Option<(f64, f64)> {
        let mut sum: Option<(f64, f64)> = None;
        for flow in self.flows.iter().filter(|_| !step.jump) {
            let Some(rate) = step.extras.rate_at(flow.through) else { continue };
            let values = |k: usize| {
                let values = step.samples[k].values;
                (values[rate.symbol], values[flow.across])
            };
            let (mut rough, mut size, mut fine, mut both) = (0.0, 0.0, 0.0, 0.0);
            for (k, sample) in step.samples.iter().enumerate() {
                let now = values(k);
                if k > 0 {
                    let before = values(k - 1);
                    let part = (now.0 - before.0) * f64::midpoint(now.1, before.1);
                    rough += part;
                    size += part.abs();
                    both += (now.0 - before.0) * (now.1 - before.1);
                }
                if sample.weight > 0.0 {
                    fine += sample.weight * now.1 * step.weights.rate(k, |other| values(other).0);
                }
            }
            if (rough - fine).abs() > 0.1 * size {
                let sum = sum.get_or_insert_default();
                sum.0 += flow.sign() * (rough - fine);
                sum.1 += flow.sign() * both;
            }
        }
        sum
    }

    /// How much less or more would be stored if the states changed by the integrals of
    /// their rates, seen from both ends. Such states never occurred, so the store may
    /// not be defined there, like a root of something negative. Then the other end tells
    /// it alone, and if none does, anything is possible.
    fn missed(&self, step: &Step, missed: &Missed) -> f64 {
        let Some(store) = &self.stored else { return 0.0 };
        let moved = missed.samples(step.samples);
        let change = |k: usize| {
            let own = store.evaluate(&step.samples[k], &step.stored[k]);
            (store.evaluate(&moved[k], &missed.stored[k]) - own).abs()
        };
        let (start, end) = (change(0), change(step.samples.len() - 1));
        match (start.is_finite(), end.is_finite()) {
            (true, true) => start + end,
            (true, false) => 2.0 * start,
            (false, true) => 2.0 * end,
            (false, false) => f64::INFINITY,
        }
    }

    /// How far the energy of a step can be wrong if its length was not chosen for its
    /// error: the length times how much the powers change within it.
    ///
    /// A solver meets the equations at the ends of a step only, and an implicit step
    /// of the first order uses the values at one end for all of it. Between the ends,
    /// a flow and what drives it follow curves of their own. What they give together
    /// is known no better than between the least and the most that they can.
    fn roughness(&self, step: &Step) -> f64 {
        let [first, .., last] = step.samples else { return 0.0 };
        // The largest size of a value, and how much it changes.
        let range = |value: &dyn Fn(usize) -> f64, places: std::ops::Range<usize>| {
            let values = places.map(value);
            let start = (f64::INFINITY, f64::NEG_INFINITY);
            let (low, high) = values.fold(start, |own, x| (own.0.min(x), own.1.max(x)));
            (low.abs().max(high.abs()), high - low)
        };
        let count = step.samples.len();
        let mut sum = 0.0;
        for (place, flow) in self.flows.iter().enumerate() {
            let same = |other: &&Flow| other.through == flow.through;
            // What enters at one port and leaves at another counts once.
            if self.flows[..place].iter().any(|other| same(&other)) {
                continue;
            }
            let through = |k: usize| step.samples[k].values[flow.through];
            let across = |k: usize| -> f64 {
                let all = self.flows.iter().filter(same);
                all.map(|own| own.sign() * step.samples[k].values[own.across]).sum()
            };
            let (through, across) = (range(&through, 0..count), range(&across, 0..count));
            sum += through.0 * across.1 + across.0 * through.1;
        }
        if let Some(lost) = &self.lost {
            let power = |k: usize| lost.evaluate(&step.samples[k], &step.lost[k]);
            sum += range(&power, 1..count - 1).1;
        }
        sum * (last.time - first.time)
    }

    /// The products of both changes in a step in which something jumps. Those of
    /// amplitudes do not tell what jumps at the moment.
    fn jumped(&self, step: &Step) -> Option<f64> {
        let [first, middle, last] = step.samples else { return None };
        let size = |flow: &Flow| {
            let change = |k: usize| last.values[k] - first.values[k];
            let own = middle.values[flow.through] * change(flow.across)
                + middle.values[flow.across] * change(flow.through);
            flow.sign() * middle.weight * own
        };
        (step.jump && self.speed == 0.0).then(|| self.flows.iter().map(size).sum())
    }

    /// The energy that enters because flows jumped since the last step, and the
    /// products of both changes. Then notes the present values.
    fn sudden(&self, samples: &[Sample], held: &mut [f64]) -> (f64, f64) {
        let [first, .., last] = samples else { return (0.0, 0.0) };
        let mut sum = (0.0, 0.0);
        for (swing, held) in self.swings.iter().zip(held.as_chunks_mut::<2>().0) {
            let at = |sample: &Sample| {
                [swing.through, swing.across]
                    .map(|own| own.value(sample.values, self.speed, sample.time))
            };
            let now = at(first);
            let change = if swing.outward { held[0] - now[0] } else { now[0] - held[0] };
            sum.0 += change * f64::midpoint(now[1], held[1]);
            sum.1 += change * (now[1] - held[1]);
            *held = at(last);
        }
        sum
    }

    pub fn account(&self, model: &str, totals: &[f64]) -> EnergyAccount {
        let total = |slot: Slot| totals[slot as usize];
        let absorbed = total(Slot::Absorbed);
        let resolved = total(Slot::Unknown) == 0.0;
        let (stored, rest) = if resolved {
            (total(Slot::Stored), absorbed - total(Slot::Stored))
        } else {
            (0.0, 0.0)
        };
        EnergyAccount {
            component: if self.path.is_empty() { model } else { &self.path }.to_owned(),
            absorbed,
            supplied: (-rest).max(0.0),
            stored,
            dissipated: rest.max(0.0),
            unresolved: if resolved { 0.0 } else { absorbed },
            exchanged: total(Slot::Exchanged),
            lost: if resolved { total(Slot::Lost) } else { 0.0 },
            gained: if resolved { total(Slot::Gained) } else { 0.0 },
            lowest: total(Slot::Lowest),
            mismatch: (resolved && self.lost.is_some()).then(|| total(Slot::Mismatch)),
            resolved,
            // Not minus zero.
            heat: 0.0 - total(Slot::Heat),
            thermal: self.flows.iter().any(|own| own.heat)
                || self.crossings.iter().any(|own| own.heat),
        }
    }
}

/// Counts what is not stored as a loss or a gain.
fn settle(totals: &mut [f64; SLOTS], rest: f64) {
    totals[Slot::Lost as usize] += rest.max(0.0);
    totals[Slot::Gained as usize] += (-rest).max(0.0);
}
