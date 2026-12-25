//! Runs of designs in digital Verilog.

use std::fs::File;
use std::io::BufWriter;
use std::path::Path;
use std::sync::Arc;

use super::{DigitalModel, Error, Outcome};
use crate::digital::wave::{Format, Writer};
use crate::digital::{
    Bits, Declared, Engine, Item, Moment, NetKind, Program, SignalKind, Snapshot as State, Status,
    Value, from_real, to_real,
};
use crate::results::Selection;
use crate::solver::{Cancel, ModelMessage, Progress, poll};
use crate::{Diagnostic, Level, Origin};

/// How a design in digital Verilog runs.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct DigitalOptions {
    /// Where a complete run ends, in seconds. Without it, a run goes on until
    /// `$finish` or until nothing happens any more; many designs do neither.
    pub stop: Option<f64>,
    /// Patterns of nets and variables to record, such as `top.**`. If this and
    /// `without` are empty, the design decides with `$dumpvars` and its
    /// relatives, and records nothing without them.
    pub record: Vec<String>,
    /// Patterns of those not to record. On its own, it leaves out some of
    /// everything.
    pub without: Vec<String>,
}

/// A net, a variable or a named event of a design.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct DigitalSignal {
    /// The path, beginning with the uppermost module.
    pub name: String,
    /// The word that declares it, such as `wire`, `reg` or `real`.
    pub kind: &'static str,
    /// The number of bits, those of one element for an array. Zero for real
    /// numbers and events.
    pub width: u32,
    /// Whether the number has a sign.
    pub signed: bool,
    /// The first and the last index of a vector.
    pub range: Option<(i64, i64)>,
    /// The first and the last index of an array. Its elements are called like
    /// `top.memory[3]`.
    pub elements: Option<(i64, i64)>,
}

/// What was recorded of a net or variable: every change, with the first value.
#[derive(Debug, Clone, PartialEq, Default)]
#[non_exhaustive]
pub struct Trace {
    /// The times in seconds. A named event has one for each time it happened.
    pub times: Vec<f64>,
    /// The value from each time on. It is not a number if some bits are unknown,
    /// and 1 for events.
    pub values: Vec<f64>,
    /// The same bit by bit, the highest one first, in the letters `0`, `1`, `x`
    /// and `z`. Empty for real numbers.
    pub bits: Vec<String>,
}

/// Bytes that recorded values can use, about.
const MOST_RECORDED: usize = 1 << 30;

/// What was recorded so far. Snapshots share what they have in common.
#[derive(Debug, Clone, Default)]
struct Recorded {
    earlier: Vec<Arc<Vec<Moment>>>,
    last: Vec<Moment>,
    size: usize,
}

impl Recorded {
    fn add(&mut self, moments: Vec<Moment>) {
        let size = |value: &Value| match value {
            Value::Bits(bits) => 48 + bits.width() as usize / 4,
            Value::Real(_) => 48,
        };
        let sizes = moments.iter().flat_map(|own| &own.values).map(|(_, value)| size(value));
        self.size += sizes.sum::<usize>() + 64 * moments.len();
        self.last.extend(moments);
    }

    /// A copy that shares all moments.
    fn share(&mut self) -> Self {
        if !self.last.is_empty() {
            let mut last = std::mem::take(&mut self.last);
            // Without snapshots in between, two lists become one.
            match self.earlier.last_mut().and_then(Arc::get_mut) {
                Some(before) => before.append(&mut last),
                None => self.earlier.push(Arc::new(last)),
            }
        }
        self.clone()
    }

    fn all(&self) -> impl Iterator<Item = &[Moment]> {
        self.earlier.iter().map(|own| own.as_slice()).chain([self.last.as_slice()])
    }
}

/// The state of a digital run at one moment, with what was recorded until then.
#[derive(Debug, Clone)]
pub struct DigitalSnapshot {
    model: DigitalModel,
    state: State,
    recorded: Recorded,
    /// The patterns of the run, for what to record and what not.
    patterns: [Vec<String>; 2],
}

