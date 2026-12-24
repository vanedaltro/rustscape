//! Messages that a model writes while it runs.

use serde::{Deserialize, Serialize};

use crate::builder::{Built, ComponentBuilder};
use crate::diagnostic::{Diagnostic, Origin};
use crate::expr::Expr;
use crate::graph::ExprId;
use crate::model::Stop;

/// Something that a model writes at an event.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Message<E = ExprId> {
    /// The message appears only if this holds just before the event.
    pub when: E,
    /// How serious it is.
    pub level: Level,
    /// What it says.
    pub parts: Vec<Part<E>>,
    /// Whether it appears only if it says something else than the last time.
    pub changes_only: bool,
    /// Whether the simulation stops after it.
    pub stop: Option<Stop>,
    /// Where it was written.
    pub origin: Origin,
}

/// How serious a message is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Level {
    /// Ordinary output, exactly as it is. It ends in a line break only if its
    /// last part has one.
    Output,
    /// Information about the run.
    Info,
    /// A warning.
    Warning,
    /// An error, after which the simulation goes on.
    Error,
    /// An error that ends the simulation.
    Fatal,
}

/// A part of a message.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum Part<E = ExprId> {
    /// The same text every time.
    Text(String),
    /// A number.
    Number(E, Format),
    /// The text at the position that a value gives, counted from zero.
    Choice(E, Vec<String>),
    /// The path of something in the component: its name within the component,
    /// after the name of the component itself if that is the whole model, or
    /// after its path if it is a part of another one. In a
    /// [`Model`](crate::Model), it is a [`Part::Text`].
    Path {
        /// The name of the component.
        whole: String,
        /// The name within it; empty for the component itself.
        inside: String,
    },
}

/// How a number is written.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct Format {
    /// The notation.
    pub notation: Notation,
    /// The least number of characters.
    pub width: usize,
    /// Digits after the point or, for [`Notation::General`], all digits.
    pub precision: Option<usize>,
    /// What fills up the width.
    pub fill: Fill,
    /// Whether positive numbers have a sign, too.
    pub sign: bool,
    /// Whether letters are capitals.
    pub capitals: bool,
}

/// What fills up the width of a number.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum Fill {
    /// Spaces to the left.
    #[default]
    Before,
    /// Spaces to the right.
    After,
    /// Zeros between the sign and the digits.
    Zeros,
}

/// The notation of a number.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum Notation {
    /// The shorter of `Exponent` and `Fixed` without zeros at the end.
    #[default]
    General,
    /// With an exponent, as in `1.500000e+03`.
    Exponent,
    /// Without an exponent, as in `1500.000000`.
    Fixed,
    /// With a letter for a power of 1000, as in `1.500000K`.
    Scaled,
    /// The nearest whole number.
    Whole,
    /// The nearest whole number of 32 bits with 16 as its base.
    Hexadecimal,
    /// The nearest whole number of 32 bits with 8 as its base.
    Octal,
    /// The nearest whole number of 32 bits with 2 as its base.
    Binary,
    /// The character with this code.
    Character,
}

/// The most characters that a format may ask for.
const WIDEST: usize = 512;

impl Format {
    /// Writes a number.
    #[must_use]
    pub fn write(&self, value: f64) -> String {
        let precision = self.precision.unwrap_or(6).min(WIDEST);
        let size = value.abs();
        let digits = match self.notation {
            _ if value.is_nan() => return self.fill("", "nan"),
            Notation::Character => {
                let code = char::from_u32(bits(value) & 0xff).unwrap_or(' ');
                return self.fill("", &code.to_string());
            }
            Notation::Hexadecimal => return self.fill("", &format!("{:x}", bits(value))),
            Notation::Octal => return self.fill("", &format!("{:o}", bits(value))),
            Notation::Binary => return self.fill("", &format!("{:b}", bits(value))),
            _ if size.is_infinite() => "inf".to_owned(),
            Notation::Whole => format!("{:.0}", size.round()),
            Notation::Fixed => format!("{size:.precision$}"),
            Notation::Exponent => exponent(size, precision),
            Notation::General => general(size, precision.max(1)),
            Notation::Scaled => scaled(size, precision),
        };
        // Zero has no sign once it is rounded.
        let negative = value < 0.0 && digits.bytes().any(|b| matches!(b, b'1'..=b'9' | b'i'));
        self.fill(
            if negative {
                "-"
            } else if self.sign {
                "+"
            } else {
                ""
            },
            &digits,
        )
    }

    /// Fills up a text to the width.
    #[must_use]
    pub fn pad(&self, text: &str) -> String {
        let fill = if self.fill == Fill::Zeros { Fill::Before } else { self.fill };
        Self { fill, capitals: false, ..*self }.fill("", text)
    }

