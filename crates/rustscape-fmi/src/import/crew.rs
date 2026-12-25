//! All instances of units in one run.

use std::collections::BTreeSet;
use std::fmt;
use std::sync::{Arc, Mutex, PoisonError};

use rustscape_ir::{Diagnostic, ExprId, HostError, HostId, Model, Op};
use rustscape_solve::{Companion, Failure, HostFunctions, Place, Read, Simulator};

use super::Imported;
use super::runner::{Mark, Runner};
use super::text::{EPOCH, Function, INSTANCE};

/// Which units a model contains, and where.
#[derive(Debug, Clone, Default)]
pub struct Units {
    /// The unit and the path in the model, by the number of the instance.
    members: Vec<(Arc<Imported>, String)>,
    /// What the host functions of the model mean, in their order.
    functions: Vec<Option<Function>>,
    /// The parameters that a unit gets at the start or at an event.
    given: BTreeSet<String>,
}

/// The instances of one run, from [`Units::attach`].
#[derive(Debug, Clone)]
pub struct Attached {
    crew: Arc<Crew>,
    functions: Arc<[Option<Function>]>,
}

struct Crew {
    runners: Vec<Mutex<Runner>>,
    /// The names of the variables with the epochs.
    epochs: Vec<String>,
    /// The paths before the names of variables.
    paths: Vec<String>,
}

/// The names of all parameters that the first epoch depends on.
fn given(model: &Model, functions: &[Option<Function>]) -> BTreeSet<String> {
    let graph = &model.graph;
    let is_open = |id: &ExprId| match graph.op(*id) {
        Op::Call(host, _) => functions[host.index()] == Some(Function::Open),
        _ => false,
    };
    let count = u32::try_from(graph.len()).unwrap_or(u32::MAX);
    let mut roots: Vec<ExprId> = (0..count).map(ExprId::from_index).filter(is_open).collect();
    let mut names = BTreeSet::new();
    while !roots.is_empty() {
        let mut next = Vec::new();
        for id in graph.reachable(&roots) {
            let Op::Parameter(parameter) = graph.op(id) else { continue };
            let parameter = &model.parameters[parameter.index()];
            // The value of a parameter can depend on others.
            if names.insert(parameter.name.clone()) {
                next.extend(parameter.value);
            }
        }
        roots = next;
    }
    names
}

impl Units {
    /// Finds the units in a model and numbers their instances.
    #[must_use]
    pub fn find(model: &mut Model, known: &[Arc<Imported>]) -> Self {
        let mut members = Vec::new();
        for parameter in &mut model.parameters {
            let (path, name) = parameter.name.rsplit_once('.').unwrap_or(("", &parameter.name));
            let Some(name) = name.strip_suffix(INSTANCE) else { continue };
            let Some(unit) = known.iter().find(|unit| unit.name == name) else { continue };
            #[allow(clippy::cast_precision_loss, reason = "it is a small count")]
            let number = model.graph.constant(members.len() as f64);
            members.push((Arc::clone(unit), path.to_owned()));
            parameter.value = Some(number);
        }
        let meaning = |host: &str| {
            let (name, function) = host.split_once('.')?;
            let unit = known.iter().find(|unit| unit.name == name)?;
            let position = unit.text.functions.iter().position(|own| own.name == function)?;
            Some(unit.text.meanings[position])
        };
        let functions: Vec<_> = model.hosts.iter().map(|host| meaning(&host.name)).collect();
        let given = given(model, &functions);
        Self { members, functions, given }
    }

    /// Whether a parameter acts through a unit, which gives no slopes for it.
    #[must_use]
    pub fn takes(&self, parameter: &str) -> bool {
        self.given.contains(parameter)
    }

