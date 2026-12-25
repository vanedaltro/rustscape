//! Nets and variables of a digital engine by their names, and what was recorded
//! of them.

use std::fs::File;
use std::io::BufWriter;
use std::path::Path;
use std::sync::Arc;

use super::{DigitalSignal, Error, Outcome, Trace};
use crate::Diagnostic;
use crate::digital::wave::{Format, Writer};
use crate::digital::{
    Bits, Declared, Engine, Item, Moment, NetKind, Program, SignalKind, Value, from_real, to_real,
};
use crate::results::Selection;

/// Bytes that recorded values can use, about.
pub(super) const MOST_RECORDED: usize = 1 << 30;

/// The most moments that a copy does not share.
const CHUNK: usize = 4096;

/// What was recorded so far. Snapshots share what they have in common.
#[derive(Debug, Clone, Default)]
pub(super) struct Recorded {
    earlier: Vec<Arc<Vec<Moment>>>,
    last: Vec<Moment>,
    pub(super) size: usize,
}

impl Recorded {
    pub(super) fn add(&mut self, moments: Vec<Moment>) {
        let size = |value: &Value| match value {
            Value::Bits(bits) => 48 + bits.width() as usize / 4,
            Value::Real(_) => 48,
        };
        let sizes = moments.iter().flat_map(|own| &own.values).map(|(_, value)| size(value));
        self.size += sizes.sum::<usize>() + 64 * moments.len();
        self.last.extend(moments);
        if self.last.len() >= CHUNK {
            self.close();
        }
    }

    /// Puts the last moments where copies share them.
    fn close(&mut self) {
        if self.last.is_empty() {
            return;
        }
        let mut last = std::mem::take(&mut self.last);
        // Without copies in between, two lists become one.
        match self.earlier.last_mut().and_then(Arc::get_mut) {
            Some(before) => before.append(&mut last),
            None => self.earlier.push(Arc::new(last)),
        }
    }

    /// A copy that shares all moments.
    pub(super) fn share(&mut self) -> Self {
        self.close();
        self.clone()
    }

    pub(super) fn all(&self) -> impl Iterator<Item = &[Moment]> {
        self.earlier.iter().map(|own| own.as_slice()).chain([self.last.as_slice()])
    }
}

pub(super) fn invalid(code: &'static str, text: impl Into<String>) -> Error {
    Diagnostic::error(code, text.into()).into()
}