/// A run of a design in digital Verilog.
///
/// Times are in seconds and rounded to the precision of the design, its shortest
/// step. Paths begin with the uppermost module, as in `top.counter.q`.
///
/// ```
/// # let directory = std::env::temp_dir().join(format!("scape-run-{}", std::process::id()));
/// # std::fs::create_dir_all(&directory).unwrap();
/// # let path = directory.join("count.v");
/// # std::fs::write(&path, "`timescale 1ns/1ns
/// # module count(input clk, output reg [3:0] q);
/// #   initial q = 0;
/// #   always @(posedge clk) begin q <= q + 1; $display(\"%0d\", q); end
/// # endmodule").unwrap();
/// use rustscape::session::{DigitalOptions, Project};
///
/// // module count(input clk, output reg [3:0] q);
/// //   initial q = 0;
/// //   always @(posedge clk) begin q <= q + 1; $display("%0d", q); end
/// let model = Project::open(&path)?.digital(None, &[])?;
/// let options = DigitalOptions { record: vec!["count.q".into()], ..Default::default() };
/// let mut run = model.simulate(&options)?;
/// for _ in 0..3 {
///     run.set("count.clk", 0.0)?;
///     run.advance_by(5e-9)?;
///     run.set("count.clk", 1.0)?;
///     run.advance_by(5e-9)?;
/// }
/// assert_eq!((run.value("count.q")?, run.bits("count.q")?), (3.0, "0011".to_owned()));
/// assert_eq!(run.trace("count.q")?.times, [0.0, 5e-9, 15e-9, 25e-9]);
/// let written: String = run.take_messages().into_iter().map(|own| own.text).collect();
/// assert_eq!(written, "0\n1\n2\n");
/// # std::fs::remove_dir_all(&directory).unwrap();
/// # Ok::<(), rustscape::session::Error>(())
/// ```
#[derive(Debug)]
pub struct DigitalSimulation {
    model: DigitalModel,
    options: DigitalOptions,
    stop: Option<u64>,
    engine: Engine,
    recorded: Recorded,
    cancel: Cancel,
    /// An error left the engine in the middle of a step.
    is_broken: bool,
}

fn invalid(code: &'static str, text: impl Into<String>) -> Error {
    Diagnostic::error(code, text.into()).into()
}

/// A number of ticks as a time in seconds.
fn to_seconds(ticks: u64, tick: i32) -> f64 {
    #[expect(clippy::cast_precision_loss, reason = "seconds are rounded")]
    let count = ticks as f64;
    // One of both factors is exact, unlike a negative power of ten.
    if tick < 0 { count / 10_f64.powi(-tick) } else { count * 10_f64.powi(tick) }
}

/// A time in seconds as a number of ticks, to the nearest one.
#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "the range is checked before"
)]
fn to_ticks(seconds: f64, tick: i32) -> Outcome<u64> {
    if !(seconds.is_finite() && seconds >= 0.0) {
        return Err(invalid("invalid-setting", format!("{seconds} s is not a time to run to")));
    }
    let count = if tick < 0 { seconds * 10_f64.powi(-tick) } else { seconds / 10_f64.powi(tick) };
    let count = count.round();
    if count >= 2_f64.powi(63) {
        let text = format!("{seconds} s is too long for the time precision of the design");
        return Err(invalid("invalid-setting", text));
    }
    Ok(count as u64)
}

fn kind(declared: Declared) -> &'static str {
    match declared {
        Declared::Net(NetKind::Wire) => "wire",
        Declared::Net(NetKind::Single) => "uwire",
        Declared::Net(NetKind::And) => "wand",
        Declared::Net(NetKind::Or) => "wor",
        Declared::Net(NetKind::Pulldown) => "tri0",
        Declared::Net(NetKind::Pullup) => "tri1",
        Declared::Net(NetKind::Supply0) => "supply0",
        Declared::Net(NetKind::Supply1) => "supply1",
        Declared::Net(NetKind::Charge(_)) => "trireg",
        Declared::Register => "reg",
        Declared::Integer => "integer",
        Declared::Time => "time",
        Declared::Real => "real",
        Declared::RealNet => "wreal",
        Declared::RealTime => "realtime",
        Declared::Event => "event",
    }
}

/// The bits of an item, or of one element of an array.
fn width(program: &Program, item: &Item) -> u32 {
    let signal = item.parts.first().and_then(|part| program.signals.get(part.signal as usize));
    match signal.map(|signal| &signal.kind) {
        Some(SignalKind::Net { .. } | SignalKind::Bits(_)) => {
            item.parts.iter().map(|part| part.width).sum()
        }
        Some(SignalKind::Array { width, .. }) => *width,
        _ => 0,
    }
}

fn number(value: &Value, signed: bool) -> Option<f64> {
    match value {
        Value::Bits(bits) => bits.is_known().then(|| to_real(bits, signed)),
        Value::Real(value) => Some(*value),
    }
}

