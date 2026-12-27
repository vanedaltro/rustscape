//! Recording a run and reading what was recorded.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use rustscape_compile::{CompiledModel, PhasorKind, Phasors};
use rustscape_ir::Diagnostic;
use rustscape_solve::{
    EventSource, ModeChange, Progress, RunStatistics, Sampling, Simulator, Trace,
};
use rustscape_units::{Registry, Temperature, Unit};

use crate::names::{Selection, error, unknown};
use crate::store::{Store, temporary_directory};
use crate::summary::Summary;

type Outcome<T> = Result<T, Vec<Diagnostic>>;

/// What to record, when, and where to keep it.
#[derive(Debug, Clone)]
pub struct Recording {
    selection: Selection,
    sampling: Sampling,
    keep_every: usize,
    memory_limit: usize,
    directory: PathBuf,
    units: Registry,
}

/// Records everything after each step.
impl Default for Recording {
    fn default() -> Self {
        Self::new(Selection::all())
    }
}

impl Recording {
    /// Records the chosen variables after each step.
    #[must_use]
    pub fn new(selection: Selection) -> Self {
        Self {
            selection,
            sampling: Sampling::Steps,
            keep_every: 1,
            memory_limit: 256 << 20,
            directory: temporary_directory(),
            units: Registry::standard(),
        }
    }

    /// Records other variables than before.
    #[must_use]
    pub fn selecting(mut self, selection: Selection) -> Self {
        self.selection = selection;
        self
    }

    /// Chooses when to record. With [`Sampling::Every`], the values around
    /// events are not recorded; [`Sampling::EveryAndEvents`] adds them.
    #[must_use]
    pub fn sampling(mut self, sampling: Sampling) -> Self {
        self.sampling = sampling;
        self
    }

    /// Keeps only one of so many rows, beginning with the first. Rows around
    /// events are always kept. Zero counts as one.
    #[must_use]
    pub fn keep_every(mut self, rows: usize) -> Self {
        self.keep_every = rows.max(1);
        self
    }

    /// How many bytes of memory the recorded values may use before older ones
    /// move to a temporary file. The default is 256 MiB. Changes of modes always
    /// stay in memory.
    #[must_use]
    pub fn memory_limit(mut self, bytes: usize) -> Self {
        self.memory_limit = bytes;
        self
    }

    /// Where to put the temporary file, instead of the directory that the
    /// system has for them.
    #[must_use]
    pub fn spill_into(mut self, directory: impl Into<PathBuf>) -> Self {
        self.directory = directory.into();
        self
    }

    /// The units that results can be converted to, if they are not only the
    /// standard ones.
    #[must_use]
    pub fn units(mut self, units: Registry) -> Self {
        self.units = units;
        self
    }

    /// Prepares a simulator for recording from now on. Results that it recorded
    /// before are dropped.
    ///
    /// # Errors
    ///
    /// Fails if a pattern matches nothing or the interval is not positive.
    pub fn attach(&self, simulator: &mut Simulator) -> Outcome<Results> {
        let model = simulator.model();
        let mut symbols: Vec<(String, Column, Part)> = describe(model, false);
        if symbols.is_empty() {
            // The analog part of a digital program can have only internal ones.
            symbols = describe(model, true);
        }
        // A part of an amplitude also goes by the name of the whole.
        let names: Vec<Vec<&str>> = symbols
            .iter()
            .map(|(own, _, part)| {
                let whole = part.iter().map(|(name, _)| name.as_str());
                std::iter::once(own.as_str()).chain(whole).collect()
            })
            .collect();
        self.selection.check(&names.concat())?;
        let kept: Vec<bool> = names.iter().map(|names| self.selection.takes(names)).collect();
        let chosen: Vec<&str> =
            names.iter().zip(&kept).filter(|(_, kept)| **kept).map(|(names, _)| names[0]).collect();
        if chosen.is_empty() && !symbols.is_empty() {
            return Err(vec![
                error("the selection leaves nothing to record").with_code("nothing-to-record"),
            ]);
        }
        let kept = symbols.iter().zip(&kept).filter(|(_, kept)| **kept);
        let (columns, parts) =
            kept.map(|((_, column, part), _)| (column.clone(), part.clone())).unzip();
        let columns: Vec<Column> = columns;
        let frequency = model.phasors().map(Phasors::frequency);
        let model = model.model().name.clone();
        simulator.record(&chosen, self.sampling)?;
        Ok(Results {
            model,
            // One more column for the time.
            store: Store::new(columns.len() + 1, self.memory_limit, self.directory.clone()),
            columns,
            changes: Vec::new(),
            events: Vec::new(),
            keep_every: self.keep_every,
            seen: 0,
            last: f64::NEG_INFINITY,
            reached: f64::NEG_INFINITY,
            skipped: Vec::new(),
            units: self.units.clone(),
            parts,
            frequency,
        })
    }
}

