//! Models with a digital and an analog part.
//!
//! A project whose file ends in `.vams` is a program in Verilog-AMS with both
//! parts. `rustscape_model_couple` connects any other model with a design in
//! digital Verilog and with pins, which the program drives and reads.
//!
//! Only one thread can use a run at a time, as with simulations.

use std::ffi::{CString, c_void};
use std::sync::{Mutex, PoisonError, TryLockError};

use rustscape::session::{
    CompileOptions, Edge, End, Link, MixedModel, MixedOptions, MixedSimulation, MixedSnapshot,
    Outcome,
};
use rustscape::solver::Progress;
use rustscape::verilog::{Flow, InsertedConverter};

use crate::callback::{
    self, equation_function, rustscape_equation_function, rustscape_input_function,
    rustscape_release_function,
};
use crate::digital::{
    Changes, listed, rustscape_digital_model, rustscape_digital_signals, rustscape_trace,
};
use crate::foreign::{
    Give, In, Items, Letters, Made, Out, OutText, RecordIn, RecordOut, Text, Texts, Use,
};
use crate::list::{entry, rustscape_names, texts};
use crate::message::{Messages, rustscape_messages};
use crate::model::{Prepared, rustscape_compiled, rustscape_model};
use crate::object::{Opaque, broken};
use crate::options::{compile_options, options, rustscape_compile_options, rustscape_options};
use crate::output::{rustscape_model_messages, written_by_both};
use crate::project::rustscape_project;
use crate::report::{Accounts, Work, rustscape_energy, rustscape_summary};
use crate::results::{Recorded, rustscape_results};
use crate::simulation::{Canceller, ending, rustscape_canceller, view_options};
use crate::status::{c_text, call, invalid, rustscape_status};

/// Connections that are not part of a model.
pub struct rustscape_links {
    _private: [u8; 0],
}

impl Opaque for rustscape_links {
    type Value = Mutex<Vec<Link>>;
    const NAME: &'static str = "list of links";
}

/// Makes an empty list of links.
#[unsafe(no_mangle)]
pub extern "C" fn rustscape_links_new(links: Made<rustscape_links>) -> rustscape_status {
    call(|| {
        links.clear("links")?;
        links.put(Mutex::default());
        Ok(())
    })
}

/// One end of a link. Set `size` before using it.
///
/// `kind` is one of these:
///
/// - `pin`: a pin, which `rustscape_mixed_exchange` drives and reads. The model
///   gets a pin for each new name.
/// - `net`: a net or variable of the digital part by its path, such as `top.pwm`.
/// - `levels`: an input of the analog part that is `low` for zero and `high` for
///   one, in SI units.
/// - `threshold`: a variable of the analog part, which is one above `high` and
///   zero below `low`, in SI units. Both can be the same.
/// - `number`: a number in SI units: an input of the analog part that gets the
///   value of a digital vector or real number, or a variable that the digital
///   part reads.
#[repr(C)]
#[derive(Debug, Clone, Copy)]
pub struct rustscape_end {
    /// The size of this struct.
    pub size: usize,
    /// What it is.
    pub kind: Text,
    /// The name of the pin, net, input or variable.
    pub name: Text,
    /// The lower value; other kinds do not use it.
    pub low: f64,
    /// The higher value; other kinds do not use it.
    pub high: f64,
}

fn end(given: RecordIn<rustscape_end>, what: &str) -> Outcome<End> {
    let own = given.get(what)?;
    End::of_kind(own.kind.get("kind")?, own.name.get("name")?, own.low, own.high)
}

/// Adds a link through which `to` gets what `from` has.
#[unsafe(no_mangle)]
pub extern "C" fn rustscape_links_add(
    links: Use<rustscape_links>,
    from: RecordIn<rustscape_end>,
    to: RecordIn<rustscape_end>,
) -> rustscape_status {
    call(|| {
        let link = Link::new(end(from, "from")?, end(to, "to")?);
        links.get()?.lock().unwrap_or_else(PoisonError::into_inner).push(link);
        Ok(())
    })
}

/// Releases a list of links. Models that were made with it stay.
#[unsafe(no_mangle)]
pub extern "C" fn rustscape_links_release(links: Give<rustscape_links>) -> rustscape_status {
    call(|| links.release())
}

