//! Numbers with units.

use std::sync::LazyLock;

use super::Outcome;
use crate::Diagnostic;
use crate::units::{Base, Dimension, Ratio, Registry, Temperature, Unit};

fn registry() -> &'static Registry {
    static UNITS: LazyLock<Registry> = LazyLock::new(Registry::standard);
    &UNITS
}

pub(super) fn parse(unit: &str) -> Result<Unit, Diagnostic> {
    registry().parse(unit).map_err(|problem| {
        Diagnostic::error("invalid-unit", format!("`{unit}` is not a unit: {problem}"))
    })
}

/// Whether a conversion between two units is about differences.
fn kind(from: &Unit, to: &Unit) -> Temperature {
    if [from, to].iter().any(|unit| unit.to_string().starts_with("delta")) {
        Temperature::Difference
    } else {
        Temperature::Absolute
    }
}

/// A unit in which something can be given or asked for.
fn fitting(name: &str, own: &Unit, unit: &str) -> Result<(Unit, Temperature), Diagnostic> {
    let unit = parse(unit)?;
    if !unit.is_commensurate(own) {
        let text = format!("`{name}` is in `{own}`, which cannot be converted to `{unit}`");
        return Err(
            Diagnostic::error("unit-mismatch", text).help("choose a unit of the same dimension")
        );
    }
    let kind = kind(own, &unit);
    Ok((unit, kind))
}

/// Converts a value of something with a unit of its own to SI units. Without a
/// unit it is in SI units already.
pub(super) fn to_si(
    name: &str,
    own: &Unit,
    value: f64,
    unit: Option<&str>,
) -> Result<f64, Diagnostic> {
    let Some(unit) = unit else { return Ok(value) };
    let (unit, kind) = fitting(name, own, unit)?;
    Ok(unit.to_si(value, kind))
}

/// Like [`to_si`], for a rate of change, to which no offset applies.
pub(super) fn rate_to_si(
    name: &str,
    own: &Unit,
    rate: f64,
    unit: Option<&str>,
) -> Result<f64, Diagnostic> {
    let Some(unit) = unit else { return Ok(rate) };
    let (unit, _) = fitting(name, own, unit)?;
    Ok(unit.to_si(rate, Temperature::Difference))
}

/// The opposite of [`to_si`].
pub(super) fn from_si(
    name: &str,
    own: &Unit,
    value: f64,
    unit: Option<&str>,
) -> Result<f64, Diagnostic> {
    let Some(unit) = unit else { return Ok(value) };
    let (unit, kind) = fitting(name, own, unit)?;
    Ok(unit.from_si(value, kind))
}

/// Like [`from_si`], for a difference or an amplitude, to which no offset applies.
#[cfg(feature = "periodic")]
pub(super) fn amplitude_from_si(
    name: &str,
    own: &Unit,
    value: f64,
    unit: Option<&str>,
) -> Result<f64, Diagnostic> {
    let Some(unit) = unit else { return Ok(value) };
    let (unit, _) = fitting(name, own, unit)?;
    Ok(unit.from_si(value, Temperature::Difference))
}

/// A number with a unit like another one, or without one in SI units, as on the command
/// line: `quantity("1.1 mm", "m")` is 0.0011, and `quantity("20 degC", "K")` is 293.15.
///
/// # Errors
///
/// Fails if the text is not such a number.
pub fn quantity(text: &str, like: &str) -> Outcome<f64> {
    let wrong = || {
        let message = format!("`{text}` is not a number in `{like}` or a unit like it");
        Diagnostic::error("invalid-value", message)
    };
    let own = read_as(text, parse(like)?.dimension(), Temperature::Absolute).ok_or_else(wrong)?;
    // The last digit, which conversion spoils, is rounded.
    Ok(format!("{own:.14e}").parse().map_err(|_| wrong())?)
}

/// A time such as `2 ms`, or in seconds such as `0.002`, as on the command line.
///
/// # Errors
///
/// Fails if the text is not a number with a unit of time.
pub fn seconds(text: &str) -> Outcome<f64> {
    let wrong = || {
        let message = format!("`{text}` is not a time such as `2 ms` or `3 hr`");
        Diagnostic::error("invalid-value", message)
    };
    Ok(read_seconds(text).ok_or_else(wrong)?)
}

/// A frequency such as `50 Hz`, or in hertz such as `50`, as on the command
/// line. An angular frequency in `rad/s` is not one.
///
/// # Errors
///
/// Fails if the text is not a number with a unit of frequency.
pub fn hertz(text: &str) -> Outcome<f64> {
    let wrong = || {
        let message = format!("`{text}` is not a frequency such as `50 Hz` or `16.7 Hz`");
        Diagnostic::error("invalid-value", message)
    };
    let angular = text.contains("rad") || text.contains("deg") || text.contains("rpm");
    let found = if angular { None } else { read_frequency(text) };
    Ok(found.ok_or_else(wrong)?)
}

