//! Values as text: what `$display` and its relatives write.

use rustscape_ir::{Fill, Format, Notation};

use crate::arithmetic::{decimal, from_real, to_real};
use crate::bits::{Bit, Bits};
use crate::program::Radix;

/// A value that code leaves.
#[derive(Debug, Clone, PartialEq)]
pub enum Value {
    /// A vector.
    Bits(Bits),
    /// A real number.
    Real(f64),
}

/// How `%t` writes a time, as `$timeformat` sets it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct TimeFormat {
    /// The unit as a power of ten in seconds.
    pub unit: i32,
    /// Digits after the point.
    pub digits: usize,
    /// The text behind the number.
    pub suffix: String,
    /// The least number of characters.
    pub width: usize,
}

/// An argument whose value is known.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Shown {
    Text(String),
    Empty,
    Value {
        value: Value,
        signed: bool,
        /// The strength of a net, for `%v`.
        strength: Option<String>,
        /// How many ticks the unit of the module has.
        unit: u64,
    },
}

/// What a line depends on besides its arguments.
pub(crate) struct Context<'c> {
    pub scope: &'c str,
    pub radix: Radix,
    pub time: &'c TimeFormat,
    /// The power of ten of a tick.
    pub tick: i32,
}

/// The most characters that a width in a format can ask for.
const WIDEST: usize = 1000;

/// A format in a text.
#[derive(Debug, PartialEq)]
struct Directive {
    letter: char,
    width: Option<usize>,
    precision: Option<usize>,
    left: bool,
    /// The width begins with a zero, so zeros fill it.
    zeros: bool,
}

/// How many digits the largest number of a width has. A power of two is no
/// power of ten, so the estimate is exact.
#[expect(clippy::cast_possible_truncation, clippy::cast_sign_loss, reason = "it is small")]
fn most_digits(width: u32) -> usize {
    (f64::from(width) * std::f64::consts::LOG10_2) as usize + 1
}

/// The characters of a number in decimal: digits, or a letter for unknown bits.
/// A capital letter says that only some of them are unknown.
fn decimal_text(bits: &Bits, signed: bool) -> String {
    if bits.is_known() {
        let (minus, digits) = decimal(bits, signed);
        return format!("{}{digits}", if minus { "-" } else { "" });
    }
    let all = |bit| (0..bits.width()).all(|index| bits.get(index) == bit);
    let any = |bit| (0..bits.width()).any(|index| bits.get(index) == bit);
    let letter = match () {
        () if all(Bit::X) => "x",
        () if all(Bit::Z) => "z",
        () if any(Bit::X) => "X",
        () => "Z",
    };
    letter.to_owned()
}

/// The digits of a number whose base is a power of two.
fn digits(bits: &Bits, size: u32) -> String {
    let count = bits.width().div_ceil(size);
    let digit = |index: u32| {
        let first = index * size;
        let part = bits.slice(i64::from(first), size.min(bits.width() - first));
        if let Some(number) = part.to_u64() {
            let number = u32::try_from(number).unwrap_or(0);
            return char::from_digit(number, 16).unwrap_or('?');
        }
        let all = |bit| (0..part.width()).all(|index| part.get(index) == bit);
        let any = |bit| (0..part.width()).any(|index| part.get(index) == bit);
        match () {
            () if all(Bit::X) => 'x',
            () if all(Bit::Z) => 'z',
            () if any(Bit::X) => 'X',
            () => 'Z',
        }
    };
    (0..count).rev().map(digit).collect()
}

fn pad(text: &str, width: usize, left: bool, zeros: bool) -> String {
    let missing = width.min(WIDEST).saturating_sub(text.chars().count());
    match (left, zeros) {
        (true, _) => format!("{text}{}", " ".repeat(missing)),
        (false, true) => format!("{}{text}", "0".repeat(missing)),
        (false, false) => format!("{}{text}", " ".repeat(missing)),
    }
}

/// A number in decimal. Zeros to fill it stand behind the sign.
fn pad_decimal(bits: &Bits, signed: bool, room: usize, left: bool, zeros: bool) -> String {
    let text = decimal_text(bits, signed);
    if !zeros || left || !bits.is_known() {
        return pad(&text, room, left, false);
    }
    let digits = text.trim_start_matches('-');
    let sign = &text[..text.len() - digits.len()];
    format!("{sign}{}", pad(digits, room.saturating_sub(sign.len()), false, true))
}

