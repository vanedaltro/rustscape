//! The best design.

use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::sync::{Arc, Mutex, PoisonError};
use std::thread;
use std::time::{Duration, Instant};

use pyo3::exceptions::{PyTypeError, PyValueError};
use pyo3::prelude::*;
use pyo3::types::PyDict;
use rustscape::Diagnostic;
use rustscape::analysis;
use rustscape::session;
use rustscape::session::{
    Coverage, DesignCase, DesignParameter, DesignProblem, DesignValues, Ending, Goal, Limit,
    Measure, OptimiseOptions, Outcome, Over, Part, RangeEnd, RunFunction, SearchProgress, Way,
};

use crate::analysis::{Stop, check_class, items};
use crate::data::{Floats, make};
use crate::error::{check_callable, messages, panicked};
use crate::functions::Owned;
use crate::project::pairs;
use crate::simulation::Simulation;

/// How often a search asks Python whether a signal has arrived.
const PAUSE: Duration = Duration::from_millis(50);

// --- The question

/// A question about a design, with the functions that it names.
pub struct Question {
    pub problem: DesignProblem,
    functions: Vec<(String, Py<PyAny>)>,
}

fn unknown(what: &str, own: &str) -> PyErr {
    PyValueError::new_err(format!("there is no {what} `{own}`"))
}

impl Question {
    pub fn new(
        parameters: &Bound<'_, PyAny>,
        goals: &Bound<'_, PyAny>,
        limits: Option<&Bound<'_, PyAny>>,
        cases: Option<&Bound<'_, PyAny>>,
    ) -> PyResult<Self> {
        let mut own = Self { problem: DesignProblem::default(), functions: Vec::new() };
        for given in parameters.try_iter()? {
            own.problem.parameters.push(parameter(&given?)?);
        }
        if goals.is_instance(&goals.py().import("rustscape._data")?.getattr("Goal")?)? {
            own.add_goal(goals)?;
        } else {
            goals.try_iter()?.try_for_each(|given| own.add_goal(&given?))?;
        }
        if let Some(limits) = limits {
            limits.try_iter()?.try_for_each(|given| own.add_limit(&given?))?;
        }
        for (name, Values(values)) in cases.map(items).transpose()?.unwrap_or_default() {
            own.problem.cases.push(DesignCase { name, values });
        }
        Ok(own)
    }

    fn add_goal(&mut self, given: &Bound<'_, PyAny>) -> PyResult<()> {
        check_class(given, "Goal", "a `Goal`")?;
        let over: String = given.getattr("over")?.extract()?;
        let case: Option<String> = given.getattr("in_case")?.extract()?;
        let over = match (case, &*over) {
            (Some(name), "worst") => Over::Case(name),
            (Some(_), _) => {
                let text = "a goal has either `in_case` or `over`";
                return Err(PyValueError::new_err(text));
            }
            (None, "worst") => Over::Worst,
            (None, "mean") => Over::Mean,
            (None, other) => return Err(unknown("way to take cases together", other)),
        };
        let measure = self.measure(&given.getattr("measure")?)?;
        let large = given.getattr("large")?.extract()?;
        self.problem.goals.push(Goal { measure, large, over });
        Ok(())
    }

    fn add_limit(&mut self, given: &Bound<'_, PyAny>) -> PyResult<()> {
        check_class(given, "Limit", "a `Limit`")?;
        let number = |name: &str| given.getattr(name)?.extract::<Option<f64>>();
        // One of them stands for both.
        let mut limit = Limit::at_most(self.measure(&given.getattr("measure")?)?, 0.0);
        (limit.lower, limit.upper) = (number("lower")?, number("upper")?);
        limit.tolerance = number("tolerance")?;
        limit.case = given.getattr("only_in")?.extract()?;
        self.problem.limits.push(limit);
        Ok(())
    }

