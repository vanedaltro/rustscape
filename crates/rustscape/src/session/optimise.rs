//! The best design of a model.

use std::collections::BTreeMap;
use std::sync::{Arc, Mutex, PoisonError};

use super::simulation::Supplied;
use super::{Channel, CompileOptions, CompiledModel, Options, Outcome, Project, Simulation};
use crate::Diagnostic;
use crate::analysis::{
    self, DesignParameter, DesignProblem, DesignValues, Experiment, MeasureKind, OptimiseOptions,
    Optimum, Part, SearchStep, SearchSteps, Workshop,
};
use crate::solver::{Progress as Ended, Simulator};

type Messages<T> = Result<T, Vec<Diagnostic>>;

/// Makes a number of a finished run, for a goal or a limit that no measure
/// expresses. Several threads call it at once.
pub type RunFunction = Arc<dyn Fn(&Simulation) -> Outcome<f64> + Send + Sync>;

/// A question about a design whose models may have to be built for it.
///
/// Parameters with a range become adjustable. So do whole numbers, lists and parts
/// where the model permits it. For others, such as the size of an array or a
/// parameter with a text for its value, a model is built and compiled for each
/// choice. This can take much longer than its run, so such lists should be short.
#[derive(Clone, Default)]
pub struct DesignStudy {
    /// The component, or none for the only one.
    pub component: Option<String>,
    /// Values of other parameters, as for [`Project::model`].
    pub overrides: Vec<(String, String)>,
    /// How each model is compiled.
    pub compile: CompileOptions,
    /// How each model runs. What it records matters only for functions.
    pub run: Options,
    /// What can be chosen, what for, and what must hold.
    pub problem: DesignProblem,
    /// How to search.
    pub search: OptimiseOptions,
    /// Functions for measures of the kind [`MeasureKind::Function`], by name.
    pub functions: Vec<(String, RunFunction)>,
}

/// What runs of one model need besides the experiment.
#[derive(Clone)]
struct Pattern {
    model: CompiledModel,
    options: Options,
    supplied: Supplied,
    experiment: Experiment,
}

impl Pattern {
    fn new(simulation: &Simulation) -> Messages<Self> {
        Ok(Self {
            model: simulation.model().clone(),
            options: simulation.options().clone(),
            supplied: simulation.supplied.clone(),
            experiment: simulation.experiment()?,
        })
    }

    /// Does a run and asks functions about it.
    fn drive(
        &self,
        functions: &[(String, RunFunction)],
        mut run: Simulator,
        names: &[&str],
        look: &mut dyn FnMut(&Simulator) -> Messages<()>,
    ) -> Messages<Vec<f64>> {
        let stop = self.experiment.stop;
        if names.is_empty() {
            run.start(&self.experiment.start)?;
            while run.advance(stop)? == Ended::Paused {}
            look(&run)?;
            return Ok(Vec::new());
        }
        let made = Simulation::around(self.model.clone(), self.options.clone(), run)?;
        let mut made = made.with_functions(&self.supplied);
        let plain = |error: super::Error| error.messages().to_vec();
        while made.advance_to(stop).map_err(plain)? == Ended::Paused {}
        look(&made.run)?;
        let ask = |name: &&str| {
            let function = functions.iter().find(|(own, _)| own == name);
            let (_, function) = function.ok_or_else(|| vec![no_function(name)])?;
            function(&made).map_err(plain)
        };
        names.iter().map(ask).collect()
    }
}

fn no_function(name: &str) -> Diagnostic {
    let text = format!("there is no function `{name}` for the design");
    Diagnostic::error("unknown-name", text)
}

/// Finds functions that are missing before anything is computed.
fn check_functions(problem: &DesignProblem, functions: &[(String, RunFunction)]) -> Messages<()> {
    let goals = problem.goals.iter().map(|own| &own.measure);
    let all = goals.chain(problem.limits.iter().map(|own| &own.measure));
    let missing: Vec<Diagnostic> = all
        .filter(|own| own.kind == MeasureKind::Function)
        .filter(|own| functions.iter().all(|(name, _)| *name != own.variable))
        .map(|own| no_function(&own.variable))
        .collect();
    if missing.is_empty() { Ok(()) } else { Err(missing) }
}

/// Runs of a model that stays as it is.
struct Fixed<'a> {
    pattern: Pattern,
    functions: &'a [(String, RunFunction)],
}

