//! Simulations and snapshots.

use mlua::{AnyUserData, IntoLua, Lua, Table, Value};
use rustscape::session::{
    HostFunction, InputFunction, OperatingPoint, Options, Outcome, Simulation, Snapshot,
    SteadyState, ViewOptions, analysis_kind, method,
};
use rustscape::solver::{Cancel, Progress};

use super::arguments::{Arguments, Fields, Given};
use super::call::Callback;
use super::failure::{Answer, messages, wrong};
use super::network;
use super::object::{Class, Methods, Object, create};
use super::periodic;
use super::study;
use super::tables::{
    energy, equations, explanation, noise_total, quantities, record, response, spectrum, summary,
    written,
};
use super::watch;

/// Where a Lua object keeps the functions that supply inputs, by name.
const INPUTS: usize = 1;
/// The same for functions that the equations call.
const EQUATIONS: usize = 2;

/// A simulation. Its functions of the program are kept in Lua, so that Lua
/// sees when nothing else uses them.
pub struct Running(pub Simulation);

impl Running {
    pub fn new(simulation: Simulation) -> Self {
        Self(simulation)
    }
}

/// An object with a simulation in it.
pub trait Analog: Class {
    fn analog(&self) -> &Simulation;
    fn analog_mut(&mut self) -> &mut Simulation;
}

impl Analog for Running {
    fn analog(&self) -> &Simulation {
        &self.0
    }

    fn analog_mut(&mut self) -> &mut Simulation {
        &mut self.0
    }
}

fn kept(lua: &Lua, data: &AnyUserData, place: usize) -> mlua::Result<Table> {
    data.nth_user_value::<Option<Table>>(place)?.map_or_else(
        || {
            let table = lua.create_table()?;
            data.set_nth_user_value(place, &table)?;
            Ok(table)
        },
        Ok,
    )
}

/// Gives a new simulation to Lua that uses the functions of another one.
pub fn sibling(lua: &Lua, from: &AnyUserData, own: Simulation) -> mlua::Result<AnyUserData> {
    let made = create(lua, Running::new(own)).map_err(mlua::Error::from)?;
    keep_too(lua, from, &made, INPUTS)?;
    keep_too(lua, from, &made, EQUATIONS)?;
    Ok(made)
}

/// Lets another object keep the same functions.
pub fn keep_too(lua: &Lua, from: &AnyUserData, to: &AnyUserData, place: usize) -> mlua::Result<()> {
    let copy = lua.create_table()?;
    kept(lua, from, place)?.for_each(|name: Value, own: Value| copy.raw_set(name, own))?;
    to.set_nth_user_value(place, copy)
}

/// Whether functions of the program take part in the runs of a simulation.
pub fn has_functions(lua: &Lua, data: &AnyUserData) -> mlua::Result<bool> {
    Ok(!kept(lua, data, INPUTS)?.is_empty() || !kept(lua, data, EQUATIONS)?.is_empty())
}

/// The names of the fields of [`Options`].
const OPTIONS: [&str; 13] = [
    "stop",
    "rtol",
    "atol",
    "method",
    "max_step",
    "record",
    "without",
    "interval",
    "events",
    "conserve_impulses",
    "energy",
    "memory_limit",
    "threads",
];

/// Reads the options of a run.
pub fn options(arguments: &mut Arguments) -> Answer<Options> {
    let given = arguments.options(&OPTIONS)?;
    let mut own = settings(&given, Options::default())?;
    given.read("stop", &mut own.stop, Given::number)?;
    given.read("threads", &mut own.threads, Given::count)?;
    Ok(own)
}

/// Reads all options but `stop`. The others stay as they are.
pub fn options_without_stop(arguments: &mut Arguments, own: Options) -> Answer<Options> {
    let given = arguments.options(&OPTIONS[1..])?;
    let mut own = settings(&given, own)?;
    given.read("threads", &mut own.threads, Given::count)?;
    Ok(own)
}

pub fn settings(given: &Fields, mut own: Options) -> Answer<Options> {
    given.read("rtol", &mut own.rtol, Given::number)?;
    given.read("atol", &mut own.atol, Given::number)?;
    given.read("method", &mut own.method, |given| Ok(method(&given.text()?)?))?;
    given.read("max_step", &mut own.max_step, |given| given.number().map(Some))?;
    given.read("record", &mut own.record, Given::texts)?;
    given.read("without", &mut own.without, Given::texts)?;
    given.read("interval", &mut own.interval, |given| given.number().map(Some))?;
    given.read("events", &mut own.events, Given::boolean)?;
    given.read("conserve_impulses", &mut own.conserve_impulses, Given::boolean)?;
    given.read("energy", &mut own.energy, Given::boolean)?;
    given.read("memory_limit", &mut own.memory_limit, |given| given.count().map(Some))?;
    Ok(own)
}