/// The name of the whole and what a variable is of it.
type Part = Option<(String, PhasorKind)>;

/// Everything that can be recorded. Names with `#` are internal.
fn describe(model: &CompiledModel, internal: bool) -> Vec<(String, Column, Part)> {
    let source = model.model();
    (0..model.symbol_count())
        .filter_map(|k| {
            let id = model.symbol_at(k);
            let name = model.name(id);
            if !internal && name.contains('#') {
                return None;
            }
            let symbol = model.symbol_info(id);
            let own = &source.variables[symbol.variable.index()].unit;
            let unit = if symbol.order == 0 { own.clone() } else { rate_unit(own, symbol.order) };
            let chart = source.charts.iter().find(|chart| chart.active == symbol.variable);
            let names = chart.map(|c| c.modes.iter().map(|mode| mode.name.clone()).collect());
            let part = model.phasors().and_then(|phasors| {
                let whole = phasors.original_name(symbol.variable, &name)?;
                Some((whole, phasors.part(symbol.variable)?.kind))
            });
            Some((name.clone(), Column { name, unit, modes: names }, part))
        })
        .collect()
}

/// The SI unit of a time derivative.
fn rate_unit(unit: &Unit, order: u32) -> Unit {
    let second = rustscape_units::Dimension::base(rustscape_units::Base::Second);
    let per_second = second.power(rustscape_units::Ratio::MINUS_ONE);
    let rate =
        (0..order).try_fold(unit.dimension(), |dimension, _| dimension.multiply(&per_second?));
    rate.map_or_else(Unit::one, Unit::si)
}

/// A recorded variable.
#[derive(Debug, Clone, PartialEq)]
pub struct Column {
    /// Full hierarchical name.
    pub name: String,
    /// The unit it was declared with. That of a derivative is an SI unit.
    pub unit: Unit,
    /// The names of the modes, if this is the active mode of a chart.
    pub modes: Option<Vec<String>>,
}

impl Column {
    /// The name of the mode that a recorded value stands for.
    pub(crate) fn mode(&self, value: f64) -> Option<&str> {
        let numbers = (0..).map(f64::from);
        let mut modes = numbers.zip(self.modes.as_ref()?);
        modes.find(|(number, _)| *number == value).map(|(_, name)| name.as_str())
    }
}

/// The recorded values of one variable with its name and unit.
#[derive(Debug, Clone, PartialEq)]
pub struct Series {
    name: String,
    unit: Unit,
    /// In SI units.
    values: Vec<f64>,
}

impl Series {
    /// Full hierarchical name.
    #[must_use]
    pub fn name(&self) -> &str {
        &self.name
    }

    /// The unit the variable was declared with.
    #[must_use]
    pub fn unit(&self) -> &Unit {
        &self.unit
    }

    /// The values in SI units, exactly as they were computed.
    #[must_use]
    pub fn si(&self) -> &[f64] {
        &self.values
    }