impl DigitalSimulation {
    pub(super) fn new(model: &DigitalModel, options: &DigitalOptions) -> Outcome<Self> {
        let mut engine = model.engine()?;
        let stop = options.stop.map(|stop| to_ticks(stop, engine.program().tick)).transpose()?;
        if let Some(items) = chosen(&engine, options)? {
            engine.record(&items);
        }
        Ok(Self {
            model: model.clone(),
            options: options.clone(),
            stop,
            engine,
            recorded: Recorded::default(),
            cancel: Cancel::default(),
            is_broken: false,
        })
    }

    /// The design.
    #[must_use]
    pub fn model(&self) -> &DigitalModel {
        &self.model
    }

    /// The options that the simulation was made with.
    #[must_use]
    pub fn options(&self) -> &DigitalOptions {
        &self.options
    }

    /// The engine, for functions that need it.
    #[must_use]
    pub fn inner(&self) -> &Engine {
        &self.engine
    }

    /// The shortest step of the design in seconds.
    #[must_use]
    pub fn precision(&self) -> f64 {
        to_seconds(1, self.tick())
    }

    fn tick(&self) -> i32 {
        self.engine.program().tick
    }

    /// Every net, variable and named event, sorted by module.
    #[must_use]
    pub fn signals(&self) -> Vec<DigitalSignal> {
        let program = self.engine.program();
        let signal = |(number, item): (u32, &Item)| DigitalSignal {
            name: self.engine.path(number).unwrap_or_default(),
            kind: kind(item.declared),
            width: width(program, item),
            signed: item.signed,
            range: item.range,
            elements: item.elements,
        };
        (0..).zip(&program.items).map(signal).collect()
    }

    // --- Running

    /// The present time in seconds.
    #[must_use]
    pub fn time(&self) -> f64 {
        to_seconds(self.engine.time(), self.tick())
    }

    /// When something happens next, in seconds, as far as it is known. Nothing
    /// if only a change from outside can cause anything, or the design has ended
    /// the run.
    #[must_use]
    pub fn next_time(&self) -> Option<f64> {
        self.engine.next_time().map(|time| to_seconds(time, self.tick()))
    }

    /// Does everything up to a time in seconds, and at this time.
    ///
    /// # Errors
    ///
    /// Fails if the time is in the past, the design does not let time go on, or
    /// it needs too much memory. After the last two, only
    /// [`restore`](Self::restore) helps; what was recorded can still be read.
    pub fn advance_to(&mut self, time: f64) -> Outcome<Progress> {
        let target = to_ticks(time, self.tick())?;
        if target < self.engine.time() {
            let text = format!("cannot go back to {time} s, the time is {} s", self.time());
            let help = "`restore` goes back to a snapshot";
            return Err(Diagnostic::error("invalid-request", text).help(help).into());
        }
        self.advance(Some(target))
    }

    /// Advances by a time in seconds.
    ///
    /// # Errors
    ///
    /// Fails like [`advance_to`](Self::advance_to).
    pub fn advance_by(&mut self, time: f64) -> Outcome<Progress> {
        let step = to_ticks(time, self.tick())?;
        self.advance(Some(self.engine.time().saturating_add(step)))
    }

    /// Advances to the `stop` time of the options, or without one until `$finish`
    /// or until nothing happens any more.
    ///
    /// # Errors
    ///
    /// Fails like [`advance_to`](Self::advance_to).
    pub fn run(&mut self) -> Outcome<Progress> {
        match self.stop {
            // As with equations, a run that is over stays where it is.
            Some(stop) => self.advance(Some(stop.max(self.engine.time()))),
            None => self.advance(None),
        }
    }

    fn check(&self) -> Outcome<()> {
        if self.is_broken {
            let text = "this run cannot go on after its error";
            let help = "restore a snapshot, or begin a new run";
            return Err(Diagnostic::error("invalid-request", text).help(help).into());
        }
        Ok(())
    }

    fn explain(&self, error: Diagnostic) -> Error {
        self.model.explain(error).at_time(self.time())
    }

