//! Why runs do not start as wanted.

use super::journal::Witness;
use super::{Outcome, Simulation};
use crate::Diagnostic;
use crate::solver::{
    ExplainedChange, ExplainedValue, MomentRecorder, Simulator, SlowStretch, SpanRecorder,
    StartCause, WorkRecorder,
};

/// Looks for one moment.
struct Moment<'a> {
    name: &'a str,
    time: f64,
    recorder: Option<MomentRecorder>,
    begun: bool,
}

impl Witness for Moment<'_> {
    fn prepare(&mut self, run: &mut Simulator) -> Result<(), Vec<Diagnostic>> {
        let recorder = MomentRecorder::new(run, self.name, self.time);
        run.set_watcher(Some(recorder.watcher()));
        self.recorder = Some(recorder);
        Ok(())
    }

    fn look(&mut self, run: &Simulator) {
        if let Some(recorder) = self.recorder.as_ref().filter(|_| !self.begun) {
            recorder.begin(run);
            self.begun = true;
        }
    }
}

/// Looks at a span.
struct Span<'a> {
    name: &'a str,
    times: (f64, f64),
    recorder: Option<SpanRecorder>,
    begun: bool,
}

impl Witness for Span<'_> {
    fn prepare(&mut self, run: &mut Simulator) -> Result<(), Vec<Diagnostic>> {
        let recorder = SpanRecorder::new(run, self.name, self.times.0, self.times.1)?;
        run.set_watcher(Some(recorder.watcher()));
        self.recorder = Some(recorder);
        Ok(())
    }

    fn look(&mut self, run: &Simulator) {
        if let Some(recorder) = self.recorder.as_ref().filter(|_| !self.begun) {
            recorder.begin(run);
            self.begun = true;
        }
    }
}

/// Counts the work of a span.
struct Work {
    times: (f64, f64),
    recorder: Option<WorkRecorder>,
}

impl Witness for Work {
    fn prepare(&mut self, run: &mut Simulator) -> Result<(), Vec<Diagnostic>> {
        self.recorder = Some(WorkRecorder::new(run, self.times.0, self.times.1)?);
        Ok(())
    }

    fn look(&mut self, run: &Simulator) {
        if let Some(recorder) = &mut self.recorder {
            recorder.look(run);
        }
    }
}

fn unprepared() -> Vec<Diagnostic> {
    vec![Diagnostic::error("internal", "nobody looked at the run")]
}

impl Simulation {
    /// Explains why the run does not start from the wanted values: which
    /// initial values, equations and bounds contradict each other, or what else
    /// prevents it. The list is empty if it does start from them.
    ///
    /// This makes a run of its own from the beginning, with the options, the
    /// functions and the present inputs and parameters of this one, which stays
    /// as it is.
    ///
    /// ```
    /// use rustscape::session::{CompileOptions, Options, Project};
    ///
    /// let text = "
    /// component scales
    ///   variables
    ///     a = {value = {1, 'kg'}, priority = priority.high};
    ///     b = {value = {2, 'kg'}, priority = priority.high};
    ///     sum = {value = {4, 'kg'}, priority = priority.high};
    ///   end
    ///   equations
    ///     sum == a + b;
    ///     der(a) == {0, 'kg/s'};
    ///     der(b) == {0, 'kg/s'};
    ///   end
    /// end";
    /// let model = Project::from_text("scales.scape", text).model(None, &[])?;
    /// let run = model.compile(&CompileOptions::default())?.simulate(&Options::default())?;
    /// let causes = run.explain_start()?;
    /// let names: Vec<&str> = causes[0].targets.iter().map(|own| &*own.name).collect();
    /// assert_eq!(names, ["a", "b", "sum"]);
    /// assert_eq!(causes[0].equations.len(), 1);
    /// # Ok::<(), rustscape::session::Error>(())
    /// ```
    ///
    /// # Errors
    ///
    /// Fails if the model needs functions that were not supplied.
    pub fn explain_start(&self) -> Outcome<Vec<StartCause>> {
        let mut run = self.experiment().and_then(|own| own.simulator());
        let run = run.as_mut().map_err(|errors| self.explain(std::mem::take(errors)))?;
        let source = self.model().source();
        let causes = run.explain_start(self.model().start()).into_iter();
        Ok(causes.map(|own| StartCause { message: source.with_line(own.message), ..own }).collect())
    }

