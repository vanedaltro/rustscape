//! Functions of the program that a run calls.

use std::fmt;
use std::sync::{Arc, Weak};

use super::quantity::{rate_to_si, to_si};
use crate::solver;
use crate::units::Unit;
use crate::{Diagnostic, HostError, HostId};

type Evaluate = Arc<dyn Fn(&[f64]) -> Result<f64, HostError> + Send + Sync>;
type WeakEvaluate = Weak<dyn Fn(&[f64]) -> Result<f64, HostError> + Send + Sync>;

/// A function that takes part in the equations of a model.
///
/// Arguments and result are in SI units. It must give the same result for the
/// same arguments, and can be called from several threads by parallel runs.
#[derive(Clone)]
pub struct HostFunction(Evaluate);

impl HostFunction {
    /// Wraps a function. It can fail with any error type, or with a
    /// [`HostError`] around any other value.
    pub fn new<E: Into<HostError>>(
        function: impl Fn(&[f64]) -> Result<f64, E> + Send + Sync + 'static,
    ) -> Self {
        Self(Arc::new(move |arguments| function(arguments).map_err(Into::into)))
    }

    pub(super) fn is_same(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.0, &other.0)
    }
}

/// A function that is only known as long as somebody else keeps it.
#[derive(Clone)]
pub(super) struct WeakHostFunction(WeakEvaluate);

impl HostFunction {
    pub(super) fn downgrade(&self) -> WeakHostFunction {
        WeakHostFunction(Arc::downgrade(&self.0))
    }
}

impl WeakHostFunction {
    pub fn upgrade(&self) -> Option<HostFunction> {
        self.0.upgrade().map(HostFunction)
    }
}

impl fmt::Debug for WeakHostFunction {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("WeakHostFunction")
    }
}

impl fmt::Debug for HostFunction {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("HostFunction")
    }
}

/// Joins functions in the order of the model for the solver.
pub(super) fn join(functions: Vec<HostFunction>) -> solver::HostFunctions {
    Arc::new(move |id: HostId, arguments: &[f64], _| match functions.get(id.index()) {
        Some(HostFunction(function)) => function(arguments),
        None => Ok(f64::NAN),
    })
}

/// When the program is asked for an input.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Timing {
    /// At multiples of this time in seconds, or a hundredth of the run.
    Sampled(Option<f64>),
    Continuous,
}

/// An input as a function of the time in seconds.
///
/// The result must depend on nothing but the time. By default it is sampled:
/// the function is called at the start and then at multiples of an interval,
/// and the input keeps each value until the next.
///
/// ```
/// use rustscape::HostError;
/// use rustscape::session::InputFunction;
///
/// // The temperature outside, every ten minutes.
/// let outside = |time: f64| Ok::<f64, HostError>(12.0 + time / 3600.0);
/// let outside = InputFunction::new(outside).every(600.0).in_unit("degC");
/// ```
#[derive(Clone)]
pub struct InputFunction {
    value: solver::TimeFunction,
    rate: Option<solver::TimeFunction>,
    timing: Timing,
    unit: Option<String>,
    /// Points that are joined by straight lines, instead of all the rest.
    points: Option<Arc<[(f64, f64)]>>,
}

type WeakTimeFunction = Weak<dyn Fn(f64) -> Result<f64, HostError> + Send + Sync>;

/// An input function that is only known as long as somebody else keeps it.
#[derive(Clone)]
pub(super) struct WeakInputFunction {
    value: WeakTimeFunction,
    rate: Option<WeakTimeFunction>,
    timing: Timing,
    unit: Option<String>,
    /// These are numbers, not something of the program, so they may stay.
    points: Option<Arc<[(f64, f64)]>>,
}

impl InputFunction {
    pub(super) fn downgrade(&self) -> WeakInputFunction {
        WeakInputFunction {
            value: Arc::downgrade(&self.value),
            rate: self.rate.as_ref().map(Arc::downgrade),
            timing: self.timing,
            unit: self.unit.clone(),
            points: self.points.clone(),
        }
    }
}

impl WeakInputFunction {
    pub fn upgrade(&self) -> Option<InputFunction> {
        if let Some(points) = &self.points {
            let unit = self.unit.clone();
            return Some(InputFunction { unit, ..InputFunction::joining(points.clone()) });
        }
        let rate = match &self.rate {
            Some(rate) => Some(rate.upgrade()?),
            None => None,
        };
        let (value, unit) = (self.value.upgrade()?, self.unit.clone());
        Some(InputFunction { value, rate, timing: self.timing, unit, points: None })
    }
}

impl fmt::Debug for WeakInputFunction {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("WeakInputFunction")
    }
}

fn timed<E: Into<HostError>>(
    function: impl Fn(f64) -> Result<f64, E> + Send + Sync + 'static,
) -> solver::TimeFunction {
    Arc::new(move |time| function(time).map_err(Into::into))
}

