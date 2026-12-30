//! States that repeat and their spectra.
//!
//! The numbers are those of `rustscape periodic`. The engine keeps the last state, so
//! that somebody can look at one variable after the other.

use rustscape::session::{
    CompiledModel, Options, Outcome, SteadyDrive, SteadyLine, SteadyRequest, SteadyState, hertz,
    quantity,
};
use serde::Deserialize;
use serde_json::{Value, json};

use super::wrong;
use crate::editor::Files;
use crate::engine::Engine;
use crate::reply;

/// Which state. All fields are as somebody wrote them; an empty one means what the
/// command line does without the option.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Wanted {
    text: String,
    #[serde(default)]
    files: Files,
    /// One frequency or two.
    tones: Vec<String>,
    /// One number for all tones, or one for each, as in `1,16`.
    #[serde(default)]
    harmonics: String,
    #[serde(default)]
    order: String,
    #[serde(default)]
    drives: Vec<Wave>,
}

/// A wave for an input. Numbers without a unit have the declared one of the input.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Wave {
    input: String,
    #[serde(default)]
    mean: String,
    peak: String,
    frequency: String,
    #[serde(default)]
    phase: String,
}

/// A whole number above zero.
fn count(what: &str, text: &str) -> Outcome<u32> {
    let text = text.trim();
    let found = text.parse().ok().filter(|own| *own > 0);
    found.ok_or_else(|| wrong(format!("{what} must be a whole number above 0, not `{text}`")))
}

fn frequency(what: &str, text: &str) -> Outcome<f64> {
    let found = hertz(text).ok().filter(|own| *own > 0.0 && own.is_finite());
    found
        .ok_or_else(|| wrong(format!("{what} must be a frequency such as `2.4 GHz`, not `{text}`")))
}

/// Where the number in a text ends and its unit begins.
fn split(text: &str) -> Option<(&str, &str)> {
    let mut ends = (1..=text.len()).rev().filter(|end| text.is_char_boundary(*end));
    let end = ends.find(|end| text[..*end].trim().parse::<f64>().is_ok())?;
    Some((text[..end].trim(), text[end..].trim()))
}

/// A value of an input in SI units, and what 0 in the same unit is there: degrees
/// Celsius begin elsewhere than kelvin, which does not count for the size of a wave.
fn value(what: &str, text: &str, own: &str) -> Outcome<(f64, f64)> {
    let bad = || wrong(format!("{what} must be a number in `{own}`, not `{text}`"));
    let (number, unit) = split(text).ok_or_else(bad)?;
    let unit = if unit.is_empty() { own } else { unit };
    let read = |number: &str| quantity(&format!("{number} {unit}"), own);
    let (found, zero) = (read(number).map_err(|_| bad())?, read("0").map_err(|_| bad())?);
    if found.is_finite() { Ok((found, zero)) } else { Err(bad()) }
}

/// `others` are the waves before this one. The means of all waves for an input add up, as
/// the waves do, so only the first one may count from where its unit begins.
fn drive(model: &CompiledModel, wave: &Wave, others: &[Wave]) -> Outcome<SteadyDrive> {
    let name = wave.input.trim();
    if name.is_empty() {
        return Err(wrong("a wave needs the name of an input"));
    }
    let inputs = model.inputs();
    let Some(input) = inputs.iter().find(|own| own.name == name) else {
        let error = rustscape::Diagnostic::error(
            "unknown-name",
            format!("the model has no input `{name}`, which a wave could drive"),
        );
        let names: Vec<&str> = inputs.iter().map(|own| own.name.as_str()).collect();
        let help = if names.is_empty() {
            "sources inside of the model need no wave".to_owned()
        } else {
            format!("its inputs are {}", names.join(", "))
        };
        return Err(error.help(help).into());
    };
    let of = |what: &str| format!("the {what} of the wave for `{name}`");
    // Without an offset nothing is subtracted, so that all bits stay.
    let beside = |(own, zero): (f64, f64)| if zero == 0.0 { own } else { own - zero };
    // Nothing means 0 in the unit of the input, as the field shows.
    let mean = Some(wave.mean.trim()).filter(|own| !own.is_empty()).unwrap_or("0");
    let mean = value(&of("mean"), mean, &input.unit)?;
    let is_first = others.iter().all(|own| own.input.trim() != name);
    let mean = if is_first { mean.0 } else { beside(mean) };
    let peak = beside(value(&of("peak"), wave.peak.trim(), &input.unit)?);
    let phase = match wave.phase.trim() {
        "" => 0.0,
        own => {
            // Alone, it is in degrees, as it is shown.
            let (number, unit) = split(own).unwrap_or((own, ""));
            let unit = if unit.is_empty() { "deg" } else { unit };
            quantity(&format!("{number} {unit}"), "rad").map_err(|_| {
                wrong(format!("{} must be an angle such as `90 deg`, not `{own}`", of("phase")))
            })?
        }
    };
    Ok(SteadyDrive {
        input: name.to_owned(),
        amplitude: peak,
        frequency: frequency(&of("frequency"), &wave.frequency)?,
        phase,
        mean,
    })
}

fn request(model: &CompiledModel, wanted: &Wanted) -> Outcome<SteadyRequest> {
    let tones = wanted.tones.iter().map(|own| frequency("a tone", own));
    let mut own = SteadyRequest::new(&tones.collect::<Outcome<Vec<_>>>()?);
    if !wanted.harmonics.trim().is_empty() {
        let all = wanted.harmonics.split(',').map(|own| count("the harmonics", own));
        own.harmonics = all.collect::<Outcome<_>>()?;
    }
    if !wanted.order.trim().is_empty() {
        own.order = Some(count("the order", &wanted.order)?);
    }
    let drives = wanted.drives.iter().enumerate();
    let drives = drives.map(|(number, own)| drive(model, own, &wanted.drives[..number]));
    own.drives = drives.collect::<Outcome<Vec<_>>>()?;
    Ok(own)
}

fn found(state: &SteadyState) -> Outcome<Value> {
    let one = |name: String| Ok(json!({"unit": state.unit(&name)?, "name": name}));
    let names = state.names().into_iter().map(one).collect::<Outcome<Vec<_>>>()?;
    let accuracy = state.accuracy();
    Ok(json!({
        "ok": true,
        "tones": state.tones(),
        "kept": state.products().len(),
        "names": names,
        "highest": accuracy.highest.value,
        "residual": accuracy.residual,
        "messages": reply::messages(&state.warnings())
    }))
}

impl Engine {
    pub(super) fn find_state(&mut self, wanted: &Wanted) -> Outcome<Value> {
        // Its memory is needed for the new one.
        self.state = None;
        let (_, _, compiled) = self.compile(&wanted.text, &wanted.files, &[], &[])?;
        let request = request(&compiled, wanted)?;
        let state = compiled.simulate(&Options::default())?.steady_state(&request)?;
        let answer = found(&state)?;
        self.state = Some(state);
        Ok(answer)
    }

    pub(super) fn spectrum(&self, name: &str) -> Outcome<Value> {
        let state = self.state.as_ref().ok_or_else(|| {
            rustscape::Diagnostic::error("invalid-request", "no state was found yet")
        })?;
        let line = |own: &SteadyLine| {
            let ([a, b], x) = (own.product, own.amplitude);
            json!([a, b, own.frequency, x.re, x.im])
        };
        let lines: Vec<Value> = state.spectrum(name, None)?.iter().map(line).collect();
        Ok(json!({"ok": true, "name": name, "unit": state.unit(name)?, "lines": lines}))
    }
}
