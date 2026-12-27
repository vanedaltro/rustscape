//! Options.
//!
//! A struct with options begins with its size. Call its `init` function first,
//! which sets the size and the defaults, then change what is needed. New
//! versions of the library add options only at the end, so that programs that
//! do not know them get the defaults. Where a function takes options, a null
//! pointer stands for all defaults. `docs/bindings.md` explains each option.

use rustscape::session::{self, CompileOptions, Options, Outcome};

use crate::foreign::{Numbers, Out, RecordIn, RecordOut, Text, Texts};
use crate::status::{call, invalid, rustscape_status};

/// How to compile a model.
#[repr(C)]
#[derive(Debug, Clone, Copy)]
pub struct rustscape_compile_options {
    /// The size of this struct.
    pub size: usize,
    /// Names of parameters that can change without compiling again.
    pub adjustable: Texts,
    /// How many there are.
    pub adjustable_count: usize,
    /// Names of inputs whose rate of change matters.
    pub input_derivative_names: Texts,
    /// What is known about each rate: `zero`, `supplied`, or the time constant
    /// of a filter such as `10 ms`.
    pub input_derivative_values: Texts,
    /// How many there are.
    pub input_derivative_count: usize,
    /// Computes the amplitudes of what alternates with this frequency in hertz,
    /// or 0 for the ordinary equations, the default. `rustscape_hertz` reads a
    /// text such as `50 Hz`.
    pub phasor: f64,
    /// With `phasor`: names of angles that turn with the network, such as
    /// `generator.theta`.
    pub rotating: Texts,
    /// How many there are.
    pub rotating_count: usize,
}

/// Sets the defaults. Pass the size of the struct.
#[unsafe(no_mangle)]
pub extern "C" fn rustscape_compile_options_init(
    options: RecordOut<rustscape_compile_options>,
    size: usize,
) -> rustscape_status {
    let defaults = rustscape_compile_options {
        size,
        adjustable: Texts::NONE,
        adjustable_count: 0,
        input_derivative_names: Texts::NONE,
        input_derivative_values: Texts::NONE,
        input_derivative_count: 0,
        phasor: 0.0,
        rotating: Texts::NONE,
        rotating_count: 0,
    };
    call(|| options.begin(&defaults, size, "options"))
}

/// Reads options for compiling.
pub fn compile_options(given: RecordIn<rustscape_compile_options>) -> Outcome<CompileOptions> {
    let Some(own) = given.optional("options")? else { return Ok(CompileOptions::default()) };
    let adjustable = own.adjustable.get(own.adjustable_count, "adjustable")?;
    let count = own.input_derivative_count;
    let names = own.input_derivative_names.get(count, "input_derivative_names")?;
    let values = own.input_derivative_values.get(count, "input_derivative_values")?;
    let pairs = names.into_iter().zip(values);
    let rates = pairs.map(|(name, text)| Ok((name.to_owned(), session::input_derivative(text)?)));
    let rotating = own.rotating.get(own.rotating_count, "rotating")?;
    let owned = |list: Vec<&str>| list.into_iter().map(str::to_owned).collect();
    let mut options = CompileOptions {
        adjustable: owned(adjustable),
        input_derivatives: rates.collect::<Outcome<_>>()?,
        ..CompileOptions::default()
    };
    options.set_phasor(chosen(own.phasor), owned(rotating))?;
    Ok(options)
}

/// How to run a model and what to record. Times are in seconds.
#[repr(C)]
#[derive(Debug, Clone, Copy)]
pub struct rustscape_options {
    /// The size of this struct.
    pub size: usize,
    /// How long a complete run is. Default: 10.
    pub stop: f64,
    /// Error allowed relative to the value of a variable. Default: 1e-6.
    pub rtol: f64,
    /// Error allowed relative to the typical size of a variable. Default: 1e-9.
    pub atol: f64,
    /// `bdf`, `bdf1` to `bdf5`, `trapezoidal` or `backward-euler`. Null stands
    /// for the default, `bdf`.
    pub method: Text,
    /// Longest step of the solver, or 0 for a fiftieth of `stop`, the default.
    pub max_step: f64,
    /// Patterns of variables to record. Null stands for the default, `**`, which
    /// is everything.
    pub record: Texts,
    /// How many there are.
    pub record_count: usize,
    /// Patterns of variables not to record. Default: none.
    pub without: Texts,
    /// How many there are.
    pub without_count: usize,
    /// Record at multiples of this time, or 0 to record after each step, the
    /// default.
    pub interval: f64,
    /// 1 to record also just before and after events, with `interval`.
    pub events: i32,
    /// 1 to keep momentum and charge when states jump.
    pub conserve_impulses: i32,
    /// 1 to keep energy accounts.
    pub energy: i32,
    /// Bytes that recorded values may use before older ones move to a file and
    /// can only be copied, or 0 for no limit, the default.
    pub memory_limit: u64,
    /// How many threads compute the steps of a large network, or the pieces of one
    /// that is split. 0 stands for one thread, the default, and -1 for as many as
    /// there are processors. The results are the same for every number.
    pub threads: i64,
}

