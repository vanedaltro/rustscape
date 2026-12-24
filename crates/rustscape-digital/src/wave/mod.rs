//! Files with waveforms: VCD, which IEEE Std 1364 describes, and the compact
//! FST.
//!
//! ```no_run
//! # fn run(mut engine: rustscape_digital::Engine) -> Result<(), Box<dyn std::error::Error>> {
//! use rustscape_digital::wave::{Format, Writer};
//!
//! let all: Vec<u32> = (0..).take(engine.program().items.len()).collect();
//! engine.record(&all);
//! let mut writer = Writer::create("run.vcd".as_ref(), Format::Vcd, &engine)?;
//! while engine.next_time().is_some_and(|time| time <= 1000) {
//!     engine.step()?;
//!     writer.write(&engine.take_moments())?;
//! }
//! writer.finish(1000)?;
//! # Ok(())
//! # }
//! ```

mod fst;
mod vcd;

use std::collections::HashMap;
use std::fs::File;
use std::io::{BufWriter, Result, Seek, Write};
use std::path::Path;

use crate::engine::{Engine, Moment, Record};
use crate::program::{Declared, Item, Program, Scope};
use crate::show::Value;

/// The kind of a file with waveforms.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Format {
    /// A text that every viewer reads.
    Vcd,
    /// A compressed file of `GTKWave` and others.
    Fst,
}

impl Format {
    /// The format that belongs to the ending of a file: `.vcd` or `.fst`.
    #[must_use]
    pub fn of(path: &Path) -> Option<Self> {
        let ending = path.extension()?.to_str()?;
        [("vcd", Self::Vcd), ("fst", Self::Fst)]
            .into_iter()
            .find_map(|(name, format)| ending.eq_ignore_ascii_case(name).then_some(format))
    }
}

/// A step through the hierarchy of the recorded items.
enum Step<'p> {
    Enter(&'p Scope),
    Leave,
    /// An item with the number of its waveform, and whether it is the first
    /// one with it.
    Item(&'p Item, u32, bool),
}

/// Waveforms of a design, which items can share if they are the same signal.
struct Layout {
    /// The number of the waveform of each recorded item.
    waves: HashMap<u32, u32>,
    /// The last value of each waveform.
    last: Vec<Option<Value>>,
    /// Whether it is a named event.
    events: Vec<bool>,
}

impl Layout {
    /// Goes through the recorded items in the order of the hierarchy.
    fn new(
        program: &Program,
        recorded: impl Fn(u32) -> bool,
        mut visit: impl FnMut(Step<'_>) -> Result<()>,
    ) -> Result<Self> {
        let count = program.scopes.len();
        let mut children: Vec<Vec<usize>> = vec![Vec::new(); count];
        let mut roots = Vec::new();
        for (index, scope) in program.scopes.iter().enumerate() {
            match scope.parent {
                Some(parent) => children[parent as usize].push(index),
                None => roots.push(index),
            }
        }
        let mut items: Vec<Vec<u32>> = vec![Vec::new(); count];
        for (number, item) in (0..).zip(&program.items) {
            // Memories are not shown, as usual.
            if recorded(number) && item.elements.is_none() {
                items[item.scope as usize].push(number);
            }
        }
        let mut used: Vec<bool> = items.iter().map(|items| !items.is_empty()).collect();
        for (index, scope) in program.scopes.iter().enumerate().rev() {
            if let (true, Some(parent)) = (used[index], scope.parent) {
                used[parent as usize] = true;
            }
        }
        let mut layout = Self { waves: HashMap::new(), last: Vec::new(), events: Vec::new() };
        let mut known = HashMap::new();
        let mut open: Vec<Option<usize>> = roots.into_iter().rev().map(Some).collect();
        while let Some(next) = open.pop() {
            let Some(index) = next else {
                visit(Step::Leave)?;
                continue;
            };
            if !used[index] {
                continue;
            }
            visit(Step::Enter(&program.scopes[index]))?;
            for number in &items[index] {
                let item = &program.items[*number as usize];
                let new = u32::try_from(layout.last.len()).unwrap_or(u32::MAX);
                let wave = *known.entry(&item.parts).or_insert(new);
                if wave == new {
                    layout.last.push(None);
                    layout.events.push(item.declared == Declared::Event);
                }
                layout.waves.insert(*number, wave);
                visit(Step::Item(item, wave, wave == new))?;
            }
            open.push(None);
            open.extend(children[index].iter().rev().copied().map(Some));
        }
        Ok(layout)
    }

    /// The waveforms that a moment changes, with their values.
    fn changes<'m>(&mut self, moment: &'m Moment) -> Vec<(u32, &'m Value)> {
        let mut result = Vec::new();
        for (item, value) in &moment.values {
            let Some(wave) = self.waves.get(item).copied() else { continue };
            let last = &mut self.last[wave as usize];
            if self.events[wave as usize] {
                if result.last().is_none_or(|(before, _)| *before != wave) {
                    result.push((wave, value));
                }
            } else if last.as_ref() != Some(value) || moment.record != Record::Changes {
                if last.as_ref() == Some(value)
                    && result.iter().any(|(before, _): &(u32, _)| *before == wave)
                {
                    continue;
                }
                *last = Some(value.clone());
                result.push((wave, value));
            }
        }
        result
    }
}

/// Something that can hold a file.
trait Target: Write + Seek + Send {}
impl<T: Write + Seek + Send> Target for T {}

type Output = Box<dyn Target>;

enum Kind {
    Vcd(vcd::Vcd),
    Fst(Box<fst::Fst>),
}

/// Writes the moments of an engine to a file.
pub struct Writer {
    layout: Layout,
    kind: Kind,
}

impl std::fmt::Debug for Writer {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Writer").field("waveforms", &self.layout.last.len()).finish_non_exhaustive()
    }
}