fn listed_links(links: In<rustscape_links>) -> Outcome<Vec<Link>> {
    let own = links.optional()?;
    Ok(own.map_or_else(Vec::new, |own| own.lock().unwrap_or_else(PoisonError::into_inner).clone()))
}

/// A model with both parts. It never changes.
pub struct rustscape_mixed_model {
    _private: [u8; 0],
}

impl Opaque for rustscape_mixed_model {
    type Value = MixedModel;
    const NAME: &'static str = "mixed model";
}

/// Gives 1 if a project is a program in Verilog-AMS with a digital and an analog
/// part, otherwise 0.
#[unsafe(no_mangle)]
pub extern "C" fn rustscape_project_is_mixed(
    project: In<rustscape_project>,
    mixed: Out<i32>,
) -> rustscape_status {
    call(|| mixed.put(i32::from(project.get()?.read().is_mixed()), "mixed"))
}

/// How nets of both parts are connected.
#[repr(C)]
#[derive(Debug, Clone, Copy)]
pub struct rustscape_mixed_options {
    /// The size of this struct.
    pub size: usize,
    /// 1 to give each port of an instance its own converter, 0 to share them, the
    /// default. Rules of the program can decide this too.
    pub detailed: i32,
    /// The name of the `connectrules` that insert converters, or null for the
    /// only ones.
    pub rules: Text,
}

/// Sets the defaults. Pass the size of the struct.
#[unsafe(no_mangle)]
pub extern "C" fn rustscape_mixed_options_init(
    options: RecordOut<rustscape_mixed_options>,
    size: usize,
) -> rustscape_status {
    let defaults = rustscape_mixed_options { size, detailed: 0, rules: Text::NONE };
    call(|| options.begin(&defaults, size, "options"))
}

/// Builds and compiles a program in Verilog-AMS.
///
/// If `module` is null, all modules that no other one uses are its uppermost
/// ones. The parameters called `names` get the `values`, which are written as in
/// the language; both lists have `count` entries. `options`, `links` and
/// `compile` can be null.
#[unsafe(no_mangle)]
pub extern "C" fn rustscape_project_mixed(
    project: In<rustscape_project>,
    module: Text,
    names: Texts,
    values: Texts,
    count: usize,
    options: RecordIn<rustscape_mixed_options>,
    links: In<rustscape_links>,
    compile: RecordIn<rustscape_compile_options>,
    model: Made<rustscape_mixed_model>,
) -> rustscape_status {
    call(|| {
        model.clear("model")?;
        let names = names.get(count, "names")?;
        let overrides: Vec<_> = names.into_iter().zip(values.get(count, "values")?).collect();
        let given = options.optional("options")?;
        let rules = match &given {
            Some(own) => own.rules.optional("rules")?.map(str::to_owned),
            None => None,
        };
        let options = MixedOptions {
            rules,
            detailed: given.is_some_and(|own| own.detailed != 0),
            links: listed_links(links)?,
            compile: compile_options(compile)?,
        };
        let own = project.get()?;
        model.put(own.read().mixed(module.optional("module")?, &overrides, &options)?);
        Ok(())
    })
}

/// Connects a model with a design in digital Verilog and with pins, and compiles
/// it. `digital`, `links` and `compile` can be null.
#[unsafe(no_mangle)]
pub extern "C" fn rustscape_model_couple(
    model: In<rustscape_model>,
    digital: In<rustscape_digital_model>,
    links: In<rustscape_links>,
    compile: RecordIn<rustscape_compile_options>,
    mixed: Made<rustscape_mixed_model>,
) -> rustscape_status {
    call(|| {
        mixed.clear("mixed")?;
        let digital = digital.optional()?;
        let options: CompileOptions = compile_options(compile)?;
        let own = model.get()?;
        mixed.put(own.model().coupled(digital.as_deref(), &listed_links(links)?, &options)?);
        Ok(())
    })
}

/// Gives the analog part as a compiled model, which shows its inputs, parameters,
/// variables and functions.
#[unsafe(no_mangle)]
pub extern "C" fn rustscape_mixed_model_analog(
    model: In<rustscape_mixed_model>,
    analog: Made<rustscape_compiled>,
) -> rustscape_status {
    call(|| {
        analog.clear("analog")?;
        analog.put(Prepared::new(model.get()?.analog().clone()));
        Ok(())
    })
}

