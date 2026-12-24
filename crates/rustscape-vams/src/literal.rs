//! The values of numbers and texts.

/// The value of a real or a whole number without a base, with its scale.
pub(crate) fn number(text: &str) -> Option<f64> {
    let text = text.replace('_', "");
    // The scale is applied to the decimal exponent, so that the value is the
    // number nearest to what is written.
    let exponent = match text.chars().last()? {
        'T' => 12,
        'G' => 9,
        'M' => 6,
        'K' | 'k' => 3,
        'm' => -3,
        'u' => -6,
        'n' => -9,
        'p' => -12,
        'f' => -15,
        'a' => -18,
        _ => return text.parse().ok(),
    };
    format!("{}e{exponent}", &text[..text.len() - 1]).parse().ok()
}

/// The value of a text in quotes, with its escapes replaced.
pub(crate) fn string(text: &str) -> String {
    let inner = text.strip_prefix('"').unwrap_or(text);
    let inner = inner.strip_suffix('"').unwrap_or(inner);
    let mut result = String::with_capacity(inner.len());
    let mut characters = inner.chars().peekable();
    while let Some(c) = characters.next() {
        if c != '\\' {
            result.push(c);
            continue;
        }
        match characters.next() {
            Some('\r') if characters.peek() == Some(&'\n') => {
                characters.next();
            }
            Some('n') => result.push('\n'),
            Some('t') => result.push('\t'),
            Some(first @ '0'..='7') => {
                let mut code = first.to_digit(8).unwrap_or(0);
                for _ in 0..2 {
                    let Some(digit) = characters.peek().and_then(|c| c.to_digit(8)) else { break };
                    code = code * 8 + digit;
                    characters.next();
                }
                result.push(char::from_u32(code & 0xff).unwrap_or_default());
            }
            // After a line end the text goes on in the next line.
            Some('\n') | None => {}
            Some(other) => result.push(other),
        }
    }
    result
}

/// A whole number with a base.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Based {
    /// The bits, without a sign.
    pub bits: u64,
    pub signed: bool,
}

/// The value of digits after a base. Nothing if a digit does not fit the base
/// or is unknown, or if there are more than 64 bits.
pub(crate) fn based(base: &str, digits: &str) -> Result<Based, &'static str> {
    let letters = base.trim_start_matches('\'').to_ascii_lowercase();
    let signed = letters.starts_with('s');
    let radix = match letters.chars().last() {
        Some('b') => 2,
        Some('o') => 8,
        Some('d') => 10,
        _ => 16,
    };
    let mut bits = 0_u64;
    for c in digits.chars().filter(|c| *c != '_') {
        if matches!(c, 'x' | 'X' | 'z' | 'Z' | '?') {
            return Err("x and z are values of digital signals");
        }
        let digit = c.to_digit(radix).ok_or("a digit does not fit the base")?;
        bits = bits
            .checked_mul(u64::from(radix))
            .and_then(|bits| bits.checked_add(u64::from(digit)))
            .ok_or("the number has more than 64 bits")?;
    }
    Ok(Based { bits, signed })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_scales_exactly() {
        for (text, value) in [
            ("1.3u", 1.3e-6),
            ("7k", 7e3),
            ("2.5T", 2.5e12),
            ("4f", 4e-15),
            ("1_000.5", 1000.5),
            ("3a", 3e-18),
            ("1e3", 1000.0),
            ("9M", 9e6),
            ("9m", 9e-3),
        ] {
            assert_eq!(number(text), Some(value), "{text}");
        }
        assert_eq!(number(""), None);
    }

    #[test]
    fn replaces_escapes() {
        assert_eq!(string(r#""a\n\t\\\"\101z""#), "a\n\t\\\"Az");
        assert_eq!(string(r#""\7""#), "\u{7}");
    }

    #[test]
    fn reads_based_numbers() {
        assert_eq!(based("'h", "fF_f"), Ok(Based { bits: 4095, signed: false }));
        assert_eq!(based("'sb", "101"), Ok(Based { bits: 5, signed: true }));
        assert_eq!(based("'o", "17"), Ok(Based { bits: 15, signed: false }));
        assert!(based("'o", "8").is_err());
        assert!(based("'b", "1x").is_err());
        assert!(based("'h", "fffffffffffffffff").is_err());
    }
}