impl Writer {
    /// Creates a file for the items that an engine records now. Those that it
    /// begins to record later do not become part of the file.
    ///
    /// # Errors
    ///
    /// Fails if the file cannot be written.
    pub fn create(path: &Path, format: Format, engine: &Engine) -> Result<Self> {
        Self::new(BufWriter::new(File::create(path)?), format, engine)
    }

    /// Writes to something else than a file.
    ///
    /// # Errors
    ///
    /// Fails if it cannot be written.
    pub fn new(
        output: impl Write + Seek + Send + 'static,
        format: Format,
        engine: &Engine,
    ) -> Result<Self> {
        let output: Output = Box::new(output);
        let program = engine.program();
        let recorded = |item| engine.is_recorded(item);
        let (layout, kind) = match format {
            Format::Vcd => {
                let mut vcd = vcd::Vcd::new(output, program.tick, engine.dump().limit)?;
                let layout = Layout::new(program, recorded, |step| vcd.declare(&step))?;
                vcd.begin()?;
                (layout, Kind::Vcd(vcd))
            }
            Format::Fst => {
                let mut fst = fst::Header::new(output, program.tick)?;
                let layout = Layout::new(program, recorded, |step| fst.declare(&step))?;
                (layout, Kind::Fst(Box::new(fst.begin()?)))
            }
        };
        Ok(Self { layout, kind })
    }

    /// Writes some moments, which follow those before.
    ///
    /// # Errors
    ///
    /// Fails if the file cannot be written.
    pub fn write(&mut self, moments: &[Moment]) -> Result<()> {
        for moment in moments {
            let changes = self.layout.changes(moment);
            match &mut self.kind {
                Kind::Vcd(vcd) => vcd.write(moment, &changes)?,
                Kind::Fst(fst) => fst.write(moment.time, &changes)?,
            }
        }
        Ok(())
    }

    /// Ends the file at a time.
    ///
    /// # Errors
    ///
    /// Fails if the file cannot be written.
    pub fn finish(self, time: u64) -> Result<()> {
        match self.kind {
            Kind::Vcd(vcd) => vcd.finish(time),
            Kind::Fst(fst) => fst.finish(time),
        }
    }
}
