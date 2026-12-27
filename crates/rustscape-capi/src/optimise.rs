//! The best design: values of parameters and inputs that make a measure of a run
//! as small or as large as possible while limits hold.
//!
//! A program first makes a question, `rustscape_design_problem`, and adds what
//! can be chosen, one or two goals, limits and cases. The answer is the same for
//! any number of threads and in every language.

use std::collections::BTreeSet;
use std::ffi::{CString, c_void};
use std::ptr;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use rustscape::analysis::Stop;
use rustscape::session::{
    Coverage, DesignCase, DesignParameter, DesignProblem, DesignStudy, DesignValues, Ending,
    FoundDesign, Goal, Limit, Measure, OptimiseOptions, Optimum, Outcome, Over, Part, RangeEnd,
    Reading, SearchProgress, Way,
};
use rustscape::{Diagnostic, HostError};

use crate::callback::{rustscape_search_function, search_progress};
use crate::foreign::{
    Give, In, Items, Made, Numbers, Out, OutText, RecordIn, RecordOut, Text, Texts, Use,
};
use crate::list::{entry, texts};
use crate::message::{Messages, rustscape_messages};
use crate::object::Opaque;
use crate::options::{compile_options, options, rustscape_compile_options, rustscape_options};
use crate::project::rustscape_project;
use crate::simulation::{Canceller, rustscape_canceller, rustscape_simulation, with_simulation};
use crate::status::{c_text, call, invalid, rustscape_status};

/// What is taken of a variable.
#[repr(i32)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum rustscape_measure_kind {
    /// Its value at the end of the run.
    End = 0,
    /// Its largest value at any time, also between the steps.
    Largest = 1,
    /// Its smallest value at any time.
    Smallest = 2,
    /// Its mean over the time of the run.
    Mean = 3,
    /// Its integral over the time of the run.
    Integral = 4,
    /// The time in seconds at which it first meets the value `level`.
    Reaches = 5,
}

/// How a variable meets a value.
#[repr(i32)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum rustscape_way {
    /// From below or from above.
    Either = 0,
    /// From below.
    Rising = 1,
    /// From above.
    Falling = 2,
}

/// What a goal means if there are several cases.
#[repr(i32)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum rustscape_over {
    /// The case in which it is worst.
    Worst = 0,
    /// The mean of all cases.
    Mean = 1,
    /// One case, which has a name.
    Case = 2,
}

/// Why a search ended.
#[repr(i32)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum rustscape_ending {
    /// Every combination was computed.
    Complete = 0,
    /// Nothing better was found near the design or by a population.
    Settled = 1,
    /// The number of runs was used up. There may be better designs nearby.
    RunsUsed = 2,
    /// It was cancelled.
    Stopped = 3,
}

/// How much of all possible designs was seen.
#[repr(i32)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum rustscape_coverage {
    /// Only some designs were computed. A better one can exist.
    Searched = 0,
    /// All combinations were computed, so no better one exists, unless it is
    /// among those whose runs failed.
    All = 1,
    /// For each combination of whole numbers, lists and parts, the best
    /// continuous parameters were searched.
    Each = 2,
}

/// A number that sums up a run. `rustscape_measure_init` sets the defaults.
#[repr(C)]
#[derive(Debug, Clone, Copy)]
pub struct rustscape_measure {
    /// The size of this struct.
    pub size: usize,
    /// The variable or adjustable parameter.
    pub name: Text,
    /// One of `rustscape_measure_kind`.
    pub kind: i32,
    /// One of `rustscape_way`, for `RUSTSCAPE_MEASURE_KIND_REACHES`.
    pub way: i32,
    /// The value to reach in SI units.
    pub level: f64,
}

/// Prepares a measure of the variable `name` with a kind, one of
/// `rustscape_measure_kind`. Pass the size of the struct. It keeps the pointer to
/// the name.
#[unsafe(no_mangle)]
pub extern "C" fn rustscape_measure_init(
    measure: RecordOut<rustscape_measure>,
    size: usize,
    name: Text,
    kind: i32,
) -> rustscape_status {
    let defaults = rustscape_measure { size, name, kind, way: 0, level: 0.0 };
    call(|| measure.begin(&defaults, size, "measure"))
}

