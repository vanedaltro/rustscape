//! FST files. The crate `fst-writer` knows their inside.

use std::io::{Error, Result};

use fst_writer::{
    FstBodyWriter, FstFileType, FstHeaderWriter, FstInfo, FstScopeType, FstSignalId, FstSignalType,
    FstVarDirection, FstVarType, FstWriteError,
};

use super::{Output, Step, vcd};
use crate::program::{Declared, ScopeKind};
use crate::show::Value;
use crate::strength::NetKind;

/// Bytes that are kept before they go to the file.
const BLOCK: usize = 64 << 20;

/// The longest name that the format permits.
const LONGEST: usize = 500;

fn failed(error: FstWriteError) -> Error {
    match error {
        FstWriteError::Io(error) => error,
        other => Error::other(other),
    }
}

/// The names before the first value.
pub(super) struct Header {
    writer: FstHeaderWriter<Output>,
    ids: Vec<FstSignalId>,
}

/// The values.
pub(super) struct Fst {
    writer: FstBodyWriter<Output>,
    ids: Vec<FstSignalId>,
    time: u64,
}

fn shortened(name: &str) -> &str {
    let mut end = name.len().min(LONGEST);
    while !name.is_char_boundary(end) {
        end -= 1;
    }
    &name[..end]
}

fn kind(declared: Declared) -> FstVarType {
    match declared {
        Declared::Net(kind) => match kind {
            NetKind::Wire | NetKind::Single => FstVarType::Wire,
            NetKind::And => FstVarType::Wand,
            NetKind::Or => FstVarType::Wor,
            NetKind::Pulldown => FstVarType::Tri0,
            NetKind::Pullup => FstVarType::Tri1,
            NetKind::Supply0 => FstVarType::Supply0,
            NetKind::Supply1 => FstVarType::Supply1,
            NetKind::Charge(_) => FstVarType::TriReg,
        },
        Declared::Register => FstVarType::Reg,
        Declared::Integer => FstVarType::Integer,
        Declared::Time => FstVarType::Time,
        Declared::Real | Declared::RealNet => FstVarType::Real,
        Declared::RealTime => FstVarType::RealTime,
        Declared::Event => FstVarType::Event,
    }
}

impl Header {
    pub fn new(output: Output, tick: i32) -> Result<Self> {
        let info = FstInfo {
            start_time: 0,
            timescale_exponent: i8::try_from(tick).unwrap_or(0),
            version: concat!("rustscape ", env!("CARGO_PKG_VERSION")).to_owned(),
            // The same run gives the same file on every day.
            date: String::new(),
            file_type: FstFileType::Verilog,
        };
        let writer = FstHeaderWriter::new(output, &info).map_err(failed)?;
        Ok(Self { writer, ids: Vec::new() })
    }

    pub fn declare(&mut self, step: &Step<'_>) -> Result<()> {
        let result = match step {
            Step::Enter(scope) => {
                let kind = match scope.kind {
                    ScopeKind::Module => FstScopeType::Module,
                    ScopeKind::Task => FstScopeType::Task,
                    ScopeKind::Function => FstScopeType::Function,
                    ScopeKind::Block => FstScopeType::Begin,
                    ScopeKind::Fork => FstScopeType::Fork,
                    ScopeKind::Generate => FstScopeType::Generate,
                };
                let name = vcd::name(&scope.name);
                self.writer.scope(shortened(&name), shortened(&scope.definition), kind)
            }
            Step::Leave => self.writer.up_scope(),
            Step::Item(item, wave, new) => {
                let size = match item.declared {
                    Declared::Real | Declared::RealNet | Declared::RealTime => {
                        FstSignalType::real()
                    }
                    _ => FstSignalType::bit_vec(vcd::width(item)),
                };
                let known = if *new { None } else { self.ids.get(*wave as usize).copied() };
                let label = vcd::label(item);
                let direction = FstVarDirection::Implicit;
                self.writer.var(shortened(&label), size, kind(item.declared), direction, known).map(
                    |id| {
                        if *new {
                            self.ids.push(id);
                        }
                    },
                )
            }
        };
        result.map_err(failed)
    }

    pub fn begin(self) -> Result<Fst> {
        let mut writer = self.writer.finish().map_err(failed)?;
        // A named event has the same value each time.
        writer.set_deduplicate(false);
        Ok(Fst { writer, ids: self.ids, time: 0 })
    }
}

impl Fst {
    fn go(&mut self, time: u64) -> Result<()> {
        if time > self.time {
            if self.writer.size() > BLOCK {
                self.writer.flush().map_err(failed)?;
            }
            self.time = time;
        }
        self.writer.time_change(time.max(self.time)).map_err(failed)
    }

    pub fn write(&mut self, time: u64, changes: &[(u32, &Value)]) -> Result<()> {
        self.go(time)?;
        for (wave, value) in changes {
            let id = self.ids[*wave as usize];
            let result = match value {
                Value::Bits(bits) => self.writer.signal_change(id, bits.to_letters().as_bytes()),
                Value::Real(value) => self.writer.signal_change(id, &value.to_ne_bytes()),
            };
            result.map_err(failed)?;
        }
        Ok(())
    }

    pub fn finish(mut self, time: u64) -> Result<()> {
        self.go(time)?;
        let mut output = self.writer.finish().map_err(failed)?;
        std::io::Write::flush(&mut output)
    }
}
