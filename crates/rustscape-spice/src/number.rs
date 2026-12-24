//! Numbers with the scale factors of SPICE.

use crate::Dialect;

/// A number at the beginning of a text, and how many characters it has.
/// Letters after it are a scale factor and a unit, as in `10kOhm`.
pub(crate) fn number(text: &[char], dialect: Dialect) -> Option<(f64, usize)> {
    let digits = |from: usize| text[from..].iter().take_while(|c| c.is_ascii_digit()).count();
    let whole = digits(0);
    let mut end = whole;
    let mut fraction = 0;
    if text.get(end) == Some(&'.') {
        fraction = digits(end + 1);
        end += 1 + fraction;
    }
    if whole + fraction == 0 {
        return None;
    }
    let mut mantissa: String = text[..end].iter().collect();
    let mut exponent = 0;
    if matches!(text.get(end), Some('e' | 'E')) {
        let signed = usize::from(matches!(text.get(end + 1), Some('+' | '-')));
        let count = digits(end + 1 + signed.min(text.len() - end - 1));
        if count > 0 {
            let start = end + 1;
            end = start + signed + count;
            let power: String = text[start..end].iter().collect();
            // Beyond this, the number is zero or infinite anyway.
            exponent = power
                .parse::<i64>()
                .map_or(if power.starts_with('-') { -100_000 } else { 100_000 }, |power| {
                    power.clamp(-100_000, 100_000)
                });
        }
    }
    let (scale, mut length) = factor(&text[end..]);
    // In the notation of LTspice, a factor can stand in place of the point.
    let more = digits((end + length).min(text.len()));
    if dialect == Dialect::Ltspice && length == 1 && fraction == 0 && more > 0 {
        mantissa.push('.');
        mantissa.extend(&text[end + length..end + length + more]);
        length += more;
    }
    end += length;
    // Reading the power together with the digits rounds only once.
    let (value, factor) = match scale {
        Scale::Power(power) => (format!("{mantissa}e{}", exponent + power), 1.0),
        Scale::Mil => (format!("{mantissa}e{exponent}"), 25.4e-6),
    };
    let value: f64 = value.parse().ok()?;
    let unit = text[end..].iter().take_while(|c| c.is_alphabetic() || **c == '_').count();
    Some((value * factor, end + unit))
}

enum Scale {
    Power(i64),
    /// A thousandth of an inch.
    Mil,
}

/// The scale factor at the beginning of a text, and its length.
fn factor(text: &[char]) -> (Scale, usize) {
    let begin: String = text.iter().take(3).map(char::to_ascii_lowercase).collect();
    if begin == "meg" {
        return (Scale::Power(6), 3);
    }
    if begin == "mil" {
        return (Scale::Mil, 3);
    }
    let power = match begin.chars().next() {
        Some('t') => 12,
        Some('g') => 9,
        Some('k') => 3,
        Some('m') => -3,
        Some('u' | '\u{b5}' | '\u{3bc}') => -6,
        Some('n') => -9,
        Some('p') => -12,
        Some('f') => -15,
        Some('a') => -18,
        _ => return (Scale::Power(0), 0),
    };
    (Scale::Power(power), 1)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read(text: &str, dialect: Dialect) -> Option<(f64, usize)> {
        number(&text.chars().collect::<Vec<_>>(), dialect)
    }

    #[test]
    fn scale_factors() {
        for (text, value) in [
            ("4.7k", 4700.0),
            ("1meg", 1e6),
            ("1MEGohm", 1e6),
            ("3m", 3e-3),
            ("10uF", 10e-6),
            ("10\u{b5}F", 10e-6),
            ("2.5e3k", 2.5e6),
            ("1e-3", 1e-3),
            (".5", 0.5),
            ("5.", 5.0),
            ("1mil", 25.4e-6),
            ("2T", 2e12),
            ("2G", 2e9),
            ("2n", 2e-9),
            ("2p", 2e-12),
            ("2fF", 2e-15),
            ("2a", 2e-18),
            ("5V", 5.0),
            ("1e", 1.0),
            ("1e999999999999999999999", f64::INFINITY),
        ] {
            assert_eq!(read(text, Dialect::Ngspice), Some((value, text.chars().count())), "{text}");
        }
        assert_eq!(read("k", Dialect::Ngspice), None);
        assert_eq!(read(".", Dialect::Ngspice), None);
        assert_eq!(read("e3", Dialect::Ngspice), None);
    }

    #[test]
    fn a_factor_in_place_of_the_point() {
        assert_eq!(read("4k7", Dialect::Ltspice), Some((4700.0, 3)));
        assert_eq!(read("2u2F", Dialect::Ltspice), Some((2.2e-6, 4)));
        // The rest is an error elsewhere.
        assert_eq!(read("4k7", Dialect::Ngspice), Some((4000.0, 2)));
    }
}