fn measure(given: RecordIn<rustscape_measure>) -> Outcome<Measure> {
    use rustscape_measure_kind::{End, Integral, Largest, Mean, Reaches, Smallest};
    use rustscape_way::{Either, Falling, Rising};
    let own = given.get("measure")?;
    let name = own.name.get("name")?;
    let kinds = [End, Largest, Smallest, Mean, Integral, Reaches];
    let Some(kind) = kinds.into_iter().find(|kind| *kind as i32 == own.kind) else {
        return Err(invalid(format!("{} is no `rustscape_measure_kind`", own.kind)));
    };
    let Some(way) = [Either, Rising, Falling].into_iter().find(|way| *way as i32 == own.way) else {
        return Err(invalid(format!("{} is no `rustscape_way`", own.way)));
    };
    let way = match way {
        Either => Way::Either,
        Rising => Way::Rising,
        Falling => Way::Falling,
    };
    Ok(match kind {
        End => Measure::end(name),
        Largest => Measure::largest(name),
        Smallest => Measure::smallest(name),
        Mean => Measure::mean(name),
        Integral => Measure::integral(name),
        Reaches => Measure::reaches_from(name, own.level, way),
    })
}

/// A question about a design: what can be chosen, what it is for, and what must
/// hold. One thread at a time may change it.
pub struct rustscape_design_problem {
    _private: [u8; 0],
}

impl Opaque for rustscape_design_problem {
    type Value = Mutex<DesignProblem>;
    const NAME: &'static str = "design problem";
}

fn change(
    problem: Use<rustscape_design_problem>,
    body: impl FnOnce(&mut DesignProblem) -> Outcome<()>,
) -> rustscape_status {
    call(|| body(&mut locked(&*problem.get()?)))
}

fn locked(problem: &Mutex<DesignProblem>) -> MutexGuard<'_, DesignProblem> {
    problem.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Makes a question without anything in it.
#[unsafe(no_mangle)]
pub extern "C" fn rustscape_design_problem_new(
    problem: Made<rustscape_design_problem>,
) -> rustscape_status {
    call(|| {
        problem.clear("problem")?;
        problem.put(Mutex::default());
        Ok(())
    })
}

/// Adds a parameter or input that can have any value from `lower` to `upper`.
///
/// If both are positive and one is at least 100 times the other, equal steps of
/// the search are equal factors.
#[unsafe(no_mangle)]
pub extern "C" fn rustscape_design_problem_between(
    problem: Use<rustscape_design_problem>,
    name: Text,
    lower: f64,
    upper: f64,
) -> rustscape_status {
    change(problem, |own| {
        own.parameters.push(DesignParameter::between(name.get("name")?, lower, upper));
        Ok(())
    })
}

/// Adds a parameter that is a whole number from `lower` to `upper`.
#[unsafe(no_mangle)]
pub extern "C" fn rustscape_design_problem_whole(
    problem: Use<rustscape_design_problem>,
    name: Text,
    lower: i64,
    upper: i64,
) -> rustscape_status {
    change(problem, |own| {
        own.parameters.push(DesignParameter::whole(name.get("name")?, lower, upper));
        Ok(())
    })
}

/// Adds a parameter that has one of `count` values.
#[unsafe(no_mangle)]
pub extern "C" fn rustscape_design_problem_list(
    problem: Use<rustscape_design_problem>,
    name: Text,
    values: Numbers,
    count: usize,
) -> rustscape_status {
    change(problem, |own| {
        let values = values.get(count, "values")?;
        own.parameters.push(DesignParameter::list(name.get("name")?, values));
        Ok(())
    })
}

/// Adds a part, such as a motor from a catalogue, to the choice called `name`,
/// which begins with its first part.
///
/// The parameters and inputs `names` have the `values` in SI units. The parameters
/// `setting_names` get the texts `settings`, such as `4.7 kOhm`; these need
/// `rustscape_project_optimise`.
#[unsafe(no_mangle)]
pub extern "C" fn rustscape_design_problem_part(
    problem: Use<rustscape_design_problem>,
    name: Text,
    part: Text,
    names: Texts,
    values: Numbers,
    count: usize,
    setting_names: Texts,
    settings: Texts,
    setting_count: usize,
) -> rustscape_status {
    change(problem, |own| {
        let name = name.get("name")?;
        let mut part = Part::new(part.get("part")?, &pairs(&names, values, count)?);
        let setting_names = setting_names.get(setting_count, "setting_names")?;
        for (name, text) in setting_names.iter().zip(settings.get(setting_count, "settings")?) {
            part = part.with(name, text);
        }
        for parameter in &mut own.parameters {
            if let DesignValues::Parts(parts) = &mut parameter.values
                && parameter.name == name
            {
                parts.push(part);
                return Ok(());
            }
        }
        own.parameters.push(DesignParameter::parts(name, vec![part]));
        Ok(())
    })
}

