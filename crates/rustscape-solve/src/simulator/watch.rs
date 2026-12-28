//! Looking at every step before what happens at its end.

use super::Simulator;

/// What a watcher is shown.
#[derive(Debug, Clone, Copy, PartialEq)]
#[non_exhaustive]
pub enum Glance {
    /// A step from this time to the present one. An event at its end, if there is
    /// one, has not happened yet. All times of the step can be asked for with
    /// [`Simulator::values_during`] and [`Simulator::slopes_during`].
    Step {
        /// When the step began.
        start: f64,
    },
    /// An event is about to happen. The values are those before it.
    Before,
    /// An event has happened. The values are those after it.
    After,
    /// The run went back to a saved state with [`Simulator::restore`]. Steps and
    /// events after that state did not happen.
    Back,
}

/// Is shown every step of a run.
pub type Watcher = Box<dyn FnMut(&Simulator, Glance) + Send + Sync>;

impl Simulator {
    /// Shows each step to a watcher, or to nobody any more. The steps stay the
    /// same to the last bit. If a step fails, the watcher may have seen it.
    pub fn set_watcher(&mut self, watcher: Option<Watcher>) {
        self.watcher = watcher;
    }

    pub(crate) fn show(&mut self, glance: Glance) {
        if let Some(mut watcher) = self.watcher.take() {
            watcher(self, glance);
            self.watcher = Some(watcher);
        }
    }

    /// The values of all symbols, by [`Simulator::symbol`], at a time in the step
    /// that a watcher is shown.
    #[must_use]
    pub fn values_during(&self, time: f64) -> Vec<f64> {
        if time.to_bits() == self.state.time.to_bits() {
            return self.state.values.clone();
        }
        self.interpolate(time)
    }

    /// How the values at a time in the step that a watcher is shown depend on
    /// each parameter that is followed: for each of them a slope for each symbol.
    /// `values` are those of [`Simulator::values_during`] at this time.
    #[must_use]
    pub fn slopes_during(&self, time: f64, values: &[f64]) -> Vec<Vec<f64>> {
        self.slopes_at(time, values)
    }

    /// How the present values depend on each parameter that is followed. During
    /// [`Glance::Before`] and [`Glance::After`] they are the slopes of the values
    /// at the event, whose time also depends on parameters; see
    /// [`Simulator::event_shift`].
    #[must_use]
    pub fn present_slopes(&self) -> &[Vec<f64>] {
        &self.state.slopes
    }

    /// By how much the event that a watcher is shown moves in time, for each unit
    /// of each parameter that is followed.
    #[must_use]
    pub fn event_shift(&self) -> &[f64] {
        &self.state.shift
    }
}