/// A number in a base. Without a width, it has room for the largest one; with
/// the width zero, it is as short as possible.
pub(crate) fn number(
    bits: &Bits,
    signed: bool,
    radix: Radix,
    width: Option<usize>,
    left: bool,
    zeros: bool,
) -> String {
    if radix == Radix::Decimal {
        let room = match (width, signed) {
            (Some(width), _) => width,
            (None, false) => most_digits(bits.width()),
            (None, true) => most_digits(bits.width() - 1) + 1,
        };
        return pad_decimal(bits, signed, room, left, zeros);
    }
    let size = match radix {
        Radix::Binary => 1,
        Radix::Octal => 3,
        _ => 4,
    };
    let text = digits(bits, size);
    let Some(width) = width else { return text };
    let short = text.trim_start_matches('0');
    // Other than a zero, an unknown digit means something at the front.
    pad(if short.is_empty() { "0" } else { short }, width, left, !left)
}

/// The characters of a vector with 8 bits each. Zeros at the front are no
/// characters.
pub(crate) fn text(bits: &Bits) -> String {
    let count = bits.width().div_ceil(8);
    let code = |index: u32| {
        let part = bits.slice(i64::from(index * 8), 8.min(bits.width() - index * 8));
        part.to_u64().and_then(|code| u8::try_from(code).ok()).unwrap_or(b'?')
    };
    let codes = (0..count).rev().map(code).skip_while(|code| *code == 0);
    codes.map(|code| if code == 0 { ' ' } else { char::from(code) }).collect()
}

fn real(value: f64, notation: Notation, directive: &Directive) -> String {
    let format = Format {
        notation,
        width: directive.width.unwrap_or(0).min(WIDEST),
        precision: directive.precision,
        fill: match (directive.left, directive.zeros) {
            (true, _) => Fill::After,
            (false, true) => Fill::Zeros,
            (false, false) => Fill::Before,
        },
        ..Format::default()
    };
    format.write(value)
}

/// A time in ticks, as `$timeformat` wants it.
fn time_text(value: &Value, unit: u64, directive: &Directive, context: &Context<'_>) -> String {
    let format = context.time;
    let width = directive.width.unwrap_or(format.width);
    if let Value::Bits(bits) = value
        && !bits.is_known()
    {
        return pad(&decimal_text(bits, false), width, directive.left, false);
    }
    // Decimal digits are moved exactly, not multiplied.
    let ticks = match value {
        Value::Bits(bits) => {
            let bits = bits.resize(bits.width() + 64, false);
            let factor = Bits::from_u64(bits.width(), unit);
            crate::arithmetic::Binary::Multiply.apply(&bits, &factor)
        }
        Value::Real(value) => {
            #[expect(clippy::cast_precision_loss, reason = "a unit is a power of ten")]
            let ticks = value * unit as f64;
            from_real(ticks, 128)
        }
    };
    let (minus, digits) = decimal(&ticks, matches!(value, Value::Real(_)));
    let digits = rounded(&digits, format.unit - context.tick, format.digits);
    let text = format!("{}{digits}{}", if minus { "-" } else { "" }, format.suffix);
    pad(&text, width, directive.left, false)
}

/// A whole number divided by a power of ten, with some digits after the point.
fn rounded(digits: &str, power: i32, after: usize) -> String {
    let after = after.min(WIDEST);
    let mut digits = digits.to_owned();
    let mut places = 0;
    match usize::try_from(power) {
        Ok(power) => places = power,
        Err(_) => digits += &"0".repeat(power.unsigned_abs() as usize),
    }
    if places > after {
        // Rounds half away from zero.
        let cut = places - after;
        digits = format!("{digits:0>width$}", width = cut + 1);
        let up = digits.as_bytes()[digits.len() - cut] >= b'5';
        digits.truncate(digits.len() - cut);
        if up {
            digits = increased(&digits);
        }
        places = after;
    }
    digits += &"0".repeat(after - places);
    if after == 0 {
        return digits;
    }
    let digits = format!("{digits:0>width$}", width = after + 1);
    let (whole, fraction) = digits.split_at(digits.len() - after);
    format!("{whole}.{fraction}")
}

/// The next number in decimal digits.
fn increased(digits: &str) -> String {
    let kept = digits.trim_end_matches('9');
    let zeros = "0".repeat(digits.len() - kept.len());
    let mut kept = kept.to_owned();
    match kept.pop().and_then(|last| last.to_digit(10)) {
        Some(last) => format!("{kept}{}{zeros}", last + 1),
        None => format!("1{zeros}"),
    }
}