/// How advancing ended.
pub fn ending(progress: Progress) -> &'static str {
    match progress {
        Progress::Reached => "reached",
        Progress::Cancelled => "cancelled",
        Progress::Paused => "paused",
        Progress::Finished => "finished",
    }
}

impl Class for Running {
    const NAME: &'static str = "simulation";

    fn describe(&self) -> String {
        format!("of `{}` at {} s", self.0.model().name(), self.0.time())
    }

    fn add_methods(methods: &Methods<Self>) -> mlua::Result<()> {
        add_inputs(methods)?;
        add_running(methods)?;
        add_found(methods)?;
        watch::add(methods)?;
        add_answers(methods)?;
        add_analyses(methods)
    }
}

/// Adds the methods for inputs, parameters and functions of the program.
pub fn add_inputs<T: Analog>(methods: &Methods<T>) -> mlua::Result<()> {
    methods.object("set", 3, |lua, object, arguments| {
        let name = arguments.next("name").text()?;
        let (value, unit) = (arguments.next("value").number()?, arguments.unit()?);
        object.change(|own| Ok(own.analog_mut().set(&name, value, unit.as_deref())?))?;
        // The value takes the place of a function.
        Ok(kept(lua, &object.data, INPUTS)?.raw_set(name, Value::Nil)?)
    })?;
    methods.object("set_ramp", 4, |lua, object, arguments| {
        let name = arguments.next("name").text()?;
        let (value, rate) = (arguments.next("value").number()?, arguments.next("rate").number()?);
        let unit = arguments.unit()?;
        object
            .change(|own| Ok(own.analog_mut().set_ramp(&name, value, rate, unit.as_deref())?))?;
        Ok(kept(lua, &object.data, INPUTS)?.raw_set(name, Value::Nil)?)
    })?;
    methods.object("set_input_function", 3, |lua, object, arguments| {
        let name = arguments.next("name").text()?;
        let function = arguments.next("function").function()?;
        let callback = Callback::new(lua, &function)?;
        let mut own = InputFunction::new(move |time: f64| callback.number(time));
        let given = arguments.options(&["every", "continuous", "rate", "unit"])?;
        let every = given.get("every").map(Given::number).transpose()?;
        let mut continuous = false;
        given.read("continuous", &mut continuous, Given::boolean)?;
        match (every, continuous) {
            (Some(_), true) => {
                let text = "an input function is either sampled with `every` or `continuous`";
                return Err(wrong(text).into());
            }
            (Some(every), false) => own = own.every(every),
            (None, true) => own = own.continuous(),
            (None, false) => {}
        }
        let rate = given.get("rate").map(Given::function).transpose()?;
        if let Some(rate) = &rate {
            let callback = Callback::new(lua, rate)?;
            own = own.with_rate(move |time: f64| callback.number(time));
        }
        if let Some(unit) = given.get("unit") {
            own = own.in_unit(unit.text()?);
        }
        object.change(|run| Ok(run.analog_mut().set_input_function(&name, own)?))?;
        let both = lua.create_table()?;
        both.raw_set("value", function)?;
        both.raw_set("rate", rate)?;
        Ok(kept(lua, &object.data, INPUTS)?.raw_set(name, both)?)
    })?;
    methods.object("set_function", 2, |lua, object, arguments| {
        let name = arguments.next("name").text()?;
        let function = arguments.next("function").function()?;
        let callback = Callback::new(lua, &function)?;
        let own = HostFunction::new(move |given: &[f64]| {
            callback.number(mlua::Variadic::from_iter(given.iter().copied()))
        });
        object.change(|run| Ok(run.analog_mut().set_function(&name, own)?))?;
        Ok(kept(lua, &object.data, EQUATIONS)?.raw_set(name, function)?)
    })
}

