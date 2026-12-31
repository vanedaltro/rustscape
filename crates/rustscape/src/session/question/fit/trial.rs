//! What was measured in one run, taken from a table.

use std::collections::BTreeMap;

use super::super::{Names, Read, Scale, kind, split, wrong};
use super::TrialTexts;
use crate::Diagnostic;
use crate::analysis::{Measurement, Unknown};
use crate::session::{
    ColumnKind, CompiledModel, InputFunction, MeasuredTable, Options, Outcome, Simulation,
};
use crate::units::{Temperature, Unit};

/// What a measured value is for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum PointUse {
    /// The fit follows it.
    Fit,
    /// It only checks the fit.
    Check,
    /// Nothing.
    None,
}

impl PointUse {
    /// Its name for programs: `fit`, `check` or `none`.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Fit => "fit",
            Self::Check => "check",
            Self::None => "none",
        }
    }
}

/// One measured value.
#[derive(Debug, Clone, Copy, PartialEq)]
#[non_exhaustive]
pub struct FitPoint {
    /// Its line in the file.
    pub line: usize,
    /// The time in seconds from the start of the run.
    pub time: f64,
    /// The value in the SI unit.
    pub measured: f64,
    /// What it is for.
    pub used: PointUse,
}

/// The measured values of one variable in a trial.
#[derive(Debug, Clone)]
#[non_exhaustive]
pub struct FitSeries {
    /// The variable.
    pub variable: String,
    /// The position of the column in the table.
    pub column: usize,
    /// How large errors of the values are, as a standard deviation in the SI unit.
    pub deviation: Option<f64>,
    /// The values.
    pub points: Vec<FitPoint>,
    /// How many rows after the start have none.
    pub missing: usize,
    pub(super) scale: Scale,
}

impl FitSeries {
    /// The unit in which answers have the values.
    #[must_use]
    pub fn unit(&self) -> &str {
        &self.scale.unit
    }

    /// A value in the unit of the answer.
    #[must_use]
    pub fn show(&self, value: f64) -> f64 {
        self.scale.show(value)
    }

    /// The largest value without its sign.
    pub(super) fn size(&self) -> f64 {
        self.points.iter().fold(0.0, |most, own| most.max(own.measured.abs()))
    }
}

/// A run and what was measured in it.
#[derive(Debug)]
#[non_exhaustive]
pub struct FitTrial {
    /// Its name.
    pub name: String,
    /// The file with the measurements.
    pub file: String,
    /// The run before the fit, with measured inputs. It ends at the last value that is
    /// used.
    pub run: Simulation,
    /// The variables.
    pub series: Vec<FitSeries>,
    /// The inputs that follow a column.
    pub inputs: Vec<FitInput>,
}

/// An input that follows a column of a table.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct FitInput {
    /// The input.
    pub name: String,
    /// The position of the column in the table.
    pub column: usize,
    /// How many rows have no value. Straight lines go past them.
    pub missing: usize,
}

impl FitTrial {
    /// What the fit has to follow, with the position of its series.
    pub fn measurements(&self) -> impl Iterator<Item = (usize, Measurement)> + '_ {
        self.series.iter().enumerate().filter_map(|(k, own)| {
            let used = own.points.iter().filter(|own| own.used == PointUse::Fit);
            let points: Vec<(f64, f64)> = used.map(|own| (own.time, own.measured)).collect();
            let measurement =
                Measurement { output: own.variable.clone(), points, deviation: own.deviation };
            (!measurement.points.is_empty()).then_some((k, measurement))
        })
    }
}

/// What a text says about a column.
struct Use<'t> {
    /// The variable, input, or `time`.
    name: &'t str,
    column: usize,
    unit: Option<&'t str>,
    deviation: Option<&'t str>,
}

/// A unit with a factor before it, for parts of a hundred.
struct Given {
    unit: Unit,
    factor: f64,
}

impl Given {
    fn to_si(&self, own: &Unit, value: f64) -> f64 {
        self.unit.to_si(value * self.factor, kind(own, &self.unit))
    }

    fn difference(&self, value: f64) -> f64 {
        self.unit.to_si(value * self.factor, Temperature::Difference)
    }
}

/// The time of each row.
struct Clock<'t> {
    table: &'t MeasuredTable,
    texts: &'t TrialTexts,
    column: usize,
    unit: Given,
    /// Seconds in the time of the file, or NaN.
    times: Vec<f64>,
}