    /// A `Measure` of Python, or a function that gets the finished run.
    fn measure(&mut self, given: &Bound<'_, PyAny>) -> PyResult<Measure> {
        if given.is_callable() {
            return Ok(self.function(given));
        }
        check_class(given, "Measure", "a `Measure` or a function")?;
        let (name, kind): (String, String) =
            (given.getattr("name")?.extract()?, given.getattr("kind")?.extract()?);
        Ok(match &*kind {
            "end" => Measure::end(&name),
            "largest" => Measure::largest(&name),
            "smallest" => Measure::smallest(&name),
            "mean" => Measure::mean(&name),
            "integral" => Measure::integral(&name),
            "reaches" => {
                let way: String = given.getattr("way")?.extract()?;
                let way = match &*way {
                    "either" => Way::Either,
                    "rising" => Way::Rising,
                    "falling" => Way::Falling,
                    other => return Err(unknown("way to meet a value", other)),
                };
                Measure::reaches_from(&name, given.getattr("level")?.extract()?, way)
            }
            other => return Err(unknown("measure", other)),
        })
    }

    fn function(&mut self, given: &Bound<'_, PyAny>) -> Measure {
        let py = given.py();
        if let Some((name, _)) = self.functions.iter().find(|(_, own)| own.bind(py).is(given)) {
            return Measure::function(name);
        }
        let own = given.getattr("__name__").and_then(|name| name.extract::<String>());
        let own = own.unwrap_or_else(|_| "function".to_owned());
        // Several can have the same name, such as `<lambda>`.
        let is_free = |name: &String| self.functions.iter().all(|(other, _)| other != name);
        let names = (2..).map(|number| format!("{own} {number}"));
        let name = std::iter::once(own.clone()).chain(names).find(is_free).unwrap_or(own);
        self.functions.push((name.clone(), given.clone().unbind()));
        Measure::function(&name)
    }

    /// The parameters of a design by name. Parts are named.
    fn design<'py>(&self, py: Python<'py>, values: &[f64]) -> PyResult<Bound<'py, PyDict>> {
        let design = PyDict::new(py);
        for (own, value) in self.problem.parameters.iter().zip(values) {
            let part = match &own.values {
                DesignValues::Parts(parts) => {
                    parts.iter().zip(0_u32..).find(|(_, number)| f64::from(*number) == *value)
                }
                _ => None,
            };
            match part {
                Some((part, _)) => design.set_item(&own.name, &part.name)?,
                None => design.set_item(&own.name, value)?,
            }
        }
        Ok(design)
    }
}

/// Names with numbers.
struct Values(Vec<(String, f64)>);

impl<'py> FromPyObject<'_, 'py> for Values {
    type Error = PyErr;

    fn extract(object: Borrowed<'_, 'py, PyAny>) -> PyResult<Self> {
        items(&object).map(Self)
    }
}

/// A `DesignParameter` of Python.
fn parameter(given: &Bound<'_, PyAny>) -> PyResult<DesignParameter> {
    check_class(given, "DesignParameter", "a `DesignParameter`")?;
    let (name, kind): (String, String) =
        (given.getattr("name")?.extract()?, given.getattr("kind")?.extract()?);
    let (values, guess) = (given.getattr("values")?, given.getattr("guess")?);
    let mut own = match &*kind {
        "between" => {
            let (lower, upper) = values.extract()?;
            DesignParameter::between(&name, lower, upper)
        }
        "whole" => {
            let (lower, upper) = values.extract()?;
            DesignParameter::whole(&name, lower, upper)
        }
        "list" => DesignParameter::list(&name, &values.extract::<Floats>()?.0),
        "parts" => {
            let parts = values.try_iter()?.map(|given| part(&given?));
            let parts = parts.collect::<PyResult<Vec<Part>>>()?;
            let wanted: Option<String> = guess.extract()?;
            let number = |wanted: String| {
                let found = (0_u32..).zip(&parts).find(|(_, own)| own.name == wanted);
                found.map(|(number, _)| f64::from(number)).ok_or_else(|| unknown("part", &wanted))
            };
            let number = wanted.map(number).transpose()?;
            let mut own = DesignParameter::parts(&name, parts);
            own.guess = number;
            return Ok(own);
        }
        other => return Err(unknown("kind of parameter", other)),
    };
    own.guess = guess.extract()?;
    Ok(own)
}

fn part(given: &Bound<'_, PyAny>) -> PyResult<Part> {
    check_class(given, "Part", "a `Part`")?;
    let mut own = Part::new(&given.getattr("name")?.extract::<String>()?, &[]);
    own.values = items(&given.getattr("values")?)?;
    own.settings = pairs(Some(&given.getattr("settings")?))?;
    Ok(own)
}

// --- The search

