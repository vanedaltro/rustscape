//! Answers about designs for people and for programs.

use std::fmt::Write;

use serde_json::{Value, json};

use super::{DesignQuestion, Scale};
use crate::session::{
    Coverage, Ending, FoundDesign, FoundParameter, Neighbour, Optimum, RangeEnd, Reading, severity,
};
use crate::{Diagnostic, Origin};

/// How an answer about a design is written.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum AnswerFormat {
    /// Lines for people.
    Text,
    /// A line for each design.
    Csv,
    /// Everything that is known; `docs/command-line.md` describes it.
    Json,
}

/// An answer with what is needed to write it.
pub(super) struct Answer<'a> {
    pub question: &'a DesignQuestion,
    pub found: &'a Optimum,
}

/// A number with as many digits as a person needs.
pub(in crate::session) fn short(value: f64) -> String {
    let text = format!("{value:.5e}");
    let Some((digits, power)) = text.split_once('e') else { return text };
    let digits = if digits.contains('.') {
        digits.trim_end_matches('0').trim_end_matches('.')
    } else {
        digits
    };
    match power.parse::<i32>() {
        // Rounded already, so that the shortest text has at most six digits.
        Ok(-3..=5) => format!("{digits}e{power}").parse::<f64>().unwrap_or(value).to_string(),
        _ => format!("{digits}e{power}"),
    }
}

/// A field of a table, in quotes if necessary.
pub(super) fn quote(text: &str) -> String {
    if text.contains([',', '"', '\n', '\r']) {
        format!("\"{}\"", text.replace('"', "\"\""))
    } else {
        text.to_owned()
    }
}

/// A value for people with its unit.
pub fn quantity(value: Option<f64>, scale: &Scale) -> String {
    match (value, &*scale.unit) {
        (None, _) => "never".to_owned(),
        (Some(value), "" | "1") => short(scale.show(value)),
        (Some(value), unit) => format!("{} {unit}", short(scale.show(value))),
    }
}

/// A difference for people with its sign and unit.
fn difference(value: f64, unit: &str) -> String {
    let sign = if value < 0.0 { "" } else { "+" };
    format!("{sign}{} {}", short(value), if unit == "1" { "" } else { unit }).trim_end().to_owned()
}

/// `1 N*s/m`, or `1` for a plain number.
fn one(unit: &str) -> String {
    if unit == "1" { "1".to_owned() } else { format!("1 {unit}") }
}

fn ending(own: Ending) -> &'static str {
    match own {
        Ending::Complete => "complete",
        Ending::Settled => "settled",
        Ending::RunsUsed => "runs-used",
        Ending::Stopped => "stopped",
        _ => "other",
    }
}

pub(in crate::session) fn plural(count: usize, one: &str) -> String {
    if count == 1 { format!("1 {one}") } else { format!("{count} {one}s") }
}

