//! Lets quick oscillations die out that only keep the steps short.
//!
//! The formulas of orders 3 to 5 do not damp an oscillation of which a period
//! takes some 6 to 60 steps, and let it grow a little. One of a few times the
//! tolerance, such as that of the oil in front of a piston, then goes on for the
//! whole run and holds the steps at a fraction of its period: whenever they
//! grow, so does the oscillation.
//!
//! Backward Euler takes away in each step about as much as its error is. It is
//! tried if the steps have not grown for a while and what bends most swings to
//! and fro. The error of each step is held to the same tolerance as always. An
//! oscillation of up to about twice the tolerance then dies out. The error of
//! this order is too large for a larger one, which stays as it is. Attempts that
//! lead nowhere become rare.

use super::{Method, Simulator};
use crate::integrate::difference;

/// How many steps are compared with as many before them, at first.
const PATIENCE: u32 = 50;

/// The most of them, after attempts without success.
const LONGEST_PATIENCE: u32 = 400;

/// Longer steps on average than this are taken for growing ones.
const GROWTH: f64 = 1.5;

/// How often a bend has to change its sign within how many steps.
const TURNS: u32 = 3;
const WATCHED: u32 = 60;

/// The largest error of backward Euler with the present length for which an
/// attempt makes sense.
const BEARABLE: f64 = 17.0;

/// The smallest amplitude, relative to the tolerance, that can keep the steps
/// short. A flow can be thousands of times more sensitive than the pressures it
/// follows from. Below this there is only the rounding of constant states, and
/// something else needs the short steps, such as a sine that no state follows.
const SMALLEST: f64 = 1e-4;

/// For how many steps an attempt keeps a length. Errors change with the phase of
/// an oscillation, and these steps are at least half a period.
const KEPT: u32 = 24;

/// The part of the tolerance that the largest of their errors shall reach. An
/// oscillation dies out more quickly in longer steps.
const GOAL: f64 = 0.7;

/// An attempt goes on as long as the errors of its steps fall to this part, for
/// steps of the same length.
const FALLING: f64 = 0.95;

/// What the steps are watched for at present.
#[derive(Debug, Clone, Copy)]
enum Phase {
    /// Whether they grow. This is the mean length in the group before, or zero.
    Growth(f64),
    /// Whether a symbol swings.
    Swing(Swing),
    /// Whether an oscillation dies out: the largest error of the steps with
    /// this length, and of those before them if they had been as long.
    Attempt { worst: f64, before: f64 },
}

/// How a symbol bends to and fro.
#[derive(Debug, Clone, Copy)]
struct Swing {
    symbol: usize,
    /// The present sign.
    up: bool,
    /// How often the sign has changed.
    turns: u32,
    /// When it did so first.
    since: f64,
    /// The largest bend from then on.
    most: f64,
}

/// How the lengths of the last steps have developed.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Stretch {
    phase: Phase,
    /// Steps in the present group and the time that they covered.
    steps: u32,
    covered: f64,
    /// Steps in a group that is watched for growth.
    patience: u32,
    /// The mean length of steps before an attempt.
    usual: f64,
}

impl Default for Stretch {
    fn default() -> Self {
        let phase = Phase::Growth(0.0);
        Self { phase, steps: 0, covered: 0.0, patience: PATIENCE, usual: 0.0 }
    }
}

impl Stretch {
    /// Begins to count again, as after an event.
    pub fn restart(&mut self) {
        *self = Self { patience: self.patience, ..Self::default() };
    }

    /// Ends an attempt, or what would have led to one.
    fn end(&mut self, success: bool) {
        let next = if success { PATIENCE } else { 2 * self.patience };
        self.patience = next.min(LONGEST_PATIENCE);
        self.restart();
    }

    fn enter(&mut self, phase: Phase) {
        (self.phase, self.steps, self.covered) = (phase, 0, 0.0);
    }

    /// Counts a step and returns whether the steps have stopped to grow.
    fn is_level(&mut self, length: f64, before: f64) -> bool {
        self.covered += length;
        if self.steps < self.patience {
            return false;
        }
        self.usual = self.covered / f64::from(self.steps);
        let level = self.usual < GROWTH * before;
        self.enter(Phase::Growth(self.usual));
        level
    }