/// Gives the digital part, or null if there is none.
#[unsafe(no_mangle)]
pub extern "C" fn rustscape_mixed_model_digital(
    model: In<rustscape_mixed_model>,
    digital: Made<rustscape_digital_model>,
) -> rustscape_status {
    call(|| {
        digital.clear("digital")?;
        if let Some(own) = model.get()?.digital() {
            digital.put(own.clone());
        }
        Ok(())
    })
}

/// Gives the names of the pins. Their positions are those that
/// `rustscape_mixed_exchange` uses.
#[unsafe(no_mangle)]
pub extern "C" fn rustscape_mixed_model_pins(
    model: In<rustscape_mixed_model>,
    pins: Made<rustscape_names>,
) -> rustscape_status {
    call(|| {
        pins.clear("pins")?;
        pins.put(texts(model.get()?.pins()));
        Ok(())
    })
}

/// Gives what is probably wrong but does not prevent using the model.
#[unsafe(no_mangle)]
pub extern "C" fn rustscape_mixed_model_warnings(
    model: In<rustscape_mixed_model>,
    messages: Made<rustscape_messages>,
) -> rustscape_status {
    call(|| {
        messages.clear("messages")?;
        messages.put(Messages::new(model.get()?.warnings()));
        Ok(())
    })
}

/// Releases a model. Runs of it stay.
#[unsafe(no_mangle)]
pub extern "C" fn rustscape_mixed_model_release(
    model: Give<rustscape_mixed_model>,
) -> rustscape_status {
    call(|| model.release())
}

/// The converters that connect nets of both parts.
pub struct rustscape_converters {
    _private: [u8; 0],
}

/// A converter with its texts for C.
#[derive(Debug)]
pub struct Converter {
    path: CString,
    module: CString,
    rule: CString,
    flow: CString,
    analog: CString,
    digital: CString,
    above: CString,
    below: Vec<CString>,
    parameters: Vec<(CString, CString)>,
}

impl Opaque for rustscape_converters {
    type Value = Vec<Converter>;
    const NAME: &'static str = "list of converters";
}

fn converter(own: &InsertedConverter) -> Converter {
    let flow = match own.flow {
        Flow::ToDigital => "to-digital",
        Flow::ToAnalog => "to-analog",
        Flow::Both => "both",
    };
    let parameters = own.parameters.iter();
    Converter {
        path: c_text(&own.path),
        module: c_text(&own.module),
        rule: c_text(&own.rule),
        flow: c_text(flow),
        analog: c_text(&own.disciplines.0),
        digital: c_text(&own.disciplines.1),
        above: c_text(&own.above),
        below: texts(&own.below),
        parameters: parameters.map(|(name, value)| (c_text(name), c_text(value))).collect(),
    }
}

/// Gives the converters that were inserted into a program in Verilog-AMS.
#[unsafe(no_mangle)]
pub extern "C" fn rustscape_mixed_model_converters(
    model: In<rustscape_mixed_model>,
    converters: Made<rustscape_converters>,
) -> rustscape_status {
    call(|| {
        converters.clear("converters")?;
        converters.put(model.get()?.converters().iter().map(converter).collect());
        Ok(())
    })
}

/// A converter. Set `size` before asking for it. The texts belong to the list.
#[repr(C)]
#[derive(Debug, Clone, Copy)]
pub struct rustscape_converter {
    /// The size of this struct.
    pub size: usize,
    /// Its path. Its nets and variables have names below it.
    pub path: Text,
    /// The `connectmodule`.
    pub module: Text,
    /// The rule that chose it, as it is written.
    pub rule: Text,
    /// Its direction: `to-digital`, `to-analog` or `both`.
    pub flow: Text,
    /// The discipline at its analog side.
    pub analog: Text,
    /// The discipline at its digital side.
    pub digital: Text,
    /// The net in the upper module.
    pub above: Text,
    /// How many nets share it at the ports below.
    pub below_count: usize,
    /// How many parameters it has.
    pub parameter_count: usize,
}