/// A density such as `7.85 g/cm^3`, or in kg/m^3 such as `7850`, as on the
/// command line.
///
/// # Errors
///
/// Fails if the text is not a number with a unit of density.
pub fn density(text: &str) -> Outcome<f64> {
    let wrong = || {
        let message = format!("`{text}` is not a density such as `7850 kg/m^3` or `7.85 g/cm^3`");
        Diagnostic::error("invalid-value", message)
    };
    Ok(like(text, "kg/m^3").ok_or_else(wrong)?)
}

fn read_frequency(text: &str) -> Option<f64> {
    let second = Dimension::base(Base::Second);
    read(text, second.power(Ratio::MINUS_ONE)?)
}

fn read_seconds(text: &str) -> Option<f64> {
    read(text, Dimension::base(Base::Second))
}

/// A number with a unit of a dimension, or without one in SI units.
fn read(text: &str, dimension: Dimension) -> Option<f64> {
    read_as(text, dimension, Temperature::Difference)
}

fn read_as(text: &str, dimension: Dimension, kind: Temperature) -> Option<f64> {
    let text = text.trim();
    // The longest number wins: the `e` of `1e3 s` belongs to it.
    let ends = (1..=text.len()).rev().filter(|end| text.is_char_boundary(*end));
    let mut numbers = ends.filter_map(|end| Some((end, text[..end].trim().parse::<f64>().ok()?)));
    let (end, number) = numbers.next()?;
    let unit = text[end..].trim();
    if unit.is_empty() {
        return Some(number);
    }
    let unit = registry().parse(unit).ok()?;
    // The names of differences begin with `delta`.
    let kind = if unit.to_string().starts_with("delta") { Temperature::Difference } else { kind };
    (unit.dimension() == dimension).then(|| unit.to_si(number, kind))
}

/// A number with a unit like `like`. The last digit, which conversion spoils, is
/// rounded, so that `7.85 g/cm^3` is 7850 kg/m^3.
pub(super) fn like(text: &str, like: &str) -> Option<f64> {
    let own = read(text, registry().parse(like).ok()?.dimension())?;
    format!("{own:.14e}").parse().ok()
}

/// Numbers in one unit like `like`, such as `[20 0 0] mm`. Without a unit they
/// are in SI units.
pub(super) fn list(text: &str, like: &str) -> Option<Vec<f64>> {
    let (numbers, unit) = text.trim().strip_prefix('[')?.split_once(']')?;
    let words = numbers.split(|c: char| c.is_whitespace() || c == ',').filter(|x| !x.is_empty());
    words.map(|x| self::like(&format!("{x} {unit}"), like)).collect()
}

#[cfg(test)]
mod tests {
    use super::{parse, read_seconds, to_si};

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
            let found = read_seconds(text);
            let close = match (found, expected) {
                (Some(found), Some(expected)) => (found - expected).abs() < 1e-12 * expected,
                (found, expected) => found == expected,
            };
            assert!(close, "`{text}` is {found:?}");
        }
    }

    #[test]
    fn quantities_have_units_like_another() {
        let read = |text: &str, like: &str| super::quantity(text, like).ok();
        assert_eq!(read("1.1 mm", "m"), Some(0.0011));
        assert_eq!(read("20 degC", "K"), Some(293.15));
        assert_eq!(read("20 mS/m", "S/m"), Some(0.02));
        assert_eq!(read("5.8e7", "S/m"), Some(5.8e7));
        assert_eq!(read("50", "Ohm"), Some(50.0));
        assert_eq!(read("50 V", "Ohm"), None);
    }

    #[test]
    fn frequencies_are_in_hertz() {
        for (text, expected) in
            [("50 Hz", Some(50.0)), ("0.4kHz", Some(400.0)), ("60", Some(60.0)), ("20 ms", None)]
        {
            assert_eq!(super::hertz(text).ok(), expected, "`{text}`");
        }
        assert!(super::hertz("314 rad/s").is_err());
    }

    #[test]
    fn temperatures_are_points_unless_a_unit_says_otherwise() {
        let kelvin = parse("K").unwrap();
        assert_eq!(to_si("t", &kelvin, 20.0, Some("degC")), Ok(293.15));
        assert_eq!(to_si("t", &kelvin, 20.0, Some("deltadegC")), Ok(20.0));
        assert_eq!(to_si("t", &kelvin, 20.0, None), Ok(20.0));
        let problem = |unit| to_si("t", &kelvin, 20.0, Some(unit)).unwrap_err().code;
        assert_eq!(problem("V").as_deref(), Some("unit-mismatch"));
        assert_eq!(problem("grad").as_deref(), Some("invalid-unit"));
    }
}
