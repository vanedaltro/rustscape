//! VCD files with four states.

use std::io::{Result, Write};

use super::{Output, Step};
use crate::bits::Bits;
use crate::engine::{Moment, Record};
use crate::program::{Declared, Item, ScopeKind};
use crate::show::Value;
use crate::strength::NetKind;

pub(super) struct Vcd {
    output: Output,
    /// The bytes so far, and how many there may be.
    written: u64,
    limit: Option<u64>,
    full: bool,
    time: Option<u64>,
}

/// The word for a unit of time.
fn unit(tick: i32) -> String {
    let names = ["s", "ms", "us", "ns", "ps", "fs", "as"];
    let down = tick.min(0).unsigned_abs();
    let name = names[(down.div_ceil(3) as usize).min(6)];
    let count = if tick > 0 { tick.unsigned_abs() } else { down.div_ceil(3) * 3 - down };
    format!("1{} {name}", "0".repeat(count as usize))
}

/// A short name of printable characters.
fn code(mut number: u32) -> String {
    let mut result = String::new();
    loop {
        result.push(char::from(33 + u8::try_from(number % 94).unwrap_or(0)));
        number /= 94;
        if number == 0 {
            return result;
        }
        number -= 1;
    }
}

/// A name with a backslash if it could not be read otherwise.
pub(super) fn name(own: &str) -> String {
    let plain = |c: char| c.is_ascii_alphanumeric() || "_$[]".contains(c);
    if own.chars().all(plain) { own.to_owned() } else { format!("\\{own}") }
}

fn kind(declared: Declared) -> &'static str {
    match declared {
        Declared::Net(kind) => match kind {
            NetKind::Wire | NetKind::Single => "wire",
            NetKind::And => "wand",
            NetKind::Or => "wor",
            NetKind::Pulldown => "tri0",
            NetKind::Pullup => "tri1",
            NetKind::Supply0 => "supply0",
            NetKind::Supply1 => "supply1",
            NetKind::Charge(_) => "trireg",
        },
        Declared::Register => "reg",
        Declared::Integer => "integer",
        Declared::Time => "time",
        Declared::Real | Declared::RealNet => "real",
        Declared::RealTime => "realtime",
        Declared::Event => "event",
    }
}

/// The number of bits that a declaration has.
pub(super) fn width(item: &Item) -> u32 {
    match item.declared {
        Declared::Real | Declared::RealNet | Declared::RealTime => 64,
        Declared::Event => 1,
        _ => item.parts.iter().map(|part| part.width).sum(),
    }
}

/// The name of an item with its range.
pub(super) fn label(item: &Item) -> String {
    let range = item.range.map(|(first, last)| format!(" [{first}:{last}]"));
    format!("{}{}", name(&item.name), range.unwrap_or_default())
}

/// A value, up to the name of the variable.
fn shown(value: &Value) -> String {
    match value {
        Value::Bits(bits) if bits.width() == 1 => bits.to_letters(),
        Value::Bits(bits) => format!("b{} ", short(bits)),
        Value::Real(value) => format!("r{value:?} "),
    }
}

/// The letters without those that the reader adds again: a zero before a
/// zero or one, and an `x` or `z` before the same letter.
fn short(bits: &Bits) -> String {
    let letters = bits.to_letters();
    let first = letters.as_bytes()[0];
    if first == b'1' {
        return letters;
    }
    let rest = letters.trim_start_matches(char::from(first));
    if first == b'0' && rest.starts_with('1') {
        return rest.to_owned();
    }
    format!("{}{rest}", char::from(first))
}

impl Vcd {
    pub fn new(output: Output, tick: i32, limit: Option<u64>) -> Result<Self> {
        let mut vcd = Self { output, written: 0, limit, full: false, time: None };
        vcd.put(&format!(
            "$version rustscape {} $end\n$timescale {} $end\n",
            env!("CARGO_PKG_VERSION"),
            unit(tick)
        ))?;
        Ok(vcd)
    }

    fn put(&mut self, text: &str) -> Result<()> {
        self.written += text.len() as u64;
        self.output.write_all(text.as_bytes())
    }

    pub fn declare(&mut self, step: &Step<'_>) -> Result<()> {
        match step {
            Step::Enter(scope) => {
                let kind = match scope.kind {
                    ScopeKind::Module => "module",
                    ScopeKind::Task => "task",
                    ScopeKind::Function => "function",
                    ScopeKind::Block | ScopeKind::Generate => "begin",
                    ScopeKind::Fork => "fork",
                };
                self.put(&format!("$scope {kind} {} $end\n", name(&scope.name)))
            }
            Step::Leave => self.put("$upscope $end\n"),
            Step::Item(item, wave, _) => self.put(&format!(
                "$var {} {} {} {} $end\n",
                kind(item.declared),
                width(item),
                code(*wave),
                label(item)
            )),
        }
    }

    pub fn begin(&mut self) -> Result<()> {
        self.put("$enddefinitions $end\n")
    }

    pub fn write(&mut self, moment: &Moment, changes: &[(u32, &Value)]) -> Result<()> {
        if self.full || changes.is_empty() {
            return Ok(());
        }
        if self.limit.is_some_and(|limit| self.written >= limit) {
            self.full = true;
            return self.put("$comment the limit of the size is reached $end\n");
        }
        let mut text = String::new();
        if self.time != Some(moment.time) {
            self.time = Some(moment.time);
            text += "#";
            text += &moment.time.to_string();
            text.push('\n');
        }
        let word = match moment.record {
            Record::Changes => None,
            Record::Begin => Some("$dumpvars\n"),
            Record::Off => Some("$dumpoff\n"),
            Record::On => Some("$dumpon\n"),
            Record::All => Some("$dumpall\n"),
        };
        text += word.unwrap_or_default();
        for (wave, value) in changes {
            text += &shown(value);
            text += &code(*wave);
            text.push('\n');
        }
        if word.is_some() {
            text += "$end\n";
        }
        self.put(&text)
    }

    pub fn finish(mut self, time: u64) -> Result<()> {
        if !self.full && self.time.is_some_and(|last| last < time) {
            self.put(&format!("#{time}\n"))?;
        }
        self.output.flush()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_units() {
        for (tick, name) in
            [(0, "1 s"), (-1, "100 ms"), (-9, "1 ns"), (-11, "10 ps"), (-15, "1 fs"), (2, "100 s")]
        {
            assert_eq!(unit(tick), name);
        }
    }

    #[test]
    fn codes_are_different() {
        let all: std::collections::BTreeSet<String> = (0..20_000).map(code).collect();
        assert_eq!(all.len(), 20_000);
        assert_eq!((code(0), code(93), code(94)), ("!".into(), "~".into(), "!!".into()));
    }

    #[test]
    fn drops_only_what_a_reader_adds() {
        for (letters, expected) in [
            ("0000", "0"),
            ("0010", "10"),
            ("00x1", "0x1"),
            ("xxx1", "x1"),
            ("zzzz", "z"),
            ("1100", "1100"),
            ("0zz0", "0zz0"),
        ] {
            assert_eq!(short(&Bits::from_letters(letters).unwrap()), expected);
        }
    }
}