/// Reads what follows a `%`.
fn directive(rest: &mut std::iter::Peekable<std::str::Chars<'_>>) -> Option<Directive> {
    let left = rest.next_if_eq(&'-').is_some();
    let zeros = rest.peek() == Some(&'0');
    let mut number = || {
        let mut digits = String::new();
        while let Some(digit) = rest.next_if(char::is_ascii_digit) {
            digits.push(digit);
        }
        (!digits.is_empty()).then(|| digits.parse().unwrap_or(WIDEST))
    };
    let width = number();
    let precision = if rest.next_if_eq(&'.').is_some() {
        let mut digits = String::new();
        while let Some(digit) = rest.next_if(char::is_ascii_digit) {
            digits.push(digit);
        }
        Some(digits.parse().unwrap_or(0).min(WIDEST))
    } else {
        None
    };
    let letter = rest.next()?.to_ascii_lowercase();
    Some(Directive { letter, width, precision, left, zeros })
}

/// The letters that take an argument.
pub(crate) const FORMATS: &str = "bodhxcstvefg";

/// Checks the formats of a text before the run: how many arguments they take.
///
/// # Errors
///
/// Gives the letter of the first format that is not known, or a `%`
/// if the text ends after one.
pub fn formats(text: &str) -> Result<usize, char> {
    formats_with(text, "")
}

/// Like [`formats`], with more letters that take an argument. Verilog-AMS adds
/// `r`: a real number with a letter for its size, such as `4.7n`.
///
/// # Errors
///
/// Like [`formats`].
pub fn formats_with(text: &str, more: &str) -> Result<usize, char> {
    let mut rest = text.chars().peekable();
    let mut count = 0;
    while let Some(c) = rest.next() {
        if c != '%' {
            continue;
        }
        match directive(&mut rest) {
            Some(Directive { letter: '%' | 'm', .. }) => {}
            Some(Directive { letter, .. }) if FORMATS.contains(letter) || more.contains(letter) => {
                count += 1;
            }
            found => return Err(found.map_or('%', |found| found.letter)),
        }
    }
    Ok(count)
}

fn formatted(shown: &Shown, directive: &Directive, context: &Context<'_>) -> String {
    let Shown::Value { value, signed, strength, unit } = shown else {
        let own = match shown {
            Shown::Text(own) => own.as_str(),
            _ => "",
        };
        if directive.letter == 's' {
            return pad(own, directive.width.unwrap_or(0), directive.left, false);
        }
        let value = Value::Bits(Bits::from_text(own));
        let shown = Shown::Value { value, signed: false, strength: None, unit: 1 };
        return formatted(&shown, directive, context);
    };
    let radix = match directive.letter {
        'b' => Radix::Binary,
        'o' => Radix::Octal,
        'h' | 'x' => Radix::Hexadecimal,
        _ => Radix::Decimal,
    };
    let notation = match directive.letter {
        'e' => Notation::Exponent,
        'f' => Notation::Fixed,
        'r' => Notation::Scaled,
        _ => Notation::General,
    };
    match (directive.letter, value) {
        ('t', _) => time_text(value, *unit, directive, context),
        ('e'..='g' | 'r', Value::Real(value)) => real(*value, notation, directive),
        ('e'..='g' | 'r', Value::Bits(bits)) => real(to_real(bits, *signed), notation, directive),
        ('v', _) => strength.clone().unwrap_or_else(|| "?".to_owned()),
        ('c', Value::Bits(bits)) => {
            let code = bits.resize(8, false).to_u64().and_then(|code| u8::try_from(code).ok());
            code.map_or('?', char::from).to_string()
        }
        ('s', Value::Bits(bits)) => {
            // Each character has its place unless the width is given.
            let width = directive.width.unwrap_or(bits.width().div_ceil(8) as usize);
            pad(&text(bits), width, directive.left, false)
        }
        ('d', Value::Real(value)) => {
            let bits = from_real(*value, 1100);
            let room = directive.width.unwrap_or(0);
            pad_decimal(&bits, true, room, directive.left, directive.zeros)
        }
        (_, Value::Real(value)) => real(*value, Notation::General, directive),
        (_, Value::Bits(bits)) => {
            number(bits, *signed, radix, directive.width, directive.left, directive.zeros)
        }
    }
}

