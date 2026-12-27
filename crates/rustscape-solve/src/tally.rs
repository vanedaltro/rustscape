//! Adding up quantities over the steps of a run.

use std::sync::Arc;

use rustscape_compile::Host;

use crate::impulse::{Landing, Passage};
use crate::simulator::{Glance, Simulator};

/// Values at one moment of a step.
#[derive(Clone, Copy)]
pub struct Sample<'a> {
    /// Time in seconds.
    pub time: f64,
    /// Seconds for which this sample stands. The first and the last sample are
    /// the ends of the step and stand for no time.
    pub weight: f64,
    /// A value for each symbol of the compiled model, in SI units.
    pub values: &'a [f64],
    /// Values of the adjustable parameters.
    pub parameters: &'a [f64],
    /// The host functions, if the model uses any.
    pub host: Option<Host<'a>>,
}

/// Adds the contribution of one step to totals.
///
/// Weights and values of the samples between the ends form a quadrature rule
/// that is more accurate than the solver. At an event, one step ends with the
/// values before it and the next begins with those after it.
///
/// If states jump there, a step comes in between whose samples all have the
/// same time: the values before, those during the jump, and those after it. The
/// middle one has a tiny weight. Forces that act suddenly have huge values, such
/// that the product is the impulse; what jumps has the mean of both sides. The
/// product of both is then the energy that is exchanged.
pub type Tally = Arc<dyn Fn(&[Sample<'_>], &mut [f64]) + Send + Sync>;

/// Positions and weights of Gauss's rule with four points on 0 to 1.
const RULE: [(f64, f64); 4] = [
    (0.069_431_844_202_973_71, 0.173_927_422_568_726_93),
    (0.330_009_478_207_571_87, 0.326_072_577_431_273_07),
    (0.669_990_521_792_428_1, 0.326_072_577_431_273_07),
    (0.930_568_155_797_026_3, 0.173_927_422_568_726_93),
];

impl Simulator {
    /// Calls `tally` after every step with `count` totals that begin at zero.
    /// They begin at zero again when the run is started. Steps are not affected.
    ///
    /// The totals are part of the state of the run, so a snapshot includes them.
    pub fn set_tally(&mut self, count: usize, tally: Tally) {
        self.tally = Some(tally);
        self.state.totals = vec![0.0; count];
    }

    /// The totals of the tally.
    #[must_use]
    pub fn totals(&self) -> &[f64] {
        &self.state.totals
    }

    /// Adds what happened in a jump from the given values to the current ones.
    pub(crate) fn tally_jump(&mut self, before: &[f64], passage: Passage) {
        let Passage { length, values, landings } = passage;
        let Some(tally) = self.tally.clone() else { return };
        let count = self.model.symbol_count();
        // What the equations do not contain keeps its value.
        let mut during = values;
        for Landing { symbol, .. } in landings {
            during[symbol] = f64::midpoint(before[symbol], self.state.values[symbol]);
        }
        let after = self.state.values.clone();
        let mut totals = std::mem::take(&mut self.state.totals);
        let context = self.context();
        let samples =
            [(0.0, before), (length, &during), (0.0, &after)].map(|(weight, values)| Sample {
                time: context.time,
                weight,
                values: &values[..count],
                parameters: context.parameters,
                host: context.host,
            });
        tally(&samples, &mut totals);
        self.state.totals = totals;
    }

    /// Shows the last step to a watcher and adds it. It ends at the current time
    /// and must still be in the history.
    pub(crate) fn tally_step(&mut self, start: f64) {
        self.show(Glance::Step { start });
        let Some(tally) = self.tally.clone() else { return };
        let end = self.state.time;
        let count = self.model.symbol_count();
        let mut moments = vec![(start, 0.0, self.state.history.points[1].values.to_vec())];
        for (position, weight) in RULE {
            let time = start + position * (end - start);
            moments.push((time, weight * (end - start), self.interpolate(time)));
        }
        moments.push((end, 0.0, self.state.values.clone()));
        let mut totals = std::mem::take(&mut self.state.totals);
        let context = self.context();
        let samples: Vec<Sample> = moments
            .iter()
            .map(|(time, weight, values)| Sample {
                time: *time,
                weight: *weight,
                values: &values[..count],
                parameters: context.parameters,
                host: context.host,
            })
            .collect();
        tally(&samples, &mut totals);
        self.state.totals = totals;
    }
}