    fn advance(&mut self, target: Option<u64>) -> Outcome<Progress> {
        self.check()?;
        loop {
            if self.cancel.take() {
                return Ok(Progress::Cancelled);
            }
            poll(self.time())?;
            let next = self.engine.next_time();
            if next.is_none_or(|next| target.is_some_and(|target| next > target)) {
                break;
            }
            let result = self.engine.step();
            self.recorded.add(self.engine.take_moments());
            match result {
                Ok(Status::Reached | Status::Idle) => {}
                Ok(Status::Stopped) => return Ok(Progress::Paused),
                Ok(Status::Finished) => return Ok(Progress::Finished),
                Err(error) => {
                    self.is_broken = true;
                    return Err(self.explain(error));
                }
            }
            if self.recorded.size > MOST_RECORDED {
                let text = "the recorded values need more than 1 GiB";
                let help = "choose fewer nets and variables with `record`";
                return Err(self.explain(Diagnostic::error("too-large", text).help(help)));
            }
        }
        // Nothing is left to be done until then, but the time goes on.
        let status = self.engine.advance(target.unwrap_or_else(|| self.engine.time()));
        let status = status.map_err(|error| self.explain(error))?;
        Ok(if status == Status::Finished { Progress::Finished } else { Progress::Reached })
    }

    /// A handle that stops this simulation from another thread.
    #[must_use]
    pub fn canceller(&self) -> Cancel {
        self.cancel.clone()
    }

    /// Takes what the design has written so far, as with `$display`.
    pub fn take_messages(&mut self) -> Vec<ModelMessage> {
        let tick = self.tick();
        let message = |(time, text)| ModelMessage {
            time: to_seconds(time, tick),
            level: Level::Output,
            text,
            origin: Origin::Generated { reason: "output of the design".into(), from: Vec::new() },
        };
        self.engine.take_messages().into_iter().map(message).collect()
    }

    // --- Values

    /// Finds an item, or an element of an array.
    fn find(&self, name: &str) -> Outcome<(u32, &Item, Option<usize>)> {
        let items = &self.engine.program().items;
        let known = |path: &str| {
            let number = self.engine.find(path)?;
            Some((number, items.get(number as usize)?))
        };
        if let Some((number, item)) = known(name) {
            return Ok((number, item, None));
        }
        let element = name.strip_suffix(']').and_then(|name| name.rsplit_once('['));
        if let Some((path, index)) = element
            && let Some((number, item)) = known(path)
            && let (Some((first, last)), Ok(index)) = (item.elements, index.parse::<i64>())
        {
            let inside = (first.min(last)..=first.max(last)).contains(&index);
            return match usize::try_from(index.abs_diff(first)) {
                Ok(offset) if inside => Ok((number, item, Some(offset))),
                _ => {
                    let text = format!("`{path}` has elements from {first} to {last}, not {index}");
                    Err(invalid("unknown-name", text))
                }
            };
        }
        let text = format!("the design has no net or variable `{name}`");
        let help = "paths begin with the uppermost module, as in `top.counter.q`";
        Err(Diagnostic::error("unknown-name", text).help(help).into())
    }

    fn read(&self, name: &str) -> Outcome<(Value, bool)> {
        let (number, item, element) = self.find(name)?;
        let value = match element {
            Some(element) => self.engine.element(number, element),
            None => self.engine.value(number),
        };
        let signed = item.signed;
        value.map(|value| (value, signed)).ok_or_else(|| {
            let text = match item.elements {
                Some((first, _)) => {
                    format!("`{name}` is an array; name an element, such as `{name}[{first}]`")
                }
                None => format!("`{name}` is an event, which has no value"),
            };
            invalid("invalid-value", text)
        })
    }

    /// The present value of a net, a variable or an element of an array as a
    /// number, which is exact up to 53 bits.
    ///
    /// # Errors
    ///
    /// Fails if there is no such name, it is an event or a whole array, or some
    /// bits are `x` or `z` (`unknown-value`); [`bits`](Self::bits) shows them.
    pub fn value(&self, name: &str) -> Outcome<f64> {
        let (value, signed) = self.read(name)?;
        number(&value, signed).ok_or_else(|| {
            let bits = if let Value::Bits(bits) = &value { bits.to_letters() } else { "x".into() };
            let text = format!("`{name}` is no number, because some of its bits are unknown");
            Diagnostic::error("unknown-value", text).help(format!("they are {bits}")).into()
        })
    }

    /// The present bits, the highest one first, in the letters `0`, `1`, `x` and
    /// `z`.
    ///
    /// # Errors
    ///
    /// Fails if there is no such name, or it has no bits.
    pub fn bits(&self, name: &str) -> Outcome<String> {
        match self.read(name)?.0 {
            Value::Bits(bits) => Ok(bits.to_letters()),
            Value::Real(_) => {
                Err(invalid("invalid-value", format!("`{name}` is a real number without bits")))
            }
        }
    }