fn pairs(names: &Texts, values: Numbers, count: usize) -> Outcome<Vec<(&str, f64)>> {
    let names = names.get(count, "names")?;
    Ok(names.into_iter().zip(values.get(count, "values")?.iter().copied()).collect())
}

/// Says where the first start begins for a parameter that was added: a value in
/// SI units, or the number of a part, the first of which is 0. Without it, this
/// is the value that the parameter has.
#[unsafe(no_mangle)]
pub extern "C" fn rustscape_design_problem_guess(
    problem: Use<rustscape_design_problem>,
    name: Text,
    value: f64,
) -> rustscape_status {
    change(problem, |own| {
        let name = name.get("name")?;
        let Some(parameter) = own.parameters.iter_mut().find(|own| own.name == name) else {
            return Err(invalid(format!("nothing called `{name}` can be chosen in this problem")));
        };
        parameter.guess = Some(value);
        Ok(())
    })
}

/// Adds a goal. The measure shall be small, or large if `large` is not 0.
///
/// `over`, one of `rustscape_over`, says what counts if there are several cases,
/// and `case_name` names the one for `RUSTSCAPE_OVER_CASE`; otherwise it can be
/// null. With a second goal, the answer is a curve of designs of which none is
/// better than another in both.
#[unsafe(no_mangle)]
pub extern "C" fn rustscape_design_problem_goal(
    problem: Use<rustscape_design_problem>,
    measure: RecordIn<rustscape_measure>,
    large: i32,
    over: i32,
    case_name: Text,
) -> rustscape_status {
    change(problem, |own| {
        let measure = self::measure(measure)?;
        let kinds = [rustscape_over::Worst, rustscape_over::Mean, rustscape_over::Case];
        let over = match kinds.into_iter().find(|own| *own as i32 == over) {
            Some(rustscape_over::Worst) => Over::Worst,
            Some(rustscape_over::Mean) => Over::Mean,
            Some(rustscape_over::Case) => Over::Case(case_name.get("case_name")?.to_owned()),
            None => return Err(invalid(format!("{over} is no `rustscape_over`"))),
        };
        let goal = if large == 0 { Goal::small(measure) } else { Goal::large(measure) };
        own.goals.push(goal.over(over));
        Ok(())
    })
}

/// Adds a limit: the measure must be between two values in SI units.
///
/// `lower` is `-INFINITY` and `upper` is `INFINITY` if there is no such value.
/// `tolerance` says how far the measure may be beyond nevertheless, or is below
/// zero for the default, a part of 1e-5 of the value. `case_name` names the only
/// case for which the limit must hold, or is null for all.
#[unsafe(no_mangle)]
pub extern "C" fn rustscape_design_problem_limit(
    problem: Use<rustscape_design_problem>,
    measure: RecordIn<rustscape_measure>,
    lower: f64,
    upper: f64,
    tolerance: f64,
    case_name: Text,
) -> rustscape_status {
    change(problem, |own| {
        let limit = Limit::between(self::measure(measure)?, lower, upper);
        let case = case_name.optional("case_name")?.map(str::to_owned);
        own.limits.push(Limit {
            lower: Some(lower).filter(|lower| *lower != f64::NEG_INFINITY),
            upper: Some(upper).filter(|upper| *upper != f64::INFINITY),
            // What is not a number is refused later.
            tolerance: (tolerance.is_nan() || tolerance >= 0.0).then_some(tolerance),
            case,
            ..limit
        });
        Ok(())
    })
}

/// Adds a situation in which the design has to work, with `count` parameters and
/// inputs that have other values in SI units there.
#[unsafe(no_mangle)]
pub extern "C" fn rustscape_design_problem_case(
    problem: Use<rustscape_design_problem>,
    case_name: Text,
    names: Texts,
    values: Numbers,
    count: usize,
) -> rustscape_status {
    change(problem, |own| {
        let values = pairs(&names, values, count)?;
        own.cases.push(DesignCase::new(case_name.get("case_name")?, &values));
        Ok(())
    })
}

/// Releases a question.
#[unsafe(no_mangle)]
pub extern "C" fn rustscape_design_problem_release(
    problem: Give<rustscape_design_problem>,
) -> rustscape_status {
    call(|| problem.release())
}