    /// The values in the declared unit.
    #[must_use]
    pub fn values(&self) -> Vec<f64> {
        let kind = temperature(&self.unit, &self.unit);
        self.values.iter().map(|value| self.unit.from_si(*value, kind)).collect()
    }

    /// The values in another unit.
    ///
    /// A temperature is converted as a point on the scale, unless one of the
    /// units is a temperature difference such as `deltaK`. As everywhere,
    /// `Hz` and `rad/s` are both 1/s: no factor of 2 pi is applied.
    ///
    /// # Errors
    ///
    /// Fails if the unit has another dimension.
    pub fn convert(&self, unit: &Unit) -> Result<Vec<f64>, Diagnostic> {
        self.convert_as(unit, temperature(&self.unit, unit))
    }

    /// Like [`Series::convert`], but says whether temperatures are points on
    /// the scale or differences.
    ///
    /// # Errors
    ///
    /// Fails if the unit has another dimension.
    pub fn convert_as(&self, unit: &Unit, kind: Temperature) -> Result<Vec<f64>, Diagnostic> {
        if !self.unit.is_commensurate(unit) {
            let message = format!(
                "`{}` is in `{}` and cannot be converted to `{unit}`",
                self.name, self.unit
            );
            return Err(error(message).help("choose a unit of the same dimension"));
        }
        Ok(self.values.iter().map(|value| unit.from_si(*value, kind)).collect())
    }
}

/// Whether a conversion between two units is about differences.
fn temperature(from: &Unit, to: &Unit) -> Temperature {
    if [from, to].iter().any(|unit| unit.to_string().starts_with("delta")) {
        Temperature::Difference
    } else {
        Temperature::Absolute
    }
}

/// A change of a chart in a compact form.
#[derive(Debug, Clone, Copy)]
struct Change {
    time: f64,
    column: usize,
    from: Option<usize>,
    to: usize,
}

/// Recorded results of a run, organised in columns.
///
/// Older values move to a temporary file if they need too much memory. The file
/// is removed when the results are dropped.
#[derive(Debug)]
pub struct Results {
    model: String,
    columns: Vec<Column>,
    /// Time, then the columns.
    store: Store,
    changes: Vec<Change>,
    /// Rows that have the same time as the row before them.
    events: Vec<usize>,
    keep_every: usize,
    /// Rows received so far.
    seen: usize,
    /// The time of the last one.
    last: f64,
    /// The time to which these results advanced the simulator.
    reached: f64,
    /// The last row, if it was not kept.
    skipped: Vec<f64>,
    units: Registry,
    /// What each column is of a variable that was divided.
    pub(crate) parts: Vec<Part>,
    /// That of amplitudes, in hertz.
    pub(crate) frequency: Option<f64>,
}

impl Results {
    /// Advances the simulator to a time and records on the way. Memory use does
    /// not grow with the length of the run beyond the limit.
    ///
    /// # Errors
    ///
    /// Fails like [`Simulator::advance`], if the simulator went back in time, or
    /// if the temporary file cannot be written. Results up to the last good
    /// step can still be read, and the run can go on once there is room.
    pub fn advance(&mut self, simulator: &mut Simulator, to: f64) -> Outcome<Progress> {
        self.check_names(simulator.trace())?;
        if simulator.time() < self.reached {
            return Err(went_back(simulator.time()));
        }
        let result = simulator.advance_with(to, &mut |trace| self.receive(trace));
        self.reached = simulator.time();
        result
    }

    /// Like [`Results::advance`], but does only one step; see
    /// [`Simulator::proceed`].
    ///
    /// # Errors
    ///
    /// Fails like [`Results::advance`].
    pub fn proceed(&mut self, simulator: &mut Simulator, to: f64) -> Outcome<Option<Progress>> {
        if simulator.time() < self.reached {
            return Err(went_back(simulator.time()));
        }
        let result = simulator.proceed(to, &mut |trace| self.receive(trace));
        self.reached = simulator.time();
        result
    }