/// How to search, as both methods take it.
pub struct Search {
    pub options: OptimiseOptions,
    progress: Option<Py<PyAny>>,
    failed: Failed,
}

/// The first exception of a function of the program.
type Failed = Arc<Mutex<Option<PyErr>>>;

/// Keeps an exception, which ends the search.
fn fail(failed: &Failed, stop: &analysis::Stop, error: PyErr) {
    let mut first = failed.lock().unwrap_or_else(PoisonError::into_inner);
    let spare = if first.is_none() { first.replace(error) } else { Some(error) };
    drop(first);
    stop.stop();
    // The end of an exception can run any code and let other threads go on, which
    // may want the lock above.
    drop(spare);
}

/// What the thread that searches tells the one that waits for it.
enum News {
    Progress(SearchProgress),
    Ended,
}

/// Tells that the search has ended, also after a panic.
struct Farewell(Sender<News>);

impl Drop for Farewell {
    fn drop(&mut self) {
        let _ = self.0.send(News::Ended);
    }
}

impl Search {
    pub fn new(
        mut options: OptimiseOptions,
        stop: Option<&Bound<'_, Stop>>,
        progress: Option<&Bound<'_, PyAny>>,
    ) -> PyResult<Self> {
        if let Some(stop) = stop {
            options.stop = stop.get().0.clone();
        }
        if let Some(function) = progress {
            check_callable("progress", function)?;
        }
        let progress = progress.map(|own| own.clone().unbind());
        Ok(Self { options, progress, failed: Failed::default() })
    }

    /// The functions of a question for the engine. They get a copy of the run
    /// with the functions that belong to it.
    pub fn functions(
        &self,
        py: Python<'_>,
        question: &Question,
        owned: &Owned,
    ) -> Vec<(String, RunFunction)> {
        let made = |(name, function): &(String, Py<PyAny>)| {
            let (function, owned) = (function.clone_ref(py), owned.clone_ref(py));
            let (failed, stop) = (Arc::clone(&self.failed), self.options.stop.clone());
            let ask: RunFunction = Arc::new(move |run: &session::Simulation| {
                let run = run.duplicate()?;
                Python::attach(|py| {
                    let run = Simulation::new(run, owned.clone_ref(py));
                    function.call1(py, (run,)).and_then(|value| value.extract::<f64>(py)).map_err(
                        |error| {
                            let text = error.to_string();
                            fail(&failed, &stop, error);
                            Diagnostic::error("host-function-failed", text).into()
                        },
                    )
                })
            });
            (name.clone(), ask)
        };
        question.functions.iter().map(made).collect()
    }

    /// Searches on another thread, without the lock of the interpreter. This
    /// thread calls the function for progress and handles signals.
    ///
    /// Raises what a function or a signal raised.
    pub fn run<T: Send>(
        &self,
        py: Python<'_>,
        question: &Question,
        work: impl FnOnce(&OptimiseOptions) -> T + Send,
    ) -> PyResult<T> {
        let (sender, receiver) = channel();
        let mut options = self.options.clone();
        if self.progress.is_some() {
            let sender = sender.clone();
            options.progress = Some(Arc::new(move |own| {
                let _ = sender.send(News::Progress(own.clone()));
            }));
        }
        let farewell = Farewell(sender);
        let done = py.detach(move || {
            thread::scope(|scope| {
                let search = scope.spawn(move || {
                    let _farewell = farewell;
                    work(&options)
                });
                self.wait(question, &receiver);
                search.join()
            })
        });
        let failed = self.failed.lock().unwrap_or_else(PoisonError::into_inner).take();
        if let Some(error) = failed {
            return Err(error);
        }
        done.map_err(|_| panicked(py))
    }

    /// Waits for the end of the search.
    fn wait(&self, question: &Question, news: &Receiver<News>) {
        let mut asked = Instant::now();
        loop {
            let mut latest = None;
            let mut ended = match news.recv_timeout(PAUSE) {
                Ok(News::Progress(own)) => {
                    latest = Some(own);
                    false
                }
                Ok(News::Ended) | Err(RecvTimeoutError::Disconnected) => true,
                Err(RecvTimeoutError::Timeout) => false,
            };
            // A function that takes long gets only the latest news.
            while let Ok(own) = news.try_recv() {
                match own {
                    News::Progress(own) => latest = Some(own),
                    News::Ended => ended = true,
                }
            }
            let is_failed = || self.failed.lock().unwrap_or_else(PoisonError::into_inner).is_some();
            let latest = latest.filter(|_| !is_failed());
            if latest.is_some() || asked.elapsed() >= PAUSE {
                let told = Python::attach(|py| {
                    py.check_signals()?;
                    latest.map_or(Ok(()), |own| self.tell(py, question, &own))
                });
                if let Err(error) = told {
                    fail(&self.failed, &self.options.stop, error);
                }
                asked = Instant::now();
            }
            if ended {
                return;
            }
        }
    }