fn add_running(methods: &Methods<Running>) -> mlua::Result<()> {
    methods.change("start", 0, |_, own, _| Ok(own.0.start()?))?;
    methods.change("advance_to", 1, |_, own, arguments| {
        Ok(ending(own.0.advance_to(arguments.next("time").number()?)?))
    })?;
    methods.change("advance_by", 1, |_, own, arguments| {
        Ok(ending(own.0.advance_by(arguments.next("time").number()?)?))
    })?;
    methods.change("run", 0, |_, own, _| Ok(ending(own.0.run()?)))?;
    methods.change("finish", 0, |_, own, _| Ok(own.0.finish()?))?;
    methods.change("take_messages", 0, |lua, own, _| Ok(written(lua, own.0.take_messages())?))?;
    methods.read("time", 0, |_, own, _| Ok(own.0.time()))?;
    methods.read("is_started", 0, |_, own, _| Ok(own.0.is_started()))?;
    methods.read("canceller", 0, |lua, own, _| create(lua, Canceller(own.0.canceller())))?;
    add_snapshots(methods, |own| own.0.snapshot(), |own, snapshot| own.0.restore(snapshot))
}

/// Adds `snapshot` and `restore`, which concern functions of the program too.
pub fn add_snapshots<T: Class, S: Class>(
    methods: &Methods<T>,
    save: impl Fn(&T) -> S + 'static,
    restore: impl Fn(&mut T, &S) -> Outcome<()> + 'static,
) -> mlua::Result<()> {
    methods.object("snapshot", 0, move |lua, object, _| {
        let made = create(lua, object.read(|own| Ok(save(own)))?)?;
        keep_too(lua, &object.data, &made, INPUTS)?;
        Ok(made)
    })?;
    methods.object("restore", 1, move |lua, object, arguments| {
        let snapshot: Object<S> = arguments.next("snapshot").object()?;
        let result = object.change(|run| Ok(restore(run, &*snapshot.value()?)?));
        if result.is_ok() {
            keep_too(lua, &snapshot.data, &object.data, INPUTS)?;
        } else {
            // It may have taken over some of the functions. No input has an
            // empty name.
            let own = kept(lua, &snapshot.data, INPUTS)?;
            if !own.is_empty() {
                kept(lua, &object.data, INPUTS)?.raw_set("", own)?;
            }
        }
        result
    })
}

/// Adds what a run has found.
pub fn add_found<T: Analog>(methods: &Methods<T>) -> mlua::Result<()> {
    methods.read("value", 2, |_, own, arguments| {
        let (name, unit) = (arguments.next("name").text()?, arguments.unit()?);
        Ok(own.analog().value(&name, unit.as_deref())?)
    })?;
    methods.read("save_view", 2, |_, own, arguments| {
        let path = arguments.next("path").text()?;
        let given = arguments.options(&["plots", "title"])?;
        let mut options = ViewOptions::default();
        if let Some(plots) = given.get("plots") {
            options.plots = plots.texts()?;
        }
        options.title = given.get("title").map(Given::text).transpose()?;
        Ok(own.analog().save_view(path, &options)?)
    })?;
    methods.read("results", 0, |lua, own, _| create(lua, own.analog().results()))?;
    methods.read("energy", 0, |lua, own, _| Ok(energy(lua, &own.analog().energy()?)?))?;
    methods.read("summary", 0, |lua, own, _| Ok(summary(lua, &own.analog().summary())?))?;
    methods.read("warnings", 0, |lua, own, _| Ok(messages(lua, &own.analog().warnings())?))
}

fn add_answers(methods: &Methods<Running>) -> mlua::Result<()> {
    methods.read("explain_value", 2, |lua, own, arguments| {
        let (name, time) = (arguments.next("name").text()?, arguments.next("time").number()?);
        Ok(explanation(lua, &(&own.0.explain_value(&name, time)?).into())?)
    })?;
    methods.read("explain_change", 3, |lua, own, arguments| {
        let name = arguments.next("name").text()?;
        let (from, to) = (arguments.next("from").number()?, arguments.next("to").number()?);
        Ok(explanation(lua, &(&own.0.explain_change(&name, from, to)?).into())?)
    })?;
    methods.read("explain_slow", 2, |lua, own, arguments| {
        let (from, to) = (arguments.next("from").number()?, arguments.next("to").number()?);
        Ok(explanation(lua, &(&own.0.explain_slow(from, to)?).into())?)
    })
}