/// Gives the number of converters.
#[unsafe(no_mangle)]
pub extern "C" fn rustscape_converters_count(
    converters: In<rustscape_converters>,
    count: Out<usize>,
) -> rustscape_status {
    call(|| count.put(converters.get()?.len(), "count"))
}

/// Gives a converter. The first has the index 0.
#[unsafe(no_mangle)]
pub extern "C" fn rustscape_converters_get(
    converters: In<rustscape_converters>,
    index: usize,
    converter: RecordOut<rustscape_converter>,
) -> rustscape_status {
    call(|| {
        let list = converters.get()?;
        let own = entry(&list, index, "converter")?;
        let parts = rustscape_converter {
            size: 0,
            path: Text::of(&own.path),
            module: Text::of(&own.module),
            rule: Text::of(&own.rule),
            flow: Text::of(&own.flow),
            analog: Text::of(&own.analog),
            digital: Text::of(&own.digital),
            above: Text::of(&own.above),
            below_count: own.below.len(),
            parameter_count: own.parameters.len(),
        };
        converter.put(&parts, "converter")
    })
}

/// Gives the name of a net at the ports below a converter.
#[unsafe(no_mangle)]
pub extern "C" fn rustscape_converters_below(
    converters: In<rustscape_converters>,
    index: usize,
    position: usize,
    net: OutText,
) -> rustscape_status {
    call(|| {
        let list = converters.get()?;
        let own = entry(&list, index, "converter")?;
        net.put(entry(&own.below, position, "net")?, "net")
    })
}

/// Gives the name of a parameter of a converter and its value as a text.
#[unsafe(no_mangle)]
pub extern "C" fn rustscape_converters_parameter(
    converters: In<rustscape_converters>,
    index: usize,
    position: usize,
    name: OutText,
    value: OutText,
) -> rustscape_status {
    call(|| {
        let list = converters.get()?;
        let own = entry(&list, index, "converter")?;
        let parameter = entry(&own.parameters, position, "parameter")?;
        name.put(&parameter.0, "name")?;
        value.put(&parameter.1, "value")
    })
}

/// Releases a list of converters.
#[unsafe(no_mangle)]
pub extern "C" fn rustscape_converters_release(
    converters: Give<rustscape_converters>,
) -> rustscape_status {
    call(|| converters.release())
}

/// A run of a model with both parts.
pub struct rustscape_mixed {
    _private: [u8; 0],
}

/// A run that only one can use at a time.
#[derive(Debug)]
pub struct Running(Mutex<MixedSimulation>);

impl Opaque for rustscape_mixed {
    type Value = Running;
    const NAME: &'static str = "mixed run";
}

/// Does something with a run, and never waits for another thread.
fn with_run<R>(
    handle: In<rustscape_mixed>,
    body: impl FnOnce(&mut MixedSimulation) -> Outcome<R>,
) -> Outcome<R> {
    let run = handle.get()?;
    let mut run = run.0.try_lock().map_err(|problem| match problem {
        TryLockError::Poisoned(_) => broken(rustscape_mixed::NAME),
        TryLockError::WouldBlock => {
            invalid("this run is in use by another thread, or by the caller itself")
        }
    })?;
    body(&mut run)
}

/// Prepares a run. `options` can be null.
#[unsafe(no_mangle)]
pub extern "C" fn rustscape_mixed_model_simulate(
    model: In<rustscape_mixed_model>,
    options: RecordIn<rustscape_options>,
    run: Made<rustscape_mixed>,
) -> rustscape_status {
    call(|| {
        run.clear("run")?;
        let own = model.get()?.simulate(&self::options(options)?)?;
        run.put(Running(Mutex::new(own)));
        Ok(())
    })
}

/// Finds the values at the start. Advancing does this too.
#[unsafe(no_mangle)]
pub extern "C" fn rustscape_mixed_start(run: Use<rustscape_mixed>) -> rustscape_status {
    call(|| with_run(run, MixedSimulation::start))
}

/// Runs something and tells how far it went.
fn advance(
    run: Use<rustscape_mixed>,
    progress: &Out<i32>,
    body: impl FnOnce(&mut MixedSimulation) -> Outcome<Progress>,
) -> rustscape_status {
    call(|| {
        progress.offer(ending(with_run(run, body)?));
        Ok(())
    })
}

