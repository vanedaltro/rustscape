//! How to step.

use rustscape_ir::Diagnostic;

/// The formula of a step.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Method {
    /// The most robust method. It damps everything that is much faster than a
    /// step, and its error is proportional to the length of the step.
    #[default]
    BackwardEuler,
    /// Its error is proportional to the square of the length of the step, as
    /// long as nothing jumps. It does not damp what is faster than a step.
    ///
    /// Steps after an event, a changed parameter or a changed condition use
    /// backward Euler, so that jumps do not make it ring.
    Trapezoidal,
}

/// Length and effort of every step.
#[derive(Debug, Clone, PartialEq)]
pub struct Settings {
    /// Length of a step in seconds.
    pub step: f64,
    /// The formula.
    pub method: Method,
    /// Iterations of Newton's method for each solution of the equations. One is
    /// enough if they are linear.
    pub newton_iterations: u32,
    /// Solutions in each step, each with the conditions that follow from the
    /// one before. As many are made to find the values after each event. Models whose equations have no conditions need only one and
    /// get only one.
    pub mode_iterations: u32,
    /// How many events can follow each other at the end of a step. Models
    /// without events do not spend time on them.
    pub event_iterations: u32,
    /// Iterations of Newton's method that find the values after a jump, for each
    /// solution: for each of the events that can follow each other there are as
    /// many as `mode_iterations`.
    pub impulse_iterations: u32,
    /// A solution counts as converged if one more iteration would change no
    /// unknown by more than this, relative to its value plus its typical size.
    pub tolerance: f64,
}

impl Settings {
    /// Settings that suit most models, for steps of a length in seconds.
    #[must_use]
    pub fn new(step: f64) -> Self {
        Self {
            step,
            method: Method::BackwardEuler,
            newton_iterations: 3,
            mode_iterations: 3,
            event_iterations: 3,
            impulse_iterations: 2,
            tolerance: 1e-6,
        }
    }

    pub(crate) fn check(&self) -> Result<(), Vec<Diagnostic>> {
        let mut errors = Vec::new();
        let mut wrong = |text: String| errors.push(Diagnostic::error("invalid-setting", text));
        for (name, value) in [("step", self.step), ("tolerance", self.tolerance)] {
            if !(value.is_finite() && value > 0.0) {
                wrong(format!("the {name} must be positive, not {value}"));
            }
        }
        for (name, value) in [
            ("Newton iterations", self.newton_iterations),
            ("iterations over conditions", self.mode_iterations),
            ("events in a step", self.event_iterations),
            ("iterations for impulses", self.impulse_iterations),
        ] {
            if value == 0 || value > MOST {
                wrong(format!("the number of {name} must be from 1 to {MOST}, not {value}"));
            }
        }
        if errors.is_empty() { Ok(()) } else { Err(errors) }
    }
}

/// More iterations than this are certainly a mistake.
const MOST: u32 = 1000;
