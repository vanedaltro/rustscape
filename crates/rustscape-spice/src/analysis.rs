//! What a netlist asks to compute.

use rustscape_ir::{Diagnostic, Origin};

use crate::Dialect;
use crate::deck::{Command, Parsed, assignments, value};
use crate::evaluate::whole;
use crate::scope::Env;
use crate::token::{Cursor, Kind};

/// Values that a quantity takes one after the other.
#[derive(Debug, Clone, PartialEq)]
#[non_exhaustive]
pub struct Sweep {
    /// The name in the netlist: a source such as `v1`, a resistor, `temp`, or a
    /// parameter.
    pub quantity: String,
    /// The first value.
    pub start: f64,
    /// The last value.
    pub stop: f64,
    /// The distance between two values.
    pub step: f64,
}

/// How many values a sweep may have.
const VALUES: f64 = 1e7;

impl Sweep {
    /// All values, in order.
    #[must_use]
    pub fn values(&self) -> Vec<f64> {
        // The last value counts even if rounding moves it a little.
        let count = whole(((self.stop - self.start) / self.step + 1e-6).floor());
        (0..=count).map(|k| self.start + crate::devices::as_number(k) * self.step).collect()
    }
}

/// How the frequencies of an analysis are spread.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum Spread {
    /// So many for each factor of ten.
    Decade,
    /// So many for each factor of two.
    Octave,
    /// So many in all, at equal distances.
    Linear,
}

/// An analysis of a circuit.
#[derive(Debug, Clone, PartialEq)]
#[non_exhaustive]
pub enum Analysis {
    /// `.op`: the state in which nothing changes any more.
    OperatingPoint,
    /// `.dc`: operating points for the values of one or two quantities, the first
    /// of which changes fastest.
    Sweep(Vec<Sweep>),
    /// `.ac`: small sinusoidal signals around the operating point.
    #[non_exhaustive]
    Frequency {
        /// How the frequencies are spread.
        spread: Spread,
        /// How many frequencies there are for each factor, or in all.
        points: usize,
        /// The first frequency in Hz.
        start: f64,
        /// The last frequency in Hz.
        stop: f64,
    },
    /// `.tran`: a run over time.
    #[non_exhaustive]
    Transient {
        /// The distance of printed values in s, which also limits the steps.
        step: f64,
        /// The end of the run in s.
        stop: f64,
        /// From when on results are kept, in s.
        start: f64,
        /// The longest step of the solver in s.
        max_step: Option<f64>,
        /// Whether the run begins with the values of `ic` and not with the
        /// operating point.
        given: bool,
    },
}

impl Analysis {
    /// The name of its directive without the dot.
    #[must_use]
    pub fn name(&self) -> &'static str {
        match self {
            Self::OperatingPoint => "op",
            Self::Sweep(_) => "dc",
            Self::Frequency { .. } => "ac",
            Self::Transient { .. } => "tran",
        }
    }

    /// The frequencies of an `.ac` analysis in Hz; none for others.
    #[must_use]
    pub fn frequencies(&self) -> Vec<f64> {
        let Self::Frequency { spread, points, start, stop } = self else { return Vec::new() };
        let count = crate::devices::as_number(*points);
        if *spread == Spread::Linear {
            let step = if *points > 1 { (stop - start) / (count - 1.0) } else { 0.0 };
            let value = |k| start + crate::devices::as_number(k) * step;
            return (0..*points).map(value).collect();
        }
        let base = if *spread == Spread::Decade { 10.0_f64 } else { 2.0 };
        let intervals = whole(((stop / start).log(base) * count + 1e-9).floor());
        let value = |k| start * base.powf(crate::devices::as_number(k) / count);
        (0..=intervals).map(value).collect()
    }
}

/// Settings for the whole circuit.
#[derive(Debug, Clone, Default, PartialEq)]
#[non_exhaustive]
pub struct Settings {
    /// The temperature of the circuit in degrees Celsius.
    pub temperature: Option<f64>,
    /// The temperature at which models were measured, in degrees Celsius.
    pub nominal_temperature: Option<f64>,
    /// The relative tolerance of the solver.
    pub relative_tolerance: Option<f64>,
    /// The conductance in siemens that every junction has besides its own.
    pub least_conductance: Option<f64>,
}