/// A number of ticks as a time in seconds.
pub(super) fn to_seconds(ticks: u64, tick: i32) -> f64 {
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
pub(super) fn to_ticks(seconds: f64, tick: i32) -> Outcome<u64> {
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

pub(super) fn kind(declared: Declared) -> &'static str {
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
pub(super) fn width(program: &Program, item: &Item) -> u32 {
    let signal = item.parts.first().and_then(|part| program.signals.get(part.signal as usize));
    match signal.map(|signal| &signal.kind) {
        Some(SignalKind::Net { .. } | SignalKind::Bits(_)) => {
            item.parts.iter().map(|part| part.width).sum()
        }
        Some(SignalKind::Array { width, .. }) => *width,
        _ => 0,
    }
}

pub(super) fn number(value: &Value, signed: bool) -> Option<f64> {
    match value {
        Value::Bits(bits) => bits.is_known().then(|| to_real(bits, signed)),
        Value::Real(value) => Some(*value),
    }
}

/// An engine whose values have names.
#[derive(Debug, Clone, Copy)]
pub(super) struct View<'a>(pub &'a Engine);

impl<'a> View<'a> {
    /// Every net, variable and named event, sorted by module.
    pub(super) fn all(self) -> Vec<DigitalSignal> {
        let program = self.0.program();
        let signal = |(number, item): (u32, &Item)| DigitalSignal {
            name: self.0.path(number).unwrap_or_default(),
            kind: kind(item.declared),
            width: width(program, item),
            signed: item.signed,
            range: item.range,
            elements: item.elements,
        };
        let all = (0..).zip(&program.items).map(signal);
        all.filter(|own| !own.name.contains('#')).collect()
    }

    /// Finds an item, or an element of an array.
    pub(super) fn find(self, name: &str) -> Outcome<(u32, &'a Item, Option<usize>)> {
        let items = &self.0.program().items;
        let known = |path: &str| {
            let number = self.0.find(path)?;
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

    fn read(self, name: &str) -> Outcome<(Value, bool)> {
        let (number, item, element) = self.find(name)?;
        let value = match element {
            Some(element) => self.0.element(number, element),
            None => self.0.value(number),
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

    /// The present value as a number.
    pub(super) fn value(self, name: &str) -> Outcome<f64> {
        let (value, signed) = self.read(name)?;
        number(&value, signed).ok_or_else(|| {
            let bits = if let Value::Bits(bits) = &value { bits.to_letters() } else { "x".into() };
            let text = format!("`{name}` is no number, because some of its bits are unknown");
            Diagnostic::error("unknown-value", text).help(format!("they are {bits}")).into()
        })
    }

    /// The present bits, the highest one first.
    pub(super) fn bits(self, name: &str) -> Outcome<String> {
        match self.read(name)?.0 {
            Value::Bits(bits) => Ok(bits.to_letters()),
            Value::Real(_) => {
                Err(invalid("invalid-value", format!("`{name}` is a real number without bits")))
            }
        }
    }

    /// A number as something that a net or variable can have.
    pub(super) fn number_for(self, name: &str, value: f64) -> Outcome<Value> {
        let (_, item, _) = self.find(name)?;
        let bits = width(self.0.program(), item);
        if matches!(item.declared, Declared::Real | Declared::RealTime) {
            if !value.is_finite() {
                return Err(invalid("invalid-value", format!("{value} is not a finite number")));
            }
            return Ok(Value::Real(value));
        }
        let size = 2_f64.powi(i32::try_from(bits).unwrap_or(i32::MAX));
        if bits > 0 && !(value.fract() == 0.0 && value >= -size / 2.0 && value < size) {
            let text = format!("{value} is not a whole number of {bits} bits for `{name}`");
            return Err(invalid("invalid-value", text));
        }
        Ok(Value::Bits(from_real(value, bits)))
    }

    /// The same for letters.
    pub(super) fn bits_for(self, name: &str, bits: &str) -> Outcome<Value> {
        let (_, item, _) = self.find(name)?;
        let wanted = width(self.0.program(), item);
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
        Ok(Value::Bits(own))
    }

    /// What a net has that nobody drives.
    pub(super) fn nothing_for(self, name: &str) -> Outcome<Value> {
        let (_, item, _) = self.find(name)?;
        if !matches!(item.declared, Declared::Net(_)) {
            let text = format!("`{name}` is not a net; variables keep their value");
            return Err(invalid("invalid-value", text));
        }
        let bits = "z".repeat(width(self.0.program(), item) as usize);
        self.bits_for(name, &bits)
    }

    /// What was recorded of a net, a variable or an event.
    pub(super) fn trace(self, recorded: &Recorded, name: &str) -> Outcome<Trace> {
        let (number, item, element) = self.find(name)?;
        if element.is_some() || item.elements.is_some() || !self.0.is_recorded(number) {
            let text = format!("`{name}` was not recorded");
            let help = "name it in the option `record`; arrays cannot be recorded";
            return Err(Diagnostic::error("unknown-name", text).help(help).into());
        }
        let mut trace = Trace::default();
        let mut last: Option<&Value> = None;
        for moment in recorded.all().flatten() {
            let place = moment.values.binary_search_by_key(&number, |(item, _)| *item);
            let Some((_, value)) = place.ok().and_then(|place| moment.values.get(place)) else {
                continue;
            };
            if last == Some(value) && item.declared != Declared::Event {
                continue;
            }
            last = Some(value);
            trace.times.push(to_seconds(moment.time, self.0.program().tick));
            trace.values.push(self::number(value, item.signed).unwrap_or(f64::NAN));
            if let Value::Bits(bits) = value {
                trace.bits.push(bits.to_letters());
            }
        }
        Ok(trace)
    }

    /// Writes what was recorded up to a time in ticks.
    pub(super) fn save(self, recorded: &Recorded, path: &Path, time: u64) -> Outcome<()> {
        let shown = path.display();
        let Some(format) = Format::of(path) else {
            let text = format!("`{shown}` must end in `.vcd` or `.fst`, the formats for waveforms");
            return Err(invalid("invalid-request", text));
        };
        if !self.0.is_recording() {
            let help = "name nets and variables in the option `record`";
            return Err(Diagnostic::error("invalid-request", "this run records nothing")
                .help(help)
                .into());
        }
        let write = || {
            let mut writer = Writer::new(BufWriter::new(File::create(path)?), format, self.0)?;
            recorded.all().try_for_each(|moments| writer.write(moments))?;
            writer.finish(time)
        };
        write()
            .map_err(|problem| invalid("unwritable", format!("cannot write `{shown}`: {problem}")))
    }
}

/// The items that the options choose, or nothing if the design does it.
pub(super) fn chosen(
    engine: &Engine,
    wanted: &[String],
    unwanted: &[String],
) -> Outcome<Option<Vec<u32>>> {
    if wanted.is_empty() && unwanted.is_empty() {
        return Ok(None);
    }
    let everything = ["**".to_owned()];
    let wanted = if wanted.is_empty() { &everything[..] } else { wanted };
    let borrowed =
        |list: &[String]| list.iter().map(|own| own.trim().to_owned()).collect::<Vec<_>>();
    let (wanted, unwanted) = (borrowed(wanted), borrowed(unwanted));
    let selection = Selection::new(&wanted.iter().map(String::as_str).collect::<Vec<_>>())
        .without(&unwanted.iter().map(String::as_str).collect::<Vec<_>>());
    let paths: Vec<(u32, String)> = (0..)
        .take(engine.program().items.len())
        .filter_map(|item| Some((item, engine.path(item)?)))
        // These join both parts of a program.
        .filter(|(_, path)| !path.contains('#'))
        .collect();
    let names: Vec<&str> = paths.iter().map(|(_, path)| path.as_str()).collect();
    if !names.is_empty() {
        selection.choose(&names).map_err(Error::from)?;
    }
    let chosen = paths.iter().filter(|(_, path)| selection.contains(path));
    Ok(Some(chosen.map(|(item, _)| *item).collect()))
}