impl Clock<'_> {
    fn is_clock(&self) -> bool {
        self.table.columns[self.column].kind == ColumnKind::Clock
    }

    /// The seconds of a text such as `10 s` or `12:30:05`, in the time of the file.
    fn moment(&self, names: &Names, text: &str) -> Read<f64> {
        let text = text.trim();
        if self.is_clock() {
            return self.table.since_begin(self.column, text).ok_or_else(|| {
                let shown = &self.table.columns[self.column].shown;
                let text = format!("`{text}` is not a time like those of `{}`", self.table.file);
                let help = format!("write it like `{}`", shown.first().map_or("", |own| own));
                Diagnostic::error("invalid-question", text).help(help)
            });
        }
        match split(text) {
            Some((value, "")) => Ok(self.unit.difference(value)),
            Some(_) => Ok(names.values(&[text], &self.unit.unit, "a time of the measurement")?[0]),
            None => wrong(format!("`{text}` is not a time such as `10 s`")),
        }
    }

    /// Spans such as `10 .. 20 s`, of which one end can be missing.
    fn spans(&self, names: &Names, texts: &[String]) -> Read<Vec<(f64, f64)>> {
        let span = |text: &String| {
            let Some((from, to)) = text.split_once("..") else {
                return wrong(format!("`{text}` is not a span of time such as `10 .. 20 s`"));
            };
            let (from, to) = (from.trim(), to.trim());
            // The unit can stand only at the end.
            let from = match (split(from), split(to)) {
                (Some((_, "")), Some((_, unit))) if !self.is_clock() => format!("{from} {unit}"),
                _ => from.to_owned(),
            };
            let end = |text: &str, open| {
                if text.is_empty() { Ok(open) } else { self.moment(names, text) }
            };
            let own = (end(&from, f64::NEG_INFINITY)?, end(to, f64::INFINITY)?);
            if own.0 >= own.1 {
                return wrong(format!("the span `{text}` ends before it begins"));
            }
            Ok(own)
        };
        texts.iter().map(span).collect()
    }

    /// The time at which the run begins.
    fn start(&self, names: &Names) -> Read<f64> {
        let mut known = self.times.iter().copied().filter(|own| !own.is_nan());
        let first = known.next().unwrap_or(0.0);
        let last = known.next_back().unwrap_or(first);
        match self.texts.start.as_deref().map(str::trim) {
            Some("first") => Ok(first),
            Some(text) => self.moment(names, text),
            None if self.is_clock() => Ok(first),
            // Zero makes no sense if the measurement begins before it or long after.
            None if first < 0.0 || first > last - first => {
                let text = format!(
                    "the times of `{}` begin at {} s, so it is not clear when the run begins",
                    self.table.file,
                    crate::session::question::answer::short(first)
                );
                let help = "say which time it is: `first`, or a time of the file such as `0 s`";
                Err(Diagnostic::error("unknown-start", text).help(help))
            }
            None => Ok(0.0),
        }
    }
}

/// An input that follows a column.
struct Played {
    input: FitInput,
    /// Times from the start of the run with values in the SI unit.
    points: Vec<(f64, f64)>,
}

/// Makes trials from texts and tables.
pub(super) struct Maker<'a> {
    pub names: &'a Names,
    pub compiled: &'a CompiledModel,
    pub run: &'a Options,
    pub unknowns: &'a [Unknown],
}