    /// Takes over what a simulator recorded while it was advanced without these
    /// results.
    ///
    /// # Errors
    ///
    /// Fails if the simulator records something else or went back in time, or
    /// if the temporary file cannot be written.
    pub fn receive(&mut self, trace: &mut Trace) -> Outcome<()> {
        self.check_names(trace)?;
        if trace.times.first().is_some_and(|time| *time < self.last) {
            return Err(went_back(trace.times[0]));
        }
        for row in 0..trace.times.len() {
            if let Err(problem) = self.keep(trace, row) {
                // What is left can be taken later.
                trace.times.drain(..row);
                trace.values.iter_mut().for_each(|column| drop(column.drain(..row)));
                return Err(vec![unwritten(&problem)]);
            }
        }
        trace.times.clear();
        trace.values.iter_mut().for_each(Vec::clear);
        for change in trace.changes.drain(..) {
            let Some(column) = self.columns.iter().position(|c| c.name == change.chart) else {
                continue;
            };
            let modes = self.columns[column].modes.as_deref().unwrap_or_default();
            let number = |name: &String| modes.iter().position(|mode| mode == name);
            let Some(to) = number(&change.to) else { continue };
            let from = change.from.as_ref().and_then(number);
            self.changes.push(Change { time: change.time, column, from, to });
        }
        Ok(())
    }

    /// Checks that a trace has the columns of these results.
    fn check_names(&self, trace: &Trace) -> Outcome<()> {
        let same = trace.names.len() == self.columns.len()
            && trace.names.iter().zip(&self.columns).all(|(name, column)| *name == column.name);
        if !same {
            return Err(vec![
                error("the simulator does not record what these results expect")
                    .help("attach a recording to the simulator again"),
            ]);
        }
        Ok(())
    }

    /// Stores a row of a trace, unless it is left out. Changes nothing that
    /// matters if this fails.
    fn keep(&mut self, trace: &Trace, row: usize) -> std::io::Result<()> {
        let time = trace.times[row];
        let after = self.last == time;
        let event = after || trace.times.get(row + 1) == Some(&time);
        let due = self.seen.is_multiple_of(self.keep_every);
        let values = std::iter::once(time).chain(trace.values.iter().map(|c| c[row]));
        if event || due {
            if after && !self.skipped.is_empty() {
                // Nobody could know that an event would follow.
                self.store.push(self.skipped.iter().copied())?;
            }
            self.skipped.clear();
            self.store.push(values)?;
            if after && self.store.rows() > 1 {
                self.events.push(self.store.rows() - 1);
            }
        } else {
            self.skipped.clear();
            self.skipped.extend(values);
        }
        self.seen += 1;
        self.last = time;
        Ok(())
    }

    /// Notes how much was recorded, to return to it with [`Results::rewind`].
    #[must_use]
    pub fn mark(&self) -> Mark {
        Mark {
            rows: self.rows(),
            changes: self.changes.len(),
            events: self.events.len(),
            seen: self.seen,
            last: self.last,
            reached: self.reached,
            skipped: self.skipped.clone(),
        }
    }

    /// Forgets what was recorded after a mark. This goes with
    /// [`Simulator::restore`] and a snapshot that was taken together with the
    /// mark; the mark must have been taken from these results and not from a
    /// later part that was forgotten since.
    ///
    /// # Errors
    ///
    /// Fails if there are fewer rows than at the mark, or the temporary file
    /// cannot be read.
    pub fn rewind(&mut self, mark: &Mark) -> Result<(), Diagnostic> {
        if mark.rows > self.rows() || mark.changes > self.changes.len() {
            return Err(error("these results are shorter than they were at the mark"));
        }
        self.store.truncate(mark.rows).map_err(|problem| unreadable(&problem))?;
        self.changes.truncate(mark.changes);
        self.events.truncate(mark.events);
        (self.seen, self.last, self.reached) = (mark.seen, mark.last, mark.reached);
        self.skipped.clone_from(&mark.skipped);
        Ok(())
    }

