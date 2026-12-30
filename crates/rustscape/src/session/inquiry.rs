//! A question about a run that is made for it alone, in parts.
//!
//! [`Simulation::explain_value`] and the others ask a run that is there, and make it
//! again at once. A page has the run in another engine and one thread, so it makes
//! the run only once here, says how far it is and can give up.

use super::{Outcome, Simulation};
use crate::Diagnostic;
use crate::solver::{
    ExplainedChange, ExplainedValue, MomentRecorder, SlowStretch, SpanRecorder, WorkRecorder,
};

/// What is asked, with what looks at the run.
enum Asked {
    Value(String, MomentRecorder),
    Change(SpanRecorder),
    Slow(Box<WorkRecorder>),
}

/// The answer to an [`Inquiry`].
#[derive(Debug, Clone, PartialEq)]
pub enum Finding {
    /// Why a variable has its value.
    Value(Box<ExplainedValue>),
    /// What a change comes from.
    Change(ExplainedChange),
    /// What made a span slow.
    Slow(SlowStretch),
}

/// A question about a run that goes on in parts; see [`Simulation::inquire`].
pub struct Inquiry {
    run: Simulation,
    asked: Asked,
    until: f64,
}

impl std::fmt::Debug for Inquiry {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Inquiry").field("time", &self.time()).finish_non_exhaustive()
    }
}

impl Simulation {
    /// Turns a run that has not started into the answer to one question about it:
    /// with a name and two equal times why the variable has its value then, with a
    /// name and a span what its change comes from, and without a name what made the
    /// span slow. Times are in seconds.
    ///
    /// The answer is that of [`explain_value`](Self::explain_value),
    /// [`explain_change`](Self::explain_change) or
    /// [`explain_slow`](Self::explain_slow) for a run with the same options, inputs
    /// and [planned changes](Self::repeat). This makes the run once and not twice, and
    /// in parts. Record only the variable to save memory.
    ///
    /// ```
    /// use rustscape::session::{CompileOptions, Finding, Options, Project};
    ///
    /// let text = "
    /// component tank
    ///   variables
    ///     level = {value = {1, 'm'}, priority = priority.high};
    ///   end
    ///   equations
    ///     der(level) == -{0.5, '1/s'}*level;
    ///   end
    /// end";
    /// let model = Project::from_text("tank.scape", text).model(None, &[])?;
    /// let run = model.compile(&CompileOptions::default())?.simulate(&Options::until(2.0))?;
    /// let mut inquiry = run.inquire(Some("level"), 1.0, 1.0)?;
    /// let answer = loop {
    ///     // Between two parts, a program can do something else.
    ///     if let Some(answer) = inquiry.advance(10)? {
    ///         break answer;
    ///     }
    /// };
    /// let Finding::Value(why) = answer else { unreachable!() };
    /// assert_eq!(why.determination.name(), "state");
    /// # Ok::<(), rustscape::session::Error>(())
    /// ```
    ///
    /// # Errors
    ///
    /// Fails if the run has started, there is no such variable, or the times are not
    /// within the run.
    pub fn inquire(mut self, name: Option<&str>, from: f64, to: f64) -> Outcome<Inquiry> {
        let stop = self.options().stop;
        if self.is_started() || to.is_nan() || to > stop {
            let text = if self.is_started() {
                "the run has started already".to_owned()
            } else {
                format!("the run ends at {stop} s, so it does not reach {to} s")
            };
            return Err(Diagnostic::error("invalid-request", text).into());
        }
        if let Some(name) = name {
            self.known_variable(name)?;
        }
        let run = &mut self.run;
        let asked = match name {
            Some(name) if from.to_bits() == to.to_bits() => {
                let recorder = MomentRecorder::new(run, name, to);
                run.set_watcher(Some(recorder.watcher()));
                Ok(Asked::Value(name.to_owned(), recorder))
            }
            Some(name) => SpanRecorder::new(run, name, from, to).map(|recorder| {
                run.set_watcher(Some(recorder.watcher()));
                Asked::Change(recorder)
            }),
            None => WorkRecorder::new(run, from, to).map(|own| Asked::Slow(Box::new(own))),
        };
        let asked = asked.map_err(|errors| self.explain(errors))?;
        Ok(Inquiry { run: self, asked, until: to })
    }
}

impl Inquiry {
    /// How far the run is, in seconds.
    #[must_use]
    pub fn time(&self) -> f64 {
        self.run.time()
    }

    /// When the run has gone far enough for the answer, in seconds.
    #[must_use]
    pub fn until(&self) -> f64 {
        self.until
    }

    /// Goes on for so many steps of the solver, but at least one. The answer comes
    /// with the last part; without one, there is more to do. It does not depend on
    /// how many parts there are.
    ///
    /// # Errors
    ///
    /// Fails if the run fails before it has gone far enough, or there is no answer.
    pub fn advance(&mut self, steps: usize) -> Outcome<Option<Finding>> {
        if !self.run.is_started() {
            self.run.start()?;
            self.look(true);
        }
        let (stop, mut ended) = (self.run.options().stop, false);
        for _ in 0..steps.max(1) {
            if ended || self.time() >= self.until {
                break;
            }
            ended = self.run.next_step(stop)?.is_some();
            self.look(false);
            // The rest of the run would not help.
            ended |= matches!(&self.asked, Asked::Change(own) if own.has_failed());
        }
        if !ended && self.time() < self.until {
            return Ok(None);
        }
        self.answer().map(Some)
    }

    fn look(&mut self, first: bool) {
        let run = &self.run.run;
        match &mut self.asked {
            Asked::Value(_, own) if first => own.begin(run),
            Asked::Change(own) if first => own.begin(run),
            Asked::Slow(own) => own.look(run),
            // These hear of each step themselves.
            Asked::Value(..) | Asked::Change(_) => {}
        }
    }

    fn answer(&self) -> Outcome<Finding> {
        let run = &self.run.run;
        let found = match &self.asked {
            Asked::Value(name, own) => {
                run.explain_value(name, own).map(|own| Finding::Value(Box::new(own)))
            }
            Asked::Change(own) => run.explain_change(own).map(Finding::Change),
            Asked::Slow(own) => own.stretch(run).map(Finding::Slow),
        };
        found.map_err(|errors| self.run.explain(errors))
    }
}
