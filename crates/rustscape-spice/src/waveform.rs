//! The waveforms of independent sources.

use rustscape_ir::{Diagnostic, Origin};

use crate::Dialect;
use crate::deck::{Parsed, raw, value};
use crate::devices::Shape;
use crate::elements::{Mode, Reader, Setting};
use crate::expression::{Tree, formula};
use crate::token::{Cursor, Kind};

/// The kinds of waveforms.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Form {
    Pulse,
    Sine,
    Exponential,
    Frequency,
    Amplitude,
    Lines,
}

pub(crate) fn kind(name: &str) -> Option<Form> {
    Some(match name {
        "pulse" => Form::Pulse,
        "sin" | "sine" => Form::Sine,
        "exp" => Form::Exponential,
        "sffm" => Form::Frequency,
        "am" => Form::Amplitude,
        "pwl" => Form::Lines,
        _ => return None,
    })
}

/// A waveform as it is written.
#[derive(Debug)]
pub(crate) struct Wave {
    form: Form,
    values: Vec<Tree>,
    /// Options of `pwl`: from where it repeats, and a delay.
    repeat: Option<Tree>,
    delay: Option<Tree>,
}

/// More points than this in a statement are refused.
const POINTS: usize = 500_000;

impl Wave {
    /// Reads the values after the name.
    pub fn read(form: Form, cursor: &mut Cursor, dialect: Dialect) -> Parsed<Self> {
        let mut wave = Self { form, values: Vec::new(), repeat: None, delay: None };
        let brackets = cursor.accept(Kind::Open);
        loop {
            while cursor.accept(Kind::Comma) {}
            if brackets && cursor.accept(Kind::Close) {
                break;
            }
            let Some(token) = cursor.peek() else {
                if brackets {
                    return Err(cursor.error("unclosed-bracket", "expected `)`"));
                }
                break;
            };
            if cursor.at_assignment() {
                if form != Form::Lines || !matches!(token.text.as_str(), "r" | "td") {
                    return Err(cursor.error("unsupported", "this option is not supported"));
                }
                cursor.next += 2;
                let option = value(cursor, dialect)?;
                let place = if token.text == "r" { &mut wave.repeat } else { &mut wave.delay };
                *place = Some(option);
                continue;
            }
            if !brackets && matches!(token.text.as_str(), "ac" | "dc") {
                break;
            }
            if token.kind == Kind::Open {
                // Pairs of points in brackets.
                cursor.next += 1;
                while !cursor.accept(Kind::Close) {
                    wave.values.push(value(cursor, dialect)?);
                    while cursor.accept(Kind::Comma) {}
                }
                continue;
            }
            wave.values.push(value(cursor, dialect)?);
        }
        // `r` and `td` can also follow the brackets.
        while form == Form::Lines
            && cursor.at_assignment()
            && let Some(token) = cursor.peek().filter(|t| t.is("r") || t.is("td"))
        {
            cursor.next += 2;
            let option = Some(raw(cursor, dialect)?);
            if token.is("r") {
                wave.repeat = option;
            } else {
                wave.delay = option;
            }
        }
        let most = match form {
            Form::Pulse | Form::Frequency | Form::Amplitude => 8,
            Form::Sine | Form::Exponential => 6,
            Form::Lines => POINTS,
        };
        if wave.values.len() > most || wave.values.is_empty() {
            let text = format!("this waveform needs from 1 to {most} values");
            return Err(cursor.error("argument-count", text));
        }
        Ok(wave)
    }