/// How far a search has come.
#[repr(C)]
#[derive(Debug, Clone, Copy)]
pub struct rustscape_search_progress {
    /// The size of this struct.
    pub size: usize,
    /// How many runs have ended.
    pub runs: usize,
    /// How many of them failed.
    pub failed: usize,
    /// The first goal of the best design so far in SI units, or NaN if there is
    /// none yet or this is a time that never came.
    pub goal: f64,
    /// The parameters of this design in the order of the question, in SI units. For
    /// parts, it is their number.
    pub design: Numbers,
    /// How many there are: 0 if there is no design yet.
    pub design_count: usize,
    /// 1 if there is a design.
    pub is_found: i32,
    /// 1 if this design keeps all limits.
    pub kept: i32,
}

/// How to search. `threads`, `progress` and `canceller` do not change the answer,
/// unless the search is cancelled.
#[repr(C)]
#[derive(Debug, Clone, Copy)]
pub struct rustscape_optimise_options {
    /// The size of this struct.
    pub size: usize,
    /// From how many places the search with derivatives starts. Default: 8.
    pub starts: usize,
    /// Chooses the random numbers. Default: 1.
    pub seed: u64,
    /// About how many runs the search may take. Default: 20000.
    pub runs: usize,
    /// Up to so many combinations of whole numbers, lists and parts are all
    /// computed. Default: 10000.
    pub combinations: usize,
    /// How many designs a curve for two goals has. Default: 11.
    pub points: usize,
    /// A search ends when parameters change by less than this part of their
    /// range. Default: 1e-6.
    pub tolerance: f64,
    /// Number of threads, or 0 for one on each processor, the default.
    pub threads: usize,
    /// Ends the search early from another thread or from `progress`, or null. The
    /// best design so far is then the answer. It must come from
    /// `rustscape_canceller_new`.
    pub canceller: In<rustscape_canceller>,
    /// Is told how far the search has come, or null. It is called by one thread at
    /// a time, which need not be the one that began the search.
    pub progress: rustscape_search_function,
    /// Is passed to `progress`.
    pub user: *mut c_void,
}

/// Sets the defaults. Pass the size of the struct.
#[unsafe(no_mangle)]
pub extern "C" fn rustscape_optimise_options_init(
    options: RecordOut<rustscape_optimise_options>,
    size: usize,
) -> rustscape_status {
    call(|| {
        let own = OptimiseOptions::default();
        let defaults = rustscape_optimise_options {
            size,
            starts: own.starts,
            seed: own.seed,
            runs: own.runs,
            combinations: own.combinations,
            points: own.points,
            tolerance: own.tolerance,
            threads: own.threads,
            canceller: In::NONE,
            progress: None,
            user: ptr::null_mut(),
        };
        options.begin(&defaults, size, "options")
    })
}

/// Why a function for progress ended a search.
type Failure = Arc<Mutex<Option<HostError>>>;

/// Reads options for a search.
fn search(given: RecordIn<rustscape_optimise_options>) -> Outcome<(OptimiseOptions, Failure)> {
    let failure = Failure::default();
    let mut options = OptimiseOptions::default();
    let Some(own) = given.optional("options")? else { return Ok((options, failure)) };
    options.starts = own.starts;
    options.seed = own.seed;
    options.runs = own.runs;
    options.combinations = own.combinations;
    options.points = own.points;
    options.tolerance = own.tolerance;
    options.threads = own.threads;
    options.stop = match own.canceller.optional()?.as_deref() {
        None => Stop::default(),
        Some(Canceller::Study(stop)) => stop.clone(),
        Some(Canceller::Run(_)) => {
            return Err(invalid("a search needs a canceller from `rustscape_canceller_new`"));
        }
    };
    if let Some(function) = search_progress(own.progress, own.user) {
        let (stop, failure) = (options.stop.clone(), Arc::clone(&failure));
        let report = move |own: &SearchProgress| {
            let mut failure = failure.lock().unwrap_or_else(PoisonError::into_inner);
            if failure.is_some() {
                return;
            }
            let shown = rustscape_search_progress {
                size: size_of::<rustscape_search_progress>(),
                runs: own.runs,
                failed: own.failed,
                goal: own.goal.unwrap_or(f64::NAN),
                design: Numbers::of(&own.design),
                design_count: own.design.len(),
                is_found: i32::from(!own.design.is_empty()),
                kept: i32::from(own.kept),
            };
            if let Err(error) = function(&shown) {
                *failure = Some(error);
                stop.stop();
            }
        };
        options.progress = Some(Arc::new(report));
    }
    Ok((options, failure))
}