    /// Puts the results of the pieces of one model together, which were recorded at
    /// the same times. The variables come in the order of `names`, and then all others.
    ///
    /// # Errors
    ///
    /// Fails if their times differ, or a temporary file cannot be read or written.
    pub fn joined(
        pieces: &[Self],
        recording: &Recording,
        names: &[String],
    ) -> Result<Self, Diagnostic> {
        let Some((first, others)) = pieces.split_first() else {
            return Err(error("there are no results to join"));
        };
        let rows = pieces.iter().map(Self::rows).min().unwrap_or(0);
        let ranks: HashMap<&str, usize> =
            names.iter().enumerate().map(|(rank, name)| (name.as_str(), rank)).collect();
        // Each column by its piece and its place there.
        let mut places: Vec<(usize, usize)> = Vec::new();
        for (piece, own) in pieces.iter().enumerate() {
            places.extend((0..own.columns.len()).map(|k| (piece, k)));
        }
        let column = |(piece, k): (usize, usize)| &pieces[piece].columns[k];
        places.sort_by_key(|own| ranks.get(column(*own).name.as_str()).map_or(usize::MAX, |k| *k));
        let columns: Vec<Column> = places.iter().map(|own| column(*own).clone()).collect();
        let Recording { memory_limit, directory, .. } = recording;
        let mut store = Store::new(columns.len() + 1, *memory_limit, directory.clone());
        let mut start = 0;
        while start < rows {
            let range = start..rows.min(start + 4096);
            let times = first.read(0, range.clone())?;
            for other in others {
                // The last digit can differ where a step ended there.
                let same = |(a, b): (&f64, &f64)| (a - b).abs() <= 1e-12 * a.abs();
                if !times.iter().zip(&other.read(0, range.clone())?).all(same) {
                    return Err(error("the pieces were not recorded at the same times"));
                }
            }
            let mut parts = vec![times];
            for (piece, k) in &places {
                parts.push(pieces[*piece].read(k + 1, range.clone())?);
            }
            for row in 0..range.len() {
                let values = parts.iter().map(|part| part[row]);
                store.push(values).map_err(|problem| unwritten(&problem))?;
            }
            start = range.end;
        }
        let mut changes = Vec::new();
        for (column, (piece, k)) in places.iter().enumerate() {
            let own = pieces[*piece].changes.iter().filter(|own| own.column == *k);
            changes.extend(own.map(|own| Change { column, ..*own }));
        }
        changes.sort_by(|a, b| a.time.total_cmp(&b.time));
        Ok(Self {
            model: first.model.clone(),
            columns,
            store,
            changes,
            events: Vec::new(),
            keep_every: first.keep_every,
            seen: rows,
            last: first.last,
            reached: first.reached,
            skipped: Vec::new(),
            units: first.units.clone(),
            parts: pieces.iter().flat_map(|own| own.parts.clone()).collect(),
            frequency: first.frequency,
        })
    }

    /// Copies the results, with a temporary file of their own if they need one.
    ///
    /// # Errors
    ///
    /// Fails if the temporary file cannot be read or written.
    pub fn duplicate(&self) -> Result<Self, Diagnostic> {
        Ok(Self {
            model: self.model.clone(),
            columns: self.columns.clone(),
            store: self.store.duplicate().map_err(|problem| unwritten(&problem))?,
            changes: self.changes.clone(),
            events: self.events.clone(),
            keep_every: self.keep_every,
            seen: self.seen,
            last: self.last,
            reached: self.reached,
            skipped: self.skipped.clone(),
            units: self.units.clone(),
            parts: self.parts.clone(),
            frequency: self.frequency,
        })
    }

    /// The recorded times without copying them, or `None` if older ones are in
    /// the temporary file.
    #[must_use]
    pub fn times_in_memory(&self) -> Option<&[f64]> {
        self.store.whole(0)
    }

