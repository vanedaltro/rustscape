//! Why runs do not start as wanted.

use super::{Outcome, Simulation};
use crate::solver::StartCause;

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
}
