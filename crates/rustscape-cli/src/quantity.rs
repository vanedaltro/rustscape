//! Numbers and times in arguments.

use rustscape::session::{hertz, seconds};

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

/// A positive frequency in hertz, given as `50 Hz` or `50`.
pub fn frequency(arguments: &Arguments, name: &str) -> Outcome<Option<f64>> {
    let Some(text) = arguments.text(name)? else { return Ok(None) };
    match hertz(text) {
        Ok(frequency) if frequency > 0.0 && frequency.is_finite() => Ok(Some(frequency)),
        _ => refuse(format!("`{name}` needs a positive frequency such as `50 Hz`, not `{text}`")),
    }
}

/// A positive time in seconds, given as `2 ms` or, in seconds, as `0.002`.
pub fn time(arguments: &Arguments, name: &str) -> Outcome<Option<f64>> {
    let Some(text) = arguments.text(name)? else { return Ok(None) };
    match seconds(text) {
        Ok(time) if time > 0.0 && time.is_finite() => Ok(Some(time)),
        _ => {
            refuse(format!("`{name}` needs a positive time such as `2 ms` or `3 hr`, not `{text}`"))
        }
    }
}