    /// The factor for the length of the next step in an attempt, or `None` if
    /// it is over.
    fn go_on(&mut self, length: f64, worst: f64, before: f64) -> Option<f64> {
        let better = length >= 2.0 * self.usual;
        if !better && self.steps < KEPT {
            self.phase = Phase::Attempt { worst, before };
            return Some(1.0);
        }
        if better || worst > FALLING * before {
            self.end(better);
            return None;
        }
        let factor = (GOAL / worst.max(1e-3)).sqrt().min(2.0);
        let factor = if factor > 1.05 { factor } else { 1.0 };
        self.enter(Phase::Attempt { worst: 0.0, before: worst * factor * factor });
        Some(factor)
    }
}

impl Simulator {
    /// The second divided difference of a symbol over the last steps, relative
    /// to its tolerance.
    fn bend(&self, symbol: usize, weights: &[f64]) -> f64 {
        let plan = self.plan(self.current());
        let value = self.state.values[symbol];
        self.state.history.combine(weights, symbol) / self.tolerance(plan, symbol, value)
    }

    /// The state that bends most now, with its bend.
    fn most_bent(&self, weights: &[f64]) -> Option<(usize, f64)> {
        let states = self.plan(self.current()).states.iter().map(|state| state.symbol);
        let bends = states.map(|symbol| (symbol, self.bend(symbol, weights)));
        bends.max_by(|(_, a), (_, b)| a.abs().total_cmp(&b.abs()))
    }

    /// Weights for the second divided difference over the last three points.
    fn bend_weights(&self) -> Vec<f64> {
        let times = self.state.history.points.iter().take(3).map(|past| past.time);
        difference(&times.collect::<Vec<_>>())
    }

    /// Looks at an accepted step with a given error, and plans the next one if
    /// a quick oscillation is to die out. `free` says that nothing but its error
    /// kept the step from being longer. Returns whether the next step is planned.
    pub(super) fn calm_down(&mut self, length: f64, free: bool, error: f64) -> bool {
        if !matches!(self.settings.method, Method::Bdf { max_order } if max_order > 2) {
            return false;
        }
        self.state.stretch.steps += 1;
        let factor = match self.state.stretch.phase {
            Phase::Attempt { worst, before } => {
                let factor = self.state.stretch.go_on(length, worst.max(error), before);
                // After a success, order and step can grow quickly.
                self.state.growing |= factor.is_none() && length >= 2.0 * self.state.stretch.usual;
                factor
            }
            _ if !free => {
                self.state.stretch.restart();
                None
            }
            Phase::Growth(before) => {
                if self.state.stretch.is_level(length, before)
                    && let Some((symbol, bend)) = self.most_bent(&self.bend_weights())
                {
                    let (up, since) = (bend > 0.0, self.state.time);
                    let swing = Swing { symbol, up, turns: 0, since, most: 0.0 };
                    self.state.stretch.enter(Phase::Swing(swing));
                }
                None
            }
            Phase::Swing(swing) => self.watch_swing(length, swing),
        };
        if let Some(factor) = factor {
            self.state.step = Some(length * factor);
        }
        factor.is_some()
    }

    /// Counts how often a symbol turns. Returns the factor for the first step of
    /// an attempt if it is an oscillation.
    fn watch_swing(&mut self, length: f64, mut swing: Swing) -> Option<f64> {
        let weights = self.bend_weights();
        let bend = self.bend(swing.symbol, &weights);
        if (bend > 0.0) != swing.up {
            (swing.up, swing.turns) = (bend > 0.0, swing.turns + 1);
            if swing.turns == 1 {
                (swing.since, swing.most) = (self.state.time, 0.0);
            }
        }
        swing.most = swing.most.max(bend.abs());
        self.state.stretch.phase = Phase::Swing(swing);
        let turns = swing.turns;
        let steps = self.state.stretch.steps;
        // Rounding changes its sign in every second step.
        if steps >= WATCHED || 2 * turns > steps.max(2 * TURNS) {
            self.state.stretch.end(false);
            return None;
        }
        if turns < TURNS || self.state.order <= 2 {
            return None;
        }
        // The error of backward Euler is half the second derivative times the
        // square of the step.
        let error = self.most_bent(&weights)?.1.abs() * length * length;
        if error > BEARABLE {
            return None;
        }
        // There are two turns in a period, and the bend is half the second derivative.
        let halves = f64::from(turns - 1);
        let rate = std::f64::consts::PI * halves / (self.state.time - swing.since);
        let amplitude = 2.0 * swing.most / rate.powi(2);
        if amplitude < SMALLEST {
            self.state.stretch.end(false);
            return None;
        }
        self.state.stretch.enter(Phase::Attempt { worst: 0.0, before: f64::INFINITY });
        (self.state.order, self.state.at_order) = (1, 0);
        Some((GOAL / error.max(1e-3)).sqrt().min(1.0))
    }
}
