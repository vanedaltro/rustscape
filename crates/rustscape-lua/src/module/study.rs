//! Designs, and what analyses are asked for.

use mlua::{AnyUserData, IntoLua, Lua, Table, Value};
use rustscape::HostError;
use rustscape::analysis::{
    Design, Distribution, FitOptions, Free, Measurement, Progress, Stop, Trim, Unknown,
};
use rustscape::session::{
    self, RunEnd, Sample, SampleOutcome, Simulation, SweepOptions, sample_failed,
};
use std::cell::Ref;
use std::sync::{Arc, Mutex, PoisonError};

use super::arguments::{Arguments, Fields, Given, to_number};
use super::call::{Callback, original, stay};
use super::failure::{Answer, Failure, wrong};
use super::object::{Class, Methods, Object, create};
use super::results::position;
use super::simulation::{Running, has_functions, sibling};
use super::tables::{self, list as table_of, record};

pub fn names(own: &[String]) -> Vec<&str> {
    own.iter().map(String::as_str).collect()
}

// --- Designs

impl Class for Design {
    const NAME: &'static str = "design";
    const IS_LIST: bool = true;

    fn describe(&self) -> String {
        format!("with {} samples", self.len())
    }

    fn length(&self) -> Answer<usize> {
        Ok(self.len())
    }

    /// The names and values of a sample.
    fn item(&self, lua: &Lua, key: &Value) -> Answer<Value> {
        if to_number(key).is_none() {
            return Err(Given::new("the number of a sample", key.clone())
                .refuse("a number")
                .into());
        }
        let Some(values) = position(key).and_then(|k| self.sample(k)) else {
            return Ok(Value::Nil);
        };
        let pairs = self.names().iter().map(String::as_str).zip(values);
        Ok(lua.create_table_from(pairs)?.into_lua(lua)?)
    }

    fn add_methods(methods: &Methods<Self>) -> mlua::Result<()> {
        methods.read("names", 0, |_, own, _| Ok(own.names().to_vec()))
    }
}

/// `grid{{"R", {1, 2}}, {"C", {3, 4}}}`
pub fn grid(lua: &Lua, arguments: &mut Arguments) -> Answer<AnyUserData> {
    let read = |given: &Given| {
        let [name, values] = given.pair()?;
        Ok((name.text()?, values.numbers()?))
    };
    let axes: Vec<(String, Vec<f64>)> = arguments.next("axes").list(read)?;
    let axes: Vec<(&str, &[f64])> =
        axes.iter().map(|(name, values)| (name.as_str(), values.as_slice())).collect();
    create(lua, Design::grid(&axes))
}

/// `list({"R", "C"}, {{1, 3}, {2, 4}})`
pub fn list(lua: &Lua, arguments: &mut Arguments) -> Answer<AnyUserData> {
    let own = arguments.next("names").texts()?;
    let rows = arguments.next("rows").list(|row| {
        row.check_length(own.len())?;
        row.numbers()
    })?;
    create(lua, Design::list(&names(&own), rows))
}

/// `random(seed, count, {{name = "R", distribution = "normal", ...}})`
pub fn random(lua: &Lua, arguments: &mut Arguments) -> Answer<AnyUserData> {
    let (seed, count) = (arguments.next("seed").whole()?, arguments.next("count").count()?);
    let parameters = arguments.next("parameters").list(distribution)?;
    let parameters: Vec<(&str, Distribution)> =
        parameters.iter().map(|(name, own)| (name.as_str(), *own)).collect();
    create(lua, Design::random(seed, count, &parameters))
}

fn distribution(given: &Given) -> Answer<(String, Distribution)> {
    let known = ["name", "distribution", "lower", "upper", "mean", "median", "deviation"];
    let own = given.fields(&known)?;
    let kind = own.need("distribution")?.text()?;
    let number = |name: &str| own.need(name)?.number();
    let (found, foreign) = match kind.as_str() {
        "uniform" => (
            Distribution::uniform(number("lower")?, number("upper")?),
            &["mean", "median", "deviation"][..],
        ),
        "normal" => (Distribution::normal(number("mean")?, number("deviation")?), &["median"][..]),
        "log_normal" => {
            (Distribution::log_normal(number("median")?, number("deviation")?), &["mean"][..])
        }
        other => {
            let help = "there are `uniform`, `normal` and `log_normal`";
            return Err(wrong(format!("there is no distribution `{other}`")).help(help).into());
        }
    };
    if let Some(name) = foreign.iter().find(|name| own.get(name).is_some()) {
        return Err(wrong(format!("a `{kind}` distribution has no `{name}`")).into());
    }
    let (mut lower, mut upper) = (f64::NEG_INFINITY, f64::INFINITY);
    own.read("lower", &mut lower, Given::number)?;
    own.read("upper", &mut upper, Given::number)?;
    Ok((own.need("name")?.text()?, found.within(lower, upper)))
}

// --- Sweeps

/// Stops a sweep or a search from a function that it calls.
#[derive(Default)]
pub struct StopHandle(pub Stop);

impl Class for StopHandle {
    const NAME: &'static str = "stop handle";