impl Answer<'_> {
    pub fn write(&self, format: AnswerFormat) -> String {
        match format {
            AnswerFormat::Text => self.to_text(),
            AnswerFormat::Csv => self.to_csv(),
            AnswerFormat::Json => self.to_json(),
        }
    }

    fn case(&self, case: usize) -> Option<&str> {
        self.question.problem.cases.get(case).map(|own| own.name.as_str())
    }

    /// ` in heavy`, or nothing if there are no cases.
    fn in_case(&self, case: Option<usize>) -> String {
        if self.question.problem.cases.is_empty() {
            return String::new();
        }
        match case.and_then(|case| self.case(case)) {
            Some(name) => format!(" in {name}"),
            None => " on average".to_owned(),
        }
    }

    /// The lines about designs, what decides, and how they were found.
    fn to_text(&self) -> String {
        let mut text = String::new();
        if let [best] = self.found.designs.as_slice() {
            text += match (best.kept, self.found.conflict.is_empty()) {
                (true, _) if best.limits.is_empty() => "The best design:\n",
                (true, _) => "The best design that keeps all limits:\n",
                (false, _) => "No design was found that keeps all limits. The closest one:\n",
            };
            self.describe(&mut text, best);
        } else {
            let _ = writeln!(
                text,
                "{} designs, of which none is better than another in both goals:\n",
                self.found.designs.len()
            );
            self.table(&mut text);
        }
        if !self.found.conflict.is_empty() {
            text += "\nThese limits cannot be kept together with the given choices:\n";
            for position in &self.found.conflict {
                let _ = writeln!(text, "  {}", self.question.limits[*position].0);
            }
        }
        text += "\nHow it was found:\n";
        self.history(&mut text);
        text
    }

    fn describe(&self, text: &mut String, design: &FoundDesign) {
        for (own, scale) in design.parameters.iter().zip(&self.question.parameters) {
            let end = match own.at {
                Some(RangeEnd::Lower) => ", the lowest value allowed",
                Some(RangeEnd::Upper) => ", the highest value allowed",
                None => "",
            };
            let _ = writeln!(text, "  {} = {}{end}", own.name, chosen(own, scale));
        }
        text.push_str(if design.goals.len() == 1 { "\nGoal:\n" } else { "\nGoals:\n" });
        for (own, (name, scale)) in design.goals.iter().zip(&self.question.goals) {
            let (value, case) = (quantity(own.value, scale), self.in_case(own.case));
            let _ = writeln!(text, "  {name}: {value}{case}");
        }
        if !design.limits.is_empty() {
            text.push_str("\nLimits:\n");
        }
        for (own, (name, scale)) in design.limits.iter().zip(&self.question.limits) {
            let state = match (own.kept, own.decides) {
                (false, _) => ", not kept",
                (true, true) => ", decides",
                (true, false) => "",
            };
            let value = quantity(own.readings[own.case].value, scale);
            let _ = writeln!(text, "  {name}: {value}{}{state}", self.in_case(Some(own.case)));
        }
        let reactions = self.reactions(design);
        if !reactions.is_empty() {
            let _ = write!(text, "\nIf something changes:\n{reactions}");
        }
    }

    /// How goals react to parameters, other choices and limits.
    fn reactions(&self, design: &FoundDesign) -> String {
        let mut text = String::new();
        let goals = &self.question.goals;
        for (own, scale) in design.parameters.iter().zip(&self.question.parameters) {
            if !own.slopes.is_empty() {
                let slopes = own.slopes.iter().zip(goals).map(|(slope, (_, goal))| {
                    difference(goal.difference(*slope) / scale.difference(1.0), &goal.unit)
                });
                let slopes = slopes.collect::<Vec<_>>().join(" and ");
                let unit = one(&scale.unit);
                let _ = writeln!(text, "  {} by {unit} more: goal {slopes}", own.name);
            }
            for other in &own.neighbours {
                let value = match &other.part {
                    Some(part) => part.clone(),
                    None => quantity(Some(other.value), scale),
                };
                let _ = writeln!(text, "  {} = {value}: {}", own.name, self.instead(other));
            }
        }
        for (own, (name, scale)) in design.limits.iter().zip(&self.question.limits) {
            if let Some(price) = own.price.filter(|price| *price != 0.0) {
                let (_, goal) = &goals[0];
                let price = goal.difference(price) / scale.difference(1.0);
                let price = difference(price, &goal.unit);
                let unit = one(&scale.unit);
                let _ = writeln!(text, "  {name}, with {unit} more: goal {price}");
            }
        }
        text
    }

    /// What another choice would lead to.
    fn instead(&self, other: &Neighbour) -> String {
        if other.goals.is_empty() {
            return "no result".to_owned();
        }
        let goals = other.goals.iter().zip(&self.question.goals);
        let goals: Vec<String> =
            goals.map(|(value, (_, scale))| quantity(Some(*value), scale)).collect();
        let kept = if other.kept { "" } else { ", misses a limit" };
        format!("goal {}{kept}", goals.join(" and "))
    }

    /// A line for each design.
    fn table(&self, text: &mut String) {
        let title = |name: &str, unit: &str| match unit {
            "" | "1" => name.to_owned(),
            _ => format!("{name} [{unit}]"),
        };
        let mut titles = Vec::new();
        for (own, scale) in self.found.best().parameters.iter().zip(&self.question.parameters) {
            titles.push(title(&own.name, &scale.unit));
        }
        titles.extend(self.question.goals.iter().map(|(name, scale)| title(name, &scale.unit)));
        titles.push("limits that decide".to_owned());
        let mut rows = vec![titles];
        for design in &self.found.designs {
            let mut row = Vec::new();
            for (own, scale) in design.parameters.iter().zip(&self.question.parameters) {
                row.push(own.part.clone().unwrap_or_else(|| short(scale.show(own.value))));
            }
            for (own, (_, scale)) in design.goals.iter().zip(&self.question.goals) {
                row.push(own.value.map_or("never".into(), |value| short(scale.show(value))));
            }
            let limits = design.limits.iter().zip(&self.question.limits);
            let limits =
                limits.filter(|(own, _)| own.decides || !own.kept).map(|(own, (name, _))| {
                    if own.kept { name.clone() } else { format!("{name} (not kept)") }
                });
            let limits = limits.collect::<Vec<_>>().join(", ");
            row.push(if limits.is_empty() { "-".to_owned() } else { limits });
            rows.push(row);
        }
        let last = rows[0].len() - 1;
        let width = |column: usize| {
            rows.iter().map(|row| row[column].chars().count()).max().unwrap_or_default()
        };
        let widths: Vec<usize> = (0..last).map(width).collect();
        for row in &rows {
            let mut line = String::from("  ");
            for (field, width) in row.iter().zip(&widths) {
                let _ = write!(line, "{field:>width$}  ");
            }
            let _ = writeln!(text, "{line}{}", row[last]);
        }
    }

    /// How the search went, for people.
    fn history(&self, text: &mut String) {
        let found = self.found;
        let coverage = match found.coverage {
            Coverage::All(count) => format!("all {} were computed", plural(count, "combination")),
            Coverage::Each(count) => {
                format!("searched for each of {}", plural(count, "combination"))
            }
            _ => "searched, so a better design can exist".to_owned(),
        };
        let _ = writeln!(text, "  {coverage}");
        if !matches!(found.coverage, Coverage::All(_)) {
            let _ = writeln!(
                text,
                "  {} of {} ended at a design as good as this",
                found.reached,
                plural(found.starts, "search").replace("searchs", "searches")
            );
        }
        let ended = match found.ending {
            Ending::Complete => "the search is complete",
            Ending::Settled => "the search ended because nothing better was near",
            Ending::RunsUsed => "the search ended because it had used all its runs",
            Ending::Stopped => "the search was stopped",
            _ => "the search ended",
        };
        let _ = writeln!(text, "  {ended}");
        let _ = writeln!(text, "  {}, of which {} failed", plural(found.runs, "run"), found.failed);
    }

    /// A line for each design with its parameters, goals and what limits measure.
    fn to_csv(&self) -> String {
        let title = |name: &str, unit: &str| match unit {
            "" => quote(name),
            _ => quote(&format!("{name} [{unit}]")),
        };
        let mut titles = Vec::new();
        for (own, scale) in self.found.best().parameters.iter().zip(&self.question.parameters) {
            titles.push(title(&own.name, &scale.unit));
        }
        for (name, scale) in self.question.goals.iter().chain(&self.question.limits) {
            titles.push(title(name, &scale.unit));
        }
        titles.extend(["kept".to_owned(), "decides".to_owned()]);
        let mut text = titles.join(",") + "\n";
        for design in &self.found.designs {
            let mut row = Vec::new();
            for (own, scale) in design.parameters.iter().zip(&self.question.parameters) {
                let part = own.part.as_deref().map(quote);
                row.push(part.unwrap_or_else(|| format!("{:?}", scale.show(own.value))));
            }
            let goals = design.goals.iter().map(|own| own.value);
            let limits = design.limits.iter().map(|own| own.readings[own.case].value);
            let scales = self.question.goals.iter().chain(&self.question.limits);
            for (value, (_, scale)) in goals.chain(limits).zip(scales) {
                row.push(value.map_or_else(String::new, |own| format!("{:?}", scale.show(own))));
            }
            let limits = design.limits.iter().zip(&self.question.limits);
            let names = limits.filter(|(own, _)| own.decides).map(|(_, (name, _))| name.as_str());
            row.push(design.kept.to_string());
            row.push(quote(&names.collect::<Vec<_>>().join("; ")));
            text += &(row.join(",") + "\n");
        }
        text
    }

    /// Everything that is known, for programs.
    fn to_json(&self) -> String {
        let found = self.found;
        let coverage = match found.coverage {
            Coverage::All(count) => json!({ "kind": "all", "count": count }),
            Coverage::Each(count) => json!({ "kind": "each", "count": count }),
            _ => json!({ "kind": "searched", "count": null }),
        };
        let failures: Vec<Value> = found
            .failures
            .iter()
            .map(|own| {
                let values = own.values.iter().zip(&self.question.parameters);
                let values: Vec<f64> = values.map(|(own, scale)| scale.show(*own)).collect();
                let errors: Vec<Value> = own.errors.iter().map(machine_readable).collect();
                json!({ "values": values, "case": own.case, "errors": errors })
            })
            .collect();
        let cases: Vec<&str> =
            self.question.problem.cases.iter().map(|own| own.name.as_str()).collect();
        let all = json!({
            "version": 1,
            "kept": found.kept(),
            "ending": ending(found.ending),
            "coverage": coverage,
            "starts": found.starts,
            "reached": found.reached,
            "runs": found.runs,
            "failed": found.failed,
            "cases": cases,
            "conflict": found.conflict,
            "designs": found.designs.iter().map(|own| self.design(own)).collect::<Vec<_>>(),
            "failures": failures,
            "notes": found.notes.iter().map(machine_readable).collect::<Vec<_>>(),
        });
        serde_json::to_string_pretty(&all).unwrap_or_default() + "\n"
    }

    fn design(&self, design: &FoundDesign) -> Value {
        let question = self.question;
        let readings = |all: &[Reading], scale: &Scale| -> Vec<Value> {
            let shown = |own: &Reading| json!({ "value": own.value.map(|value| scale.show(value)), "time": own.time });
            all.iter().map(shown).collect()
        };
        let parameters = design.parameters.iter().zip(&question.parameters);
        let parameters = parameters.map(|(own, scale)| {
            let slopes = own.slopes.iter().zip(&question.goals);
            let slopes: Vec<f64> = slopes
                .map(|(own, (_, goal))| goal.difference(*own) / scale.difference(1.0))
                .collect();
            let neighbour = |own: &Neighbour| {
                let goals = own.goals.iter().zip(&question.goals);
                let goals: Vec<f64> = goals.map(|(own, (_, scale))| scale.show(*own)).collect();
                let value = scale.show(own.value);
                json!({ "value": value, "part": own.part, "goals": goals, "kept": own.kept })
            };
            json!({
                "name": own.name,
                "unit": scale.unit,
                "value": scale.show(own.value),
                "part": own.part,
                "at": own.at.map(|own| match own {
                    RangeEnd::Lower => "lowest",
                    RangeEnd::Upper => "highest",
                }),
                "slopes": slopes,
                "neighbours": own.neighbours.iter().map(neighbour).collect::<Vec<_>>(),
            })
        });
        let goals = design.goals.iter().zip(&question.goals).map(|(own, (name, scale))| {
            json!({
                "goal": name,
                "unit": scale.unit,
                "value": own.value.map(|value| scale.show(value)),
                "case": own.case,
                "readings": readings(&own.readings, scale),
            })
        });
        let limits = design.limits.iter().zip(&question.limits).map(|(own, (name, scale))| {
            let (_, goal) = &question.goals[0];
            let price = own.price.map(|own| goal.difference(own) / scale.difference(1.0));
            json!({
                "limit": name,
                "unit": scale.unit,
                "kept": own.kept,
                "case": own.case,
                "margin": own.margin.map(|own| scale.difference(own)),
                "decides": own.decides,
                "price": price,
                "readings": readings(&own.readings, scale),
            })
        });
        json!({
            "kept": design.kept,
            "parameters": parameters.collect::<Vec<_>>(),
            "goals": goals.collect::<Vec<_>>(),
            "limits": limits.collect::<Vec<_>>(),
        })
    }
}

