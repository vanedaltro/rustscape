//! Answers about parameters for people and for programs.

use std::fmt::Write;

use serde_json::{Value, json};

use super::super::Scale;
use super::super::answer::{machine_readable, plural, quote, short};
use super::{FitError, FitQuestion, FittedSeries, FoundFit};
use crate::session::{AnswerFormat, Estimate, FitSeries, PointUse};

/// A difference for people with its unit. Of an error, three digits matter.
pub(super) fn difference(value: f64, scale: &Scale) -> String {
    let unit = match &*scale.unit {
        "1" => "",
        // Not a point on the scale.
        "degC" => "K",
        "degF" => "deltadegF",
        unit => unit,
    };
    let value = scale.difference(value);
    let rounded = format!("{value:.2e}").parse().unwrap_or(value);
    format!("{} {unit}", short(rounded)).trim_end().to_owned()
}

/// What is known about a parameter, for programs.
fn state(own: &Estimate) -> &'static str {
    match own {
        Estimate { is_at_bound: true, .. } => "at-bound",
        Estimate { interval: Some(_), .. } => "found",
        _ => "not-determined",
    }
}

fn error_of(own: Option<FitError>, scale: &Scale) -> Value {
    own.map_or(Value::Null, |own| {
        let shown = |value| scale.difference(value);
        json!({ "count": own.count, "mean": shown(own.mean), "largest": shown(own.largest) })
    })
}

impl FitQuestion {
    /// Writes an answer to this question.
    #[must_use]
    pub fn write(&self, found: &FoundFit, format: AnswerFormat) -> String {
        match format {
            AnswerFormat::Text => self.to_text(found),
            AnswerFormat::Csv => self.to_csv(found),
            AnswerFormat::Json => self.to_json(found),
        }
    }

    fn to_text(&self, found: &FoundFit) -> String {
        let mut text = String::from("Parameters:\n");
        for (own, scale) in found.fit.parameters.iter().zip(&self.scales) {
            let unit = if scale.unit == "1" { "" } else { &scale.unit };
            let shown = |value: f64| format!("{} {unit}", short(scale.show(value)));
            let known = match own.interval {
                Some((low, high)) => {
                    let (low, high) = (short(scale.show(low)), shown(high));
                    format!(", between {low} and {}", high.trim_end())
                }
                None if own.is_at_bound => ", at the end of its range".to_owned(),
                None => ", not determined".to_owned(),
            };
            let _ = writeln!(text, "  {} = {}{known}", own.name, shown(own.value).trim_end());
        }
        for group in &found.fit.undetermined {
            if let [names @ .., last] = group.as_slice()
                && !names.is_empty()
            {
                let names = names.join(", ");
                let _ = writeln!(text, "  {names} and {last} hide each other");
            }
        }
        text += "\nMeasurements:\n";
        for (trial, found) in self.trials.iter().zip(&found.trials) {
            let _ = writeln!(text, "  {}", trial.name);
            for own in trial.inputs.iter().filter(|own| own.missing > 0) {
                let (name, count) = (&own.name, own.missing);
                let _ = writeln!(text, "    {name}: {count} missing, which straight lines pass");
            }
            if found.is_empty() {
                text += "    the run fails with these parameters\n";
            }
            for (series, own) in trial.series.iter().zip(found) {
                for line in lines(series, own) {
                    let _ = writeln!(text, "    {}: {line}", series.variable);
                }
            }
        }
        text += "\nHow it was found:\n";
        let ended = if found.fit.converged {
            "the search ended at a minimum"
        } else {
            "the search ended before it was at a minimum"
        };
        let count = plural(found.fit.evaluations, "computation");
        let _ = writeln!(text, "  {ended} after {count} of all runs");
        if found.fit.parameters.iter().any(|own| own.interval.is_some()) {
            let percent = short(100.0 * found.confidence);
            let _ =
                writeln!(text, "  each interval has the true value in {percent} % of all cases");
        }
        text
    }

    fn to_csv(&self, found: &FoundFit) -> String {
        let mut text = String::from("parameter,unit,value,deviation,low,high,state\n");
        for (own, scale) in found.fit.parameters.iter().zip(&self.scales) {
            let shown = |value: Option<f64>| value.map_or(String::new(), |own| format!("{own:?}"));
            let row = [
                quote(&own.name),
                quote(&scale.unit),
                shown(Some(scale.show(own.value))),
                shown(own.deviation.map(|own| scale.difference(own))),
                shown(own.interval.map(|(low, _)| scale.show(low))),
                shown(own.interval.map(|(_, high)| scale.show(high))),
                state(own).to_owned(),
            ];
            text += &(row.join(",") + "\n");
        }
        text
    }