    fn describe(&self) -> String {
        if self.0.is_stopped() { "(stopped)" } else { "(not stopped)" }.into()
    }

    fn add_methods(methods: &Methods<Self>) -> mlua::Result<()> {
        methods.read("stop", 0, |_, own, _| {
            own.0.stop();
            Ok(())
        })?;
        methods.read("is_stopped", 0, |_, own, _| Ok(own.0.is_stopped()))
    }
}

/// How a sweep is computed, with what the function for progress raised.
pub struct Study {
    pub options: SweepOptions,
    failed: Arc<Mutex<Option<HostError>>>,
}

impl Study {
    /// `stop` is the name of the option that stops it.
    pub fn new(lua: &Lua, given: &Fields, stop: &str) -> Answer<Self> {
        let mut options = SweepOptions::default();
        given.read("threads", &mut options.threads, Given::count)?;
        given.read("keep", &mut options.keep, Given::boolean)?;
        given.read(stop, &mut options.stop, |given| {
            given.object::<StopHandle>()?.read(|own| Ok(own.0.clone()))
        })?;
        let failed = Arc::new(Mutex::new(None));
        if let Some(function) = given.get("progress") {
            let callback = Callback::new(lua, &function.function()?)?;
            options.progress = Some(progress(callback, options.stop.clone(), Arc::clone(&failed)));
        }
        Ok(Self { options, failed })
    }

    /// Raises what the function for progress raised.
    pub fn check(&self) -> Answer<()> {
        let failed = self.failed.lock().unwrap_or_else(PoisonError::into_inner).take();
        failed.map_or(Ok(()), |error| Err(Failure::of_function("progress", &error)))
    }
}

pub fn sweep(lua: &Lua, object: &Object<Running>, arguments: &mut Arguments) -> Answer<Table> {
    let design: Object<Design> = arguments.next("design").object()?;
    let outputs = arguments.next("outputs").texts()?;
    let mut study =
        Study::new(lua, &arguments.options(&["threads", "keep", "stop", "progress"])?, "stop")?;
    if study.options.progress.is_some() || has_functions(lua, &object.data)? {
        // Lua waits for this call, so no other thread may call its functions.
        study.options.threads = 1;
    }
    let samples = object
        .read(|own| Ok(own.0.sweep(&*design.value()?, &names(&outputs), &study.options)?))?;
    study.check()?;
    let done = |table: &Table, end: RunEnd| {
        let outputs = outputs.iter().map(String::as_str).zip(end.outputs);
        table.raw_set("outputs", lua.create_table_from(outputs)?)?;
        if let Some(results) = end.results {
            table.raw_set("results", create(lua, results).map_err(mlua::Error::from)?)?;
        }
        Ok(())
    };
    Ok(table_of(lua, samples, |own| sample(lua, own, done))?)
}

/// `simulation:sweep_with(design, function(run) ... end, options)`
pub fn sweep_with(lua: &Lua, object: &Object<Running>, arguments: &mut Arguments) -> Answer<Table> {
    let design: Object<Design> = arguments.next("design").object()?;
    let function = arguments.next("compute").function()?;
    let compute = Callback::new(lua, &function)?;
    let mut study = Study::new(lua, &arguments.options(&["threads", "stop", "progress"])?, "stop")?;
    study.options.threads = 1;
    // The engine can carry only numbers of values.
    let source = stay(Value::UserData(object.data.clone()))?;
    let work = |run: &mut Simulation| {
        // The function gets the run itself, and leaves one that is not used.
        let other = run.model().simulate(run.options())?;
        let own = std::mem::replace(run, other);
        let mut given = None;
        let made = compute.call_with(|lua| {
            let Some(Value::UserData(source)) = original(source) else {
                return Err(mlua::Error::runtime("the simulation was lost"));
            };
            let own = Value::UserData(sibling(lua, &source, own)?);
            given = Object::<Running>::from(&own);
            Ok(own)
        });
        let kept = made
            .and_then(|value| stay(value).map_err(|error| HostError::new(error.to_string(), ())));
        kept.map_err(|error| {
            // The function may have closed it.
            let time = given.and_then(|run| run.read(|own| Ok(own.0.time())).ok());
            sample_failed(error, time.unwrap_or(0.0))
        })
    };
    let samples =
        object.read(|own| Ok(own.0.sweep_with(&*design.value()?, &study.options, work)?))?;
    // The engine has only its number.
    drop(function);
    study.check()?;
    let done = |table: &Table, value: u64| table.raw_set("value", original(value));
    Ok(table_of(lua, samples, |own| sample(lua, own, done))?)
}

/// Calls a function after each sample. If it fails, the sweep stops.
fn progress(callback: Callback, stop: Stop, failed: Arc<Mutex<Option<HostError>>>) -> Progress {
    Arc::new(move |done, all| {
        let mut failed = failed.lock().unwrap_or_else(PoisonError::into_inner);
        if failed.is_none()
            && let Err(error) = callback.call((done, all))
        {
            *failed = Some(error);
            stop.stop();
        }
    })
}