impl Workshop for Fixed<'_> {
    fn experiment(&self, _: &[usize]) -> Messages<Experiment> {
        Ok(self.pattern.experiment.clone())
    }

    fn drive(
        &self,
        _: &Experiment,
        _: &[usize],
        run: Simulator,
        names: &[&str],
        look: &mut dyn FnMut(&Simulator) -> Messages<()>,
    ) -> Messages<Vec<f64>> {
        self.pattern.drive(self.functions, run, names, look)
    }
}

/// How many models stay in memory for further runs.
const KEPT_MODELS: usize = 64;

/// A model, or why it cannot be built.
type Built = Messages<Arc<Pattern>>;

/// What is known about the models of a study.
pub(super) struct Workbench {
    compile: CompileOptions,
    /// The positions of the parameters that are part of the model.
    built: Vec<usize>,
    channels: Vec<Channel>,
    models: Mutex<BTreeMap<Vec<usize>, Built>>,
    /// The model as it is without a choice, for the lines in messages.
    own: CompiledModel,
    /// How many models stay in memory.
    kept: usize,
}

#[cfg(feature = "site")]
impl Workbench {
    /// The same for a study with other values, one of `count` that share the memory.
    pub(super) fn another(&self, count: usize) -> Self {
        Self {
            compile: self.compile.clone(),
            built: self.built.clone(),
            channels: self.channels.clone(),
            models: Mutex::default(),
            own: self.own.clone(),
            kept: (KEPT_MODELS / count).max(1),
        }
    }
}

/// Runs of models that are built for a choice of some parameters.
pub(super) struct Varied<'a, P> {
    pub project: &'a Project,
    pub study: &'a DesignStudy,
    pub bench: &'a Workbench,
    pub prepare: P,
}

impl<P: Fn(&mut Simulation) -> Outcome<()> + Sync> Varied<'_, P> {
    /// The pattern for a choice, which is built if it is not known.
    fn pattern(&self, choice: &[usize]) -> Built {
        let lock = || self.bench.models.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(known) = lock().get(choice) {
            return known.clone();
        }
        // Meanwhile, other threads can build other models.
        let made = self.build(choice);
        let mut models = lock();
        if models.len() >= self.bench.kept {
            models.pop_first();
        }
        models.insert(choice.to_vec(), made.clone());
        made
    }

    fn build(&self, choice: &[usize]) -> Built {
        let mut own: Vec<(String, String)> = Vec::new();
        for (position, number) in self.bench.built.iter().zip(choice) {
            let parameter = &self.study.problem.parameters[*position];
            let counted = u32::try_from(*number).map_or(f64::NAN, f64::from);
            let value = match &parameter.values {
                DesignValues::List(values) => values[*number],
                DesignValues::Whole(first, _) => whole(*first) + counted,
                _ => counted,
            };
            own.extend(texts(parameter, value, |name| self.unit(name)));
        }
        let made = || -> Outcome<Simulation> {
            let given = self.study.overrides.iter();
            let given = given.filter(|(name, _)| own.iter().all(|(other, _)| other != name));
            let overrides: Vec<(&str, &str)> =
                given.chain(&own).map(|(name, value)| (&**name, &**value)).collect();
            let model = self.project.model(self.study.component.as_deref(), &overrides)?;
            let mut simulation = model.compile(&self.bench.compile)?.simulate(&self.study.run)?;
            (self.prepare)(&mut simulation)?;
            Ok(simulation)
        };
        let simulation = made().map_err(|error| error.messages().to_vec())?;
        Pattern::new(&simulation).map(Arc::new)
    }
}

/// A whole number of a question, which has far fewer digits than a float.
#[allow(clippy::cast_precision_loss)]
fn whole(value: i64) -> f64 {
    value as f64
}

/// A value of a parameter in the SI unit, or the number of its part, as a model file has
/// it. `unit` knows the SI units of parameters.
pub(super) fn texts(
    parameter: &DesignParameter,
    value: f64,
    unit: impl Fn(&str) -> Option<String>,
) -> Vec<(String, String)> {
    let text = |name: &String, value: f64| {
        let unit = unit(name).filter(|unit| unit != "1").unwrap_or_default();
        (name.clone(), format!("{value:?} {unit}").trim_end().to_owned())
    };
    match &parameter.values {
        DesignValues::Parts(parts) => {
            let mut numbered = (0_u32..).map(f64::from).zip(parts);
            let own = numbered.find(|(number, _)| number.total_cmp(&value).is_eq());
            let Some((_, Part { values, settings, .. })) = own else { return Vec::new() };
            let values = values.iter().map(|(name, value)| text(name, *value));
            values.chain(settings.iter().cloned()).collect()
        }
        DesignValues::Whole(..) => vec![(parameter.name.clone(), value.to_string())],
        _ => vec![text(&parameter.name, value)],
    }
}