/// The answer, unless the function for progress failed.
fn answer(found: Outcome<Optimum>, failure: &Failure, cases: usize) -> Outcome<Answer> {
    if let Some(error) = failure.lock().unwrap_or_else(PoisonError::into_inner).take() {
        let text = format!("the function for progress failed: {}", error.message());
        return Err(Diagnostic::error("host-function-failed", text).caused_by(error, 0.0).into());
    }
    Ok(Answer::new(found?, cases))
}

/// Searches the best values of adjustable parameters and inputs of a simulation.
///
/// The runs begin like this one, with its options, functions and present values;
/// the simulation itself does not run. If no design keeps all limits, the answer
/// has the one that comes closest, and this is no error. `options` can be null
/// for the defaults.
#[unsafe(no_mangle)]
pub extern "C" fn rustscape_simulation_optimise(
    simulation: In<rustscape_simulation>,
    problem: In<rustscape_design_problem>,
    options: RecordIn<rustscape_optimise_options>,
    optimum: Made<rustscape_optimum>,
) -> rustscape_status {
    call(|| {
        optimum.clear("optimum")?;
        // The function for progress may use the question.
        let problem = locked(&*problem.get()?).clone();
        let (options, failure) = search(options)?;
        let found = with_simulation(simulation, |run| Ok(run.optimise(&problem, &options)))?;
        optimum.put(answer(found, &failure, problem.cases.len())?);
        Ok(())
    })
}

/// Searches the best design of a component like `rustscape_simulation_optimise`,
/// and builds models again for what cannot change in one that is ready to run,
/// such as the size of an array or a parameter with a text for its value.
///
/// `component`, `names`, `values` and `count` are as for
/// `rustscape_project_model`. What can be chosen becomes adjustable by itself. Each
/// of the three kinds of options can be null.
#[unsafe(no_mangle)]
pub extern "C" fn rustscape_project_optimise(
    project: In<rustscape_project>,
    component: Text,
    names: Texts,
    values: Texts,
    count: usize,
    problem: In<rustscape_design_problem>,
    compile: RecordIn<rustscape_compile_options>,
    run: RecordIn<rustscape_options>,
    options: RecordIn<rustscape_optimise_options>,
    optimum: Made<rustscape_optimum>,
) -> rustscape_status {
    call(|| {
        optimum.clear("optimum")?;
        let names = names.get(count, "names")?.into_iter().map(str::to_owned);
        let values = values.get(count, "values")?.into_iter().map(str::to_owned);
        let (search, failure) = search(options)?;
        let study = DesignStudy {
            component: component.optional("component")?.map(str::to_owned),
            overrides: names.zip(values).collect(),
            compile: compile_options(compile)?,
            run: self::options(run)?,
            problem: locked(&*problem.get()?).clone(),
            search,
            functions: Vec::new(),
        };
        // The function for progress may use the project.
        let project = project.get()?.read().clone();
        let found = project.optimise(&study);
        optimum.put(answer(found, &failure, study.problem.cases.len())?);
        Ok(())
    })
}

/// The answer to a question about a design.
pub struct rustscape_optimum {
    _private: [u8; 0],
}

impl Opaque for rustscape_optimum {
    type Value = Answer;
    const NAME: &'static str = "best design";
}

/// An answer with what C programs need.
#[derive(Debug)]
pub struct Answer {
    found: Optimum,
    cases: usize,
    /// All texts in it.
    texts: BTreeSet<CString>,
    readings: Vec<DesignReadings>,
    text: CString,
}

/// The measures of a design: values and times for each case.
#[derive(Debug)]
struct DesignReadings {
    goals: Vec<[Vec<f64>; 2]>,
    limits: Vec<[Vec<f64>; 2]>,
}

fn split(readings: &[Reading]) -> [Vec<f64>; 2] {
    let list = |part: fn(&Reading) -> Option<f64>| {
        readings.iter().map(|own| part(own).unwrap_or(f64::NAN)).collect()
    };
    [list(|own| own.value), list(|own| own.time)]
}

impl Answer {
    fn new(found: Optimum, cases: usize) -> Self {
        let mut all: Vec<&String> = Vec::new();
        for design in &found.designs {
            for own in &design.parameters {
                all.extend([&own.name, &own.unit]);
                all.extend(
                    own.part.iter().chain(own.neighbours.iter().filter_map(|o| o.part.as_ref())),
                );
            }
            all.extend(design.limits.iter().map(|own| &own.text));
        }
        let readings = |own: &FoundDesign| DesignReadings {
            goals: own.goals.iter().map(|own| split(&own.readings)).collect(),
            limits: own.limits.iter().map(|own| split(&own.readings)).collect(),
        };
        Self {
            texts: texts(all).into_iter().collect(),
            readings: found.designs.iter().map(readings).collect(),
            text: c_text(&found.to_string()),
            cases: cases.max(1),
            found,
        }
    }