fn sample<T>(
    lua: &Lua,
    own: Sample<T>,
    done: impl Fn(&Table, T) -> mlua::Result<()>,
) -> mlua::Result<Table> {
    let table = record!(lua, {
        index: own.index + 1,
        values: lua.create_table_from(own.values)?,
    })?;
    match own.outcome {
        SampleOutcome::Done(end) => {
            table.raw_set("status", "done")?;
            done(&table, end)?;
        }
        SampleOutcome::Failed(error) => {
            table.raw_set("status", "failed")?;
            table.raw_set("error", Failure::from(error).object(lua)?)?;
        }
        SampleOutcome::Cancelled => table.raw_set("status", "cancelled")?,
    }
    Ok(table)
}

// --- Requests

fn bounds(own: &Fields, place: &mut (f64, f64)) -> Answer<()> {
    own.read("bounds", place, |given| {
        let [lower, upper] = given.pair()?;
        Ok((lower.number()?, upper.number()?))
    })
}

/// A parameter or input to find: a name, or a table with more about it.
fn unknown(given: &Given) -> Answer<Unknown> {
    if matches!(given.value, Value::String(_)) {
        return Ok(Unknown::new(&given.text()?));
    }
    let fields = given.fields(&["name", "guess", "bounds"])?;
    let mut own = Unknown::new(&fields.need("name")?.text()?);
    fields.read("guess", &mut own.guess, |given| given.number().map(Some))?;
    bounds(&fields, &mut own.bounds)?;
    Ok(own)
}

pub fn trim(given: &Given) -> Answer<Trim> {
    let given = given.fields(&["fixed", "free", "moving"])?;
    let mut own = Trim::default();
    given.read("fixed", &mut own.fixed, |given| {
        given.named(|name, value| Ok((name, value.number()?)))
    })?;
    given.read("free", &mut own.free, |given| {
        given.list(|given| {
            let Unknown { name, guess, bounds } = unknown(given)?;
            Ok(Free { name, guess, bounds })
        })
    })?;
    given.read("moving", &mut own.moving, Given::texts)?;
    Ok(own)
}

pub fn sensitivities(lua: &Lua, own: &Running, arguments: &mut Arguments) -> Answer<Table> {
    let outputs = arguments.next("outputs").texts()?;
    let parameters = arguments.next("parameters").texts()?;
    let times = arguments.next("times").numbers()?;
    let found = own.0.sensitivities(&names(&outputs), &names(&parameters), &times)?;
    Ok(tables::sensitivities(lua, &found)?)
}

fn measurement(given: &Given) -> Answer<Measurement> {
    let fields = given.fields(&["output", "points", "deviation"])?;
    let point = |given: &Given| {
        let [time, value] = given.pair()?;
        Ok((time.number()?, value.number()?))
    };
    let points = fields.need("points")?.list(point)?;
    let mut own = Measurement::new(&fields.need("output")?.text()?, points);
    fields.read("deviation", &mut own.deviation, |given| given.number().map(Some))?;
    Ok(own)
}

fn measurements(given: &Given) -> Answer<Vec<Measurement>> {
    given.list(measurement)
}

/// The last two arguments of `fit`.
fn search(arguments: &mut Arguments) -> Answer<(Vec<Unknown>, FitOptions)> {
    let unknowns = arguments.next("unknowns").list(unknown)?;
    let given = arguments.options(&["evaluations", "tolerance", "confidence"])?;
    let mut options = FitOptions::default();
    given.read("evaluations", &mut options.evaluations, Given::count)?;
    given.read("tolerance", &mut options.tolerance, Given::number)?;
    given.read("confidence", &mut options.confidence, Given::number)?;
    Ok((unknowns, options))
}

pub fn fit(lua: &Lua, own: &Running, arguments: &mut Arguments) -> Answer<Table> {
    let measured = measurements(&arguments.next("measurements"))?;
    let (unknowns, options) = search(arguments)?;
    Ok(tables::fit(lua, own.0.fit(&measured, &unknowns, &options)?)?)
}

/// `fit({{simulation = ..., measurements = ...}, ...}, unknowns, options)`
pub fn fit_several(lua: &Lua, arguments: &mut Arguments) -> Answer<Table> {
    // The program can change its own list while the runs call its functions.
    let alive = lua.create_table()?;
    let trial = |given: &Given| {
        let fields = given.fields(&["simulation", "measurements"])?;
        let simulation: Object<Running> = fields.need("simulation")?.object()?;
        alive.raw_push(&simulation.data)?;
        Ok((simulation.into_held(), measurements(fields.need("measurements")?)?))
    };
    let trials = arguments.next("trials").list(trial)?;
    let (unknowns, options) = search(arguments)?;
    let own: Vec<Ref<'_, Running>> =
        trials.iter().map(|(simulation, _)| simulation.value()).collect::<Answer<_>>()?;
    let pairs = own.iter().zip(&trials);
    let pairs: Vec<(&Simulation, Vec<Measurement>)> =
        pairs.map(|(own, (_, measured))| (&own.0, measured.clone())).collect();
    Ok(tables::fit(lua, session::fit(&pairs, &unknowns, &options)?)?)
}
