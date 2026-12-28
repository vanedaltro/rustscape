//! What the engine says about a search, and the same in words.
//!
//! The answer is that of `rustscape optimise --format json`, which
//! `docs/command-line.md` describes, and the words are those of the command line.

use serde::Deserialize;

use crate::engine::Message;

/// The names that the model offers to a question.
#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
#[serde(default)]
pub struct Names {
    pub ok: bool,
    pub parameters: Vec<Known>,
    pub inputs: Vec<Known>,
    pub variables: Vec<Known>,
    pub messages: Vec<Message>,
}

/// Something with a value in the model.
#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
#[serde(default)]
pub struct Known {
    pub name: String,
    pub unit: String,
    pub value: Option<f64>,
    /// Whether it decides the shape of the model, so that it cannot have a range.
    pub built: bool,
}

impl Names {
    /// Everything that can be chosen or belongs to a case.
    pub fn given(&self) -> impl Iterator<Item = &Known> {
        self.parameters.iter().chain(&self.inputs)
    }

    pub fn find(&self, name: &str) -> Option<&Known> {
        self.given().chain(&self.variables).find(|own| own.name == name)
    }
}

/// What is wrong with each line of a question.
#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
#[serde(default)]
pub struct Checks {
    pub ok: bool,
    pub vary: Vec<Option<String>>,
    pub goals: Vec<Option<String>>,
    pub limits: Vec<Option<String>>,
    pub cases: Vec<Option<String>>,
}

impl Checks {
    pub fn is_good(&self) -> bool {
        let all = [&self.vary, &self.goals, &self.limits, &self.cases];
        all.into_iter().flatten().all(Option::is_none)
    }
}

/// The answer to the begin of a search and to each step of it.
#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
#[serde(default)]
pub struct Step {
    pub ok: bool,
    pub messages: Vec<Message>,
    /// Those of the parameters, the goals and the limits.
    pub units: Units,
    pub done: bool,
    /// All of the answer, in JSON.
    pub answer: Option<String>,
    #[serde(flatten)]
    pub progress: Progress,
}

#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
#[serde(default)]
pub struct Units {
    pub parameters: Vec<String>,
    pub goals: Vec<String>,
}

/// How far a search is.
#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
#[serde(default)]
pub struct Progress {
    pub runs: usize,
    pub failed: usize,
    /// The first goal of the best design so far, if there is one.
    pub goal: Option<f64>,
    pub kept: bool,
    pub design: Vec<f64>,
}

/// All that is known when a search has ended.
#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
#[serde(default)]
pub struct Answer {
    pub ending: String,
    pub coverage: Coverage,
    pub starts: usize,
    pub reached: usize,
    pub runs: usize,
    pub failed: usize,
    pub cases: Vec<String>,
    /// The positions of limits that cannot be kept together.
    pub conflict: Vec<usize>,
    pub designs: Vec<Design>,
    pub failures: Vec<Failure>,
    pub notes: Vec<Said>,
}

#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
#[serde(default)]
pub struct Coverage {
    pub kind: String,
    pub count: Option<usize>,
}

#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
#[serde(default)]
pub struct Failure {
    pub values: Vec<Option<f64>>,
    pub case: usize,
    pub errors: Vec<Said>,
}

#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
#[serde(default)]
pub struct Said {
    pub message: String,
}

/// One of the best designs.
#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
#[serde(default)]
pub struct Design {
    pub kept: bool,
    pub parameters: Vec<Parameter>,
    pub goals: Vec<Reached>,
    pub limits: Vec<Held>,
}

/// What was chosen for a parameter.
#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
#[serde(default)]
pub struct Parameter {
    pub name: String,
    pub unit: String,
    pub value: f64,
    pub part: Option<String>,
    /// Whether it is at an end of its range: `lowest` or `highest`.
    pub at: Option<String>,
    pub slopes: Vec<Option<f64>>,
    pub neighbours: Vec<Neighbour>,
}

/// What another choice would lead to.
#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
#[serde(default)]
pub struct Neighbour {
    pub value: f64,
    pub part: Option<String>,
    pub goals: Vec<Option<f64>>,
    pub kept: bool,
}

/// A goal of a design.
#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
#[serde(default)]
pub struct Reached {
    pub goal: String,
    pub unit: String,
    pub value: Option<f64>,
    pub case: Option<usize>,
}