    fn text(&self, text: &str) -> Text {
        Text::of_optional(self.texts.get(&c_text(text)))
    }

    fn design(&self, index: usize) -> Outcome<&FoundDesign> {
        entry(&self.found.designs, index, "design")
    }
}

/// What an answer says about the whole search. Set `size` before asking for it.
/// The numbers belong to the answer.
#[repr(C)]
#[derive(Debug, Clone, Copy)]
pub struct rustscape_optimum_summary {
    /// The size of this struct.
    pub size: usize,
    /// How many designs there are: one, or those of a curve for two goals, in the
    /// order of the first goal, from good to bad.
    pub design_count: usize,
    /// How many parameters each design has.
    pub parameter_count: usize,
    /// How many goals each has.
    pub goal_count: usize,
    /// How many limits each has.
    pub limit_count: usize,
    /// How many cases there are. Without any in the question, this is 1.
    pub case_count: usize,
    /// How many combinations of whole numbers, lists and parts there are, or 0 for
    /// `RUSTSCAPE_COVERAGE_SEARCHED`.
    pub combinations: usize,
    /// How many searches were started. For a curve, this is about its first
    /// design.
    pub starts: usize,
    /// How many of them ended at a design as good as the answer.
    pub reached: usize,
    /// How many runs were made.
    pub runs: usize,
    /// How many of them failed.
    pub failed: usize,
    /// How many failed designs are described.
    pub failure_count: usize,
    /// The positions of limits that cannot all be kept together, if no design was
    /// found that does. If it is only one, it conflicts with the ranges of the
    /// parameters.
    pub conflict: Items<usize>,
    /// How many there are.
    pub conflict_count: usize,
    /// One of `rustscape_ending`.
    pub ending: i32,
    /// One of `rustscape_coverage`.
    pub coverage: i32,
}

/// Tells how the search went.
#[unsafe(no_mangle)]
pub extern "C" fn rustscape_optimum_get(
    optimum: In<rustscape_optimum>,
    summary: RecordOut<rustscape_optimum_summary>,
) -> rustscape_status {
    call(|| {
        let own = optimum.get()?;
        let (found, best) = (&own.found, own.found.best());
        let (coverage, combinations) = match found.coverage {
            Coverage::All(count) => (rustscape_coverage::All, count),
            Coverage::Each(count) => (rustscape_coverage::Each, count),
            _ => (rustscape_coverage::Searched, 0),
        };
        let ending = match found.ending {
            Ending::Complete => rustscape_ending::Complete,
            Ending::RunsUsed => rustscape_ending::RunsUsed,
            Ending::Stopped => rustscape_ending::Stopped,
            _ => rustscape_ending::Settled,
        };
        let parts = rustscape_optimum_summary {
            size: 0,
            design_count: found.designs.len(),
            parameter_count: best.parameters.len(),
            goal_count: best.goals.len(),
            limit_count: best.limits.len(),
            case_count: own.cases,
            combinations,
            starts: found.starts,
            reached: found.reached,
            runs: found.runs,
            failed: found.failed,
            failure_count: found.failures.len(),
            conflict: Items::of(&found.conflict),
            conflict_count: found.conflict.len(),
            ending: ending as i32,
            coverage: coverage as i32,
        };
        summary.put(&parts, "summary")
    })
}

/// Tells whether a design keeps all limits: 1 if so, 0 if not. If the best one,
/// with the index 0, does not, no design was found that does.
#[unsafe(no_mangle)]
pub extern "C" fn rustscape_optimum_is_kept(
    optimum: In<rustscape_optimum>,
    design: usize,
    kept: Out<i32>,
) -> rustscape_status {
    call(|| kept.put(i32::from(optimum.get()?.design(design)?.kept), "kept"))
}

/// A parameter of a design that was found. Set `size` before asking for it. The
/// texts and numbers belong to the answer.
#[repr(C)]
#[derive(Debug, Clone, Copy)]
pub struct rustscape_design_parameter {
    /// The size of this struct.
    pub size: usize,
    /// Its name.
    pub name: Text,
    /// Its SI unit. Empty for a choice of parts.
    pub unit: Text,
    /// The name of the part, or null.
    pub part: Text,
    /// Its value in SI units, or the number of the part.
    pub value: f64,
    /// How much each goal changes for each unit of the parameter if nothing else
    /// changes.
    pub slopes: Numbers,
    /// How many there are: 0 for whole numbers, lists and parts, and if a goal is a
    /// time that never came.
    pub slope_count: usize,
    /// How many neighbours are known: the nearest other choices of a whole number or
    /// from a list, and all other parts, up to 20.
    pub neighbour_count: usize,
    /// -1 at the lowest value of its range, 1 at the highest one, so that a wider
    /// range may give a better design, and otherwise 0.
    pub range_end: i32,
    /// Has no meaning yet, and is 0.
    pub reserved: i32,
}