    fn fill(&self, sign: &str, digits: &str) -> String {
        let digits = if self.capitals && self.notation != Notation::Scaled {
            digits.to_uppercase()
        } else {
            digits.to_owned()
        };
        let missing = self.width.min(WIDEST).saturating_sub(sign.len() + digits.chars().count());
        if self.fill == Fill::After {
            format!("{sign}{digits}{}", " ".repeat(missing))
        } else if self.fill == Fill::Zeros && digits.starts_with(|c: char| c.is_ascii_hexdigit()) {
            format!("{sign}{}{digits}", "0".repeat(missing))
        } else {
            format!("{}{sign}{digits}", " ".repeat(missing))
        }
    }
}

/// The 32 bits of the nearest whole number.
fn bits(value: f64) -> u32 {
    let turn = 2.0_f64.powi(32);
    let whole = value.round().rem_euclid(turn);
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    // The remainder is between zero and 2^32.
    if whole.is_finite() { whole as u32 } else { 0 }
}

/// A positive number with an exponent of at least two digits.
fn exponent(size: f64, precision: usize) -> String {
    let text = format!("{size:.precision$e}");
    let (digits, power) = text.split_once('e').unwrap_or((&text, "0"));
    let (sign, power) = power.strip_prefix('-').map_or(('+', power), |power| ('-', power));
    format!("{digits}e{sign}{power:0>2}")
}

fn without_zeros(digits: &str) -> &str {
    if digits.contains('.') { digits.trim_end_matches('0').trim_end_matches('.') } else { digits }
}

fn general(size: f64, digits: usize) -> String {
    let long = exponent(size, digits - 1);
    let (number, power) = long.split_once('e').unwrap_or((&long, "0"));
    let power: i32 = power.parse().unwrap_or(0);
    match usize::try_from(i32::try_from(digits).unwrap_or(i32::MAX) - 1 - power) {
        Ok(decimals) if power >= -4 => without_zeros(&format!("{size:.decimals$}")).to_owned(),
        _ => format!("{}e{}", without_zeros(number), &long[number.len() + 1..]),
    }
}

/// A positive number with the letter of the language for its power of 1000.
fn scaled(size: f64, precision: usize) -> String {
    const LETTERS: [(f64, &str); 10] = [
        (1e12, "T"),
        (1e9, "G"),
        (1e6, "M"),
        (1e3, "K"),
        (1.0, ""),
        (1e-3, "m"),
        (1e-6, "u"),
        (1e-9, "n"),
        (1e-12, "p"),
        (1e-15, "f"),
    ];
    let fits = |scale: f64| {
        let digits: f64 = format!("{:.precision$}", size / scale).parse().unwrap_or(0.0);
        digits >= 1.0
    };
    let found = LETTERS.into_iter().find(|(scale, _)| fits(*scale));
    let smallest = if size == 0.0 { (1.0, "") } else { (1e-18, "a") };
    let (scale, letter) = found.unwrap_or(smallest);
    format!("{:.precision$}{letter}", size / scale)
}

/// Two names with a point between them, unless one is empty.
fn joined(outer: &str, inner: &str) -> String {
    let point = if outer.is_empty() || inner.is_empty() { "" } else { "." };
    format!("{outer}{point}{inner}")
}

impl<E> Message<E> {
    /// The same message in a component with this path, which is empty for the
    /// whole model.
    pub(crate) fn placed(mut self, path: &str) -> Self {
        for part in &mut self.parts {
            if let Part::Path { whole, inside } = part {
                let outer = if path.is_empty() { whole } else { path };
                *part = Part::Text(joined(outer, inside));
            }
        }
        self
    }

    /// Every expression, in order.
    pub fn operands(&self) -> Vec<&E> {
        let parts = self.parts.iter().filter_map(|part| match part {
            Part::Text(_) | Part::Path { .. } => None,
            Part::Number(value, _) | Part::Choice(value, _) => Some(value),
        });
        std::iter::once(&self.when).chain(parts).collect()
    }

    /// Replaces every expression, in the order of [`Message::operands`].
    ///
    /// # Errors
    ///
    /// Fails with the first error of `map`.
    pub fn try_map<T, F>(&self, mut map: impl FnMut(&E) -> Result<T, F>) -> Result<Message<T>, F> {
        let when = map(&self.when)?;
        let part = |part: &Part<E>| {
            Ok(match part {
                Part::Text(text) => Part::Text(text.clone()),
                Part::Path { whole, inside } => {
                    Part::Path { whole: whole.clone(), inside: inside.clone() }
                }
                Part::Number(value, format) => Part::Number(map(value)?, *format),
                Part::Choice(value, texts) => Part::Choice(map(value)?, texts.clone()),
            })
        };
        let parts = self.parts.iter().map(part).collect::<Result<_, F>>()?;
        let Self { level, changes_only, stop, .. } = *self;
        Ok(Message { when, level, parts, changes_only, stop, origin: self.origin.clone() })
    }