    /// The shape of the source and the values of its parameters.
    pub fn shape(
        &self,
        reader: &mut Reader,
        unit: &'static str,
        at: &Origin,
    ) -> Parsed<(Shape, Vec<Setting>)> {
        let (step, end) = match reader.mode {
            Mode::Run { step, stop, .. } => (step, stop),
            Mode::Rest | Mode::Signals => (1.0, 1.0),
            // A pulse without an end lasts longer than any run.
            Mode::Part => (f64::NAN, 1e12),
        };
        if reader.mode == Mode::Part {
            self.whole(reader, at)?;
        }
        if self.form == Form::Lines {
            return Ok((self.lines(reader, at)?, Vec::new()));
        }
        let get = |k: usize| self.values.get(k).cloned().unwrap_or_else(|| Tree::number(0.0, at));
        // Zero stands for the default, as in ngspice.
        let or = |k: usize, default: f64| -> Parsed<Tree> {
            let default = Tree::number(default, at);
            match self.values.get(k) {
                None => Ok(default),
                Some(own) => formula("x == 0 ? d : x", &[("x", own), ("d", &default)], at),
            }
        };
        let frequency = |k: usize, periods: f64| or(k, periods / end);
        Ok(match self.form {
            Form::Pulse => {
                let mut last = false;
                if let Some(count) = self.values.get(7) {
                    last = reader.fixed(count)? > 0.0;
                }
                let width = self.values.get(5).cloned().unwrap_or_else(|| Tree::number(end, at));
                let mut sets = vec![
                    ("v1", get(0), unit),
                    ("v2", get(1), unit),
                    ("td", get(2), "s"),
                    ("tr", or(3, step)?, "s"),
                    ("tf", or(4, step)?, "s"),
                    ("pw", width, "s"),
                    ("per", or(6, end)?, "s"),
                ];
                if last {
                    sets.push(("np", get(7), "1"));
                }
                (Shape::Pulse { last }, sets)
            }
            Form::Sine => {
                let sets = vec![
                    ("vo", get(0), unit),
                    ("va", get(1), unit),
                    ("freq", frequency(2, 1.0)?, "Hz"),
                    ("td", get(3), "s"),
                    ("theta", get(4), "1/s"),
                    ("phase", get(5), "1"),
                ];
                (Shape::Sine, sets)
            }
            Form::Exponential => {
                let first = or(2, step)?;
                let after = formula("t + d", &[("t", &first), ("d", &Tree::number(step, at))], at)?;
                let second = match self.values.get(4) {
                    None => after,
                    Some(own) => formula("x == 0 ? d : x", &[("x", own), ("d", &after)], at)?,
                };
                let sets = vec![
                    ("v1", get(0), unit),
                    ("v2", get(1), unit),
                    ("td1", first, "s"),
                    ("tau1", or(3, step)?, "s"),
                    ("td2", second, "s"),
                    ("tau2", or(5, step)?, "s"),
                ];
                (Shape::Exponential, sets)
            }
            Form::Frequency => {
                let sets = vec![
                    ("vo", get(0), unit),
                    ("va", get(1), unit),
                    ("fc", frequency(2, 5.0)?, "Hz"),
                    ("depth", get(3), "1"),
                    ("fm", frequency(4, 500.0)?, "Hz"),
                    ("td", get(5), "s"),
                    ("phasem", get(6), "1"),
                    ("phasec", get(7), "1"),
                ];
                (Shape::Modulated, sets)
            }
            Form::Amplitude | Form::Lines => {
                let sets = vec![
                    ("vo", get(0), unit),
                    ("va", get(1), unit),
                    ("depth", get(2), unit),
                    ("fm", frequency(3, 5.0)?, "Hz"),
                    ("fc", frequency(4, 500.0)?, "Hz"),
                    ("td", get(5), "s"),
                    ("phasem", get(6), "1"),
                    ("phasec", get(7), "1"),
                ];
                (Shape::Amplitude, sets)
            }
        })
    }

    /// Refuses a waveform whose missing values depend on `.tran`, if there is none.
    fn whole(&self, reader: &mut Reader, at: &Origin) -> Parsed<()> {
        let needed: &[(usize, &str)] = match self.form {
            Form::Pulse => &[(3, "a rise time"), (4, "a fall time")],
            Form::Sine => &[(2, "a frequency")],
            Form::Exponential => &[
                (2, "a delay of the rise"),
                (3, "a time constant of the rise"),
                (4, "a delay of the fall"),
                (5, "a time constant of the fall"),
            ],
            Form::Frequency => &[(2, "a carrier frequency"), (4, "a signal frequency")],
            Form::Amplitude => &[(3, "a signal frequency"), (4, "a carrier frequency")],
            Form::Lines => &[],
        };
        for (k, what) in needed {
            let missing = match self.values.get(*k) {
                None => true,
                Some(own) => reader.is_zero(own)?,
            };
            if missing {
                let text = format!("this waveform needs {what}");
                return Err(Diagnostic::error("missing-value", text).at(at, "here").help(
                    "its default depends on `.tran`, which counts only for a whole circuit",
                ));
            }
        }
        Ok(())
    }

    fn lines(&self, reader: &mut Reader, at: &Origin) -> Parsed<Shape> {
        if self.values.len() % 2 == 1 {
            let error =
                Diagnostic::error("argument-count", "a point of this waveform has no value");
            return Err(error.at(at, "here"));
        }
        let (mut times, mut values): (Vec<f64>, Vec<f64>) = (Vec::new(), Vec::new());
        for [at, value] in self.values.as_chunks::<2>().0 {
            let (time, value) = (reader.fixed(at)?, reader.fixed(value)?);
            if let Some(before) = times.last().filter(|before| **before >= time) {
                let text = "the times of this waveform must rise";
                return Err(Diagnostic::error("invalid-table", text)
                    .at(at.origin(), format!("is {time}, after {before}"))
                    .help("write a jump as a short slope"));
            }
            times.push(time);
            values.push(value);
        }
        if let ([time], [value]) = (&times[..], &values[..]) {
            (times, values) = (vec![*time, time + 1.0], vec![*value; 2]);
        }
        let delay = self.delay.as_ref().map_or(Ok(0.0), |tree| reader.fixed(tree))?;
        let mut repeat = None;
        if let Some(tree) = &self.repeat {
            let from = reader.fixed(tree)?;
            let end = times.last().copied().unwrap_or(0.0);
            // A negative value means never.
            if from >= 0.0 {
                if from >= end {
                    let text = "a waveform must repeat from a time before its last point";
                    return Err(Diagnostic::error("invalid-value", text)
                        .at(tree.origin(), format!("is {from}, the last point is at {end}")));
                }
                repeat = Some(from);
            }
        }
        Ok(Shape::Lines { times, values, repeat, delay })
    }
}
