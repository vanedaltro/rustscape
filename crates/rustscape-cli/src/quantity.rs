//! Numbers and times in arguments.

use rustscape::units::{Base, Dimension, Registry, Temperature};

use crate::arguments::Arguments;
use crate::{Outcome, refuse};

/// A positive number, such as a tolerance.
pub fn number(arguments: &Arguments, name: &str) -> Outcome<Option<f64>> {
    let Some(text) = arguments.text(name)? else { return Ok(None) };
    match text.trim().parse::<f64>() {
        Ok(number) if number > 0.0 && number.is_finite() => Ok(Some(number)),
        _ => refuse(format!("`{name}` needs a positive number, not `{text}`")),
    }
}

/// A positive time in seconds, given as `2 ms` or, in seconds, as `0.002`.
pub fn time(arguments: &Arguments, name: &str) -> Outcome<Option<f64>> {
    let Some(text) = arguments.text(name)? else { return Ok(None) };
    match seconds(text) {
        Some(time) if time > 0.0 && time.is_finite() => Ok(Some(time)),
        _ => {
            refuse(format!("`{name}` needs a positive time such as `2 ms` or `3 hr`, not `{text}`"))
        }
    }
}

fn seconds(text: &str) -> Option<f64> {
    let text = text.trim();
    // The longest number wins: the `e` of `1e3 s` belongs to it.
    let ends = (1..=text.len()).rev().filter(|end| text.is_char_boundary(*end));
    let mut numbers = ends.filter_map(|end| Some((end, text[..end].trim().parse::<f64>().ok()?)));
    let (end, number) = numbers.next()?;
    let unit = text[end..].trim();
    if unit.is_empty() {
        return Some(number);
    }
    let unit = Registry::standard().parse(unit).ok()?;
    let time = unit.dimension() == Dimension::base(Base::Second);
    time.then(|| unit.to_si(number, Temperature::Difference))
}

#[cfg(test)]
mod tests {
    use super::seconds;

    #[test]
    fn times_have_units() {
        for (text, expected) in [
            ("2 ms", Some(0.002)),
            ("2ms", Some(0.002)),
            ("0.5", Some(0.5)),
            (" 1e-3 s ", Some(0.001)),
            ("1e3us", Some(0.001)),
            ("3 min", Some(180.0)),
            ("2 V", None),
            ("ms", None),
            ("", None),
            ("2 2 s", None),
            ("\u{e9}", None),
        ] {
            let found = seconds(text);
            let close = match (found, expected) {
                (Some(found), Some(expected)) => (found - expected).abs() < 1e-12 * expected,
                (found, expected) => found == expected,
            };
            assert!(close, "`{text}` is {found:?}");
        }
    }
}