    /// Gives a net or variable a value from outside at the present time. What
    /// follows from it happens with the next advance, also with one by 0 s.
    ///
    /// A net gets one more driver of the usual strength, which stays until the
    /// next call or [`undrive`](Self::undrive). A variable keeps the value until
    /// the design assigns another one.
    ///
    /// # Errors
    ///
    /// Fails if there is no such name, it is an event, an array or an element of
    /// one, or the number is not whole or needs more bits.
    pub fn set(&mut self, name: &str, value: f64) -> Outcome<()> {
        let (_, item, _) = self.find(name)?;
        let bits = width(self.engine.program(), item);
        if matches!(item.declared, Declared::Real | Declared::RealTime) {
            if !value.is_finite() {
                return Err(invalid("invalid-value", format!("{value} is not a finite number")));
            }
            return self.give(name, &Value::Real(value));
        }
        let size = 2_f64.powi(i32::try_from(bits).unwrap_or(i32::MAX));
        if bits > 0 && !(value.fract() == 0.0 && value >= -size / 2.0 && value < size) {
            let text = format!("{value} is not a whole number of {bits} bits for `{name}`");
            return Err(invalid("invalid-value", text));
        }
        self.give(name, &Value::Bits(from_real(value, bits)))
    }

    /// Like [`set`](Self::set) with one letter for each bit, the highest one
    /// first: `0`, `1`, `x` or `z`. A `z` does not drive a net.
    ///
    /// # Errors
    ///
    /// Fails like [`set`](Self::set), or if letters or their number do not fit.
    pub fn set_bits(&mut self, name: &str, bits: &str) -> Outcome<()> {
        let (_, item, _) = self.find(name)?;
        let wanted = width(self.engine.program(), item);
        if wanted == 0 && item.elements.is_none() && item.declared != Declared::Event {
            let text = format!("`{name}` is a real number without bits");
            return Err(invalid("invalid-value", text));
        }
        let Some(own) = Bits::from_letters(bits).filter(|own| own.width() == wanted) else {
            let short: String = bits.chars().take(80).collect();
            let text = format!("`{short}` does not give the {wanted} bits of `{name}`");
            let help = "write one of `0`, `1`, `x` and `z` for each bit";
            return Err(Diagnostic::error("invalid-value", text).help(help).into());
        };
        self.give(name, &Value::Bits(own))
    }

    /// Ends what [`set`](Self::set) drives a net with.
    ///
    /// # Errors
    ///
    /// Fails if there is no net with this name.
    pub fn undrive(&mut self, name: &str) -> Outcome<()> {
        let (_, item, _) = self.find(name)?;
        if !matches!(item.declared, Declared::Net(_)) {
            let text = format!("`{name}` is not a net; variables keep their value");
            return Err(invalid("invalid-value", text));
        }
        let bits = "z".repeat(width(self.engine.program(), item) as usize);
        self.set_bits(name, &bits)
    }

    fn give(&mut self, name: &str, value: &Value) -> Outcome<()> {
        self.check()?;
        let (number, _, element) = self.find(name)?;
        let done = match element {
            Some(_) => false,
            None => self.engine.set(number, value).map_err(|error| {
                self.is_broken = true;
                self.explain(error)
            })?,
        };
        if !done {
            let text = format!("`{name}` cannot be set: only nets and single variables can");
            return Err(invalid("invalid-value", text));
        }
        Ok(())
    }

    // --- Going back

    fn patterns(&self) -> [Vec<String>; 2] {
        [self.options.record.clone(), self.options.without.clone()]
    }

    /// Saves the present state. This is cheap; recorded values are not copied.
    pub fn snapshot(&mut self) -> DigitalSnapshot {
        DigitalSnapshot {
            model: self.model.clone(),
            state: self.engine.snapshot(),
            recorded: self.recorded.share(),
            patterns: self.patterns(),
        }
    }