/// A message as described in `docs/command-line.md`.
pub(in crate::session) fn machine_readable(message: &Diagnostic) -> Value {
    let labels: Vec<Value> = message
        .labels
        .iter()
        .map(|(origin, text)| match origin {
            Origin::Source { file, line, column } => {
                json!({ "file": &**file, "line": line, "column": column, "text": text })
            }
            Origin::Generated { .. } => {
                let text = format!("{origin}: {text}");
                json!({ "file": null, "line": null, "column": null, "text": text })
            }
        })
        .collect();
    json!({
        "severity": severity(message),
        "code": message.code.as_deref(),
        "message": message.message,
        "labels": labels,
        "excerpt": message.excerpt.as_deref(),
        "help": message.help.as_deref(),
    })
}

/// The value of a parameter for people, or the name of the part.
fn chosen(own: &FoundParameter, scale: &Scale) -> String {
    own.part.clone().unwrap_or_else(|| quantity(Some(own.value), scale))
}

#[cfg(test)]
mod tests {
    use super::short;

    #[test]
    fn numbers_for_people_are_short() {
        for (value, expected) in [
            (0.0, "0"),
            (-2.5, "-2.5"),
            (0.001, "0.001"),
            (12.345_678, "12.3457"),
            (0.1 + 0.2, "0.3"),
            (123_456.7, "123457"),
            (1e6, "1e6"),
            (1.5e-7, "1.5e-7"),
        ] {
            assert_eq!(short(value), expected);
        }
    }
}