    fn to_json(&self, found: &FoundFit) -> String {
        let fit = &found.fit;
        let parameters = fit.parameters.iter().zip(&self.scales).map(|(own, scale)| {
            json!({
                "name": own.name,
                "unit": scale.unit,
                "value": scale.show(own.value),
                "deviation": own.deviation.map(|own| scale.difference(own)),
                "low": own.interval.map(|(low, _)| scale.show(low)),
                "high": own.interval.map(|(_, high)| scale.show(high)),
                "state": state(own),
            })
        });
        let covariance = self.scales.iter().enumerate().map(|(row, a)| {
            let columns = self.scales.iter().enumerate();
            let own = columns.map(|(column, b)| {
                let value = fit.covariance.get(row, column).unwrap_or(0.0);
                b.difference(a.difference(value))
            });
            own.collect::<Vec<_>>()
        });
        let trials = self.trials.iter().zip(&found.trials).map(|(trial, found)| {
            let variables = trial.series.iter().zip(found).map(|(series, own)| {
                let scale = &series.scale;
                json!({
                    "name": series.variable,
                    "unit": scale.unit,
                    "column": series.column + 1,
                    "missing": series.missing,
                    "fitted": error_of(own.fitted, scale),
                    "checked": error_of(own.checked, scale),
                    "fails_check": own.fails_check,
                    "correlation": own.pattern.as_ref().map(|own| own.correlation),
                })
            });
            let inputs = trial.inputs.iter();
            let inputs = inputs.map(
                |own| json!({ "name": own.name, "column": own.column + 1, "missing": own.missing }),
            );
            json!({
                "name": trial.name,
                "file": trial.file,
                "stop": trial.run.options().stop,
                "failed": found.is_empty(),
                "variables": variables.collect::<Vec<_>>(),
                "inputs": inputs.collect::<Vec<_>>(),
            })
        });
        let all = json!({
            "version": 1,
            "converged": fit.converged,
            "evaluations": fit.evaluations,
            "sum_of_squares": fit.sum_of_squares,
            "confidence": found.confidence,
            "parameters": parameters.collect::<Vec<_>>(),
            "covariance": covariance.collect::<Vec<_>>(),
            "undetermined": fit.undetermined,
            "trials": trials.collect::<Vec<_>>(),
            "notes": found.notes.iter().map(machine_readable).collect::<Vec<_>>(),
        });
        serde_json::to_string_pretty(&all).unwrap_or_default() + "\n"
    }

    /// Each measured value with what the model computes, as a table in CSV: the
    /// trial, the variable and its unit, the line in the file, the time in seconds from
    /// the start of the run, the measured and the computed value, their difference, and
    /// what the value was for (`fit`, `check` or `none`).
    #[must_use]
    pub fn curves(&self, found: &FoundFit) -> String {
        let mut text =
            String::from("trial,variable,unit,line,time [s],measured,computed,difference,use\n");
        for (trial, found) in self.trials.iter().zip(&found.trials) {
            for (series, own) in trial.series.iter().zip(found) {
                let begin =
                    [&trial.name, &series.variable, &series.scale.unit].map(|own| quote(own));
                let begin = begin.join(",");
                for (point, value) in series.points.iter().zip(&own.computed) {
                    let shown = |value: Option<f64>| match value {
                        Some(value) => format!("{value:?}"),
                        None => String::new(),
                    };
                    let measured = series.show(point.measured);
                    let left = value.map(|own| series.scale.difference(own - point.measured));
                    let _ = writeln!(
                        text,
                        "{begin},{},{:?},{measured:?},{},{},{}",
                        point.line,
                        point.time,
                        shown(value.map(|own| series.show(own))),
                        shown(left),
                        point.used.name()
                    );
                }
            }
        }
        text
    }
}

/// What the text says about a variable.
fn lines(series: &FitSeries, own: &FittedSeries) -> Vec<String> {
    let missing = match series.missing {
        0 => String::new(),
        count => format!(", {count} missing"),
    };
    let one = |own: Option<FitError>, what: &str| {
        own.map(|own| {
            let (values, scale) = (plural(own.count, "value"), &series.scale);
            let (mean, largest) = (difference(own.mean, scale), difference(own.largest, scale));
            format!("{values} {what}, error {mean}, at most {largest}")
        })
    };
    let mut all: Vec<String> = [one(own.fitted, "fitted"), one(own.checked, "for checking")]
        .into_iter()
        .flatten()
        .collect();
    let left = series.points.iter().filter(|own| own.used == PointUse::None).count();
    if left > 0 {
        all.push(format!("{} left out", plural(left, "value")));
    }
    if let Some(first) = all.first_mut() {
        *first += &missing;
    }
    all
}
