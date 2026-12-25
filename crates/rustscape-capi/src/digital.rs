//! Designs in digital Verilog.
//!
//! A project whose file ends in `.v` is a design in digital Verilog. It has no
//! equations; an event engine runs it. Times are in seconds and rounded to the
//! precision of the design. Names are paths from the uppermost module on, such
//! as `top.counter.q`, and `top.memory[3]` for an element of an array.
//!
//! Only one thread can use a run at a time, as with simulations.

use std::ffi::CString;
use std::sync::{Mutex, TryLockError};

use rustscape::session::{
    DigitalModel, DigitalOptions, DigitalSignal, DigitalSimulation, DigitalSnapshot, Outcome, Trace,
};
use rustscape::solver::Progress;

use crate::foreign::{
    Give, In, Letters, Made, Out, OutNumbers, OutText, RecordIn, RecordOut, Text, Texts, Use,
};
use crate::list::entry;
use crate::message::{Messages, rustscape_messages};
use crate::object::{Opaque, broken};
use crate::output::{rustscape_model_messages, written};
use crate::project::rustscape_project;
use crate::simulation::{Canceller, ending, rustscape_canceller};
use crate::status::{c_text, call, invalid, rustscape_status};

/// A design in digital Verilog with everything it contains. It never changes.
pub struct rustscape_digital_model {
    _private: [u8; 0],
}

impl Opaque for rustscape_digital_model {
    type Value = DigitalModel;
    const NAME: &'static str = "digital model";
}

/// Gives 1 if a project is a design in digital Verilog, otherwise 0.
#[unsafe(no_mangle)]
pub extern "C" fn rustscape_project_is_digital(
    project: In<rustscape_project>,
    digital: Out<i32>,
) -> rustscape_status {
    call(|| digital.put(i32::from(project.get()?.read().is_digital()), "digital"))
}

/// Builds a design in digital Verilog.
///
/// If `module` is null, all modules that no other one uses are its uppermost
/// ones. The parameters called `names`, such as `WIDTH` or `stage.WIDTH`, get the
/// `values`, which are written as in the language, such as `8` or `4'b0101`; both
/// lists have `count` entries.
#[unsafe(no_mangle)]
pub extern "C" fn rustscape_project_digital(
    project: In<rustscape_project>,
    module: Text,
    names: Texts,
    values: Texts,
    count: usize,
    model: Made<rustscape_digital_model>,
) -> rustscape_status {
    call(|| {
        model.clear("model")?;
        let names = names.get(count, "names")?;
        let overrides: Vec<_> = names.into_iter().zip(values.get(count, "values")?).collect();
        let own = project.get()?;
        model.put(own.read().digital(module.optional("module")?, &overrides)?);
        Ok(())
    })
}

/// Gives what is probably wrong but does not prevent using the design.
#[unsafe(no_mangle)]
pub extern "C" fn rustscape_digital_model_warnings(
    model: In<rustscape_digital_model>,
    messages: Made<rustscape_messages>,
) -> rustscape_status {
    call(|| {
        messages.clear("messages")?;
        messages.put(Messages::new(model.get()?.warnings()));
        Ok(())
    })
}

/// Releases a design. Runs of it stay.
#[unsafe(no_mangle)]
pub extern "C" fn rustscape_digital_model_release(
    model: Give<rustscape_digital_model>,
) -> rustscape_status {
    call(|| model.release())
}

/// How a design runs and what to record. Times are in seconds.
#[repr(C)]
#[derive(Debug, Clone, Copy)]
pub struct rustscape_digital_options {
    /// The size of this struct.
    pub size: usize,
    /// Where a complete run ends, or 0 to go on until `$finish` or until nothing
    /// happens any more, the default. Many designs do neither.
    pub stop: f64,
    /// Patterns of nets and variables to record, such as `top.**`. If this and
    /// `without` are empty, the design decides with `$dumpvars`.
    pub record: Texts,
    /// How many there are.
    pub record_count: usize,
    /// Patterns of those not to record. On its own, it leaves out some of
    /// everything.
    pub without: Texts,
    /// How many there are.
    pub without_count: usize,
}