    /// The values of the column at a position in [`Results::columns`], in SI
    /// units and without copying them. `None` if there is no such column or
    /// older values are in the temporary file.
    #[must_use]
    pub fn in_memory(&self, column: usize) -> Option<&[f64]> {
        self.store.whole(column.checked_add(1)?)
    }

    /// The position of a variable in [`Results::columns`].
    ///
    /// # Errors
    ///
    /// Fails if it was not recorded.
    pub fn index(&self, name: &str) -> Result<usize, Diagnostic> {
        self.position(name)
    }

    /// The name of the model.
    #[must_use]
    pub fn model(&self) -> &str {
        &self.model
    }

    /// The recorded variables.
    #[must_use]
    pub fn columns(&self) -> &[Column] {
        &self.columns
    }

    /// The recorded variables that match a selection.
    #[must_use]
    pub fn find(&self, selection: &Selection) -> Vec<&Column> {
        self.columns.iter().filter(|column| selection.contains(&column.name)).collect()
    }

    /// Number of recorded moments.
    #[must_use]
    pub fn rows(&self) -> usize {
        self.store.rows()
    }

    /// Bytes of memory that the recorded values use.
    #[must_use]
    pub fn memory(&self) -> usize {
        self.store.memory()
    }

    /// The temporary file with older values, if one was needed.
    #[must_use]
    pub fn spill_file(&self) -> Option<&Path> {
        self.store.file()
    }

    /// The recorded times in seconds. At an event, the same time occurs twice
    /// or more: the first row holds the values just before the event and the
    /// last those just after it.
    ///
    /// # Errors
    ///
    /// Fails if the temporary file cannot be read.
    pub fn times(&self) -> Result<Vec<f64>, Diagnostic> {
        self.read(0, 0..self.rows())
    }

    /// The rows just before and just after each recorded event.
    #[must_use]
    pub fn events(&self) -> Vec<(usize, usize)> {
        let mut pairs: Vec<(usize, usize)> = Vec::new();
        for row in &self.events {
            match pairs.last_mut() {
                Some((_, after)) if *after + 1 == *row => *after = *row,
                _ => pairs.push((row - 1, *row)),
            }
        }
        pairs
    }

    /// The recorded values of a variable, such as `drive.motor.i`.
    ///
    /// # Errors
    ///
    /// Fails if it was not recorded, or the temporary file cannot be read.
    pub fn series(&self, name: &str) -> Result<Series, Diagnostic> {
        let position = self.position(name)?;
        let Column { name, unit, .. } = self.columns[position].clone();
        Ok(Series { name, unit, values: self.read(position + 1, 0..self.rows())? })
    }

    /// The recorded values of a variable in a unit, such as `rpm`; see
    /// [`Series::convert`].
    ///
    /// # Errors
    ///
    /// Fails if the variable was not recorded, or the unit does not exist or
    /// has another dimension.
    pub fn values(&self, name: &str, unit: &str) -> Result<Vec<f64>, Diagnostic> {
        let unit = self.units.parse(unit).map_err(|problem| error(problem.to_string()))?;
        self.series(name)?.convert(&unit)
    }

    /// The name of the active mode of a chart at each recorded time.
    ///
    /// # Errors
    ///
    /// Fails if the chart was not recorded, or the temporary file cannot be
    /// read.
    pub fn modes(&self, chart: &str) -> Result<Vec<&str>, Diagnostic> {
        let position = self.chart(chart)?;
        let values = self.read(position + 1, 0..self.rows())?;
        let column = &self.columns[position];
        Ok(values.into_iter().map(|value| column.mode(value).unwrap_or_default()).collect())
    }

    /// The active mode of a chart just after a time, or `None` before the
    /// first recorded one.
    ///
    /// # Errors
    ///
    /// Fails if the chart was not recorded.
    pub fn mode_at(&self, chart: &str, time: f64) -> Result<Option<&str>, Diagnostic> {
        let position = self.chart(chart)?;
        let past = self.changes[..self.changes.partition_point(|c| c.time <= time)].iter();
        let last = past.rev().find(|change| change.column == position);
        Ok(last.and_then(|change| Some(self.columns[position].modes.as_ref()?[change.to].as_str())))
    }