/// Writes the arguments one after the other. A text can have formats for the
/// arguments behind it.
pub(crate) fn compose(arguments: &[Shown], context: &Context<'_>) -> String {
    let mut result = String::new();
    let mut arguments = arguments.iter();
    while let Some(argument) = arguments.next() {
        match argument {
            Shown::Empty => result.push(' '),
            Shown::Value { value: Value::Real(value), .. } => {
                result += &Format::default().write(*value);
            }
            Shown::Value { value: Value::Bits(bits), signed, .. } => {
                result += &number(bits, *signed, context.radix, None, false, false);
            }
            Shown::Text(own) => {
                let mut rest = own.chars().peekable();
                while let Some(c) = rest.next() {
                    if c != '%' {
                        result.push(c);
                        continue;
                    }
                    match directive(&mut rest) {
                        None | Some(Directive { letter: '%', .. }) => result.push('%'),
                        Some(Directive { letter: 'm', .. }) => result += context.scope,
                        Some(directive) => {
                            if let Some(shown) = arguments.next() {
                                result += &formatted(shown, &directive, context);
                            }
                        }
                    }
                }
            }
        }
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    fn value(bits: &str, signed: bool) -> Shown {
        let value = Value::Bits(Bits::from_letters(bits).unwrap());
        Shown::Value { value, signed, strength: None, unit: 1000 }
    }

    fn line(format: &str, shown: Shown) -> String {
        let time = TimeFormat { unit: -9, digits: 2, suffix: " ns".into(), width: 10 };
        let context = Context { scope: "top.u", radix: Radix::Decimal, time: &time, tick: -12 };
        compose(&[Shown::Text(format.into()), shown], &context)
    }

    #[test]
    fn writes_numbers_with_room_for_the_largest() {
        for (format, bits, signed, expected) in [
            ("%d", "00000101", false, "  5"),
            ("%d", "11111111", true, "  -1"),
            ("%0d", "11111111", true, "-1"),
            ("%5d|", "101", false, "    5|"),
            ("%-5d|", "101", false, "5    |"),
            ("%05d|", "101", false, "00005|"),
            ("%05d|", "11111101", true, "-0003|"),
            ("%05d|", "1x", false, "    X|"),
            ("%08.3f|", "11111101", true, "-003.000|"),
            ("%h", "000011111", false, "01f"),
            ("%0h", "000011111", false, "1f"),
            ("%4h", "000011111", false, "001f"),
            ("%0b", "0000", false, "0"),
            ("%b", "01xz", false, "01xz"),
            ("%o", "01xz", false, "0X"),
            ("%h", "zzzzxxxxz000", false, "zxZ"),
            ("%d", "xxxx", false, " x"),
            ("%d", "zzzz", false, " z"),
            ("%0d", "1xz0", false, "X"),
            ("%0d", "1z00", false, "Z"),
            ("%c%%", "01000001", false, "A%"),
            ("%s|", "000000000100000101000010", false, " AB|"),
            ("%0s|", "000000000100000101000010", false, "AB|"),
            ("%m %e", "10", false, "top.u 2.000000e+00"),
        ] {
            assert_eq!(line(format, value(bits, signed)), expected, "{format} {bits}");
        }
        let unformatted = line("a", value("1", false));
        assert_eq!(unformatted, "a1");
    }

    #[test]
    fn writes_times_without_rounding_errors() {
        // The unit of the module is a nanosecond, a tick is a picosecond.
        assert_eq!(line("%t", value("1010", false)), "  10.00 ns");
        assert_eq!(line("%0t", value("1010", false)), "10.00 ns");
        let real = |value| Shown::Value {
            value: Value::Real(value),
            signed: true,
            strength: None,
            unit: 1000,
        };
        assert_eq!(line("%0t", real(1.235)), "1.24 ns");
        assert_eq!(line("%0t", real(0.004)), "0.00 ns");
        assert_eq!(line("%0t", real(9.996)), "10.00 ns");
        assert_eq!(rounded("12", -2, 1), "1200.0");
        assert_eq!(rounded("1234", 2, 3), "12.340");
        assert_eq!(rounded("99", 2, 0), "1");
    }

    #[test]
    fn counts_formats() {
        assert_eq!(formats("a %d %0h %% %m %-5.3f"), Ok(3));
        assert_eq!(formats("%q"), Err('q'));
        assert_eq!(formats("%r"), Err('r'));
        assert_eq!(formats_with("%r %d", "r"), Ok(2));
        assert_eq!(formats("100%"), Err('%'));
    }

    #[test]
    fn knows_the_most_digits() {
        for width in 1..=127 {
            let largest = (1_u128 << width) - 1;
            assert_eq!(most_digits(width), largest.to_string().len(), "{width}");
        }
    }
}
