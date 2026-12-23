//! Recorded results.

/// When values are recorded.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Sampling {
    /// After each step of the solver.
    Steps,
    /// At multiples of an interval in seconds.
    Every(f64),
    /// At multiples of an interval in seconds, and just before and just after
    /// each event.
    EveryAndEvents(f64),
}

impl Sampling {
    /// The time between samples in seconds, if it is fixed.
    pub(crate) fn interval(self) -> Option<f64> {
        match self {
            Self::Steps => None,
            Self::Every(interval) | Self::EveryAndEvents(interval) => Some(interval),
        }
    }

    /// Whether the values on both sides of an event are recorded.
    pub(crate) fn has_events(self) -> bool {
        !matches!(self, Self::Every(_))
    }
}

/// Recorded values of some variables.
///
/// Unless only an interval is recorded, two rows have the same time at an event:
/// the values just before it and those just after it. If the mode of a chart changes
/// several times at one moment, there is a row for each mode.
#[derive(Debug, Clone, PartialEq)]
pub struct Trace {
    /// Names of the variables.
    pub names: Vec<String>,
    /// Times in seconds.
    pub times: Vec<f64>,
    /// For each variable, a value in SI units for each time.
    pub values: Vec<Vec<f64>>,
    /// Every change of the mode of a chart, beginning with the modes at the
    /// start, whatever is recorded otherwise.
    pub changes: Vec<ModeChange>,
}

impl Trace {
    pub(crate) fn new(names: Vec<String>) -> Self {
        let values = vec![Vec::new(); names.len()];
        Self { names, times: Vec::new(), values, changes: Vec::new() }
    }

    pub(crate) fn push(&mut self, time: f64, row: impl IntoIterator<Item = f64>) {
        self.times.push(time);
        for (list, value) in self.values.iter_mut().zip(row) {
            list.push(value);
        }
    }

    /// Drops the newest rows and changes until only so many are left.
    pub(crate) fn truncate(&mut self, rows: usize, changes: usize) {
        self.times.truncate(rows);
        self.values.iter_mut().for_each(|list| list.truncate(rows));
        self.changes.truncate(changes);
    }

    /// The values of a variable.
    #[must_use]
    pub fn get(&self, name: &str) -> Option<&[f64]> {
        let position = self.names.iter().position(|other| other == name)?;
        Some(&self.values[position])
    }
}

/// A change of the active mode of a chart.
#[derive(Debug, Clone, PartialEq)]
pub struct ModeChange {
    /// Time in seconds.
    pub time: f64,
    /// The name of the chart.
    pub chart: String,
    /// The mode that was left, or `None` at the start.
    pub from: Option<String>,
    /// The mode that became active.
    pub to: String,
}