    /// Says why a variable has its value at a time in seconds: the equation that
    /// determines it, with the value, the component and the place of each term. If
    /// variables are determined together, it names the group, which has no order.
    /// For a state, it says what makes it change, and for a value that only events
    /// change, which event it was.
    ///
    /// The run is made again from the beginning up to this time, with everything
    /// that was done to it, and stays as it is. Functions of the program must
    /// therefore give the same results again. The time can be at most the present
    /// one. If something happens at this time, the value after it counts, but not
    /// what the program changed there afterwards.
    ///
    /// ```
    /// use rustscape::session::{CompileOptions, Options, Project};
    ///
    /// let text = "
    /// component supply
    ///   variables
    ///     lamp = {0, 'A'};
    ///     motor = {0, 'A'};
    ///     total = {0, 'A'};
    ///   end
    ///   equations
    ///     lamp == {1, 'A'};
    ///     motor == {2, 'A'};
    ///     total == lamp + motor;
    ///   end
    /// end";
    /// let model = Project::from_text("supply.scape", text).model(None, &[])?;
    /// let compiled = model.compile(&CompileOptions::default())?;
    /// let mut run = compiled.simulate(&Options::until(1.0))?;
    /// run.run()?;
    /// let why = run.explain_value("total", 1.0)?;
    /// let terms: Vec<_> = why.terms.iter().map(|own| (own.text.as_deref(), own.value)).collect();
    /// assert_eq!(terms, [(Some("motor"), 2.0), (Some("lamp"), 1.0)]);
    /// # Ok::<(), rustscape::session::Error>(())
    /// ```
    ///
    /// # Errors
    ///
    /// Fails if there is no such variable, the run has not reached the time, or it
    /// cannot be made again.
    pub fn explain_value(&self, name: &str, time: f64) -> Outcome<ExplainedValue> {
        self.known_variable(name)?;
        let mut moment = Moment { name, time, recorder: None, begun: false };
        let run = self.again(time, Some(name), &mut moment)?;
        let found = match &moment.recorder {
            Some(recorder) => run.run.explain_value(name, recorder),
            None => Err(unprepared()),
        };
        found.map_err(|errors| self.explain(errors))
    }

    /// Says what a change of a variable over a span of time, in seconds, comes
    /// from: states that were changing already, inputs, equations that contain the
    /// time, and events. The contributions, the largest first, and the stated
    /// remainder add up to the change.
    ///
    /// The contributions come from the linear model of the run at each of its
    /// steps. If more than a tenth of the change remains,
    /// [`doubtful`](ExplainedChange::doubtful) is set. Events at both ends of the
    /// span count, as well as what the program changed at its beginning.
    ///
    /// The run is made again like for [`explain_value`](Self::explain_value).
    ///
    /// # Errors
    ///
    /// Fails if there is no such variable, the run did not go through the span, the
    /// span has too many steps, or the run cannot be made again.
    pub fn explain_change(&self, name: &str, from: f64, to: f64) -> Outcome<ExplainedChange> {
        self.known_variable(name)?;
        let mut span = Span { name, times: (from, to), recorder: None, begun: false };
        let run = self.again(to, Some(name), &mut span)?;
        let found = match &span.recorder {
            Some(recorder) => run.run.explain_change(recorder),
            None => Err(unprepared()),
        };
        found.map_err(|errors| self.explain(errors))
    }

    /// Says what a span of time, in seconds, cost: which variables limited the
    /// steps, which events came again and again, and which equations could not be
    /// solved at once.
    ///
    /// The run is made again like for [`explain_value`](Self::explain_value).
    ///
    /// # Errors
    ///
    /// Fails if the run did not go through the span, or it cannot be made again.
    pub fn explain_slow(&self, from: f64, to: f64) -> Outcome<SlowStretch> {
        let mut work = Work { times: (from, to), recorder: None };
        let run = self.again(to, None, &mut work)?;
        let found = match &work.recorder {
            Some(recorder) => recorder.stretch(&run.run),
            None => Err(unprepared()),
        };
        found.map_err(|errors| self.explain(errors))
    }

    pub(super) fn known_variable(&self, name: &str) -> Outcome<()> {
        if self.run.symbol(name).is_none() {
            self.model().known_unit(name)?;
        }
        Ok(())
    }
}
