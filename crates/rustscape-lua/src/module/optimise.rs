//! The best design.

use std::sync::{Arc, Mutex, PoisonError};

use mlua::{Lua, Table};
use rustscape::HostError;
use rustscape::session::{
    Coverage, DesignCase, DesignParameter, DesignProblem, DesignStudy, DesignValues, Ending,
    FailedDesign, FoundDesign, FoundGoal, FoundLimit, FoundParameter, Goal, Limit, Measure,
    Neighbour, OptimiseOptions, Optimum, Options, Over, Part, Project, RangeEnd, Reading,
    SearchProgress, Way,
};

use super::arguments::{Arguments, Fields, Given};
use super::call::Callback;
use super::failure::{Answer, Failure, messages, wrong};
use super::object::Object;
use super::project::{COMPILING, compile_options, values};
use super::simulation::{Running, has_functions, settings};
use super::study::StopHandle;
use super::tables::{list, numbers, record};

// --- The question

/// `{parameters = {...}, goals = {...}, limits = {...}, cases = {...}}`
fn problem(given: &Given) -> Answer<DesignProblem> {
    let fields = given.fields(&["parameters", "goals", "limits", "cases"])?;
    let mut own = DesignProblem {
        parameters: fields.need("parameters")?.list(parameter)?,
        goals: fields.need("goals")?.list(goal)?,
        ..DesignProblem::default()
    };
    fields.read("limits", &mut own.limits, |given| given.list(limit))?;
    fields.read("cases", &mut own.cases, |given| given.list(case))?;
    Ok(own)
}

/// Names with numbers.
fn pairs(given: &Given) -> Answer<Vec<(String, f64)>> {
    given.named(|name, value| Ok((name, value.number()?)))
}

fn case(given: &Given) -> Answer<DesignCase> {
    let fields = given.fields(&["name", "values"])?;
    let mut own = DesignCase::new(&fields.need("name")?.text()?, &[]);
    fields.read("values", &mut own.values, pairs)?;
    Ok(own)
}

/// `{name = "R", between = {1, 40}, guess = 2}`, or with `whole`, `list` or
/// `parts` instead of `between`.
fn parameter(given: &Given) -> Answer<DesignParameter> {
    let fields = given.fields(&["name", "between", "whole", "list", "parts", "guess"])?;
    let name = fields.need("name")?.text()?;
    let kinds = ["between", "whole", "list", "parts"];
    let mut found = kinds.iter().filter_map(|kind| Some((*kind, fields.get(kind)?)));
    let (Some((kind, given)), None) = (found.next(), found.next()) else {
        let text = format!("`{name}` needs one of `between`, `whole`, `list` and `parts`");
        return Err(wrong(text).into());
    };
    let mut own = match kind {
        "between" => {
            let [lower, upper] = given.pair()?;
            DesignParameter::between(&name, lower.number()?, upper.number()?)
        }
        "whole" => {
            let [lower, upper] = given.pair()?;
            DesignParameter::whole(&name, integer(&lower)?, integer(&upper)?)
        }
        "list" => DesignParameter::list(&name, &given.numbers()?),
        _ => DesignParameter::parts(&name, given.list(part)?),
    };
    if let Some(guess) = fields.get("guess") {
        own.guess = Some(match &own.values {
            DesignValues::Parts(parts) => {
                let wanted = guess.text()?;
                let known = (0_u32..).zip(parts).find(|(_, part)| part.name == wanted);
                let missing = || wrong(format!("`{name}` has no part `{wanted}`"));
                f64::from(known.ok_or_else(missing)?.0)
            }
            _ => guess.number()?,
        });
    }
    Ok(own)
}

/// A whole number, which can be below zero.
fn integer(given: &Given) -> Answer<i64> {
    let number = given.number()?;
    #[expect(clippy::cast_possible_truncation, reason = "checked")]
    let own = (number.fract() == 0.0 && number.abs() <= 2_f64.powi(53)).then_some(number as i64);
    Ok(own.ok_or_else(|| given.refuse("a whole number"))?)
}