    /// Whether the model contains none.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.members.is_empty()
    }

    /// Whether a host function of the model, by its position, belongs to a unit.
    #[must_use]
    pub fn supplies(&self, host: usize) -> bool {
        self.functions.get(host).is_some_and(Option::is_some)
    }

    /// Makes instances for a run that has not started, together with the other
    /// host functions of the model. Code of the units runs when the run starts.
    pub fn attach(&self, run: &mut Simulator, others: Option<HostFunctions>) -> Attached {
        let runner = |(unit, path): &(Arc<Imported>, String)| {
            Mutex::new(Runner::new(Arc::clone(unit), path.clone()))
        };
        let before =
            |path: &String| if path.is_empty() { String::new() } else { format!("{path}.") };
        let paths: Vec<String> = self.members.iter().map(|(_, path)| before(path)).collect();
        let crew = Arc::new(Crew {
            runners: self.members.iter().map(runner).collect(),
            epochs: paths.iter().map(|path| format!("{path}{EPOCH}")).collect(),
            paths,
        });
        let attached =
            Attached { crew: Arc::clone(&crew), functions: self.functions.as_slice().into() };
        run.set_host_functions(attached.functions(others));
        run.set_companion(crew);
        attached
    }

    /// The units and their places in the model.
    pub fn members(&self) -> impl Iterator<Item = (&Imported, &str)> {
        self.members.iter().map(|(unit, path)| (&**unit, &**path))
    }
}

impl Attached {
    /// The host functions for the solver, with those that do not belong to
    /// units. They can replace earlier ones during the run.
    #[must_use]
    pub fn functions(&self, others: Option<HostFunctions>) -> HostFunctions {
        let Self { crew, functions } = self.clone();
        Arc::new(move |id: HostId, arguments: &[f64], time: f64| {
            let Some(Some(function)) = functions.get(id.index()) else {
                return others.as_ref().map_or(Ok(f64::NAN), |others| others(id, arguments, time));
            };
            let Some((number, arguments)) = arguments.split_first() else { return Ok(f64::NAN) };
            #[allow(
                clippy::cast_possible_truncation,
                clippy::cast_sign_loss,
                reason = "it is a small count"
            )]
            let Some(runner) = crew.runners.get(*number as usize) else { return Ok(f64::NAN) };
            let mut runner = runner.lock().unwrap_or_else(PoisonError::into_inner);
            let result = runner.call(*function, arguments, time);
            result.map_err(|message| HostError::from(Failure(message)))
        })
    }
}

impl fmt::Debug for Crew {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Crew").field("epochs", &self.epochs).finish_non_exhaustive()
    }
}

impl Crew {
    fn each<T>(
        &self,
        mut ask: impl FnMut(usize, &mut Runner) -> Result<T, Diagnostic>,
    ) -> Result<Vec<T>, Diagnostic> {
        let runners = self.runners.iter().enumerate();
        runners
            .map(|(k, runner)| ask(k, &mut runner.lock().unwrap_or_else(PoisonError::into_inner)))
            .collect()
    }
}

impl Companion for Crew {
    fn begin(&self) {
        let _ = self.each(|_, runner| {
            runner.begin();
            Ok(())
        });
    }

    fn mark(&self) -> Place {
        let marks: Vec<Mark> = self.each(|_, runner| Ok(runner.mark())).unwrap_or_default();
        Arc::new(marks)
    }

    fn rewind(&self, place: &Place) -> Result<(), Diagnostic> {
        let marks = place.downcast_ref::<Vec<Mark>>();
        let Some(marks) = marks.filter(|marks| marks.len() == self.runners.len()) else {
            let text = "this snapshot was made without the units of the model";
            return Err(Diagnostic::error("wrong-snapshot", text));
        };
        // All or none return.
        self.each(|k, runner| runner.can_rewind(&marks[k]))?;
        self.each(|k, runner| {
            runner.rewind(&marks[k]);
            Ok(())
        })?;
        Ok(())
    }

    fn horizon(&self, time: f64, read: Read<'_>) -> Result<f64, Diagnostic> {
        let times = self.each(|k, runner| runner.horizon(time, read(&self.epochs[k])))?;
        Ok(times.into_iter().fold(f64::INFINITY, f64::min))
    }

    fn accept(&self, time: f64, read: Read<'_>) -> Result<bool, Diagnostic> {
        let events = self.each(|k, runner| {
            let own = |name: &str| read(&format!("{}{name}", self.paths[k]));
            runner.accept(time, read(&self.epochs[k]), &own)
        })?;
        Ok(events.contains(&true))
    }

    /// A unit that wants to end makes the run fail.
    fn can_stop(&self) -> bool {
        false
    }
}