/// Sets the defaults. Pass the size of the struct.
#[unsafe(no_mangle)]
pub extern "C" fn rustscape_digital_options_init(
    options: RecordOut<rustscape_digital_options>,
    size: usize,
) -> rustscape_status {
    let defaults = rustscape_digital_options {
        size,
        stop: 0.0,
        record: Texts::NONE,
        record_count: 0,
        without: Texts::NONE,
        without_count: 0,
    };
    call(|| options.begin(&defaults, size, "options"))
}

fn options(given: RecordIn<rustscape_digital_options>) -> Outcome<DigitalOptions> {
    let Some(own) = given.optional("options")? else { return Ok(DigitalOptions::default()) };
    let owned = |list: Vec<&str>| list.into_iter().map(str::to_owned).collect();
    Ok(DigitalOptions {
        stop: (own.stop != 0.0).then_some(own.stop),
        record: owned(own.record.get(own.record_count, "record")?),
        without: owned(own.without.get(own.without_count, "without")?),
    })
}

/// A run of a design in digital Verilog.
pub struct rustscape_digital {
    _private: [u8; 0],
}

/// A run that only one can use at a time.
#[derive(Debug)]
pub struct Running(Mutex<DigitalSimulation>);

impl Opaque for rustscape_digital {
    type Value = Running;
    const NAME: &'static str = "digital run";
}

/// Does something with a run, and never waits for another thread.
fn with_run<R>(
    handle: In<rustscape_digital>,
    body: impl FnOnce(&mut DigitalSimulation) -> Outcome<R>,
) -> Outcome<R> {
    let run = handle.get()?;
    let mut run = run.0.try_lock().map_err(|problem| match problem {
        TryLockError::Poisoned(_) => broken(rustscape_digital::NAME),
        TryLockError::WouldBlock => invalid("this run is in use by another thread"),
    })?;
    body(&mut run)
}

/// Prepares a run at the time zero. `options` can be null.
#[unsafe(no_mangle)]
pub extern "C" fn rustscape_digital_model_simulate(
    model: In<rustscape_digital_model>,
    options: RecordIn<rustscape_digital_options>,
    run: Made<rustscape_digital>,
) -> rustscape_status {
    call(|| {
        run.clear("run")?;
        let own = model.get()?.simulate(&self::options(options)?)?;
        run.put(Running(Mutex::new(own)));
        Ok(())
    })
}

/// Runs something and tells how far it went.
fn advance(
    run: Use<rustscape_digital>,
    progress: &Out<i32>,
    body: impl FnOnce(&mut DigitalSimulation) -> Outcome<Progress>,
) -> rustscape_status {
    call(|| {
        progress.offer(ending(with_run(run, body)?));
        Ok(())
    })
}

/// Does everything up to a time in seconds, and at this time.
///
/// `progress` gets one of `rustscape_progress`, and can be null. If the design
/// fails, only restoring a snapshot helps; what was recorded can still be read.
#[unsafe(no_mangle)]
pub extern "C" fn rustscape_digital_advance_to(
    run: Use<rustscape_digital>,
    time: f64,
    progress: Out<i32>,
) -> rustscape_status {
    advance(run, &progress, |own| own.advance_to(time))
}

/// Advances by a time in seconds, like `rustscape_digital_advance_to`. A time of
/// 0 does what follows from values that were set.
#[unsafe(no_mangle)]
pub extern "C" fn rustscape_digital_advance_by(
    run: Use<rustscape_digital>,
    time: f64,
    progress: Out<i32>,
) -> rustscape_status {
    advance(run, &progress, |own| own.advance_by(time))
}

/// Advances to the `stop` time of the options, or without one until `$finish` or
/// until nothing happens any more.
#[unsafe(no_mangle)]
pub extern "C" fn rustscape_digital_run(
    run: Use<rustscape_digital>,
    progress: Out<i32>,
) -> rustscape_status {
    advance(run, &progress, DigitalSimulation::run)
}

/// Gives the present time in seconds.
#[unsafe(no_mangle)]
pub extern "C" fn rustscape_digital_time(
    run: In<rustscape_digital>,
    time: Out<f64>,
) -> rustscape_status {
    call(|| time.put(with_run(run, |own| Ok(own.time()))?, "time"))
}