impl Maker<'_> {
    /// Looks for mistakes in what a text says about a column.
    pub fn check(&self, table: &MeasuredTable, text: &str) -> Outcome<()> {
        let own = used(table, text)?;
        if own.name == "time" {
            return Ok(self.time_unit(table, &own).map(drop)?);
        }
        let (unit, _) = self.names.unit(own.name)?;
        let given = given_unit(table, &own, unit)?;
        Ok(deviation(&own, unit, &given).map(drop)?)
    }

    pub fn trial(
        &self,
        texts: &TrialTexts,
        table: &MeasuredTable,
        notes: &mut Vec<Diagnostic>,
    ) -> Outcome<FitTrial> {
        let uses: Vec<Use> =
            texts.columns.iter().map(|text| used(table, text)).collect::<Outcome<_>>()?;
        for (k, own) in uses.iter().enumerate() {
            if uses[..k].iter().any(|other| other.name == own.name) {
                let text = format!("`{}` has two columns in `{}`", own.name, table.file);
                return Err(Diagnostic::error("invalid-question", text).into());
            }
        }
        let clock = self.clock(texts, table, &uses)?;
        let start = clock.start(self.names)?;
        let (left, check) =
            (clock.spans(self.names, &texts.leave_out)?, clock.spans(self.names, &texts.check)?);
        let within = |all: &[(f64, f64)], time: f64| {
            all.iter().any(|(from, to)| (*from..=*to).contains(&time))
        };
        let role = |time: f64| match () {
            () if within(&left, time) => PointUse::None,
            () if texts.only_checks || within(&check, time) => PointUse::Check,
            () => PointUse::Fit,
        };
        let inputs = self.compiled.inputs();
        let (mut series, mut measured) = (Vec::new(), Vec::new());
        for own in uses.iter().filter(|own| own.name != "time") {
            let (unit, _) = self.names.unit(own.name)?;
            let given = given_unit(table, own, unit)?;
            let values = &table.columns[own.column].values;
            let rows = clock.times.iter().zip(values).zip(&table.lines);
            let rows = rows.filter(|((time, _), _)| !time.is_nan());
            if inputs.iter().any(|input| input.name == own.name) {
                if own.deviation.is_some() {
                    let text = format!("`{}` is an input, which is taken as exact", own.name);
                    return Err(Diagnostic::error("invalid-question", text).into());
                }
                let rows: Vec<_> = rows.collect();
                let points: Vec<(f64, f64)> = rows
                    .iter()
                    .filter(|((_, value), _)| !value.is_nan())
                    .map(|((time, value), _)| (*time - start, given.to_si(unit, **value)))
                    .collect();
                let missing = rows.len() - points.len();
                let input = FitInput { name: own.name.to_owned(), column: own.column, missing };
                measured.push(Played { input, points });
                continue;
            }
            let rows: Vec<_> = rows.filter(|((time, _), _)| **time >= start).collect();
            let points: Vec<FitPoint> = rows
                .iter()
                .filter(|((_, value), _)| !value.is_nan())
                .map(|((time, value), line)| FitPoint {
                    line: **line,
                    time: *time - start,
                    measured: given.to_si(unit, **value),
                    used: role(**time),
                })
                .collect();
            series.push(FitSeries {
                variable: own.name.to_owned(),
                column: own.column,
                deviation: deviation(own, unit, &given)?,
                missing: rows.len() - points.len(),
                points,
                scale: self.names.scale(own.name)?,
            });
        }
        let points = series.iter().flat_map(|own| &own.points);
        let times = points.filter(|own| own.used != PointUse::None).map(|own| own.time);
        let Some(stop) = times.reduce(f64::max) else {
            let text = format!("no measured value of `{}` is used", table.file);
            let help = "name a column for a variable, as in `T = surface in degC`, and look at \
                        the start and the spans";
            return Err(Diagnostic::error("nothing-measured", text).help(help).into());
        };
        let name = texts.name.clone().unwrap_or_else(|| table.file.clone());
        remark(&name, table, &clock, &measured, stop, notes);
        let run = self.simulation(texts, &measured, stop)?;
        notes.extend(
            table.notes.iter().filter(|own| own.severity != crate::Severity::Note).cloned(),
        );
        let inputs = measured.into_iter().map(|own| own.input).collect();
        Ok(FitTrial { name, file: table.file.clone(), run, series, inputs })
    }

    /// The unit of a column with times.
    fn time_unit(&self, table: &MeasuredTable, own: &Use) -> Read<Given> {
        let seconds = self.names.registry.parse("s").unwrap_or_else(|_| Unit::one());
        if table.columns[own.column].kind != ColumnKind::Clock {
            return given_unit(table, own, &seconds);
        }
        check_column(table, own)?;
        if own.unit.is_some() {
            let name = &table.columns[own.column].name;
            return wrong(format!("`{name}` has times of the clock, which need no unit"));
        }
        Ok(Given { unit: seconds, factor: 1.0 })
    }

    fn clock<'t>(
        &self,
        texts: &'t TrialTexts,
        table: &'t MeasuredTable,
        uses: &[Use],
    ) -> Read<Clock<'t>> {
        let column = match uses.iter().find(|own| own.name == "time") {
            Some(own) if own.deviation.is_some() => return wrong("a time has no deviation"),
            Some(own) => own.column,
            // The name says enough if there is one such column.
            None => table.column("time").map_err(|_| {
                let text = format!("say which column of `{}` has the time", table.file);
                let help = "write it as `time = COLUMN in UNIT`";
                Diagnostic::error("invalid-question", text).help(help)
            })?,
        };
        let nothing = Use { name: "time", column, unit: None, deviation: None };
        let own = uses.iter().find(|own| own.name == "time").unwrap_or(&nothing);
        let unit = self.time_unit(table, own)?;
        let times: Vec<f64> =
            table.columns[column].values.iter().map(|own| unit.difference(*own)).collect();
        let mut last: Option<(f64, usize)> = None;
        for (time, line) in times.iter().zip(&table.lines).filter(|(time, _)| !time.is_nan()) {
            if let Some((before, _)) = last.filter(|(before, _)| before > time) {
                let text = format!(
                    "the time in line {line} of `{}` is before that of the line above",
                    table.file
                );
                let label = format!("is {} s earlier", before - time);
                return Err(Diagnostic::error("times-decrease", text)
                    .at(&table.place(*line), label)
                    .help("correct the file, or read parts of it as trials of their own"));
            }
            last = Some((*time, *line));
        }
        Ok(Clock { table, texts, column, unit, times })
    }

    /// The run with what this trial has of its own.
    fn simulation(
        &self,
        texts: &TrialTexts,
        measured: &[Played],
        stop: f64,
    ) -> Outcome<Simulation> {
        let mut run = self.compiled.simulate(&Options { stop, ..self.run.clone() })?;
        let mut known = BTreeMap::new();
        for text in &texts.set {
            let Some((name, value)) = text.split_once('=') else {
                let text = format!("`{text}` is no value such as `load = 5 kg`");
                return Err(Diagnostic::error("invalid-question", text).into());
            };
            let name = name.trim();
            known.insert(name, "a value");
            run.set(name, self.names.value(name, value)?, None)?;
        }
        for Played { input: FitInput { name, .. }, points } in measured {
            if known.insert(name, "a column").is_some() {
                let text = format!("the input `{name}` has a value and a column");
                return Err(Diagnostic::error("invalid-question", text).into());
            }
            run.set_input_function(name, InputFunction::through(points.clone()))?;
        }
        if let Some(own) = self.unknowns.iter().find(|own| known.contains_key(&*own.name)) {
            let text = format!("`{}` is to be found, but also has {}", own.name, known[&*own.name]);
            return Err(Diagnostic::error("invalid-question", text).into());
        }
        Ok(run)
    }
}