/// `{name = "small", values = {price = 1}, settings = {R = "4.7 kOhm"}}`
fn part(given: &Given) -> Answer<Part> {
    let fields = given.fields(&["name", "values", "settings"])?;
    let mut own = Part::new(&fields.need("name")?.text()?, &[]);
    fields.read("values", &mut own.values, pairs)?;
    fields.read("settings", &mut own.settings, values)?;
    Ok(own)
}

/// `{"largest", "x"}` or `{"reaches", "x", 0.9, "rising"}`
fn measure(given: &Given) -> Answer<Measure> {
    let mut items = given.items(4)?.into_iter();
    let mut next = |what: &str| -> Answer<Given> {
        Ok(items.next().ok_or_else(|| given.refuse(&format!("a list with {what}")))?)
    };
    let kind = next("the kind of a measure")?.text()?;
    let name = next("the name of a variable")?.text()?;
    let own = match kind.as_str() {
        "end" => Measure::end(&name),
        "largest" => Measure::largest(&name),
        "smallest" => Measure::smallest(&name),
        "mean" => Measure::mean(&name),
        "integral" => Measure::integral(&name),
        "reaches" => {
            let level = next("the value that is reached")?.number()?;
            let way = items.next().map(|given| given.text()).transpose()?;
            let way = match way.as_deref() {
                None | Some("either") => Way::Either,
                Some("rising") => Way::Rising,
                Some("falling") => Way::Falling,
                Some(other) => {
                    let help = "there are `either`, `rising` and `falling`";
                    let text = format!("there is no way `{other}` to reach a value");
                    return Err(wrong(text).help(help).into());
                }
            };
            Measure::reaches_from(&name, level, way)
        }
        other => {
            let help = "there are `end`, `largest`, `smallest`, `mean`, `integral` and `reaches`";
            return Err(wrong(format!("there is no measure `{other}`")).help(help).into());
        }
    };
    if items.next().is_some() {
        return Err(wrong(format!("the measure `{kind}` has too many items")).into());
    }
    Ok(own)
}

/// `{smallest = {"end", "cost"}}`, with `largest` for the opposite.
fn goal(given: &Given) -> Answer<Goal> {
    let fields = given.fields(&["smallest", "largest", "over", "in_case"])?;
    let own = match (fields.get("smallest"), fields.get("largest")) {
        (Some(own), None) => Goal::small(measure(own)?),
        (None, Some(own)) => Goal::large(measure(own)?),
        _ => return Err(wrong("a goal needs either `smallest` or `largest`").into()),
    };
    let over = match (fields.get("over"), fields.get("in_case")) {
        (None, None) => Over::Worst,
        (None, Some(name)) => Over::Case(name.text()?),
        (Some(over), None) => match over.text()?.as_str() {
            "worst" => Over::Worst,
            "mean" => Over::Mean,
            other => {
                let text = format!("a goal cannot be over `{other}`");
                return Err(wrong(text).help("there are `worst` and `mean`").into());
            }
        },
        _ => return Err(wrong("a goal has either `over` or `in_case`").into()),
    };
    Ok(own.over(over))
}

/// `{measure = {"largest", "x"}, upper = 1.05}`
fn limit(given: &Given) -> Answer<Limit> {
    let fields = given.fields(&["measure", "lower", "upper", "tolerance", "only_in"])?;
    // One of them stands for both.
    let mut own = Limit::at_most(measure(fields.need("measure")?)?, 0.0);
    own.upper = None;
    fields.read("lower", &mut own.lower, |given| given.number().map(Some))?;
    fields.read("upper", &mut own.upper, |given| given.number().map(Some))?;
    fields.read("tolerance", &mut own.tolerance, |given| given.number().map(Some))?;
    fields.read("only_in", &mut own.case, |given| given.text().map(Some))?;
    Ok(own)
}

// --- The search

const SEARCHING: [&str; 8] =
    ["starts", "seed", "runs", "combinations", "points", "tolerance", "threads", "progress"];

/// How to search, with what the function for progress raised.
struct Search {
    options: OptimiseOptions,
    failed: Arc<Mutex<Option<HostError>>>,
}