/// Gives a parameter of a design, in the order of the question.
#[unsafe(no_mangle)]
pub extern "C" fn rustscape_optimum_parameter(
    optimum: In<rustscape_optimum>,
    design: usize,
    index: usize,
    parameter: RecordOut<rustscape_design_parameter>,
) -> rustscape_status {
    call(|| {
        let answer = optimum.get()?;
        let own = entry(&answer.design(design)?.parameters, index, "parameter")?;
        let parts = rustscape_design_parameter {
            size: 0,
            name: answer.text(&own.name),
            unit: answer.text(&own.unit),
            part: own.part.as_ref().map_or(Text::NONE, |part| answer.text(part)),
            value: own.value,
            slopes: Numbers::of(&own.slopes),
            slope_count: own.slopes.len(),
            neighbour_count: own.neighbours.len(),
            range_end: match own.at {
                Some(RangeEnd::Lower) => -1,
                Some(RangeEnd::Upper) => 1,
                None => 0,
            },
            reserved: 0,
        };
        parameter.put(&parts, "parameter")
    })
}

/// A design in which only one parameter differs. Set `size` before asking for it.
/// The text and the numbers belong to the answer.
#[repr(C)]
#[derive(Debug, Clone, Copy)]
pub struct rustscape_design_neighbour {
    /// The size of this struct.
    pub size: usize,
    /// The value of this parameter in SI units, or the number of the part.
    pub value: f64,
    /// The name of the part, or null.
    pub part: Text,
    /// All goals in SI units.
    pub goals: Numbers,
    /// How many there are: 0 if a run failed or a time never came.
    pub goal_count: usize,
    /// 1 if it keeps all limits, otherwise 0.
    pub kept: i32,
    /// Has no meaning yet, and is 0.
    pub reserved: i32,
}

/// Gives a neighbour of a design for one of its parameters.
#[unsafe(no_mangle)]
pub extern "C" fn rustscape_optimum_neighbour(
    optimum: In<rustscape_optimum>,
    design: usize,
    parameter: usize,
    index: usize,
    neighbour: RecordOut<rustscape_design_neighbour>,
) -> rustscape_status {
    call(|| {
        let answer = optimum.get()?;
        let own = entry(&answer.design(design)?.parameters, parameter, "parameter")?;
        let own = entry(&own.neighbours, index, "neighbour")?;
        let parts = rustscape_design_neighbour {
            size: 0,
            value: own.value,
            part: own.part.as_ref().map_or(Text::NONE, |part| answer.text(part)),
            goals: Numbers::of(&own.goals),
            goal_count: own.goals.len(),
            kept: i32::from(own.kept),
            reserved: 0,
        };
        neighbour.put(&parts, "neighbour")
    })
}

/// A goal of a design that was found, in SI units. Set `size` before asking for
/// it. The numbers belong to the answer.
#[repr(C)]
#[derive(Debug, Clone, Copy)]
pub struct rustscape_design_goal {
    /// The size of this struct.
    pub size: usize,
    /// Its value, or NaN for a time that never came.
    pub value: f64,
    /// The measure in each case, or NaN.
    pub values: Numbers,
    /// The time to which each belongs, for an extreme or a time, or NaN.
    pub times: Numbers,
    /// How many cases there are.
    pub case_count: usize,
    /// The position of the case that the value belongs to, or -1 for a mean.
    pub case_index: i64,
}

/// Gives a goal of a design.
#[unsafe(no_mangle)]
pub extern "C" fn rustscape_optimum_goal(
    optimum: In<rustscape_optimum>,
    design: usize,
    index: usize,
    goal: RecordOut<rustscape_design_goal>,
) -> rustscape_status {
    call(|| {
        let answer = optimum.get()?;
        let own = entry(&answer.design(design)?.goals, index, "goal")?;
        let [values, times] = &answer.readings[design].goals[index];
        let parts = rustscape_design_goal {
            size: 0,
            value: own.value.unwrap_or(f64::NAN),
            values: Numbers::of(values),
            times: Numbers::of(times),
            case_count: values.len(),
            case_index: own.case.and_then(|case| i64::try_from(case).ok()).unwrap_or(-1),
        };
        goal.put(&parts, "goal")
    })
}