/// Gives the time in seconds at which something happens next, or infinity if only
/// a change from outside can cause anything.
#[unsafe(no_mangle)]
pub extern "C" fn rustscape_digital_next_time(
    run: In<rustscape_digital>,
    time: Out<f64>,
) -> rustscape_status {
    call(|| {
        let own = with_run(run, |own| Ok(own.next_time()))?;
        time.put(own.unwrap_or(f64::INFINITY), "time")
    })
}

/// Gives the shortest step of the design in seconds.
#[unsafe(no_mangle)]
pub extern "C" fn rustscape_digital_precision(
    run: In<rustscape_digital>,
    precision: Out<f64>,
) -> rustscape_status {
    call(|| precision.put(with_run(run, |own| Ok(own.precision()))?, "precision"))
}

/// Gives the present value of a net, a variable or an element of an array. It is
/// exact up to 53 bits. Fails with the code `unknown-value` if some bits are `x`
/// or `z`.
#[unsafe(no_mangle)]
pub extern "C" fn rustscape_digital_value(
    run: In<rustscape_digital>,
    name: Text,
    value: Out<f64>,
) -> rustscape_status {
    call(|| {
        let name = name.get("name")?;
        value.put(with_run(run, |own| own.value(name))?, "value")
    })
}

/// Copies the present bits as a text, the highest bit first, with the letters
/// `0`, `1`, `x` and `z`.
///
/// `bits` has room for `capacity` bytes, one more than there are bits. `length`
/// gets the number of bits, and can be null. If `bits` is null, only `length` is
/// written.
#[unsafe(no_mangle)]
pub extern "C" fn rustscape_digital_bits(
    run: In<rustscape_digital>,
    name: Text,
    bits: Letters,
    capacity: usize,
    length: Out<usize>,
) -> rustscape_status {
    call(|| {
        let name = name.get("name")?;
        let own = with_run(run, |own| own.bits(name))?;
        bits.fill(capacity, &length, &c_text(&own))
    })
}

/// Gives a net or variable a value from outside. What follows from it happens
/// with the next advance.
///
/// A net gets one more driver, which stays until the next call or
/// `rustscape_digital_undrive`. A variable keeps the value until the design
/// assigns another one.
#[unsafe(no_mangle)]
pub extern "C" fn rustscape_digital_set(
    run: Use<rustscape_digital>,
    name: Text,
    value: f64,
) -> rustscape_status {
    call(|| {
        let name = name.get("name")?;
        with_run(run, |own| own.set(name, value))
    })
}

/// Like `rustscape_digital_set` with one letter for each bit, the highest one
/// first: `0`, `1`, `x` or `z`. A `z` does not drive a net.
#[unsafe(no_mangle)]
pub extern "C" fn rustscape_digital_set_bits(
    run: Use<rustscape_digital>,
    name: Text,
    bits: Text,
) -> rustscape_status {
    call(|| {
        let (name, bits) = (name.get("name")?, bits.get("bits")?);
        with_run(run, |own| own.set_bits(name, bits))
    })
}

/// Ends what `rustscape_digital_set` drives a net with.
#[unsafe(no_mangle)]
pub extern "C" fn rustscape_digital_undrive(
    run: Use<rustscape_digital>,
    name: Text,
) -> rustscape_status {
    call(|| {
        let name = name.get("name")?;
        with_run(run, |own| own.undrive(name))
    })
}

/// Takes what the design has written since the start or the last call, as with
/// `$display`.
#[unsafe(no_mangle)]
pub extern "C" fn rustscape_digital_take_messages(
    run: Use<rustscape_digital>,
    messages: Made<rustscape_model_messages>,
) -> rustscape_status {
    call(|| {
        messages.clear("messages")?;
        messages.put(written(with_run(run, |own| Ok(own.take_messages()))?));
        Ok(())
    })
}