/// Notes about times and inputs.
fn remark(
    name: &str,
    table: &MeasuredTable,
    clock: &Clock,
    measured: &[Played],
    stop: f64,
    notes: &mut Vec<Diagnostic>,
) {
    let gaps = clock.times.iter().filter(|own| own.is_nan()).count();
    if gaps > 0 {
        let text = format!("{gaps} rows of `{}` have no time and were left out", table.file);
        notes.push(Diagnostic::warning("missing-values", text));
    }
    for Played { input: FitInput { name: input, .. }, points } in measured {
        let (Some((from, _)), Some((to, _))) = (points.first(), points.last()) else {
            continue;
        };
        // A gap at an end, not a run that begins with its first value.
        if *from > 0.0 && *from > 0.01 * stop || *to < 0.99 * stop {
            let short = super::super::answer::short;
            let text = format!(
                "`{input}` was measured from {} s to {} s of the run of `{name}`, which ends at \
                 {} s",
                short(from.max(0.0)),
                short(*to),
                short(stop)
            );
            let help = "it keeps its first and last value outside this span";
            notes.push(Diagnostic::warning("missing-values", text).help(help));
        }
    }
}

/// Reads a text such as `T = surface in degC +- 0.5 K`.
fn used<'t>(table: &MeasuredTable, text: &'t str) -> Outcome<Use<'t>> {
    let Some((name, rest)) = text.split_once('=') else {
        let text = format!("`{text}` does not name a column, as in `T = surface in degC`");
        return Err(Diagnostic::error("invalid-question", text).into());
    };
    let (name, rest) = (name.trim(), rest.trim());
    let whole = Use { name, column: 0, unit: None, deviation: None };
    // The names of columns can contain anything.
    if let Ok(column) = table.column(rest) {
        return Ok(Use { column, ..whole });
    }
    let divided = ["+-", "\u{b1}"].iter().find_map(|sign| rest.rsplit_once(sign));
    let (rest, deviation) = match divided {
        Some((rest, own)) => (rest.trim(), Some(own.trim())),
        None => (rest, None),
    };
    if let Ok(column) = table.column(rest) {
        return Ok(Use { column, deviation, ..whole });
    }
    if let Some((column, unit)) = rest.rsplit_once(" in ") {
        let column = table.column(column.trim())?;
        return Ok(Use { column, unit: Some(unit.trim()), deviation, ..whole });
    }
    Ok(Use { column: table.column(rest)?, deviation, ..whole })
}

