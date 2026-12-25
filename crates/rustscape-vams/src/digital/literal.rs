//! Numbers with four states.

use rustscape_digital::{Bit, Bits, MAX_WIDTH, Value, from_decimal};
use rustscape_ir::Diagnostic;

use super::{Constant, Type};
use crate::literal::{number, string};
use crate::report::shorten;
use crate::syntax::Node;
use crate::token::TokenKind;

/// The bits of numbers without a size.
pub(super) const WHOLE: u32 = 32;

/// A number as it is written.
#[derive(Debug, Clone, PartialEq)]
pub(super) struct Literal {
    pub value: Value,
    pub signed: bool,
    /// The number of bits stands before it.
    pub sized: bool,
    /// What fills more bits: only a leading `x` or `z` of a number without a
    /// size does that beyond 32 bits.
    pub fill: Option<Bit>,
}

impl Literal {
    pub fn kind(&self) -> Type {
        match &self.value {
            Value::Real(_) => Type::Real,
            Value::Bits(bits) => Type::Bits { width: bits.width(), signed: self.signed },
        }
    }

    /// The value with at least so many bits.
    pub fn with_width(&self, width: u32) -> Value {
        match (&self.value, self.fill) {
            (Value::Bits(bits), Some(fill)) if width > bits.width() => {
                let mut result = Bits::filled(width, fill);
                result.splice(0, bits);
                Value::Bits(result)
            }
            (value, _) => value.clone(),
        }
    }
}