impl Search {
    /// `stop` is the name of the option that stops it.
    fn new(lua: &Lua, given: &Fields, problem: &DesignProblem, stop: &str) -> Answer<Self> {
        let mut options = OptimiseOptions::default();
        given.read("starts", &mut options.starts, Given::count)?;
        given.read("seed", &mut options.seed, Given::whole)?;
        given.read("runs", &mut options.runs, Given::count)?;
        given.read("combinations", &mut options.combinations, Given::count)?;
        given.read("points", &mut options.points, Given::count)?;
        given.read("tolerance", &mut options.tolerance, Given::number)?;
        given.read("threads", &mut options.threads, Given::count)?;
        given.read(stop, &mut options.stop, |given| {
            given.object::<StopHandle>()?.read(|own| Ok(own.0.clone()))
        })?;
        let failed = Arc::new(Mutex::new(None));
        if let Some(function) = given.get("progress") {
            let callback = Callback::new(lua, &function.function()?)?;
            // Lua waits for this call, so no other thread may call its functions.
            options.threads = 1;
            let (stop, failed) = (options.stop.clone(), Arc::clone(&failed));
            let parameters = problem.parameters.clone();
            options.progress = Some(Arc::new(move |own| {
                let mut failed = failed.lock().unwrap_or_else(PoisonError::into_inner);
                let news = |lua: &Lua| Ok(mlua::Value::Table(news(lua, &parameters, own)?));
                if failed.is_none()
                    && let Err(error) = callback.call_with(news)
                {
                    *failed = Some(error);
                    stop.stop();
                }
            }));
        }
        Ok(Self { options, failed })
    }

    /// Raises what the function for progress raised.
    fn check(&self) -> Answer<()> {
        let failed = self.failed.lock().unwrap_or_else(PoisonError::into_inner).take();
        failed.map_or(Ok(()), |error| Err(Failure::of_function("progress", &error)))
    }
}

/// How far a search has come.
fn news(lua: &Lua, parameters: &[DesignParameter], own: &SearchProgress) -> mlua::Result<Table> {
    let known = (!own.design.is_empty()).then_some(&own.design);
    let best = known.map(|values| design(lua, parameters, values)).transpose()?;
    record!(lua, {
        runs: own.runs,
        failed: own.failed,
        goal: own.goal,
        kept: own.kept,
        design: best,
    })
}

/// The parameters of a design by name. Parts are named.
fn design(lua: &Lua, parameters: &[DesignParameter], values: &[f64]) -> mlua::Result<Table> {
    let table = lua.create_table()?;
    for (own, value) in parameters.iter().zip(values) {
        let part = match &own.values {
            DesignValues::Parts(parts) => {
                parts.iter().zip(0_u32..).find(|(_, number)| f64::from(*number) == *value)
            }
            _ => None,
        };
        match part {
            Some((part, _)) => table.raw_set(own.name.as_str(), part.name.as_str())?,
            None => table.raw_set(own.name.as_str(), *value)?,
        }
    }
    Ok(table)
}

/// `simulation:optimise(problem, options)`
pub fn fixed(lua: &Lua, object: &Object<Running>, arguments: &mut Arguments) -> Answer<Table> {
    let problem = problem(&arguments.next("problem"))?;
    let mut known = SEARCHING.to_vec();
    known.push("stop");
    let mut search = Search::new(lua, &arguments.options(&known)?, &problem, "stop")?;
    if has_functions(lua, &object.data)? {
        search.options.threads = 1;
    }
    let found = object.read(|own| Ok(own.0.optimise(&problem, &search.options)));
    search.check()?;
    Ok(optimum(lua, &problem, &found??)?)
}

/// `project:optimise(component, problem, options)`
pub fn varied(lua: &Lua, object: &Object<Project>, arguments: &mut Arguments) -> Answer<Table> {
    let component = arguments.next_if("component").map(|own| own.text()).transpose()?;
    let problem = problem(&arguments.next("problem"))?;
    let mut known = SEARCHING.to_vec();
    known.extend(["overrides", "canceller", "stop", "rtol", "atol", "method", "max_step"]);
    known.push("conserve_impulses");
    known.extend(&COMPILING[1..]);
    let given = arguments.options(&known)?;
    let search = Search::new(lua, &given, &problem, "canceller")?;
    let mut study = DesignStudy {
        component,
        compile: compile_options(&given)?,
        run: settings(&given, Options::default())?,
        problem,
        search: search.options.clone(),
        ..DesignStudy::default()
    };
    given.read("stop", &mut study.run.stop, Given::number)?;
    given.read("overrides", &mut study.overrides, values)?;
    // The function for progress may change the project.
    let project = object.read(|own| Ok(own.clone()))?;
    let found = project.optimise(&study);
    search.check()?;
    Ok(optimum(lua, &study.problem, &found?)?)
}

