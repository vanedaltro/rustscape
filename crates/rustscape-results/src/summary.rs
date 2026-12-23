//! What a run cost and what slowed it down.

use std::fmt;

use rustscape_solve::{EventSource, RunStatistics};

/// How many conditions are written out.
const LISTED: usize = 10;

/// The work done for a run and the conditions that interrupted it most.
#[derive(Debug, Clone, PartialEq)]
pub struct Summary {
    /// The name of the model.
    pub model: String,
    /// The time reached in seconds.
    pub time: f64,
    /// Steps, iterations, events and elapsed time.
    pub work: RunStatistics,
    /// The conditions that caused events, the most frequent first.
    pub sources: Vec<EventSource>,
}

/// Writes one line for each number and for each of the ten most frequent
/// conditions.
impl fmt::Display for Summary {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let work = &self.work;
        writeln!(f, "`{}` up to {} s", self.model, self.time)?;
        writeln!(f, "steps: {} ({} rejected)", work.steps, work.rejected_steps)?;
        writeln!(f, "Newton iterations: {}", work.newton_iterations)?;
        writeln!(f, "factorisations: {}", work.factorisations)?;
        writeln!(f, "events: {}", work.events)?;
        writeln!(f, "elapsed time: {:.3} s", work.elapsed.as_secs_f64())?;
        if !self.sources.is_empty() {
            writeln!(f, "most frequent causes of events:")?;
        }
        for EventSource { description, component, origin, count } in
            self.sources.iter().take(LISTED)
        {
            writeln!(f, "  {count} x {description} in `{component}` ({origin})")?;
        }
        Ok(())
    }
}