/// Advances both parts to a time in seconds.
///
/// `progress` gets one of `rustscape_progress`, and can be null.
#[unsafe(no_mangle)]
pub extern "C" fn rustscape_mixed_advance_to(
    run: Use<rustscape_mixed>,
    time: f64,
    progress: Out<i32>,
) -> rustscape_status {
    advance(run, &progress, |own| own.advance_to(time))
}

/// Advances by a time in seconds, like `rustscape_mixed_advance_to`. A time of 0
/// does what follows from values that were set.
#[unsafe(no_mangle)]
pub extern "C" fn rustscape_mixed_advance_by(
    run: Use<rustscape_mixed>,
    time: f64,
    progress: Out<i32>,
) -> rustscape_status {
    advance(run, &progress, |own| own.advance_by(time))
}

/// Advances to the `stop` time of the options.
#[unsafe(no_mangle)]
pub extern "C" fn rustscape_mixed_run(
    run: Use<rustscape_mixed>,
    progress: Out<i32>,
) -> rustscape_status {
    advance(run, &progress, MixedSimulation::run)
}

/// Lets everything happen that the analog part does at the end.
#[unsafe(no_mangle)]
pub extern "C" fn rustscape_mixed_finish(run: Use<rustscape_mixed>) -> rustscape_status {
    call(|| with_run(run, MixedSimulation::finish))
}

/// Gives the present time in seconds.
#[unsafe(no_mangle)]
pub extern "C" fn rustscape_mixed_time(
    run: In<rustscape_mixed>,
    time: Out<f64>,
) -> rustscape_status {
    call(|| time.put(with_run(run, |own| Ok(own.time()))?, "time"))
}

/// Sets an input or adjustable parameter of the analog part from now on. The
/// value is in `unit`, or in SI units if it is null.
#[unsafe(no_mangle)]
pub extern "C" fn rustscape_mixed_set(
    run: Use<rustscape_mixed>,
    name: Text,
    value: f64,
    unit: Text,
) -> rustscape_status {
    call(|| {
        let (name, unit) = (name.get("name")?, unit.optional("unit")?);
        with_run(run, |own| own.analog_mut().set(name, value, unit))
    })
}

/// Lets an input of the analog part grow from `value` at the constant `rate` a
/// second, both in `unit` or in SI units.
#[unsafe(no_mangle)]
pub extern "C" fn rustscape_mixed_set_ramp(
    run: Use<rustscape_mixed>,
    name: Text,
    value: f64,
    rate: f64,
    unit: Text,
) -> rustscape_status {
    call(|| {
        let (name, unit) = (name.get("name")?, unit.optional("unit")?);
        with_run(run, |own| own.analog_mut().set_ramp(name, value, rate, unit))
    })
}

/// Lets a function of the program supply an input of the analog part, like
/// `rustscape_simulation_set_input_function`.
#[unsafe(no_mangle)]
pub extern "C" fn rustscape_mixed_set_input_function(
    run: Use<rustscape_mixed>,
    name: Text,
    function: RecordIn<rustscape_input_function>,
) -> rustscape_status {
    call(|| {
        let function = callback::input_function(function)?;
        let name = name.get("name")?;
        with_run(run, |own| own.analog_mut().set_input_function(name, function))
    })
}

/// Supplies a function that equations of the analog part call, like
/// `rustscape_simulation_set_function`.
#[unsafe(no_mangle)]
pub extern "C" fn rustscape_mixed_set_function(
    run: Use<rustscape_mixed>,
    name: Text,
    function: rustscape_equation_function,
    user: *mut c_void,
    release: rustscape_release_function,
) -> rustscape_status {
    call(|| {
        let function = equation_function(function, user, release)?;
        let name = name.get("name")?;
        with_run(run, |own| own.analog_mut().set_function(name, function))
    })
}

/// Gives the present value of a variable, input or parameter of the analog part,
/// in `unit` or in SI units if it is null.
#[unsafe(no_mangle)]
pub extern "C" fn rustscape_mixed_value(
    run: In<rustscape_mixed>,
    name: Text,
    unit: Text,
    value: Out<f64>,
) -> rustscape_status {
    call(|| {
        let (name, unit) = (name.get("name")?, unit.optional("unit")?);
        value.put(with_run(run, |own| own.analog().value(name, unit))?, "value")
    })
}