    /// Returns to a saved state, any number of times, with what was driven and
    /// recorded then. The snapshot can be one of another simulation of the same
    /// design. If that one recorded something else than the options of this one
    /// name, this one records its own choice anew from here on.
    ///
    /// # Errors
    ///
    /// Fails if the snapshot belongs to another design.
    pub fn restore(&mut self, snapshot: &DigitalSnapshot) -> Outcome<()> {
        if !self.model.is_same(&snapshot.model) {
            return Err(invalid("wrong-snapshot", "this snapshot belongs to another design"));
        }
        let items = chosen(&self.engine, &self.options)?;
        self.engine.restore(&snapshot.state);
        match items.filter(|_| snapshot.patterns != self.patterns()) {
            None => self.recorded.clone_from(&snapshot.recorded),
            Some(items) => {
                self.engine.record_anew(&items);
                self.recorded = Recorded::default();
                self.recorded.add(self.engine.take_moments());
            }
        }
        self.is_broken = false;
        Ok(())
    }

    // --- What was recorded

    /// What was recorded of a net, a variable or an event so far.
    ///
    /// # Errors
    ///
    /// Fails if there is no such name or it was not recorded. Arrays cannot be
    /// recorded.
    pub fn trace(&self, name: &str) -> Outcome<Trace> {
        let (number, item, element) = self.find(name)?;
        if element.is_some() || item.elements.is_some() || !self.engine.is_recorded(number) {
            let text = format!("`{name}` was not recorded");
            let help = "name it in the option `record`; arrays cannot be recorded";
            return Err(Diagnostic::error("unknown-name", text).help(help).into());
        }
        let mut trace = Trace::default();
        let mut last: Option<&Value> = None;
        for moment in self.recorded.all().flatten() {
            let place = moment.values.binary_search_by_key(&number, |(item, _)| *item);
            let Some((_, value)) = place.ok().and_then(|place| moment.values.get(place)) else {
                continue;
            };
            if last == Some(value) && item.declared != Declared::Event {
                continue;
            }
            last = Some(value);
            trace.times.push(to_seconds(moment.time, self.tick()));
            trace.values.push(self::number(value, item.signed).unwrap_or(f64::NAN));
            if let Value::Bits(bits) = value {
                trace.bits.push(bits.to_letters());
            }
        }
        Ok(trace)
    }

    /// Writes what was recorded so far to a file for viewers of waveforms, whose
    /// name ends in `.vcd` or `.fst`.
    ///
    /// # Errors
    ///
    /// Fails if nothing was recorded, or the file cannot be written.
    pub fn save(&self, path: impl AsRef<Path>) -> Outcome<()> {
        let path = path.as_ref();
        let shown = path.display();
        let Some(format) = Format::of(path) else {
            let text = format!("`{shown}` must end in `.vcd` or `.fst`, the formats for waveforms");
            return Err(invalid("invalid-request", text));
        };
        if !self.engine.is_recording() {
            let help = "name nets and variables in the option `record`";
            return Err(Diagnostic::error("invalid-request", "this run records nothing")
                .help(help)
                .into());
        }
        let write = || {
            let mut writer =
                Writer::new(BufWriter::new(File::create(path)?), format, &self.engine)?;
            self.recorded.all().try_for_each(|moments| writer.write(moments))?;
            writer.finish(self.engine.time())
        };
        write()
            .map_err(|problem| invalid("unwritable", format!("cannot write `{shown}`: {problem}")))
    }
}

/// The items that the options choose, or nothing if the design does it.
fn chosen(engine: &Engine, options: &DigitalOptions) -> Outcome<Option<Vec<u32>>> {
    if options.record.is_empty() && options.without.is_empty() {
        return Ok(None);
    }
    let everything = ["**".to_owned()];
    let wanted = if options.record.is_empty() { &everything[..] } else { &options.record };
    let borrowed =
        |list: &[String]| list.iter().map(|own| own.trim().to_owned()).collect::<Vec<_>>();
    let (wanted, unwanted) = (borrowed(wanted), borrowed(&options.without));
    let selection = Selection::new(&wanted.iter().map(String::as_str).collect::<Vec<_>>())
        .without(&unwanted.iter().map(String::as_str).collect::<Vec<_>>());
    let paths: Vec<(u32, String)> = (0..)
        .take(engine.program().items.len())
        .filter_map(|item| Some((item, engine.path(item)?)))
        .collect();
    let names: Vec<&str> = paths.iter().map(|(_, path)| path.as_str()).collect();
    if !names.is_empty() {
        selection.choose(&names).map_err(Error::from)?;
    }
    let chosen = paths.iter().filter(|(_, path)| selection.contains(path));
    Ok(Some(chosen.map(|(item, _)| *item).collect()))
}