fn add_analyses(methods: &Methods<Running>) -> mlua::Result<()> {
    methods.object("operating_point", 0, |lua, object, _| {
        point(lua, object, object.read(|own| Ok(own.0.operating_point()?))?)
    })?;
    methods.object("operating_point_for", 1, |lua, object, arguments| {
        let analysis = analysis_kind(&arguments.next("analysis").text()?)?;
        point(lua, object, object.read(|own| Ok(own.0.operating_point_for(analysis)?))?)
    })?;
    methods.object("trim", 1, |lua, object, arguments| {
        let request = study::trim(&arguments.next("request"))?;
        point(lua, object, object.read(|own| Ok(own.0.trim(&request)?))?)
    })?;
    methods.read("linearise", 2, |lua, own, arguments| {
        let (inputs, outputs) =
            (arguments.next("inputs").texts()?, arguments.next("outputs").texts()?);
        create(lua, own.0.linearise(&study::names(&inputs), &study::names(&outputs))?)
    })?;
    methods.read("noise", 3, |lua, own, arguments| {
        let output = arguments.next("output").text()?;
        let frequencies = arguments.next("frequencies").numbers()?;
        let given = arguments.options(&["input"])?;
        let input = given.get("input").map(Given::text).transpose()?;
        Ok(spectrum(lua, &own.0.noise(&output, input.as_deref(), &frequencies)?)?)
    })?;
    methods.read("noise_total", 3, |lua, own, arguments| {
        let output = arguments.next("output").text()?;
        let lowest = arguments.next("lowest").number()?;
        let highest = arguments.next("highest").number()?;
        Ok(noise_total(lua, &own.0.noise_total(&output, lowest, highest)?)?)
    })?;
    methods.read("s_parameters", 2, |lua, own, arguments| {
        let frequencies = arguments.next("frequencies").numbers()?;
        let options = network::options(arguments)?;
        create(lua, own.0.radio_network(&frequencies, &options)?)
    })?;
    methods.read("periodic_state", 2, |lua, own, arguments| {
        create(lua, own.0.steady_state(&periodic::request(arguments)?)?)
    })?;
    methods.read("follow_periodic", 2, |lua, own, arguments| {
        let state = arguments.next("state").object::<SteadyState>()?;
        let given = arguments.next("periods");
        let periods =
            u32::try_from(given.whole()?).map_err(|_| given.refuse("a smaller number"))?;
        state.read(|state| Ok(periodic::followed(lua, own.0.follow_steady(state, periods)?)?))
    })?;
    methods.read("stimulated", 3, |lua, own, arguments| {
        let output = arguments.next("output").text()?;
        let frequencies = arguments.next("frequencies").numbers()?;
        let given = arguments.options(&["analysis"])?;
        let mut analysis = "ac".to_owned();
        given.read("analysis", &mut analysis, Given::text)?;
        Ok(response(lua, &own.0.stimulated(&output, &analysis, &frequencies)?)?)
    })?;
    methods.change("start_fault", 1, |_, own, arguments| {
        Ok(own.0.start_fault(&arguments.next("fault").text()?)?)
    })?;
    methods.change("end_fault", 1, |_, own, arguments| {
        Ok(own.0.end_fault(&arguments.next("fault").text()?)?)
    })?;
    methods.read("fault_changes", 0, |lua, own, _| {
        Ok(super::faults::changes(lua, &own.0.fault_changes())?)
    })?;
    methods.object("sweep", 3, study::sweep)?;
    methods.object("sweep_with", 3, study::sweep_with)?;
    methods.object("optimise", 2, super::optimise::fixed)?;
    methods.read("sensitivities", 3, study::sensitivities)?;
    methods.read("fit", 3, study::fit)
}

/// An operating point, whose simulation uses the same functions.
fn point(lua: &Lua, object: &Object<Running>, own: OperatingPoint) -> Answer<Table> {
    let simulation = sibling(lua, &object.data, own.simulation)?;
    Ok(record!(lua, {
        simulation: simulation.into_lua(lua)?,
        satisfied: own.satisfied,
        equations: equations(lua, own.equations)?,
        rates: quantities(lua, own.rates)?,
    })?)
}

impl Class for Snapshot {
    const NAME: &'static str = "snapshot";

    fn describe(&self) -> String {
        "of a simulation".into()
    }

    fn add_methods(_: &Methods<Self>) -> mlua::Result<()> {
        Ok(())
    }
}

/// Stops a run, for example from a function that the run calls.
pub struct Canceller(pub Cancel);

impl Class for Canceller {
    const NAME: &'static str = "canceller";

    fn describe(&self) -> String {
        "of a simulation".into()
    }

    fn add_methods(methods: &Methods<Self>) -> mlua::Result<()> {
        methods.read("cancel", 0, |_, own, _| {
            own.0.cancel();
            Ok(())
        })
    }
}