/// Gives every net, variable and named event of the digital part.
#[unsafe(no_mangle)]
pub extern "C" fn rustscape_mixed_get_signals(
    run: In<rustscape_mixed>,
    signals: Made<rustscape_digital_signals>,
) -> rustscape_status {
    call(|| {
        signals.clear("signals")?;
        signals.put(listed(with_run(run, |own| Ok(own.signals()))?));
        Ok(())
    })
}

/// Gives the present value of a net or variable of the digital part, like
/// `rustscape_digital_value`.
#[unsafe(no_mangle)]
pub extern "C" fn rustscape_mixed_digital_value(
    run: In<rustscape_mixed>,
    name: Text,
    value: Out<f64>,
) -> rustscape_status {
    call(|| {
        let name = name.get("name")?;
        value.put(with_run(run, |own| own.digital_value(name))?, "value")
    })
}

/// Copies the present bits of a net or variable of the digital part, like
/// `rustscape_digital_bits`.
#[unsafe(no_mangle)]
pub extern "C" fn rustscape_mixed_digital_bits(
    run: In<rustscape_mixed>,
    name: Text,
    bits: Letters,
    capacity: usize,
    length: Out<usize>,
) -> rustscape_status {
    call(|| {
        let name = name.get("name")?;
        let own = with_run(run, |own| own.digital_bits(name))?;
        bits.fill(capacity, &length, &c_text(&own))
    })
}

/// Gives a net or variable of the digital part a value from outside, like
/// `rustscape_digital_set`. The run starts with this, if it has not yet.
#[unsafe(no_mangle)]
pub extern "C" fn rustscape_mixed_set_digital(
    run: Use<rustscape_mixed>,
    name: Text,
    value: f64,
) -> rustscape_status {
    call(|| {
        let name = name.get("name")?;
        with_run(run, |own| own.set_digital_value(name, value))
    })
}

/// Like `rustscape_mixed_set_digital` with one letter for each bit, the highest
/// one first: `0`, `1`, `x` or `z`. A `z` does not drive a net.
#[unsafe(no_mangle)]
pub extern "C" fn rustscape_mixed_set_digital_bits(
    run: Use<rustscape_mixed>,
    name: Text,
    bits: Text,
) -> rustscape_status {
    call(|| {
        let (name, bits) = (name.get("name")?, bits.get("bits")?);
        with_run(run, |own| own.set_digital_bits(name, bits))
    })
}

/// Ends what `rustscape_mixed_set_digital` drives a net with.
#[unsafe(no_mangle)]
pub extern "C" fn rustscape_mixed_undrive_digital(
    run: Use<rustscape_mixed>,
    name: Text,
) -> rustscape_status {
    call(|| {
        let name = name.get("name")?;
        with_run(run, |own| own.undrive_digital(name))
    })
}

/// A change of a pin.
#[repr(C)]
#[derive(Debug, Clone, Copy)]
pub struct rustscape_edge {
    /// The time in picoseconds since the beginning of the run.
    pub time: u64,
    /// The position of the pin in `rustscape_mixed_model_pins`.
    pub pin: usize,
    /// The level from this time on, 0 or 1.
    pub level: i32,
}

/// Changes of pins.
pub struct rustscape_edges {
    _private: [u8; 0],
}

impl Opaque for rustscape_edges {
    type Value = Vec<Edge>;
    const NAME: &'static str = "list of edges";
}

/// Advances to a time in picoseconds while the program changes pins at exact
/// times, and gives how the other pins have changed since the last call.
///
/// `edges` has `count` changes between the present time and `until`. Those of pins
/// that the model drives are ignored. If the program pauses or finishes, or
/// someone cancels the run, `rustscape_mixed_time` is earlier than `until`. Edges
/// that are still to come then wait for the next call.
#[unsafe(no_mangle)]
pub extern "C" fn rustscape_mixed_exchange(
    run: Use<rustscape_mixed>,
    edges: Items<rustscape_edge>,
    count: usize,
    until: u64,
    changed: Made<rustscape_edges>,
) -> rustscape_status {
    call(|| {
        changed.clear("changed")?;
        let edges = edges.get(count, "edges")?.iter();
        let edge =
            |own: &rustscape_edge| Edge { time: own.time, pin: own.pin, level: own.level != 0 };
        let edges: Vec<Edge> = edges.map(edge).collect();
        changed.put(with_run(run, |own| own.exchange(&edges, until))?);
        Ok(())
    })
}