/// A limit of a design.
#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
#[serde(default)]
pub struct Held {
    pub limit: String,
    pub unit: String,
    pub kept: bool,
    pub case: usize,
    pub decides: bool,
    pub price: Option<f64>,
    pub readings: Vec<Reading>,
}

#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
#[serde(default)]
pub struct Reading {
    pub value: Option<f64>,
}

/// A number with as many digits as a person needs, as the command line has it.
pub fn short(value: f64) -> String {
    let text = format!("{value:.5e}");
    let Some((digits, power)) = text.split_once('e') else { return text };
    let digits = digits.trim_end_matches('0').trim_end_matches('.');
    let digits = if digits.is_empty() || digits == "-" { "0" } else { digits };
    match power.parse::<i32>() {
        Ok(-3..=5) => format!("{digits}e{power}").parse::<f64>().unwrap_or(value).to_string(),
        _ => format!("{digits}e{power}"),
    }
}

/// A value with its unit.
pub fn quantity(value: Option<f64>, unit: &str) -> String {
    match (value, unit) {
        (None, _) => "never".to_owned(),
        (Some(value), "" | "1") => short(value),
        (Some(value), unit) => format!("{} {unit}", short(value)),
    }
}

fn difference(value: f64, unit: &str) -> String {
    let sign = if value < 0.0 { "" } else { "+" };
    format!("{sign}{}", quantity(Some(value), unit))
}

/// `1 N*s/m`, or `1` for a plain number.
fn one(unit: &str) -> String {
    if unit == "1" { "1".to_owned() } else { format!("1 {unit}") }
}

fn plural(count: usize, one: &str, many: &str) -> String {
    format!("{count} {}", if count == 1 { one } else { many })
}

/// A name with its unit, for a table or a scale.
pub fn title(name: &str, unit: &str) -> String {
    match unit {
        "" | "1" => name.to_owned(),
        unit => format!("{name} [{unit}]"),
    }
}

impl Parameter {
    /// The value with its unit, or the name of the part.
    pub fn chosen(&self) -> String {
        self.part.clone().unwrap_or_else(|| quantity(Some(self.value), &self.unit))
    }

    /// The value with all its digits, as a text of the language and its unit.
    pub fn exact(&self) -> (String, Option<String>) {
        let unit = Some(self.unit.clone()).filter(|own| !["", "1"].contains(&&**own));
        (self.value.to_string(), unit)
    }
}

impl Design {
    /// Where the parameters are, in one line.
    pub fn said(&self) -> String {
        let own = self.parameters.iter().map(|own| format!("{} = {}", own.name, own.chosen()));
        own.collect::<Vec<_>>().join(", ")
    }

    /// The limits that decide, or that are not kept.
    pub fn deciding(&self) -> String {
        let own = self.limits.iter().filter(|own| own.decides || !own.kept);
        let own =
            own.map(
                |own| {
                    if own.kept { own.limit.clone() } else { format!("{} (not kept)", own.limit) }
                },
            );
        own.collect::<Vec<_>>().join(", ")
    }

    /// How the goals react to parameters, other choices and limits.
    pub fn reactions(&self) -> Vec<String> {
        let mut all = Vec::new();
        for own in &self.parameters {
            if !own.slopes.is_empty() {
                let slopes = own.slopes.iter().zip(&self.goals);
                let slopes = slopes.map(|(slope, goal)| {
                    slope.map_or("unknown".to_owned(), |own| difference(own, &goal.unit))
                });
                let slopes = slopes.collect::<Vec<_>>().join(" and ");
                all.push(format!("{} by {} more: goal {slopes}", own.name, one(&own.unit)));
            }
            for other in &own.neighbours {
                let value =
                    other.part.clone().unwrap_or_else(|| quantity(Some(other.value), &own.unit));
                let goals = other.goals.iter().zip(&self.goals);
                let goals: Vec<String> =
                    goals.map(|(value, goal)| quantity(*value, &goal.unit)).collect();
                let result = match (&goals[..], other.kept) {
                    ([], _) => "no result".to_owned(),
                    (goals, true) => format!("goal {}", goals.join(" and ")),
                    (goals, false) => format!("goal {}, misses a limit", goals.join(" and ")),
                };
                all.push(format!("{} = {value}: {result}", own.name));
            }
        }
        for own in &self.limits {
            if let Some(price) = own.price.filter(|price| *price != 0.0)
                && let Some(goal) = self.goals.first()
            {
                let price = difference(price, &goal.unit);
                all.push(format!("{}, with {} more: goal {price}", own.limit, one(&own.unit)));
            }
        }
        all
    }
}