    /// What it says, given the values of all operands but the first.
    #[must_use]
    pub fn text(&self, values: &[f64]) -> String {
        let mut values = values.iter().copied();
        let mut text = String::new();
        for part in &self.parts {
            match part {
                Part::Text(own) => text.push_str(own),
                Part::Path { whole, inside } => text += &joined(whole, inside),
                Part::Number(_, format) => {
                    text.push_str(&format.write(values.next().unwrap_or(f64::NAN)));
                }
                Part::Choice(_, texts) => {
                    let index = values.next().unwrap_or(f64::NAN).round();
                    let own = (0..).map(f64::from).zip(texts).find(|(k, _)| *k == index);
                    text.push_str(own.map_or("", |(_, text)| text));
                }
            }
        }
        text
    }
}

impl ComponentBuilder<'_> {
    /// Lets a case of the clause or sequence that was added last write a
    /// message. `case` counts from zero. The values in it are those just
    /// before the assignments of this case.
    ///
    /// # Errors
    ///
    /// Fails if there is no such case, or an expression is none of the kind
    /// that is needed.
    #[track_caller]
    pub fn say(&mut self, case: usize, message: &Message<Expr>) -> Built<()> {
        let origin = self.here();
        let mut first = true;
        let message = message.try_map(|expr| {
            if std::mem::take(&mut first) {
                let term = self.component.lower(self.library, expr)?;
                self.component.condition(&term)?;
                return Ok(term.id);
            }
            let term = self.component.lower(self.library, expr)?;
            self.scalar(&term)?;
            if term.boolean {
                let text = "expected a number, found a condition";
                return Err(
                    Diagnostic::error("type-mismatch", text).at(&term.origin, "is true or false")
                );
            }
            Ok::<_, Diagnostic>(term.id)
        })?;
        let event = self.component.events.get_mut(self.latest + case);
        let event = event.ok_or_else(|| {
            Diagnostic::error("not-an-event", "there is no such case to write a message")
                .at(&origin, "here")
        })?;
        event.messages.push(message);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn format(notation: Notation) -> Format {
        Format { notation, ..Format::default() }
    }

    /// The expected texts are those of `printf` in C.
    #[test]
    fn writes_numbers_like_c() {
        let write =
            |notation, precision, value| Format { precision, ..format(notation) }.write(value);
        for (value, general, exponent, fixed) in [
            (0.0, "0", "0.000000e+00", "0.000000"),
            (1500.0, "1500", "1.500000e+03", "1500.000000"),
            (-0.000_012_5, "-1.25e-05", "-1.250000e-05", "-0.000013"),
            (1e6, "1e+06", "1.000000e+06", "1000000.000000"),
            (999_999.5, "1e+06", "9.999995e+05", "999999.500000"),
            (0.0001, "0.0001", "1.000000e-04", "0.000100"),
            (1e100, "1e+100", "1.000000e+100", &format!("{:.6}", 1e100)),
        ] {
            assert_eq!(write(Notation::General, None, value), general);
            assert_eq!(write(Notation::Exponent, None, value), exponent);
            assert_eq!(write(Notation::Fixed, None, value), fixed);
        }
        assert_eq!(write(Notation::General, Some(3), 2.348_1), "2.35");
        assert_eq!(write(Notation::Fixed, Some(0), 2.0), "2");
        assert_eq!(write(Notation::General, Some(0), 25.0), "2e+01");
        assert_eq!(write(Notation::Fixed, None, f64::NEG_INFINITY), "-inf");
        assert_eq!(write(Notation::Fixed, None, f64::NAN), "nan");
    }

    #[test]
    fn writes_whole_numbers() {
        assert_eq!(format(Notation::Whole).write(-3.0), "-3");
        assert_eq!(format(Notation::Hexadecimal).write(-1.0), "ffffffff");
        assert_eq!(format(Notation::Octal).write(8.0), "10");
        assert_eq!(format(Notation::Binary).write(5.0), "101");
        assert_eq!(format(Notation::Character).write(65.0), "A");
        assert_eq!(Format { capitals: true, ..format(Notation::Hexadecimal) }.write(255.0), "FF");
    }

    #[test]
    fn scales_by_thousands() {
        let short = Format { precision: Some(1), ..format(Notation::Scaled) };
        for (value, text) in [
            (0.0, "0.0"),
            (1500.0, "1.5K"),
            (-2e-6, "-2.0u"),
            (999.96, "1.0K"),
            (3e13, "30.0T"),
            (4e-18, "4.0a"),
        ] {
            assert_eq!(short.write(value), text);
        }
    }

    #[test]
    fn fills_up_the_width() {
        let wide = Format { width: 6, ..format(Notation::Whole) };
        assert_eq!(wide.write(-42.0), "   -42");
        assert_eq!(Format { fill: Fill::After, ..wide }.write(-42.0), "-42   ");
        assert_eq!(Format { fill: Fill::Zeros, ..wide }.write(-42.0), "-00042");
        assert_eq!(Format { sign: true, ..wide }.write(42.0), "   +42");
        assert_eq!(wide.pad("ab"), "    ab");
        assert_eq!(Format { width: usize::MAX, ..wide }.write(1.0).len(), WIDEST);
    }
}