// --- The answer

fn optimum(lua: &Lua, problem: &DesignProblem, own: &Optimum) -> mlua::Result<Table> {
    let ending = match own.ending {
        Ending::Complete => "complete",
        Ending::Settled => "settled",
        Ending::RunsUsed => "runs-used",
        Ending::Stopped => "stopped",
        _ => "unknown",
    };
    let (coverage, combinations) = match own.coverage {
        Coverage::All(count) => ("all", Some(count)),
        Coverage::Each(count) => ("each", Some(count)),
        _ => ("searched", None),
    };
    let failure = |own: &FailedDesign| {
        record!(lua, {
            design: design(lua, &problem.parameters, &own.values)?,
            case: own.case + 1,
            errors: messages(lua, &own.errors)?,
        })
    };
    record!(lua, {
        designs: list(lua, &own.designs, |own| found(lua, own))?,
        kept: own.kept(),
        // Lua counts from one.
        conflict: list(lua, &own.conflict, |position| Ok(position + 1))?,
        ending: ending,
        coverage: coverage,
        combinations: combinations,
        starts: own.starts,
        reached: own.reached,
        runs: own.runs,
        failed: own.failed,
        failures: list(lua, &own.failures, failure)?,
        notes: messages(lua, &own.notes)?,
        text: own.to_string(),
    })
}

fn found(lua: &Lua, own: &FoundDesign) -> mlua::Result<Table> {
    let values = lua.create_table()?;
    for own in &own.parameters {
        match &own.part {
            Some(part) => values.raw_set(own.name.as_str(), part.as_str())?,
            None => values.raw_set(own.name.as_str(), own.value)?,
        }
    }
    record!(lua, {
        values: values,
        kept: own.kept,
        parameters: list(lua, &own.parameters, |own| found_parameter(lua, own))?,
        goals: list(lua, &own.goals, |own| found_goal(lua, own))?,
        limits: list(lua, &own.limits, |own| found_limit(lua, own))?,
    })
}

/// A value, or the number of a part, which begins with one in Lua.
fn counted(value: f64, part: Option<&str>) -> f64 {
    if part.is_some() { value + 1.0 } else { value }
}

fn found_parameter(lua: &Lua, own: &FoundParameter) -> mlua::Result<Table> {
    let neighbour = |own: &Neighbour| {
        record!(lua, {
            value: counted(own.value, own.part.as_deref()),
            part: own.part.as_deref(),
            goals: numbers(lua, &own.goals)?,
            kept: own.kept,
        })
    };
    record!(lua, {
        name: own.name.as_str(),
        unit: own.unit.as_str(),
        value: counted(own.value, own.part.as_deref()),
        part: own.part.as_deref(),
        at: own.at.map(|end| if end == RangeEnd::Lower { "lowest" } else { "highest" }),
        slopes: numbers(lua, &own.slopes)?,
        neighbours: list(lua, &own.neighbours, neighbour)?,
    })
}

fn readings(lua: &Lua, own: &[Reading]) -> mlua::Result<Table> {
    list(lua, own, |own| record!(lua, { value: own.value, time: own.time }))
}

fn found_goal(lua: &Lua, own: &FoundGoal) -> mlua::Result<Table> {
    record!(lua, {
        value: own.value,
        case: own.case.map(|position| position + 1),
        readings: readings(lua, &own.readings)?,
    })
}

fn found_limit(lua: &Lua, own: &FoundLimit) -> mlua::Result<Table> {
    record!(lua, {
        text: own.text.as_str(),
        readings: readings(lua, &own.readings)?,
        kept: own.kept,
        case: own.case + 1,
        margin: own.margin,
        decides: own.decides,
        price: own.price,
    })
}