/// Gives the number of changes.
#[unsafe(no_mangle)]
pub extern "C" fn rustscape_edges_count(
    edges: In<rustscape_edges>,
    count: Out<usize>,
) -> rustscape_status {
    call(|| count.put(edges.get()?.len(), "count"))
}

/// Gives a change. The first has the index 0.
#[unsafe(no_mangle)]
pub extern "C" fn rustscape_edges_get(
    edges: In<rustscape_edges>,
    index: usize,
    edge: Out<rustscape_edge>,
) -> rustscape_status {
    call(|| {
        let list = edges.get()?;
        let own = entry(&list, index, "edge")?;
        let level = i32::from(own.level);
        edge.put(rustscape_edge { time: own.time, pin: own.pin, level }, "edge")
    })
}

/// Releases a list of changes.
#[unsafe(no_mangle)]
pub extern "C" fn rustscape_edges_release(edges: Give<rustscape_edges>) -> rustscape_status {
    call(|| edges.release())
}

/// Gives the present level of a pin, 0 or 1, by its position.
#[unsafe(no_mangle)]
pub extern "C" fn rustscape_mixed_level(
    run: In<rustscape_mixed>,
    pin: usize,
    level: Out<i32>,
) -> rustscape_status {
    call(|| {
        let own = with_run(run, |own| Ok(own.level(pin)))?;
        let own = own.ok_or_else(|| invalid(format!("there is no pin {pin}")))?;
        level.put(i32::from(own), "level")
    })
}

/// Records nets and variables of the digital part from now on, by patterns such
/// as `top.**`, except those of `without`. What was recorded before is lost.
#[unsafe(no_mangle)]
pub extern "C" fn rustscape_mixed_record_digital(
    run: Use<rustscape_mixed>,
    record: Texts,
    record_count: usize,
    without: Texts,
    without_count: usize,
) -> rustscape_status {
    call(|| {
        let owned = |list: Vec<&str>| list.into_iter().map(str::to_owned).collect::<Vec<_>>();
        let record = owned(record.get(record_count, "record")?);
        let without = owned(without.get(without_count, "without")?);
        with_run(run, |own| own.record_digital(&record, &without))
    })
}

/// Gives what was recorded of a net, variable or event of the digital part.
#[unsafe(no_mangle)]
pub extern "C" fn rustscape_mixed_trace(
    run: In<rustscape_mixed>,
    name: Text,
    trace: Made<rustscape_trace>,
) -> rustscape_status {
    call(|| {
        trace.clear("trace")?;
        let name = name.get("name")?;
        trace.put(Changes::new(with_run(run, |own| own.trace(name))?));
        Ok(())
    })
}

/// Writes what was recorded of the digital part to a file for viewers of
/// waveforms, whose name ends in `.vcd` or `.fst`.
#[unsafe(no_mangle)]
pub extern "C" fn rustscape_mixed_save_digital(
    run: In<rustscape_mixed>,
    path: Text,
) -> rustscape_status {
    call(|| {
        let path = path.get("path")?;
        with_run(run, |own| own.save_digital(path))
    })
}

/// Gives what was recorded of the analog part so far.
#[unsafe(no_mangle)]
pub extern "C" fn rustscape_mixed_results(
    run: In<rustscape_mixed>,
    results: Made<rustscape_results>,
) -> rustscape_status {
    call(|| {
        results.clear("results")?;
        results.put(Recorded::new(with_run(run, |own| Ok(own.results()))?));
        Ok(())
    })
}