impl<P: Fn(&mut Simulation) -> Outcome<()> + Sync> Workshop for Varied<'_, P> {
    fn built(&self) -> &[usize] {
        &self.bench.built
    }

    fn unit(&self, name: &str) -> Option<String> {
        self.bench.channels.iter().find(|own| own.name == name).map(|own| own.si_unit.clone())
    }

    fn experiment(&self, choice: &[usize]) -> Messages<Experiment> {
        Ok(self.pattern(choice)?.experiment.clone())
    }

    fn drive(
        &self,
        _: &Experiment,
        choice: &[usize],
        run: Simulator,
        names: &[&str],
        look: &mut dyn FnMut(&Simulator) -> Messages<()>,
    ) -> Messages<Vec<f64>> {
        self.pattern(choice)?.drive(&self.study.functions, run, names, look)
    }
}

/// Adds the lines of the model to messages in an answer.
pub(super) fn explained(
    mut found: Optimum,
    explain: impl Fn(Vec<Diagnostic>) -> super::Error,
) -> Optimum {
    for own in &mut found.failures {
        own.errors = explain(std::mem::take(&mut own.errors)).messages().to_vec();
    }
    found
}

impl Simulation {
    /// Finds values of adjustable parameters and inputs that make a measure of a
    /// run as small or as large as possible while limits hold, all in SI units.
    ///
    /// The runs begin like this one, with its options, functions and present
    /// values. The answer is the same for any number of threads. It names what
    /// decides, how strongly the goal reacts, and how many searches agree.
    ///
    /// ```
    /// use rustscape::session::{
    ///     CompileOptions, DesignParameter, DesignProblem, Goal, Limit, Measure, OptimiseOptions,
    ///     Options, Project,
    /// };
    ///
    /// // A load that a spring pulls to its place, with a damper.
    /// let text = "
    /// component positioner
    ///   parameters
    ///     damping = {2, 'N*s/m'};
    ///   end
    ///   variables
    ///     x = {value = {0, 'm'}, priority = priority.high};
    ///     v = {value = {0, 'm/s'}, priority = priority.high};
    ///   end
    ///   equations
    ///     der(x) == v;
    ///     {1, 'kg'}*der(v) == {100, 'N/m'}*({1, 'm'} - x) - damping*v;
    ///   end
    /// end";
    /// let model = Project::from_text("positioner.scape", text).model(None, &[])?;
    /// let compiled = model.compile(&CompileOptions::adjustable(&["damping"]))?;
    /// let pattern = compiled.simulate(&Options::until(3.0))?;
    ///
    /// // It should reach 0.9 m as early as possible, but never pass 1.05 m.
    /// let problem = DesignProblem::new(
    ///     vec![DesignParameter::between("damping", 1.0, 40.0)],
    ///     Goal::small(Measure::reaches("x", 0.9)),
    /// )
    /// .subject_to(Limit::at_most(Measure::largest("x"), 1.05));
    /// let found = pattern.optimise(&problem, &OptimiseOptions::default())?;
    ///
    /// // An overshoot of 5 % belongs to a damping ratio of 0.690.
    /// let best = found.best();
    /// assert!(best.kept && best.limits[0].decides, "{found}");
    /// assert!((best.value("damping").unwrap() / 20.0 - 0.690).abs() < 1e-3);
    /// # Ok::<(), rustscape::session::Error>(())
    /// ```
    ///
    /// # Errors
    ///
    /// Fails if a name is unknown or the question makes no sense, if no design at
    /// all could be computed, or if the search was stopped before the first one.
    /// If no design keeps all limits, this is an answer and no error.
    pub fn optimise(&self, problem: &DesignProblem, options: &OptimiseOptions) -> Outcome<Optimum> {
        self.optimise_with(problem, options, &[])
    }