/// A limit of a design that was found, in SI units. Set `size` before asking for
/// it. The text and the numbers belong to the answer.
#[repr(C)]
#[derive(Debug, Clone, Copy)]
pub struct rustscape_design_limit {
    /// The size of this struct.
    pub size: usize,
    /// The limit in words.
    pub text: Text,
    /// The measure in each case, or NaN.
    pub values: Numbers,
    /// The time to which each belongs, for an extreme or a time, or NaN.
    pub times: Numbers,
    /// How many cases there are.
    pub case_count: usize,
    /// The position of the case that decides: the one in which the measure is
    /// closest to a value that is not allowed, or farthest beyond it.
    pub case_index: usize,
    /// How far the measure is from there, or below zero if it is beyond. NaN for a
    /// time that never came.
    pub margin: f64,
    /// How much the first goal changes for each unit by which the value of the
    /// limit grows, or NaN if this is not known.
    pub price: f64,
    /// 1 if the limit holds, otherwise 0.
    pub kept: i32,
    /// 1 if the goal would be better without the limit, otherwise 0.
    pub decides: i32,
}

/// Gives a limit of a design, in the order of the question.
#[unsafe(no_mangle)]
pub extern "C" fn rustscape_optimum_limit(
    optimum: In<rustscape_optimum>,
    design: usize,
    index: usize,
    limit: RecordOut<rustscape_design_limit>,
) -> rustscape_status {
    call(|| {
        let answer = optimum.get()?;
        let own = entry(&answer.design(design)?.limits, index, "limit")?;
        let [values, times] = &answer.readings[design].limits[index];
        let parts = rustscape_design_limit {
            size: 0,
            text: answer.text(&own.text),
            values: Numbers::of(values),
            times: Numbers::of(times),
            case_count: values.len(),
            case_index: own.case,
            margin: own.margin.unwrap_or(f64::NAN),
            price: own.price.unwrap_or(f64::NAN),
            kept: i32::from(own.kept),
            decides: i32::from(own.decides),
        };
        limit.put(&parts, "limit")
    })
}

/// A design that could not be computed. Set `size` before asking for it. The
/// numbers belong to the answer.
#[repr(C)]
#[derive(Debug, Clone, Copy)]
pub struct rustscape_failed_design {
    /// The size of this struct.
    pub size: usize,
    /// Its parameters in the order of the question, in SI units, or the numbers of
    /// parts.
    pub values: Numbers,
    /// How many there are.
    pub value_count: usize,
    /// The position of the case.
    pub case_index: usize,
}

/// Gives a failed design. `messages` gets why its run failed, and can be null.
#[unsafe(no_mangle)]
pub extern "C" fn rustscape_optimum_failure(
    optimum: In<rustscape_optimum>,
    index: usize,
    failure: RecordOut<rustscape_failed_design>,
    messages: Made<rustscape_messages>,
) -> rustscape_status {
    call(|| {
        if !messages.is_null() {
            messages.clear("messages")?;
        }
        let answer = optimum.get()?;
        let own = entry(&answer.found.failures, index, "failed design")?;
        let parts = rustscape_failed_design {
            size: 0,
            values: Numbers::of(&own.values),
            value_count: own.values.len(),
            case_index: own.case,
        };
        failure.put(&parts, "failure")?;
        messages.put(Messages::new(&own.errors));
        Ok(())
    })
}

/// Gives what to know about the answer.
#[unsafe(no_mangle)]
pub extern "C" fn rustscape_optimum_notes(
    optimum: In<rustscape_optimum>,
    messages: Made<rustscape_messages>,
) -> rustscape_status {
    call(|| {
        messages.clear("messages")?;
        messages.put(Messages::new(&optimum.get()?.found.notes));
        Ok(())
    })
}

/// Gives the answer as a text for people, in SI units, which belongs to it.
#[unsafe(no_mangle)]
pub extern "C" fn rustscape_optimum_text(
    optimum: In<rustscape_optimum>,
    text: OutText,
) -> rustscape_status {
    call(|| text.put(&optimum.get()?.text, "text"))
}

/// Releases an answer. Messages that were taken from it stay.
#[unsafe(no_mangle)]
pub extern "C" fn rustscape_optimum_release(optimum: Give<rustscape_optimum>) -> rustscape_status {
    call(|| optimum.release())
}