/// Writes a page that shows the mechanisms of the analog part in motion, like
/// `rustscape_simulation_save_view`.
#[unsafe(no_mangle)]
pub extern "C" fn rustscape_mixed_save_view(
    run: In<rustscape_mixed>,
    path: Text,
    plots: Texts,
    plot_count: usize,
    title: Text,
) -> rustscape_status {
    call(|| {
        let path = path.get("path")?;
        let options = view_options(plots, plot_count, title)?;
        with_run(run, |own| own.analog().save_view(path, &options))
    })
}

/// Gives the energy that components of the analog part took and gave.
#[unsafe(no_mangle)]
pub extern "C" fn rustscape_mixed_energy(
    run: In<rustscape_mixed>,
    energy: Made<rustscape_energy>,
) -> rustscape_status {
    call(|| {
        energy.clear("energy")?;
        energy.put(Accounts::new(&with_run(run, |own| own.analog().energy())?));
        Ok(())
    })
}

/// Tells what the solver of the analog part did.
#[unsafe(no_mangle)]
pub extern "C" fn rustscape_mixed_summary(
    run: In<rustscape_mixed>,
    summary: Made<rustscape_summary>,
) -> rustscape_status {
    call(|| {
        summary.clear("summary")?;
        summary.put(Work::new(&with_run(run, |own| Ok(own.analog().summary()))?));
        Ok(())
    })
}

/// Gives what looked suspicious in the analog part so far.
#[unsafe(no_mangle)]
pub extern "C" fn rustscape_mixed_warnings(
    run: In<rustscape_mixed>,
    messages: Made<rustscape_messages>,
) -> rustscape_status {
    call(|| {
        messages.clear("messages")?;
        messages.put(Messages::new(&with_run(run, |own| Ok(own.analog().warnings()))?));
        Ok(())
    })
}

/// Takes what both parts have written since the start or the last call, as with
/// `$display`.
#[unsafe(no_mangle)]
pub extern "C" fn rustscape_mixed_take_messages(
    run: Use<rustscape_mixed>,
    messages: Made<rustscape_model_messages>,
) -> rustscape_status {
    call(|| {
        messages.clear("messages")?;
        messages.put(written_by_both(with_run(run, |own| Ok(own.take_messages()))?));
        Ok(())
    })
}

/// Makes a canceller for a run. Make it before the run begins.
#[unsafe(no_mangle)]
pub extern "C" fn rustscape_mixed_canceller(
    run: In<rustscape_mixed>,
    canceller: Made<rustscape_canceller>,
) -> rustscape_status {
    call(|| {
        canceller.clear("canceller")?;
        canceller.put(Canceller::Run(with_run(run, |own| Ok(own.canceller()))?));
        Ok(())
    })
}

/// The state of a mixed run at one moment.
pub struct rustscape_mixed_snapshot {
    _private: [u8; 0],
}

impl Opaque for rustscape_mixed_snapshot {
    type Value = MixedSnapshot;
    const NAME: &'static str = "snapshot of a mixed run";
}

/// Saves the present state with everything that was recorded.
#[unsafe(no_mangle)]
pub extern "C" fn rustscape_mixed_take_snapshot(
    run: In<rustscape_mixed>,
    snapshot: Made<rustscape_mixed_snapshot>,
) -> rustscape_status {
    call(|| {
        snapshot.clear("snapshot")?;
        snapshot.put(with_run(run, |own| Ok(own.snapshot()))?);
        Ok(())
    })
}

/// Returns to a saved state of a run of the same model, any number of times.
/// Edges and messages that were taken since then stay taken.
#[unsafe(no_mangle)]
pub extern "C" fn rustscape_mixed_restore(
    run: Use<rustscape_mixed>,
    snapshot: In<rustscape_mixed_snapshot>,
) -> rustscape_status {
    call(|| {
        let snapshot = snapshot.get()?;
        with_run(run, |own| own.restore(&snapshot))
    })
}

/// Releases a snapshot.
#[unsafe(no_mangle)]
pub extern "C" fn rustscape_mixed_snapshot_release(
    snapshot: Give<rustscape_mixed_snapshot>,
) -> rustscape_status {
    call(|| snapshot.release())
}

/// Releases a run. Its results and snapshots stay.
#[unsafe(no_mangle)]
pub extern "C" fn rustscape_mixed_release(run: Give<rustscape_mixed>) -> rustscape_status {
    call(|| run.release())
}