impl Answer {
    /// ` in heavy`, or nothing if there are no cases. Without one it is a mean.
    pub fn in_case(&self, case: Option<usize>) -> String {
        match &self.cases[..] {
            [] => String::new(),
            [one] if one.is_empty() => String::new(),
            all => match case.and_then(|own| all.get(own)) {
                Some(name) => format!(" in {name}"),
                None => " on average".to_owned(),
            },
        }
    }

    /// What the answer is, as a title.
    pub fn title(&self) -> String {
        match &self.designs[..] {
            [one] if one.kept && one.limits.is_empty() => "The best design".to_owned(),
            [one] if one.kept => "The best design that keeps all limits".to_owned(),
            [_] => "No design was found that keeps all limits. The closest one".to_owned(),
            all => {
                let count = all.len();
                format!("{count} designs, of which none is better than another in both goals")
            }
        }
    }

    /// Whether everything was computed, and how the search ended.
    pub fn history(&self) -> Vec<String> {
        let count =
            |own: &str| plural(self.coverage.count.unwrap_or_default(), own, "combinations");
        let mut all = vec![match &*self.coverage.kind {
            "all" => {
                format!("All {} were computed, so no better one exists.", count("combination"))
            }
            "each" => format!(
                "Searched for each of {}, so a better design can exist.",
                count("combination")
            ),
            _ => "Searched, so a better design can exist.".to_owned(),
        }];
        if self.coverage.kind != "all" {
            all.push(format!(
                "{} of {} ended at a design as good as this.",
                self.reached,
                plural(self.starts, "search", "searches")
            ));
        }
        let ended = match &*self.ending {
            "complete" => "The search is complete.",
            "settled" => "The search ended because nothing better was near.",
            "runs-used" => "The search ended because it had used all its runs.",
            "stopped" => "The search was ended early.",
            _ => "The search ended.",
        };
        all.push(ended.to_owned());
        all.push(format!("{}, of which {} failed.", plural(self.runs, "run", "runs"), self.failed));
        all
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_are_those_of_the_command_line() {
        for (value, expected) in [
            (0.0, "0"),
            (-2.5, "-2.5"),
            (12.345_678, "12.3457"),
            (0.1 + 0.2, "0.3"),
            (100.0, "100"),
            (1e6, "1e6"),
            (1.5e-7, "1.5e-7"),
        ] {
            assert_eq!(short(value), expected);
        }
        assert_eq!((&*quantity(None, "s"), &*quantity(Some(2.0), "1")), ("never", "2"));
    }

    #[test]
    fn a_design_says_what_it_reacts_to() {
        let text = r#"{"kept": true, "parameters": [
            {"name": "d", "unit": "mm", "value": 3, "part": null, "at": "lowest", "slopes": [-0.5, null], "neighbours": []},
            {"name": "n", "unit": "1", "value": 2, "part": null, "at": null, "slopes": [], "neighbours":
                [{"value": 3, "part": null, "goals": [4, 5], "kept": false}, {"value": 1, "part": null, "goals": [], "kept": false}]}],
            "goals": [{"goal": "smallest m", "unit": "kg", "value": 1, "case": 0, "readings": []},
                {"goal": "largest T", "unit": "s", "value": null, "case": null, "readings": []}],
            "limits": [{"limit": "x <= 3 m", "unit": "m", "kept": true, "case": 0, "margin": 0, "decides": true, "price": 2, "readings": []}]}"#;
        let own: Design = serde_json::from_str(text).unwrap();
        assert_eq!(own.said(), "d = 3 mm, n = 2");
        assert_eq!(own.deciding(), "x <= 3 m");
        assert_eq!(
            own.reactions(),
            [
                "d by 1 mm more: goal -0.5 kg and unknown",
                "n = 3: goal 4 kg and 5 s, misses a limit",
                "n = 1: no result",
                "x <= 3 m, with 1 m more: goal +2 kg"
            ]
        );
    }
}