/// The mistakes in numbers.
type Mistake = (&'static str, String);

fn wrong(message: impl Into<String>) -> Mistake {
    ("invalid-number", message.into())
}

/// The digits of a number whose base is a power of two, or a single `x` or `z`.
fn powers(digits: &str, size: u32) -> Result<Bits, Mistake> {
    let digits: Vec<char> = digits.chars().filter(|c| *c != '_').collect();
    let width = u32::try_from(digits.len()).ok().and_then(|count| count.checked_mul(size));
    let Some(width) = width.filter(|width| (1..=MAX_WIDTH).contains(width)) else {
        return Err((
            "too-large",
            format!("the number has no digits or more than {MAX_WIDTH} bits"),
        ));
    };
    let mut result = Bits::zero(width);
    for (index, digit) in (0..).zip(digits.iter().rev()) {
        let part = if let Some(bit @ (Bit::X | Bit::Z)) = Bit::from_letter(*digit) {
            Bits::filled(size, bit)
        } else {
            let value = digit.to_digit(1 << size);
            let value =
                value.ok_or_else(|| wrong(format!("the digit `{digit}` does not fit the base")))?;
            Bits::from_u64(size, u64::from(value))
        };
        result.splice(i64::from(index * size), &part);
    }
    Ok(result)
}

/// A decimal number with no more bits than it needs.
fn decimal(digits: &str) -> Result<Bits, Mistake> {
    let digits = digits.replace('_', "");
    if digits.is_empty() || !digits.bytes().all(|digit| digit.is_ascii_digit()) {
        return Err(wrong("a digit does not fit the base"));
    }
    from_decimal(&digits)
        .ok_or_else(|| ("too-large", format!("the number has more than {MAX_WIDTH} bits")))
}

/// Reads the size, the base and the digits, of which any but the digits can
/// be missing.
pub(super) fn read(
    size: Option<&str>,
    base: Option<&str>,
    digits: &str,
) -> Result<Literal, Mistake> {
    let Some(base) = base else {
        let bits = decimal(digits)?;
        // A number without a sign in front is not negative, so it needs one
        // more bit if it has all 32.
        let used = (0..bits.width()).rev().find(|bit| bits.get(*bit) == Bit::One);
        let width = used.map_or(1, |bit| bit + 2).clamp(WHOLE, MAX_WIDTH);
        let value = Value::Bits(bits.resize(width, false));
        return Ok(Literal { value, signed: true, sized: false, fill: None });
    };
    let letters = base.trim_start_matches('\'').trim_start().to_ascii_lowercase();
    let signed = letters.starts_with('s');
    let own = match letters.chars().last() {
        Some('b') => powers(digits, 1)?,
        Some('o') => powers(digits, 3)?,
        Some('h') => powers(digits, 4)?,
        _ => match digits.trim_end_matches('_') {
            "x" | "X" => Bits::single(Bit::X),
            "z" | "Z" | "?" => Bits::single(Bit::Z),
            digits => decimal(digits)?,
        },
    };
    let highest = own.get(own.width() - 1);
    let fill = matches!(highest, Bit::X | Bit::Z).then_some(highest);
    let width = if let Some(size) = size {
        let width = size.replace('_', "").parse::<u32>().ok();
        width.filter(|width| (1..=MAX_WIDTH).contains(width)).ok_or_else(|| {
            wrong(format!("the size of a number is between 1 and {MAX_WIDTH} bits"))
        })?
    } else {
        // More than 32 bits only if the digits need them.
        let zero = Bit::Zero;
        let used = (0..own.width()).rev().find(|bit| own.get(*bit) != zero);
        used.map_or(1, |bit| bit + 1).max(WHOLE)
    };
    let mut value = Bits::filled(width, fill.unwrap_or(Bit::Zero));
    let kept = own.width().min(width);
    value.splice(0, &own.slice(0, kept));
    let sized = size.is_some();
    Ok(Literal { value: Value::Bits(value), signed, sized, fill: fill.filter(|_| !sized) })
}

/// Whether a number ends with a scale letter, as only Verilog-AMS has them.
pub(super) fn is_scaled(node: Node<'_>) -> bool {
    let first = node.leaves().next().filter(|first| first.kind() == TokenKind::Real);
    first.is_some_and(|first| !first.raw().ends_with(|c: char| c.is_ascii_digit()))
}

/// Reads a node of the syntax tree.
pub(super) fn literal(node: Node<'_>) -> Result<Literal, Mistake> {
    let leaves: Vec<_> = node.leaves().collect();
    let first = leaves.first().ok_or_else(|| wrong("expected a number"))?;
    if first.kind() == TokenKind::Real {
        let text = first.raw();
        let value = number(text).filter(|value| value.is_finite());
        let value = value.ok_or_else(|| wrong("the number is too large"))?;
        return Ok(Literal { value: Value::Real(value), signed: true, sized: false, fill: None });
    }
    match &leaves[..] {
        [digits] => read(None, None, digits.raw()),
        [base, digits] if base.kind() == TokenKind::Base => {
            read(None, Some(base.raw()), digits.raw())
        }
        [size, base, digits] => read(Some(size.raw()), Some(base.raw()), digits.raw()),
        _ => Err(wrong("expected a number")),
    }
}

/// The bits of a number that has a base and a size, or an unknown digit.
pub(crate) fn sized_number(node: Node<'_>) -> Option<Bits> {
    let own = literal(node).ok()?;
    match own.value {
        Value::Bits(bits) if own.sized || !bits.is_known() => Some(bits),
        _ => None,
    }
}

/// The value of a text in quotes. An empty one is a zero byte.
pub(super) fn text(raw: &str) -> Bits {
    Bits::from_text(&string(raw))
}

/// Reads the new value of a parameter from outside of the program.
pub(super) fn given(name: &str, value: &str) -> Result<Constant, Diagnostic> {
    let trimmed = value.trim();
    if trimmed.len() >= 2 && trimmed.starts_with('"') && trimmed.ends_with('"') {
        return Ok(Constant { value: Value::Bits(text(trimmed)), signed: false });
    }
    let (minus, digits) = match trimmed.strip_prefix('-') {
        Some(rest) => (true, rest.trim_start()),
        None => (false, trimmed),
    };
    let read = match digits.split_once('\'') {
        Some((size, rest)) => {
            let signs = rest.chars().take_while(|c| "sSbBoOdDhH".contains(*c)).count();
            // `d` is a base and also a digit after `h`.
            let signs = signs.min(1 + usize::from(rest.starts_with(['s', 'S'])));
            let (base, digits) = rest.split_at(signs);
            let size = size.trim();
            let known = !base.is_empty() && !base.eq_ignore_ascii_case("s");
            known.then(|| read((!size.is_empty()).then_some(size), Some(base), digits.trim()).ok())
        }
        None if digits.starts_with(|c: char| c.is_ascii_digit() || c == '.') => {
            if digits.bytes().all(|digit| digit.is_ascii_digit() || digit == b'_') {
                Some(read(None, None, digits).ok())
            } else {
                let real = number(digits).filter(|value| value.is_finite());
                Some(real.map(|value| Literal {
                    value: Value::Real(value),
                    signed: true,
                    sized: false,
                    fill: None,
                }))
            }
        }
        None => None,
    };
    let Some(literal) = read.flatten() else {
        let message = format!("`{}` is no value for the parameter `{name}`", shorten(value));
        return Err(Diagnostic::error("invalid-value", message)
            .help("write a number such as 8, 2.5 or 16'hff, or a text in double quotes"));
    };
    let value = match literal.value {
        Value::Real(value) if minus => Value::Real(-value),
        Value::Bits(bits) if minus => Value::Bits(rustscape_digital::Unary::Negate.apply(&bits)),
        value => value,
    };
    Ok(Constant { value, signed: literal.signed })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn letters(size: Option<&str>, base: &str, digits: &str) -> String {
        match read(size, Some(base), digits).unwrap().value {
            Value::Bits(bits) => bits.to_letters(),
            Value::Real(_) => unreachable!(),
        }
    }

    #[test]
    fn extends_and_cuts_numbers() {
        assert_eq!(letters(Some("4"), "'b", "1001"), "1001");
        assert_eq!(letters(Some("5"), "'D", "3"), "00011");
        assert_eq!(letters(Some("3"), "'b", "01x"), "01x");
        assert_eq!(letters(Some("12"), "'h", "x"), "x".repeat(12));
        assert_eq!(letters(Some("8"), "'h", "z3"), "zzzz0011");
        assert_eq!(letters(Some("10"), "'h", "z3"), "zzzzzz0011");
        assert_eq!(letters(Some("6"), "'o", "?1"), "zzz001");
        assert_eq!(letters(Some("4"), "'hF", "0"), "0000");
        assert_eq!(letters(Some("2"), "'h", "f_f"), "11");
        assert_eq!(letters(None, "'h", "837FF"), format!("{:032b}", 0x837ff));
        assert_eq!(letters(None, "'h", "1_0000_0000").len(), 33);
    }

    #[test]
    fn numbers_without_a_base_have_a_sign() {
        let one = read(None, None, "4_294_967_295").unwrap();
        assert!(one.signed && !one.sized);
        assert_eq!(one.kind(), Type::Bits { width: 33, signed: true });
        assert_eq!(read(None, None, "7").unwrap().kind().width(), 32);
        assert!(read(Some("4"), Some("'sb"), "1").unwrap().signed);
        assert!(read(Some("0"), Some("'b"), "1").is_err());
        assert!(read(Some("4"), Some("'b"), "2").is_err());
        assert!(read(None, Some("'d"), "1x").is_err());
    }

    #[test]
    fn an_unknown_number_without_a_size_fills_everything() {
        let own = read(None, Some("'b"), "z").unwrap();
        assert_eq!(own.with_width(40), Value::Bits(Bits::filled(40, Bit::Z)));
        let sized = read(Some("4"), Some("'b"), "z").unwrap();
        assert_eq!(sized.with_width(8), sized.value);
    }

    #[test]
    fn reads_values_from_outside() {
        let bits = |text| match given("p", text).unwrap().value {
            Value::Bits(bits) => bits.to_i64().unwrap(),
            Value::Real(_) => panic!("{text}"),
        };
        assert_eq!([bits("12"), bits("-3"), bits("8'hdd"), bits("'d9")], [12, -3, -35, 9]);
        assert_eq!(given("p", "2.5").unwrap().value, Value::Real(2.5));
        assert_eq!(given("p", "\"ab\"").unwrap().value, Value::Bits(Bits::from_text("ab")));
        for text in ["", "abc", "8'", "8'q1", "1 2", "'s3", "8'b2"] {
            assert!(given("p", text).is_err(), "{text}");
        }
    }
}