impl InputFunction {
    /// Wraps a function that is sampled a hundred times during the `stop` time
    /// of the options. It can fail with any error type, or with a [`HostError`]
    /// around any other value.
    pub fn new<E: Into<HostError>>(
        function: impl Fn(f64) -> Result<f64, E> + Send + Sync + 'static,
    ) -> Self {
        let timing = Timing::Sampled(None);
        Self { value: timed(function), rate: None, timing, unit: None, points: None }
    }

    /// Joins points by straight lines, as for something that was measured. Each has a
    /// time in seconds and a value. Before the first and after the last one, the input
    /// keeps their values. Two points with the same time are a jump. The rate of change
    /// is known, and the solver ends its steps at the points.
    ///
    /// What happened between two points is lost: an input that changed faster than it
    /// was measured is only as good as these lines. Neither [`every`](Self::every) nor
    /// [`continuous`](Self::continuous) or [`with_rate`](Self::with_rate) has an effect
    /// on it.
    ///
    /// Points that make no sense, or none, are found when it is given to a simulation.
    ///
    /// ```
    /// use rustscape::session::InputFunction;
    ///
    /// let current = InputFunction::through(vec![(0.0, 1.0), (10.0, 1.2)]).in_unit("mA");
    /// ```
    #[must_use]
    pub fn through(points: Vec<(f64, f64)>) -> Self {
        Self::joining(points.into())
    }

    fn joining(points: Arc<[(f64, f64)]>) -> Self {
        let own = Self::new(|_| Ok::<f64, HostError>(f64::NAN));
        Self { points: Some(points), ..own }
    }

    /// Sets the time between samples in seconds.
    #[must_use]
    pub fn every(mut self, interval: f64) -> Self {
        self.timing = Timing::Sampled(Some(interval));
        self
    }

    /// Declares that the function changes smoothly, so that the solver can ask
    /// for its value at any time. A jump is not noticed as an event and costs
    /// many short steps.
    #[must_use]
    pub fn continuous(mut self) -> Self {
        self.timing = Timing::Continuous;
        self
    }

    /// Supplies the rate of change for each second. It is needed if the rate
    /// matters to the model and was declared as supplied when compiling. A
    /// sampled input then grows at this rate between samples.
    #[must_use]
    pub fn with_rate<E: Into<HostError>>(
        mut self,
        rate: impl Fn(f64) -> Result<f64, E> + Send + Sync + 'static,
    ) -> Self {
        self.rate = Some(timed(rate));
        self
    }

    /// Says in which unit the results are, if not in SI units.
    #[must_use]
    pub fn in_unit(mut self, unit: impl Into<String>) -> Self {
        self.unit = Some(unit.into());
        self
    }

    /// The function in the form for the solver, for an input with a unit in a
    /// run of some length.
    pub(super) fn for_solver(
        &self,
        name: &str,
        own: &Unit,
        stop: f64,
    ) -> Result<solver::InputFunction, Diagnostic> {
        if let Some(points) = &self.points {
            let convert = |(time, value): &(f64, f64)| {
                Ok((*time, to_si(name, own, *value, self.unit.as_deref())?))
            };
            let points = points.iter().map(convert).collect::<Result<Vec<_>, Diagnostic>>()?;
            return solver::InputFunction::through(&points).map_err(|mut problem| {
                problem.message = format!("`{name}`: {}", problem.message);
                problem
            });
        }
        let (mut value, mut rate) = (Arc::clone(&self.value), self.rate.clone());
        if let Some(unit) = &self.unit {
            // A unit that does not fit is found now.
            to_si(name, own, 0.0, Some(unit))?;
            let convert = |function: solver::TimeFunction, convert: Convert| {
                let (name, own, unit) = (name.to_owned(), own.clone(), unit.clone());
                let result = move |time| {
                    let value = function(time)?;
                    convert(&name, &own, value, Some(&unit)).map_err(HostError::from)
                };
                Arc::new(result) as solver::TimeFunction
            };
            value = convert(value, to_si);
            rate = rate.map(|rate| convert(rate, rate_to_si));
        }
        let function = match self.timing {
            Timing::Continuous => solver::InputFunction::continuous(value),
            Timing::Sampled(Some(interval)) => solver::InputFunction::sampled(interval, value),
            Timing::Sampled(None) if stop > 0.0 => {
                solver::InputFunction::sampled(stop / 100.0, value)
            }
            Timing::Sampled(None) => {
                let text = format!("the time between samples of `{name}` is not known");
                return Err(Diagnostic::error("invalid-setting", text)
                    .help("choose an interval, or a stop time above zero"));
            }
        };
        Ok(match rate {
            Some(rate) => function.with_rate(rate),
            None => function,
        })
    }
}

type Convert = fn(&str, &Unit, f64, Option<&str>) -> Result<f64, Diagnostic>;

impl fmt::Debug for InputFunction {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("InputFunction")
            .field("timing", &self.timing)
            .field("unit", &self.unit)
            .field("points", &self.points.as_ref().map(|own| own.len()))
            .finish_non_exhaustive()
    }
}