/// Refuses a column whose values are not certain.
fn check_column(table: &MeasuredTable, own: &Use) -> Read<()> {
    if let Some(question) = table.question_about(own.column) {
        return Err(question.message.clone());
    }
    let column = &table.columns[own.column];
    let name = &column.name;
    if let Some((line, cell)) = &column.first_unreadable {
        let others = match column.unreadable - 1 {
            0 => String::new(),
            count => format!(", and {count} more cells of `{name}` are like this"),
        };
        let text = format!("`{cell}` in line {line} of `{}` cannot be read{others}", table.file);
        return Err(Diagnostic::error("unreadable-cell", text)
            .at(&table.place(*line), "is not like the others")
            .help(format!("if it means that a value is missing, choose `missing` = `{cell}`")));
    }
    if matches!(column.kind, ColumnKind::Text | ColumnKind::Empty) {
        let text = format!("column `{name}` of `{}` has no numbers", table.file);
        return Err(Diagnostic::error("unreadable-cell", text));
    }
    Ok(())
}

/// The unit of the values of a column for something with a unit of its own.
fn given_unit(table: &MeasuredTable, own: &Use, unit: &Unit) -> Read<Given> {
    check_column(table, own)?;
    let column = &table.columns[own.column];
    let (title, name) = (&column.name, own.name);
    if column.kind == ColumnKind::Clock {
        return wrong(format!("column `{title}` has times of the clock and no values of `{name}`"));
    }
    let known = column.unit.as_deref();
    let text = match (own.unit, known) {
        (Some(own), _) => own,
        (None, Some(known)) if column.unit_is_stated => known,
        (None, _) if super::super::is_plain(unit) => "1",
        (None, known) => {
            let text = format!("column `{title}` of `{}` does not say its unit", table.file);
            let help = match known {
                Some(known) => format!("it can be `{known}`; write `{name} = {title} in {known}`"),
                None => format!("write it as in `{name} = {title} in {unit}`"),
            };
            return Err(Diagnostic::error("unknown-unit", text).help(help));
        }
    };
    // `1/min` counts turns at a motor, but is a number of radians for the units.
    let turns = |text: &str| ["rad", "rev", "rpm", "deg"].iter().any(|own| text.contains(own));
    if own.unit.is_none() && turns(&unit.to_string()) && !turns(text) {
        let about = format!("column `{title}` of `{}` is in `{text}`", table.file);
        let text = format!("{about}, which can count turns or radians");
        let help = format!("write `{name} = {title} in rpm`, or in another unit of an angle");
        return Err(Diagnostic::error("unknown-unit", text).help(help));
    }
    let (given, factor) = match text {
        "%" => (Unit::one(), 0.01),
        _ => (crate::session::quantity::parse(text)?, 1.0),
    };
    if !given.is_commensurate(unit) {
        let text = format!(
            "`{name}` is in `{unit}`, but column `{title}` of `{}` in `{text}`",
            table.file
        );
        let help = "match the column with something of the same dimension";
        return Err(Diagnostic::error("unit-mismatch", text).help(help));
    }
    Ok(Given { unit: given, factor })
}

/// The deviation of a column in SI units.
fn deviation(own: &Use, unit: &Unit, column: &Given) -> Read<Option<f64>> {
    let Some(text) = own.deviation else { return Ok(None) };
    let form = || format!("`{text}` is no deviation of `{}`, such as `0.5 {unit}`", own.name);
    let Some((value, given)) = split(text).filter(|(value, _)| *value > 0.0) else {
        return wrong(form());
    };
    if given.is_empty() {
        return Ok(Some(column.difference(value)));
    }
    let given = crate::session::quantity::parse(given)?;
    if !given.is_commensurate(unit) {
        return Err(Diagnostic::error("unit-mismatch", form()));
    }
    Ok(Some(given.to_si(value, Temperature::Difference)))
}