/// Sets the defaults. Pass the size of the struct.
#[unsafe(no_mangle)]
pub extern "C" fn rustscape_options_init(
    options: RecordOut<rustscape_options>,
    size: usize,
) -> rustscape_status {
    call(|| {
        let own = Options::default();
        let defaults = rustscape_options {
            size,
            stop: own.stop,
            rtol: own.rtol,
            atol: own.atol,
            method: Text::of(c"bdf"),
            max_step: 0.0,
            record: Texts::NONE,
            record_count: 0,
            without: Texts::NONE,
            without_count: 0,
            interval: 0.0,
            events: 0,
            conserve_impulses: 0,
            energy: 0,
            memory_limit: 0,
            threads: 0,
        };
        options.begin(&defaults, size, "options")
    })
}

/// A number that stands for no choice if it is zero.
pub fn chosen(value: f64) -> Option<f64> {
    (value != 0.0).then_some(value)
}

/// Reads options for running.
pub fn options(given: RecordIn<rustscape_options>) -> Outcome<Options> {
    let mut options = Options::default();
    let Some(own) = given.optional("options")? else { return Ok(options) };
    if let Some(name) = own.method.optional("method")? {
        options.method = session::method(name)?;
    }
    let owned = |list: Vec<&str>| list.into_iter().map(str::to_owned).collect();
    if !own.record.is_null() {
        options.record = owned(own.record.get(own.record_count, "record")?);
    } else if own.record_count != 0 {
        return Err(invalid("`record` is a null pointer, but `record_count` is not 0"));
    }
    options.without = owned(own.without.get(own.without_count, "without")?);
    options.stop = own.stop;
    options.rtol = own.rtol;
    options.atol = own.atol;
    options.max_step = chosen(own.max_step);
    options.interval = chosen(own.interval);
    options.events = own.events != 0;
    options.conserve_impulses = own.conserve_impulses != 0;
    options.energy = own.energy != 0;
    options.threads = match own.threads {
        0 => 1,
        -1 => 0,
        threads => usize::try_from(threads)
            .map_err(|_| invalid("`threads` must be a number of threads, 0 or -1"))?,
    };
    // More than fits into the memory of the machine is no limit.
    let limit = Some(own.memory_limit).filter(|limit| *limit != 0);
    options.memory_limit = limit.and_then(|limit| usize::try_from(limit).ok());
    Ok(options)
}

/// Inputs and adjustable parameters to find. All numbers are in SI units.
#[repr(C)]
#[derive(Debug, Clone, Copy)]
pub struct rustscape_unknowns {
    /// The size of this struct.
    pub size: usize,
    /// Their names.
    pub names: Texts,
    /// Where to begin, or null for the present values. NaN stands for the
    /// present value of one of them.
    pub guesses: Numbers,
    /// The lowest values allowed, or null for no bounds.
    pub lower: Numbers,
    /// The highest values allowed, or null for no bounds.
    pub upper: Numbers,
    /// How many there are.
    pub count: usize,
}

/// Sets the defaults. Pass the size of the struct.
#[unsafe(no_mangle)]
pub extern "C" fn rustscape_unknowns_init(
    unknowns: RecordOut<rustscape_unknowns>,
    size: usize,
) -> rustscape_status {
    let defaults = rustscape_unknowns {
        size,
        names: Texts::NONE,
        guesses: Numbers::NONE,
        lower: Numbers::NONE,
        upper: Numbers::NONE,
        count: 0,
    };
    call(|| unknowns.begin(&defaults, size, "unknowns"))
}

/// One quantity to find.
pub struct Wanted {
    pub name: String,
    pub guess: Option<f64>,
    pub bounds: (f64, f64),
}

/// Reads what is to be found.
pub fn unknowns(given: RecordIn<rustscape_unknowns>) -> Outcome<Vec<Wanted>> {
    let own = given.get("unknowns")?;
    let names = own.names.get(own.count, "names")?;
    let guesses = own.guesses.optional(own.count, "guesses")?;
    let lower = own.lower.optional(own.count, "lower")?;
    let upper = own.upper.optional(own.count, "upper")?;
    let at = |list: Option<&[f64]>, k: usize, other| list.map_or(other, |list| list[k]);
    let read = |(k, name): (usize, &str)| Wanted {
        name: name.to_owned(),
        guess: Some(at(guesses, k, f64::NAN)).filter(|guess| !guess.is_nan()),
        bounds: (at(lower, k, f64::NEG_INFINITY), at(upper, k, f64::INFINITY)),
    };
    Ok(names.into_iter().enumerate().map(read).collect())
}

/// Reads a time such as `2 ms` or `3 hr` in seconds.
#[unsafe(no_mangle)]
pub extern "C" fn rustscape_seconds(text: Text, seconds: Out<f64>) -> rustscape_status {
    call(|| seconds.put(session::seconds(text.get("text")?)?, "seconds"))
}

/// Reads a frequency such as `50 Hz` or `0.4 kHz` in hertz.
#[unsafe(no_mangle)]
pub extern "C" fn rustscape_hertz(text: Text, hertz: Out<f64>) -> rustscape_status {
    call(|| hertz.put(session::hertz(text.get("text")?)?, "hertz"))
}