/// Makes a canceller for a run. Make it before the run begins.
#[unsafe(no_mangle)]
pub extern "C" fn rustscape_digital_canceller(
    run: In<rustscape_digital>,
    canceller: Made<rustscape_canceller>,
) -> rustscape_status {
    call(|| {
        canceller.clear("canceller")?;
        canceller.put(Canceller::Run(with_run(run, |own| Ok(own.canceller()))?));
        Ok(())
    })
}

/// The state of a digital run at one moment, with what was recorded until then.
pub struct rustscape_digital_snapshot {
    _private: [u8; 0],
}

impl Opaque for rustscape_digital_snapshot {
    type Value = DigitalSnapshot;
    const NAME: &'static str = "snapshot of a digital run";
}

/// Saves the present state.
#[unsafe(no_mangle)]
pub extern "C" fn rustscape_digital_take_snapshot(
    run: Use<rustscape_digital>,
    snapshot: Made<rustscape_digital_snapshot>,
) -> rustscape_status {
    call(|| {
        snapshot.clear("snapshot")?;
        snapshot.put(with_run(run, |own| Ok(own.snapshot()))?);
        Ok(())
    })
}

/// Returns to a saved state, any number of times. The snapshot can be one of
/// another run of the same design.
#[unsafe(no_mangle)]
pub extern "C" fn rustscape_digital_restore(
    run: Use<rustscape_digital>,
    snapshot: In<rustscape_digital_snapshot>,
) -> rustscape_status {
    call(|| {
        let snapshot = snapshot.get()?;
        with_run(run, |own| own.restore(&snapshot))
    })
}

/// Releases a snapshot.
#[unsafe(no_mangle)]
pub extern "C" fn rustscape_digital_snapshot_release(
    snapshot: Give<rustscape_digital_snapshot>,
) -> rustscape_status {
    call(|| snapshot.release())
}

/// Writes what was recorded so far to a file for viewers of waveforms, whose name
/// ends in `.vcd` or `.fst`.
#[unsafe(no_mangle)]
pub extern "C" fn rustscape_digital_save(
    run: In<rustscape_digital>,
    path: Text,
) -> rustscape_status {
    call(|| {
        let path = path.get("path")?;
        with_run(run, |own| own.save(path))
    })
}

/// Releases a run. Its snapshots stay.
#[unsafe(no_mangle)]
pub extern "C" fn rustscape_digital_release(run: Give<rustscape_digital>) -> rustscape_status {
    call(|| run.release())
}

/// The nets, variables and named events of a design.
pub struct rustscape_digital_signals {
    _private: [u8; 0],
}

/// A signal with its texts for C.
#[derive(Debug)]
pub struct Signal {
    own: DigitalSignal,
    name: CString,
    kind: CString,
}

impl Opaque for rustscape_digital_signals {
    type Value = Vec<Signal>;
    const NAME: &'static str = "list of signals";
}

/// Signals with their texts.
pub fn listed(list: Vec<DigitalSignal>) -> Vec<Signal> {
    let convert =
        |own: DigitalSignal| Signal { name: c_text(&own.name), kind: c_text(own.kind), own };
    list.into_iter().map(convert).collect()
}

/// Gives every net, variable and named event, sorted by module.
#[unsafe(no_mangle)]
pub extern "C" fn rustscape_digital_get_signals(
    run: In<rustscape_digital>,
    signals: Made<rustscape_digital_signals>,
) -> rustscape_status {
    call(|| {
        signals.clear("signals")?;
        let list = with_run(run, |own| Ok(own.signals()))?;
        signals.put(listed(list));
        Ok(())
    })
}

/// A net, a variable or a named event. Set `size` before asking for it. The texts
/// belong to the list.
#[repr(C)]
#[derive(Debug, Clone, Copy)]
pub struct rustscape_digital_signal {
    /// The size of this struct.
    pub size: usize,
    /// The path.
    pub name: Text,
    /// The word that declares it, such as `wire`, `reg` or `real`.
    pub kind: Text,
    /// The number of bits, those of one element for an array, or 0 for real
    /// numbers and events.
    pub width: u32,
    /// 1 if the number has a sign, otherwise 0.
    pub is_signed: i32,
    /// 1 if it is a vector with a range, otherwise 0.
    pub is_vector: i32,
    /// 1 if it is an array, otherwise 0.
    pub is_array: i32,
    /// The first index of a vector.
    pub first: i64,
    /// The last index of a vector.
    pub last: i64,
    /// The first index of an array.
    pub first_element: i64,
    /// The last index of an array.
    pub last_element: i64,
}

