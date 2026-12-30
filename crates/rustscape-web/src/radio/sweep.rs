//! S-parameters, stability and noise between the ports of a model.
//!
//! The numbers are those of `rustscape radio`. What needs files of others, such as
//! parts that stand for a Touchstone file, is left to the command line.

use rustscape::rf::Complex;
use rustscape::session::{
    Analysis, Options, Outcome, RadioNetwork, RadioOptions, hertz, logarithmic,
};
use serde::Deserialize;
use serde_json::{Value, json};

use super::wrong;
use crate::editor::Files;
use crate::engine::Engine;
use crate::reply;

/// The most frequencies in an answer. More make no better picture.
const MOST: usize = 10_001;

/// Which S-parameters.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Sweep {
    text: String,
    #[serde(default)]
    files: Files,
    /// The ends of the range, such as `80 MHz`, or in hertz.
    from: String,
    to: String,
    /// How many frequencies with equal steps, or with `decade` how many in each decade
    /// with equal factors.
    points: String,
    #[serde(default)]
    decade: bool,
    /// Whether to compute noise too.
    #[serde(default)]
    noise: bool,
}

/// The frequencies of the command line, to the last bit.
fn frequencies(sweep: &Sweep) -> Outcome<Vec<f64>> {
    let end = |name: &str, text: &str| match hertz(text) {
        Ok(found) if found >= 0.0 && found.is_finite() => Ok(found),
        _ => Err(wrong(format!(
            "the {name} frequency must be a number such as `2.4 GHz`, not `{text}`"
        ))),
    };
    let (low, high) = (end("lowest", &sweep.from)?, end("highest", &sweep.to)?);
    if low >= high {
        return Err(wrong("the highest frequency must be above the lowest one"));
    }
    let points = sweep.points.trim();
    let count = points.parse::<u32>().ok().filter(|own| *own > 0);
    let count =
        count.ok_or_else(|| wrong(format!("the points must be a whole number, not `{points}`")))?;
    let many = || wrong(format!("this page shows up to {MOST} frequencies; ask for fewer points"));
    if sweep.decade {
        if low == 0.0 {
            return Err(wrong("with equal factors, the lowest frequency must be above 0 Hz"));
        }
        #[expect(clippy::cast_precision_loss, reason = "a small count")]
        if f64::from(count) * (high / low).log10() > MOST as f64 {
            return Err(many());
        }
        return logarithmic(low, high, count);
    }
    if count < 2 {
        return Err(wrong("a range needs two points or more"));
    }
    if usize::try_from(count).is_ok_and(|own| own > MOST) {
        return Err(many());
    }
    let step = (high - low) / f64::from(count - 1);
    let mut list: Vec<f64> = (0..count - 1).map(|k| low + step * f64::from(k)).collect();
    list.push(high);
    list.dedup();
    Ok(list)
}

/// A power as a ratio in decibels.
fn decibels(ratio: f64) -> f64 {
    10.0 * ratio.log10()
}

/// Real and imaginary parts as two lists.
fn parts<'c>(all: impl Iterator<Item = &'c Complex> + Clone) -> Value {
    let re: Vec<f64> = all.clone().map(|own| own.re).collect();
    json!([re, all.map(|own| own.im).collect::<Vec<_>>()])
}

fn network(own: &RadioNetwork) -> Outcome<Value> {
    let count = own.ports().len();
    // As files have them: the first port as the source comes first.
    let ways = (1..=count).flat_map(|from| (1..=count).map(move |to| (to, from)));
    let mut elements = Vec::new();
    for (to, from) in ways {
        let values = own.element("S", to, from)?;
        elements.push(json!({"to": to, "from": from, "values": parts(values.iter())}));
    }
    // JSON has no numbers that are not finite. They become nothing.
    let stability = if count == 2 {
        let all = own.stability()?;
        let of = |value: fn(&rustscape::rf::Stability) -> f64| -> Vec<f64> {
            all.iter().map(value).collect()
        };
        json!({
            "k": of(|own| own.k),
            "mu": of(|own| own.mu),
            "available": of(|own| own.available_gain.map_or(f64::NAN, decibels)),
            "stable": of(|own| decibels(own.stable_gain))
        })
    } else {
        Value::Null
    };
    let noise = if count == 2 && own.has_noise() && !own.touchstone().noise.is_empty() {
        let all = own.noise(2, 1)?;
        let figure: Vec<f64> = all.iter().map(|own| own.parameters.figure()).collect();
        let least: Vec<f64> = all.iter().map(|own| own.parameters.minimum_figure()).collect();
        json!({"figure": figure, "least": least})
    } else {
        Value::Null
    };
    Ok(json!({
        "ok": true,
        "ports": own.ports(),
        "references": own.references().iter().map(|own| [own.re, own.im]).collect::<Vec<_>>(),
        "frequencies": own.frequencies(),
        "elements": elements,
        "stability": stability,
        "noise": noise,
        "messages": reply::messages(own.warnings())
    }))
}

impl Engine {
    pub(super) fn sweep(&mut self, sweep: &Sweep) -> Outcome<Value> {
        let frequencies = frequencies(sweep)?;
        let (_, _, compiled) = self.compile(&sweep.text, &sweep.files, &[], &[])?;
        let options = RadioOptions { noise: sweep.noise, ..RadioOptions::default() };
        let kind = if sweep.noise { Analysis::Noise } else { Analysis::Frequency };
        let rest = compiled.simulate(&Options::default())?.operating_point_for(kind)?.simulation;
        network(&rest.radio_network(&frequencies, &options)?)
    }
}
