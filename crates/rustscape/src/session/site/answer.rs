//! Answers about sites for people and for programs.

use std::fmt::Write;

use serde_json::{Value, json};

use super::{MeanPower, SiteBest, SiteYield, StateYield, YearEnergy};
use crate::session::AnswerFormat;
use crate::session::question::{machine_readable, plural, short};

/// What both powers are, for people.
const ABSORBED: &str = "taken from the waves by the take-off";
const DELIVERED: &str = "delivered, after the losses that the model has";

/// A unit with its size in the unit of the answers.
type Large = (&'static str, f64);

/// Units in which the largest of some numbers is easy to read.
fn units(largest: f64) -> (Large, Large) {
    match largest {
        own if own >= 1e6 => (("MW", 1e6), ("MWh", 1e6)),
        own if own >= 1e3 => (("kW", 1e3), ("MWh", 1e6)),
        _ => (("W", 1.0), ("kWh", 1e3)),
    }
}

/// A number with four digits.
fn four(value: f64) -> String {
    let text = format!("{value:.3e}");
    text.parse::<f64>().map_or(text, short)
}

fn with_margin(value: f64, margin: Option<f64>, size: f64) -> String {
    let own = four(value / size);
    margin.map_or(own.clone(), |margin| format!("{own} +- {}", short_margin(margin / size)))
}

/// Two digits are enough for how sure something is.
fn short_margin(value: f64) -> String {
    let text = format!("{value:.1e}");
    text.parse::<f64>().map_or(text, short)
}

/// Writes rows with columns below each other.
fn aligned(text: &mut String, rows: &[Vec<String>]) {
    let count = rows.first().map_or(0, Vec::len);
    let width = |k: usize| rows.iter().map(|row| row[k].chars().count()).max().unwrap_or(0);
    let widths: Vec<usize> = (0..count).map(width).collect();
    for row in rows {
        let mut line = String::from(" ");
        for (field, width) in row.iter().zip(&widths) {
            let _ = write!(line, " {field:>width$} ");
        }
        text.push_str(line.trim_end());
        text.push('\n');
    }
}

type Pick = fn(&StateYield) -> Option<MeanPower>;

impl SiteYield {
    /// The powers that the model has, with their word, variable and meaning, and their
    /// energy if a state is known.
    fn powers(&self) -> Vec<(&'static str, &str, &'static str, Pick, Option<YearEnergy>)> {
        let mut all: Vec<(_, &str, _, Pick, _)> = Vec::new();
        if let Some(name) = &self.absorbed {
            all.push(("absorbed", name, ABSORBED, |own| own.absorbed, self.absorbed()));
        }
        if let Some(name) = &self.delivered {
            all.push(("delivered", name, DELIVERED, |own| own.delivered, self.delivered()));
        }
        all
    }

    /// Writes the states and the energy of the year.
    #[must_use]
    pub fn write(&self, format: AnswerFormat) -> String {
        match format {
            AnswerFormat::Csv => self.to_csv(),
            AnswerFormat::Json => {
                let mut all = self.to_json();
                if let Value::Object(all) = &mut all {
                    all.insert("version".to_owned(), json!(1));
                }
                serde_json::to_string_pretty(&all).unwrap_or_default() + "\n"
            }
            AnswerFormat::Text => self.to_text(),
        }
    }

    fn to_text(&self) -> String {
        let mut text = String::new();
        let powers = self.powers();
        for (word, name, meaning, ..) in &powers {
            let _ = writeln!(text, "{word}: `{name}`, the power {meaning}");
        }
        if self.delivered.is_none() {
            text +=
                "The model has no power delivered, so losses after the take-off are not known.\n";
        }
        let has_direction = self.states.iter().any(|own| own.state.direction.is_some());
        let has_seeds = self.states.iter().any(|own| own.seeds.len() > 1);
        let largest = powers.iter().flat_map(|(.., pick, _)| self.states.iter().filter_map(pick));
        let largest = largest.map(|own| own.mean.abs()).fold(0.0, f64::max);
        let ((power, watts), (energy, watt_hours)) = units(largest);
        let mut titles = vec!["state".to_owned(), "height [m]".into(), "period [s]".into()];
        if has_direction {
            titles.push("direction [deg]".into());
        }
        titles.push("hours".into());
        for (word, ..) in &powers {
            titles.push(format!("{word} [{power}]"));
            if has_seeds {
                titles.push("scatter".into());
            }
            titles.push(format!("energy [{energy}]"));
        }
        let mut rows = vec![titles];
        for (k, own) in self.states.iter().enumerate() {
            let state = &own.state;
            let mut row = vec![(k + 1).to_string(), short(state.height), short(state.period)];
            if has_direction {
                row.push(state.direction.map_or("-".into(), |own| short(own.to_degrees())));
            }
            row.push(short(state.hours));
            for (.., pick, _) in &powers {
                let known = pick(own);
                let lacking = if own.errors.is_empty() { "-" } else { "failed" };
                let field = |known: Option<String>| known.unwrap_or_else(|| lacking.to_owned());
                row.push(field(known.map(|own| with_margin(own.mean, own.margin, watts))));
                if has_seeds {
                    let part = known.and_then(|own| Some(own.deviation? / own.mean.abs()));
                    let part = part.filter(|own| own.is_finite());
                    row.push(part.map_or("-".into(), |own| format!("{:.0} %", 100.0 * own)));
                }
                row.push(field(known.map(|own| four(own.mean * state.hours / watt_hours))));
            }
            rows.push(row);
        }
        text.push('\n');
        aligned(&mut text, &rows);
        text.push('\n');
        for (word, _, _, _, sum) in &powers {
            let Some(sum) = sum else {
                let _ = writeln!(text, "energy {word}: not known, because no state is");
                continue;
            };
            let _ = writeln!(
                text,
                "energy {word} in {} h: {} {energy}, on average {} {power}",
                short(sum.hours),
                with_margin(sum.watt_hours, sum.margin, watt_hours),
                four(sum.mean_power() / watts)
            );
        }
        text.push_str(&self.basis(has_seeds));
        text
    }

    /// How the means were taken, for people.
    fn basis(&self, has_seeds: bool) -> String {
        let run = self.states.iter().filter(|own| own.averaged > 0.0);
        let (mut least, mut most, mut seas) = (f64::INFINITY, 0.0_f64, 1);
        for own in run {
            (least, most) = (least.min(own.averaged), most.max(own.averaged));
            seas = seas.max(own.seeds.len());
        }
        if most <= 0.0 {
            return "No state has hours, so nothing was computed.\n".to_owned();
        }
        let length = if least < most {
            format!("{} to {} s", short(least), short(most))
        } else {
            format!("{} s", short(most))
        };
        let mut text = format!(
            "Each mean is over {length}, after {} s that are left out, in which the waves grow for \
             {} s.\n",
            short(self.skipped),
            short(self.soft_start)
        );
        if has_seeds {
            let _ = writeln!(
                text,
                "Each state has {} with other phases. `scatter` is the standard deviation of their \
                 means, and the mean of all possible seas is within `+-` with 95 %.",
                plural(seas, "sea")
            );
        }
        if self.states.iter().all(|own| own.seeds.is_empty()) {
            text += "The waves are regular. If the heights are significant heights, they carry twice \
                     the energy of these seas.\n";
        }
        text
    }

    /// A line for each state.
    fn to_csv(&self) -> String {
        let mut text =
            "state,height [m],period [s],direction [deg],hours [h],seas,averaged [s]".to_owned();
        let powers = self.powers();
        for (word, ..) in &powers {
            let _ = write!(
                text,
                ",{word} [W],{word} deviation [W],{word} margin [W],{word} energy [kWh]"
            );
        }
        text += ",result\n";
        for (k, own) in self.states.iter().enumerate() {
            let state = &own.state;
            let direction =
                state.direction.map_or_else(String::new, |own| format!("{:?}", own.to_degrees()));
            let seas = if own.averaged > 0.0 { own.seeds.len().max(1) } else { 0 };
            let _ = write!(
                text,
                "{},{:?},{:?},{direction},{:?},{seas},{:?}",
                k + 1,
                state.height,
                state.period,
                state.hours,
                own.averaged
            );
            for (.., pick, _) in &powers {
                let known = pick(own);
                let energy = known.map(|own| own.mean * state.hours / 1e3);
                let fields = [
                    known.map(|own| own.mean),
                    known.and_then(|own| own.deviation),
                    known.and_then(|own| own.margin),
                    energy,
                ];
                for field in fields {
                    let _ = match field {
                        Some(own) => write!(text, ",{own:?}"),
                        None => write!(text, ","),
                    };
                }
            }
            let result = match (own.is_known(), own.errors.is_empty()) {
                (true, _) => "known",
                (_, false) => "failed",
                _ => "no hours",
            };
            let _ = writeln!(text, ",{result}");
        }
        text
    }

    fn to_json(&self) -> Value {
        let mean = |own: Option<MeanPower>| {
            own.map(|own| {
                json!({
                    "mean": own.mean,
                    "deviation": own.deviation,
                    "margin": own.margin,
                    "change": own.change,
                })
            })
        };
        let states = self.states.iter().map(|own| {
            json!({
                "height": own.state.height,
                "period": own.state.period,
                "direction": own.state.direction.map(f64::to_degrees),
                "hours": own.state.hours,
                "line": own.state.line,
                "seeds": own.seeds,
                "averaged": own.averaged,
                "absorbed": mean(own.absorbed),
                "delivered": mean(own.delivered),
                "errors": own.errors.iter().map(machine_readable).collect::<Vec<_>>(),
                "warnings": own.warnings.iter().map(machine_readable).collect::<Vec<_>>(),
            })
        });
        let sum = |name: &Option<String>, sum: Option<YearEnergy>| {
            sum.map(|sum| {
                json!({
                    "variable": name,
                    "energy": sum.watt_hours / 1e3,
                    "margin": sum.margin.map(|own| own / 1e3),
                    "hours": sum.hours,
                    "mean": sum.mean_power(),
                })
            })
        };
        json!({
            "units": { "power": "W", "energy": "kWh", "time": "s", "height": "m",
                "direction": "deg", "hours": "h" },
            "hours": self.hours(),
            "soft_start": self.soft_start,
            "skipped": self.skipped,
            "absorbed": sum(&self.absorbed, self.absorbed()),
            "delivered": sum(&self.delivered, self.delivered()),
            "failed": self.failed().map(|(k, _)| k + 1).collect::<Vec<_>>(),
            "states": states.collect::<Vec<_>>(),
            "notes": self.notes.iter().map(machine_readable).collect::<Vec<_>>(),
        })
    }
}

impl SiteBest {
    /// The energy of the goal in a year.
    fn energy(&self, year: &SiteYield) -> Option<YearEnergy> {
        if year.delivered.as_ref() == Some(&self.goal) { year.delivered() } else { year.absorbed() }
    }

    /// Whether all limits hold and no state failed.
    #[must_use]
    pub fn is_good(&self) -> bool {
        let failed = |own: &SiteYield| own.failed().next().is_some();
        self.found.kept() && !failed(&self.best) && !self.fresh.as_ref().is_some_and(failed)
    }

    /// Writes the design, and the year with it. As a table, these are the states with the
    /// best design.
    #[must_use]
    pub fn write(&self, format: AnswerFormat) -> String {
        match format {
            AnswerFormat::Csv => self.best.write(format),
            AnswerFormat::Json => {
                let design = self.question.write(&self.found, format);
                let all = json!({
                    "version": 1,
                    "goal": self.goal,
                    "design": serde_json::from_str::<Value>(&design).unwrap_or_default(),
                    "before": self.before.to_json(),
                    "best": self.best.to_json(),
                    "other_seas": self.fresh.as_ref().map(SiteYield::to_json),
                });
                serde_json::to_string_pretty(&all).unwrap_or_default() + "\n"
            }
            AnswerFormat::Text => {
                let mut text = self.question.write(&self.found, format);
                text += "\nThe year with this design:\n";
                text += &self.best.write(format);
                let mut rows = Vec::new();
                let years = [
                    ("with the values of the model", Some(&self.before)),
                    ("with the best design", Some(&self.best)),
                    ("with the best design in other seas", self.fresh.as_ref()),
                ];
                for (what, year) in years {
                    let Some(sum) = year.and_then(|own| self.energy(own)) else { continue };
                    let (_, (unit, size)) = units(sum.mean_power().abs());
                    rows.push((
                        what,
                        format!("{} {unit}", with_margin(sum.watt_hours, sum.margin, size)),
                    ));
                }
                let _ = writeln!(text, "\nEnergy of `{}` in a year:", self.goal);
                for (what, sum) in rows {
                    let _ = writeln!(text, "  {what}: {sum}");
                }
                text
            }
        }
    }
}