/// Gives the number of signals.
#[unsafe(no_mangle)]
pub extern "C" fn rustscape_digital_signals_count(
    signals: In<rustscape_digital_signals>,
    count: Out<usize>,
) -> rustscape_status {
    call(|| count.put(signals.get()?.len(), "count"))
}

/// Gives a signal. The first has the index 0.
#[unsafe(no_mangle)]
pub extern "C" fn rustscape_digital_signals_get(
    signals: In<rustscape_digital_signals>,
    index: usize,
    signal: RecordOut<rustscape_digital_signal>,
) -> rustscape_status {
    call(|| {
        let list = signals.get()?;
        let own = entry(&list, index, "signal")?;
        let range = own.own.range.unwrap_or_default();
        let (first_element, last_element) = own.own.elements.unwrap_or_default();
        let parts = rustscape_digital_signal {
            size: 0,
            name: Text::of(&own.name),
            kind: Text::of(&own.kind),
            width: own.own.width,
            is_signed: i32::from(own.own.signed),
            is_vector: i32::from(own.own.range.is_some()),
            is_array: i32::from(own.own.elements.is_some()),
            first: range.0,
            last: range.1,
            first_element,
            last_element,
        };
        signal.put(&parts, "signal")
    })
}

/// Releases a list of signals.
#[unsafe(no_mangle)]
pub extern "C" fn rustscape_digital_signals_release(
    signals: Give<rustscape_digital_signals>,
) -> rustscape_status {
    call(|| signals.release())
}

/// What was recorded of a net or variable: every change, with the first value.
pub struct rustscape_trace {
    _private: [u8; 0],
}

/// A trace with its texts for C.
#[derive(Debug)]
pub struct Changes {
    own: Trace,
    bits: Vec<CString>,
}

impl Changes {
    /// Makes the texts.
    pub fn new(own: Trace) -> Self {
        Self { bits: own.bits.iter().map(|own| c_text(own)).collect(), own }
    }
}

impl Opaque for rustscape_trace {
    type Value = Changes;
    const NAME: &'static str = "trace";
}

/// Gives what was recorded of a net, a variable or an event so far. It does not
/// change any more if the run goes on.
#[unsafe(no_mangle)]
pub extern "C" fn rustscape_digital_trace(
    run: In<rustscape_digital>,
    name: Text,
    trace: Made<rustscape_trace>,
) -> rustscape_status {
    call(|| {
        trace.clear("trace")?;
        let name = name.get("name")?;
        let own = with_run(run, |own| own.trace(name))?;
        trace.put(Changes::new(own));
        Ok(())
    })
}

/// Gives the times of the changes in seconds. A named event has one for each time
/// it happened.
#[unsafe(no_mangle)]
pub extern "C" fn rustscape_trace_times(
    trace: In<rustscape_trace>,
    values: OutNumbers,
    count: Out<usize>,
) -> rustscape_status {
    call(|| values.put(&trace.get()?.own.times, &count, "values"))
}

/// Gives the value from each time on. It is not a number if some bits are
/// unknown.
#[unsafe(no_mangle)]
pub extern "C" fn rustscape_trace_values(
    trace: In<rustscape_trace>,
    values: OutNumbers,
    count: Out<usize>,
) -> rustscape_status {
    call(|| values.put(&trace.get()?.own.values, &count, "values"))
}

/// Gives the bits from a time on, the highest one first. Real numbers have none.
#[unsafe(no_mangle)]
pub extern "C" fn rustscape_trace_bits(
    trace: In<rustscape_trace>,
    index: usize,
    bits: OutText,
) -> rustscape_status {
    call(|| bits.put(entry(&trace.get()?.bits, index, "list of bits")?, "bits"))
}

/// Releases a trace.
#[unsafe(no_mangle)]
pub extern "C" fn rustscape_trace_release(trace: Give<rustscape_trace>) -> rustscape_status {
    call(|| trace.release())
}