    /// Like [`optimise`](Self::optimise), with functions for measures of the kind
    /// [`MeasureKind::Function`]. They look at each finished run, which has
    /// recorded what the options of this simulation say. Such a search has no
    /// derivatives and needs many more runs.
    ///
    /// # Errors
    ///
    /// Fails like `optimise`, or if there is no function with a name.
    pub fn optimise_with(
        &self,
        problem: &DesignProblem,
        options: &OptimiseOptions,
        functions: &[(String, RunFunction)],
    ) -> Outcome<Optimum> {
        let source = self.model().source();
        let found = check_functions(problem, functions)
            .and_then(|()| Pattern::new(self))
            .map(|mut pattern| {
                let chosen = problem.parameters.iter().flat_map(names);
                let given = problem.cases.iter().flat_map(|own| &own.values);
                pattern.supplied.release(chosen.chain(given.map(|(name, _)| name.as_str())));
                Fixed { pattern, functions }
            })
            .and_then(|own| analysis::optimise(&own, problem, options));
        let found = found.map_err(|errors| source.explain(errors))?;
        Ok(explained(found, |errors| source.explain(errors)))
    }
}

/// The names that a parameter of a design gives values to.
fn names(parameter: &DesignParameter) -> Vec<&str> {
    let DesignValues::Parts(parts) = &parameter.values else { return vec![&parameter.name] };
    let values = parts.iter().flat_map(|own| own.values.iter().map(|(name, _)| name.as_str()));
    let settings = parts.iter().flat_map(|own| own.settings.iter().map(|(name, _)| name.as_str()));
    let mut names: Vec<&str> = values.chain(settings).collect();
    names.sort_unstable();
    names.dedup();
    names
}

impl Project {
    /// Finds the best design among parts, lists and ranges; see
    /// [`Simulation::optimise`]. Models are built again for what cannot change in a
    /// model that is ready to run.
    ///
    /// ```
    /// use rustscape::session::{
    ///     DesignParameter, DesignProblem, DesignStudy, Goal, Limit, Measure, Options, Part,
    ///     Project,
    /// };
    ///
    /// // A resistor that heats a block with a current from a table of supplies.
    /// let text = "
    /// component heater
    ///   parameters
    ///     R = {1, 'Ohm'};
    ///     i = {1, 'A'};
    ///     price = 1;
    ///   end
    ///   variables
    ///     T = {value = {20, 'K'}, priority = priority.high};
    ///     cost = 1;
    ///   end
    ///   equations
    ///     {50, 'J/K'}*der(T) == R*i^2 - {0.1, 'W/K'}*(T - {20, 'K'});
    ///     cost == price + R/{10, 'Ohm'};
    ///   end
    /// end";
    /// let supply = |name: &str, current: &str, price: f64| {
    ///     Part::new(name, &[("price", price)]).with("i", current)
    /// };
    /// let study = DesignStudy {
    ///     problem: DesignProblem::new(
    ///         vec![
    ///             DesignParameter::parts(
    ///                 "supply",
    ///                 vec![supply("A", "500 mA", 1.0), supply("B", "1 A", 2.0)],
    ///             ),
    ///             DesignParameter::list("R", &[4.7, 10.0, 22.0, 47.0]),
    ///         ],
    ///         Goal::small(Measure::end("cost")),
    ///     )
    ///     .subject_to(Limit::at_least(Measure::end("T"), 60.0)),
    ///     run: Options::until(600.0),
    ///     ..DesignStudy::default()
    /// };
    /// let found = Project::from_text("heater.scape", text).optimise(&study)?;
    ///
    /// // With 500 mA, it would need the dear resistor of 47 Ohm.
    /// let best = found.best();
    /// assert_eq!(best.parameters[0].part.as_deref(), Some("B"));
    /// assert_eq!(best.value("R"), Some(10.0));
    /// # Ok::<(), rustscape::session::Error>(())
    /// ```
    ///
    /// # Errors
    ///
    /// Fails like [`Simulation::optimise`], or if the first model cannot be built.
    /// A choice that gives no model counts as a design that failed.
    pub fn optimise(&self, study: &DesignStudy) -> Outcome<Optimum> {
        self.optimise_with(study, |_| Ok(()))
    }

    /// Like [`optimise`](Self::optimise), but prepares each simulation first, for
    /// example with functions for its inputs.
    ///
    /// # Errors
    ///
    /// Fails like `optimise`.
    pub fn optimise_with(
        &self,
        study: &DesignStudy,
        prepare: impl Fn(&mut Simulation) -> Outcome<()> + Sync,
    ) -> Outcome<Optimum> {
        let bench = self.workbench(study)?;
        let varied = Varied { project: self, study, bench: &bench, prepare };
        let found = analysis::optimise(&varied, &study.problem, &study.search);
        let source = bench.own.source();
        let found = found.map_err(|errors| source.explain(errors))?;
        Ok(explained(found, |errors| source.explain(errors)))
    }