/// A number with its place.
fn next(cursor: &mut Cursor, env: &Env) -> Parsed<(f64, Origin)> {
    cursor.skip();
    let at = cursor.place();
    let tree = value(cursor, env.deck.dialect)?;
    Ok((env.number(&tree)?, at))
}

fn invalid(text: &str, value: f64, at: &Origin) -> Diagnostic {
    Diagnostic::error("invalid-value", text).at(at, format!("is {value}"))
}

/// Whether a number can come next.
fn more(cursor: &Cursor) -> bool {
    cursor.peek().is_some_and(|token| {
        let numeric = |c: char| c.is_ascii_digit() || "+-.".contains(c);
        token.kind == Kind::Expression || token.text.starts_with(numeric)
    })
}

fn at_end(cursor: &Cursor) -> Parsed<()> {
    if cursor.peek().is_none() {
        return Ok(());
    }
    Err(cursor.error("unsupported", "this part of the analysis is not supported"))
}

/// Reads one command. Settings go to `settings`.
pub(crate) fn read(
    command: &Command,
    env: &Env,
    settings: &mut Settings,
    messages: &mut Vec<Diagnostic>,
) -> Parsed<Option<Analysis>> {
    let statement = &command.statement;
    let mut cursor = Cursor { next: 1, ..Cursor::new(statement, &command.tokens) };
    let analysis = match command.tokens[0].text.as_str() {
        ".op" => Analysis::OperatingPoint,
        ".dc" => sweep(&mut cursor, env)?,
        ".ac" => frequency(&mut cursor, env)?,
        ".tran" => transient(&mut cursor, env)?,
        ".temp" => {
            let (value, at) = next(&mut cursor, env)?;
            if more(&cursor) {
                let text = "several temperatures in one netlist are not supported";
                return Err(cursor.error("unsupported", text));
            }
            check_temperature(value, &at)?;
            settings.temperature = Some(value);
            return at_end(&cursor).map(|()| None);
        }
        _ => {
            options(&mut cursor, env, settings, messages)?;
            return Ok(None);
        }
    };
    at_end(&cursor)?;
    Ok(Some(analysis))
}

fn check_temperature(value: f64, at: &Origin) -> Parsed<()> {
    if value > -273.15 {
        return Ok(());
    }
    Err(invalid("a temperature must be above absolute zero", value, at))
}

fn sweep(cursor: &mut Cursor, env: &Env) -> Parsed<Analysis> {
    let mut sweeps = Vec::new();
    let mut total = 1.0;
    while cursor.peek().is_some() {
        if sweeps.len() == 2 {
            return Err(cursor.error("unsupported", "a sweep can have at most two quantities"));
        }
        let quantity = cursor.name("the name of a source or parameter")?;
        let own = cursor.statement.place(quantity.start);
        let quantity = quantity.text.clone();
        if matches!(quantity.as_str(), "lin" | "dec" | "oct" | "param") {
            let text = format!("`{quantity}` in a sweep is not supported");
            return Err(Diagnostic::error("unsupported", text)
                .at(&own, "here")
                .help("write `.dc name first last step`"));
        }
        let ((start, _), (stop, _)) = (next(cursor, env)?, next(cursor, env)?);
        let (given, at) = next(cursor, env)?;
        // The sign of the step follows from the order of the limits.
        let given = if stop < start { -given.abs() } else { given.abs() };
        if given == 0.0 && start.to_bits() != stop.to_bits() {
            return Err(invalid("the step of a sweep cannot be zero", given, &at));
        }
        let given = if given == 0.0 { 1.0 } else { given };
        total *= (stop - start) / given + 1.0;
        if total.is_nan() || total > VALUES {
            let text = "this sweep has more than ten million values";
            return Err(invalid(text, given, &at));
        }
        sweeps.push(Sweep { quantity, start, stop, step: given });
    }
    if sweeps.is_empty() {
        return Err(cursor.error("unexpected", "expected the name of a source or parameter"));
    }
    Ok(Analysis::Sweep(sweeps))
}