    /// Every change of the mode of a recorded chart, beginning with the modes
    /// at the start.
    #[must_use]
    pub fn mode_changes(&self) -> Vec<ModeChange> {
        let describe = |change: &Change| {
            let column = &self.columns[change.column];
            let modes = column.modes.as_ref()?;
            Some(ModeChange {
                time: change.time,
                chart: column.name.clone(),
                from: change.from.map(|mode| modes[mode].clone()),
                to: modes[change.to].clone(),
            })
        };
        self.changes.iter().filter_map(describe).collect()
    }

    /// Finds a recorded variable.
    fn position(&self, name: &str) -> Result<usize, Diagnostic> {
        self.columns.iter().position(|column| column.name == name).ok_or_else(|| {
            if self.parts.iter().flatten().any(|(whole, _)| whole == name) {
                let text = format!("it is recorded in parts, such as `{name}.re`");
                return error(format!("nothing was recorded for `{name}`"))
                    .with_code("unknown-name")
                    .help(text);
            }
            let known = self.columns.iter().map(|column| column.name.as_str());
            let message = unknown("nothing was recorded for", name, known);
            if message.help.is_some() {
                return message;
            }
            message.help("check the name, or select the variable for recording")
        })
    }

    fn chart(&self, name: &str) -> Result<usize, Diagnostic> {
        let position = self.position(name)?;
        if self.columns[position].modes.is_none() {
            return Err(error(format!("`{name}` is not a mode chart")));
        }
        Ok(position)
    }

    /// Some rows of a column, also if they have moved to a temporary file. Column zero
    /// is the time, and those of the variables follow.
    ///
    /// # Errors
    ///
    /// Fails if the temporary file with older values cannot be read.
    pub fn read(
        &self,
        column: usize,
        rows: std::ops::Range<usize>,
    ) -> Result<Vec<f64>, Diagnostic> {
        self.store.read(column, rows).map_err(|problem| unreadable(&problem))
    }
}

/// How much was recorded at some moment; see [`Results::mark`].
#[derive(Debug, Clone, PartialEq)]
pub struct Mark {
    rows: usize,
    changes: usize,
    events: usize,
    seen: usize,
    last: f64,
    reached: f64,
    skipped: Vec<f64>,
}

impl Mark {
    /// Number of rows.
    #[must_use]
    pub fn rows(&self) -> usize {
        self.rows
    }

    /// Whether nothing was recorded at this mark that was not there at another
    /// one of the same results.
    #[must_use]
    pub fn is_within(&self, other: &Self) -> bool {
        let sizes = |own: &Self| [own.rows, own.changes, own.events, own.seen];
        sizes(self).iter().zip(sizes(other)).all(|(own, other)| *own <= other)
    }
}

fn unreadable(problem: &std::io::Error) -> Diagnostic {
    error(format!("recorded results cannot be read: {problem}")).with_code("unreadable")
}

fn went_back(time: f64) -> Vec<Diagnostic> {
    vec![
        error(format!("the simulator went back in time to {time} s"))
            .help("attach a new recording after restoring or starting again"),
    ]
}

fn unwritten(problem: &std::io::Error) -> Diagnostic {
    error(format!("recorded results cannot be written to a temporary file: {problem}"))
        .with_code("unwritable")
        .help("record less, raise the memory limit, or choose another directory for the file")
}

/// Describes a run; see [`Summary`].
#[must_use]
pub fn summary(simulator: &Simulator) -> Summary {
    let (work, sources): (RunStatistics, Vec<EventSource>) =
        (simulator.statistics(), simulator.event_sources());
    Summary { model: simulator.model().model().name.clone(), time: simulator.time(), work, sources }
}