    /// Prepares a search that is computed in steps, for programs that must do other
    /// work meanwhile without a thread for it; see [`DesignSearch`].
    ///
    /// # Errors
    ///
    /// Fails if the first model cannot be built.
    pub fn search(&self, study: DesignStudy) -> Outcome<DesignSearch> {
        let bench = self.workbench(&study)?;
        Ok(DesignSearch { project: self.clone(), study, bench, steps: SearchSteps::default() })
    }

    /// Decides which parameters stay adjustable in one model.
    pub(super) fn workbench(&self, study: &DesignStudy) -> Outcome<Workbench> {
        check_functions(&study.problem, &study.functions)?;
        let overrides: Vec<(&str, &str)> =
            study.overrides.iter().map(|(name, value)| (&**name, &**value)).collect();
        let model = self.model(study.component.as_deref(), &overrides)?;
        let channels = model.parameters();
        let mut compile = study.compile.clone();
        let is_parameter = |name: &str| channels.iter().any(|own| own.name == name);
        let add = |list: &mut Vec<String>, name: &str| {
            if is_parameter(name) && list.iter().all(|own| own != name) {
                list.push(name.to_owned());
            }
        };
        let cases = study.problem.cases.iter().flat_map(|own| &own.values);
        cases.for_each(|(name, _)| add(&mut compile.adjustable, name));
        let mut built = Vec::new();
        for (position, own) in study.problem.parameters.iter().enumerate() {
            let mut wanted = compile.clone();
            for name in names(own) {
                add(&mut wanted.adjustable, name);
            }
            let ranged = matches!(own.values, DesignValues::Between(..));
            let texts = matches!(&own.values, DesignValues::Parts(parts)
                if parts.iter().any(|part| !part.settings.is_empty()));
            // A range that cannot be adjustable is an error with a reason.
            if ranged || !texts && model.compile(&wanted).is_ok() {
                compile = wanted;
            } else {
                built.push(position);
            }
        }
        let compiled = model.compile(&compile)?;
        Ok(Workbench {
            compile,
            built,
            channels,
            models: Mutex::default(),
            own: compiled,
            kept: KEPT_MODELS,
        })
    }
}

/// The search of [`Project::optimise`] in steps. The answer is the same, however
/// many steps there are.
///
/// ```
/// use rustscape::session::{
///     DesignParameter, DesignProblem, DesignStudy, Goal, Measure, Options, Project, SearchStep,
/// };
///
/// // The power of a load is the largest if its resistance is that of the source.
/// let text = "
/// component load
///   parameters
///     R = {1, 'Ohm'};
///   end
///   variables
///     P = {0, 'W'};
///   end
///   equations
///     P == R*({10, 'V'}/(R + {50, 'Ohm'}))^2;
///   end
/// end";
/// let study = DesignStudy {
///     problem: DesignProblem::new(
///         vec![DesignParameter::between("R", 1.0, 1000.0)],
///         Goal::large(Measure::end("P")),
///     ),
///     run: Options::until(0.0),
///     ..DesignStudy::default()
/// };
/// let mut search = Project::from_text("load.scape", text).search(study)?;
/// let found = loop {
///     match search.advance(20)? {
///         SearchStep::Paused(progress) => println!("{} runs", progress.runs),
///         SearchStep::Done(found) => break found,
///     }
/// };
/// assert!((found.best().value("R").unwrap() - 50.0).abs() < 1e-2);
/// # Ok::<(), rustscape::session::Error>(())
/// ```
pub struct DesignSearch {
    project: Project,
    study: DesignStudy,
    bench: Workbench,
    steps: SearchSteps,
}

impl DesignSearch {
    /// Goes on for about so many runs, and for one design at least. Later steps
    /// should be longer, since each looks through all runs so far.
    ///
    /// # Errors
    ///
    /// Fails like [`Project::optimise`].
    pub fn advance(&mut self, runs: usize) -> Outcome<SearchStep> {
        let Self { project, study, bench, steps } = self;
        let varied = Varied { project, study, bench, prepare: |_: &mut Simulation| Ok(()) };
        let source = bench.own.source();
        let step = steps.advance(&varied, &study.problem, &study.search, runs);
        Ok(match step.map_err(|errors| source.explain(errors))? {
            SearchStep::Done(found) => {
                SearchStep::Done(Box::new(explained(*found, |errors| source.explain(errors))))
            }
            SearchStep::Paused(progress) => SearchStep::Paused(progress),
        })
    }

    /// Ends the search: the next step returns the best design so far.
    pub fn finish(&mut self) {
        self.steps.finish();
    }
}