fn frequency(cursor: &mut Cursor, env: &Env) -> Parsed<Analysis> {
    let spread = match cursor.peek().map(|token| token.text.as_str()) {
        Some("dec") => Spread::Decade,
        Some("oct") => Spread::Octave,
        Some("lin") => Spread::Linear,
        _ => return Err(cursor.error("unexpected", "expected `dec`, `oct` or `lin`")),
    };
    cursor.next += 1;
    let (points, at) = next(cursor, env)?;
    if !(points.fract() == 0.0 && points >= 1.0) {
        return Err(invalid("the number of points must be whole and positive", points, &at));
    }
    let ((start, from), (stop, to)) = (next(cursor, env)?, next(cursor, env)?);
    let positive = if spread == Spread::Linear { start >= 0.0 } else { start > 0.0 };
    if !positive {
        return Err(invalid("the first frequency must be greater than zero", start, &from));
    }
    if stop < start {
        return Err(invalid("the last frequency is below the first", stop, &to));
    }
    let factors = match spread {
        Spread::Linear => 1.0,
        Spread::Decade => (stop / start).log10() + 1.0,
        Spread::Octave => (stop / start).log2() + 1.0,
    };
    if points * factors > VALUES {
        return Err(invalid("this is more than ten million frequencies", points, &at));
    }
    Ok(Analysis::Frequency { spread, points: whole(points), start, stop })
}

fn transient(cursor: &mut Cursor, env: &Env) -> Parsed<Analysis> {
    let (first, at) = next(cursor, env)?;
    let (mut step, mut end) = (first, first);
    if more(cursor) {
        end = next(cursor, env)?.0;
    } else if env.deck.dialect == Dialect::Ltspice {
        // The only number is the end.
        step = end / 50.0;
    } else {
        return Err(cursor.error("unexpected", "expected the end of the run"));
    }
    let start = if more(cursor) { next(cursor, env)?.0 } else { 0.0 };
    let max_step = if more(cursor) { Some(next(cursor, env)?.0) } else { None };
    if step == 0.0 && env.deck.dialect != Dialect::Ngspice {
        step = end / 50.0;
    }
    let given = cursor.accept_word("uic");
    if !(step > 0.0 && end > 0.0) {
        let text = "the step and the end of a run must be greater than zero";
        return Err(invalid(text, step.min(end), &at));
    }
    if !(0.0..end).contains(&start) {
        let text = "results must begin between zero and the end of the run";
        return Err(invalid(text, start, &at));
    }
    // Zero stands for the default.
    let max_step = max_step.filter(|step| *step != 0.0);
    if let Some(limit) = max_step.filter(|step| *step < 0.0) {
        return Err(invalid("the longest step must be greater than zero", limit, &at));
    }
    Ok(Analysis::Transient { step, stop: end, start, max_step, given })
}

/// Flags of `.options` that stand without a value.
const FLAGS: [&str; 16] = [
    "acct",
    "list",
    "nomod",
    "nopage",
    "node",
    "opts",
    "noacct",
    "noinit",
    "savecurrents",
    "keepopinfo",
    "trytocompact",
    "badmos3",
    "noopiter",
    "nostepsizelimit",
    "autostop",
    "seedinfo",
];

fn options(
    cursor: &mut Cursor,
    env: &Env,
    settings: &mut Settings,
    messages: &mut Vec<Diagnostic>,
) -> Parsed<()> {
    let at = cursor.statement.place(0);
    for own in assignments(cursor, env.deck.dialect, &FLAGS)? {
        let ignore = || {
            let text = format!("the option `{}` is not supported and is ignored", own.name);
            Diagnostic::warning("no-effect", text).at(&own.origin, "here")
        };
        let read = || env.number(&own.value);
        match own.name.as_str() {
            "temp" => {
                let value = read()?;
                check_temperature(value, &own.origin)?;
                settings.temperature = Some(value);
            }
            "tnom" => {
                let value = read()?;
                check_temperature(value, &own.origin)?;
                settings.nominal_temperature = Some(value);
            }
            "gmin" => {
                let value = read()?;
                if value < 0.0 {
                    return Err(invalid("`gmin` cannot be negative", value, &at));
                }
                settings.least_conductance = Some(value);
            }
            "reltol" => {
                let value = read()?;
                if !(value > 0.0 && value < 1.0) {
                    return Err(invalid("`reltol` must be between 0 and 1", value, &at));
                }
                settings.relative_tolerance = Some(value);
            }
            _ => messages.push(ignore()),
        }
    }
    Ok(())
}