    fn tell(&self, py: Python<'_>, question: &Question, own: &SearchProgress) -> PyResult<()> {
        let Some(function) = &self.progress else { return Ok(()) };
        let known = (!own.design.is_empty()).then_some(&own.design);
        let design = known.map(|values| question.design(py, values)).transpose()?;
        let fields = (own.runs, own.failed, own.goal, own.kept, design);
        function.call1(py, (make(py, "SearchProgress", fields)?,)).map(drop)
    }
}

// --- The answer

/// An `Optimum`.
pub fn optimum<'py>(
    py: Python<'py>,
    question: &Question,
    own: &session::Optimum,
) -> PyResult<Bound<'py, PyAny>> {
    let failure = |own: &session::FailedDesign| {
        let fields = (question.design(py, &own.values)?, own.case, messages(py, &own.errors)?);
        make(py, "FailedDesign", fields)
    };
    let ending = match own.ending {
        Ending::Complete => "complete",
        Ending::Settled => "settled",
        Ending::RunsUsed => "runs-used",
        Ending::Stopped => "stopped",
        _ => return Err(PyTypeError::new_err("this way to end has no name")),
    };
    let (coverage, combinations) = match own.coverage {
        Coverage::All(count) => ("all", Some(count)),
        Coverage::Each(count) => ("each", Some(count)),
        _ => ("searched", None),
    };
    let head = (all(&own.designs, |own| design(py, own))?, own.conflict.clone());
    let tail = (all(&own.failures, failure)?, messages(py, &own.notes)?, own.to_string());
    let fields = (
        head.0,
        head.1,
        ending,
        coverage,
        combinations,
        own.starts,
        own.reached,
        own.runs,
        own.failed,
        tail.0,
        tail.1,
        tail.2,
    );
    make(py, "Optimum", fields)
}

fn all<'py, T>(
    list: &[T],
    convert: impl Fn(&T) -> PyResult<Bound<'py, PyAny>>,
) -> PyResult<Vec<Bound<'py, PyAny>>> {
    list.iter().map(convert).collect()
}

fn design<'py>(py: Python<'py>, own: &session::FoundDesign) -> PyResult<Bound<'py, PyAny>> {
    let reading = |own: &session::Reading| make(py, "Reading", (own.value, own.time));
    let neighbour = |own: &session::Neighbour| {
        make(py, "Neighbour", (own.value, own.part.as_deref(), own.goals.clone(), own.kept))
    };
    let parameter = |own: &session::FoundParameter| {
        let at = own.at.map(|end| if end == RangeEnd::Lower { "lowest" } else { "highest" });
        let neighbours = all(&own.neighbours, neighbour)?;
        let (part, slopes) = (own.part.as_deref(), own.slopes.clone());
        let fields = (&own.name, &own.unit, own.value, part, at, slopes, neighbours);
        make(py, "FoundParameter", fields)
    };
    let goal = |own: &session::FoundGoal| {
        make(py, "FoundGoal", (own.value, own.case, all(&own.readings, reading)?))
    };
    let limit = |own: &session::FoundLimit| {
        let readings = all(&own.readings, reading)?;
        let fields = (&own.text, readings, own.kept, own.case, own.margin, own.decides, own.price);
        make(py, "FoundLimit", fields)
    };
    let fields = (
        all(&own.parameters, parameter)?,
        all(&own.goals, goal)?,
        all(&own.limits, limit)?,
        own.kept,
    );
    make(py, "FoundDesign", fields)
}

/// The answer to a question, or its error.
pub fn answer<'py>(
    py: Python<'py>,
    question: &Question,
    found: Outcome<session::Optimum>,
) -> PyResult<Bound<'py, PyAny>> {
    optimum(py, question, &found.map_err(|error| crate::error::raise(py, &error))?)
}
