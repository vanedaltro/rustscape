//! Values that the user gives for a whole model.

use rustscape_ir::{Diagnostic, Origin};
use rustscape_units::Temperature;

use super::elaborate;
use super::functions::{Item, canonical};
use super::index::Index;
use super::inside::{self, Inside};
use super::report::{Outcome, Reported};
use super::session::{Given, GivenTarget, GivenValue, Session, Start};
use super::term::Run;
use crate::spelling::closest;
use crate::syntax::ast::{Definition, MemberClass};
use crate::value::{Evaluator, Value};

/// The name that messages use for the text of overrides.
const FILE: &str = "override";

/// Splits `4.7 kOhm` into a number and a unit.
fn number_with_unit(text: &str) -> Option<(f64, &str)> {
    let text = text.trim();
    // The longest number wins, so that `1e3 V` is not `1` in `e3 V`.
    let ends = (1..=text.len()).rev().filter(|end| text.is_char_boundary(*end));
    let mut numbers =
        ends.filter(|end| text[..*end].ends_with(|c: char| c.is_ascii_digit() || c == '.'));
    let (end, number) = numbers.find_map(|end| Some((end, text[..end].parse::<f64>().ok()?)))?;
    let unit = text[end..].trim();
    unit.starts_with(|c: char| c.is_alphabetic() || c == '%').then_some((number, unit))
}

pub(super) fn origin(name: &str) -> Origin {
    Origin::Source { file: format!("{FILE} of `{name}`").into(), line: 1, column: 1 }
}

impl Session<'_> {
    /// Reads the values that a user gives for members of a component.
    pub fn overrides(&mut self, file: usize, overrides: &[(&str, &str)]) -> Outcome<Given> {
        let mut given = Given { outermost: true, ..Given::default() };
        let outline = self.outline(file);
        let mut failed = false;
        for (name, text) in overrides {
            let path = inside::split(name);
            let part = outline.get(inside::array_of(&path[0]));
            if path.len() > 1 && part.is_some_and(|m| m.class == MemberClass::Components) {
                if given.inside.iter().any(|other| other.path == path) {
                    failed = true;
                    self.twice(name);
                }
                let (name, text) = ((*name).to_owned(), (*text).to_owned());
                given.inside.push(Inside { name, path, text });
                continue;
            }
            let (member, setting) = name.split_once('.').unwrap_or((name, ""));
            let variable = outline.get(member).is_some_and(|m| m.class == MemberClass::Variables);
            let result = match (setting, variable) {
                ("", false) => self.constant(file, name, text).map(|(value, origin)| {
                    let unit = value.as_quantity().map(|q| q.measure.unit().clone());
                    let dims = value.dims().to_vec();
                    let any_unit = outline.get(member).is_some_and(|m| m.any_unit);
                    let value = GivenValue { known: Some(value), dims, unit, any_unit, origin };
                    given.parameters.insert(member.to_owned(), value).is_some()
                }),
                ("" | "value", true) => {
                    self.target_value(file, name, text).map(|(value, origin)| {
                        let target = target(&mut given, member, origin);
                        target.value.replace(value).is_some()
                    })
                }
                ("priority", true) => self.target_priority(name, text).map(|priority| {
                    let target = target(&mut given, member, origin(name));
                    target.priority.replace(priority).is_some()
                }),
                _ => Err(self.unknown(name)),
            };
            match result {
                Err(Reported) => failed = true,
                Ok(false) => {}
                Ok(true) => {
                    failed = true;
                    self.twice(name);
                }
            }
        }
        if failed { Err(Reported) } else { Ok(given) }
    }

    /// Reports that a name has two values.
    pub fn twice(&mut self, name: &str) {
        let error = Diagnostic::error("duplicate-name", format!("`{name}` is set twice"));
        self.report(error.at(&origin(name), "set again here"));
    }

    fn unknown(&mut self, name: &str) -> Reported {
        let message = format!("`{name}` is no parameter or variable of the model");
        let error = Diagnostic::error("unknown-name", message);
        let help = "set `parameter`, `variable.value` or `variable.priority`, after the names of the \
                    parts that contain it";
        self.report(error.at(&origin(name), "is not known").help(help))
    }

    /// The value of a text such as `4.7 kOhm`, `{2, 'V'}` or `3*pi`.
    pub fn constant(&mut self, file: usize, name: &str, text: &str) -> Outcome<(Value, Origin)> {
        let at = origin(name);
        if let Some((number, unit)) = number_with_unit(text)
            // One unknown word is a mistake in the unit, not in an expression.
            && let Some(label) = match super::units().parse(unit) {
                Ok(parsed) => Some(parsed.to_string()),
                Err(_) => unit.chars().all(char::is_alphanumeric).then(|| unit.to_owned()),
            }
        {
            let mut evaluator = Evaluator::new(super::units());
            let value = evaluator.with_unit(&number.into(), &label, Temperature::Absolute);
            return value
                .map(|value| (value, at.clone()))
                .map_err(|problem| self.report(problem.locate(&at, &[]).with_excerpt(text)));
        }
        if let Some(member) = self.member_named(file, text.trim()) {
            return Ok((member?, at));
        }
        let value = evaluate(self, name, text)?;
        Ok((value, at))
    }

    /// The member of an enumeration that a full name such as
    /// `valves.position.open` stands for, if there is such an enumeration. An
    /// enumeration in the file of the component needs only its own name.
    fn member_named(&mut self, file: usize, text: &str) -> Option<Outcome<Value>> {
        let (owner, name) = text.rsplit_once('.')?;
        let mut local = self.index.files[file].ast.enumerations.iter();
        if let Some(local) = local.position(|e| e.name.text == owner) {
            return Some(self.member(Item { file, local: Some(local) }, name));
        }
        let (_, files) = self.index.names().find(|(other, _)| *other == owner)?;
        let [file] = files else { return None };
        if !matches!(self.index.files[*file].ast.definition, Some(Definition::Enumeration(_))) {
            return None;
        }
        Some(self.member(Item { file: *file, local: None }, name))
    }

    fn member(&mut self, item: Item, name: &str) -> Outcome<Value> {
        let members = self.members_of(item)?;
        if let Some(found) = members.iter().find(|member| *member.name == *name) {
            return Ok(canonical(&members, found));
        }
        let message = format!("enumeration has no member `{name}`");
        let error = Diagnostic::error("unknown-name", message);
        let names = members.iter().map(|member| &*member.name);
        Err(self.report(match closest(name, names) {
            Some(near) => error.help(format!("did you mean `{near}`?")),
            None => error,
        }))
    }

    fn target_value(&mut self, file: usize, name: &str, text: &str) -> Outcome<(Start, Origin)> {
        let (value, at) = self.constant(file, name, text)?;
        let Some(run) = Run::constants(&value, &at) else {
            let message = format!("`{name}` must be a number");
            let error = Diagnostic::error("type-mismatch", message);
            return Err(self.report(error.at(&at, format!("is {}", value.describe()))));
        };
        let (items, unit) = run.into_numbers(&at);
        let dims = items.dims().to_vec();
        Ok(((dims, items.into_items(), unit), at))
    }

    pub fn target_priority(&mut self, name: &str, text: &str) -> Outcome<rustscape_ir::Priority> {
        match text.trim().trim_start_matches("priority.") {
            "high" => Ok(rustscape_ir::Priority::High),
            "low" => Ok(rustscape_ir::Priority::Low),
            "none" => Ok(rustscape_ir::Priority::None),
            _ => {
                let message = format!("`{name}` must be `high`, `low` or `none`");
                let error = Diagnostic::error("type-mismatch", message);
                Err(self.report(error.at(&origin(name), format!("is `{text}`")).with_excerpt(text)))
            }
        }
    }
}

fn target<'g>(given: &'g mut Given, name: &str, origin: Origin) -> &'g mut GivenTarget {
    let empty = GivenTarget { value: None, priority: None, origin };
    given.targets.entry(name.to_owned()).or_insert(empty)
}

/// What stands before and after the text of an override, to make it a file.
const BEFORE: &str = "component override; parameters; value = ";
const AFTER: &str = "; end; end";

/// Evaluates a text that is a constant expression.
fn evaluate(session: &mut Session<'_>, name: &str, text: &str) -> Outcome<Value> {
    let file = format!("{FILE} of `{name}`");
    let index = Index::single(&file, &format!("{BEFORE}{text}{AFTER}"));
    let mut inner = Session::new(&index);
    let range = BEFORE.len()..BEFORE.len() + text.len();
    let result = elaborate::constant(&mut inner, range);
    let failed = result.is_err();
    // Places in the text itself, without what was put around it.
    let before = u32::try_from(BEFORE.chars().count()).unwrap_or(0);
    let mut reported = false;
    for mut message in inner.reports.into_list() {
        for (origin, _) in &mut message.labels {
            if let Origin::Source { column, .. } = origin {
                *column = column.saturating_sub(before).max(1);
            }
        }
        reported |= message.severity == rustscape_ir::Severity::Error;
        session.reports.push(message.with_excerpt(text));
    }
    if failed && !reported {
        let message = format!("the value of `{name}` is not a single expression");
        let error = Diagnostic::error("invalid-override", message).with_excerpt(text);
        session.report(error.at(&origin(name), "is something else"));
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn splits_numbers_and_units() {
        assert_eq!(number_with_unit("4.7 kOhm"), Some((4.7, "kOhm")));
        assert_eq!(number_with_unit(" -1e3V "), Some((-1000.0, "V")));
        assert_eq!(number_with_unit("5 m^2/s"), Some((5.0, "m^2/s")));
        assert_eq!(number_with_unit("2 1/s"), None);
        assert_eq!(number_with_unit("4.7"), None);
        assert_eq!(number_with_unit("inf"), None);
        assert_eq!(number_with_unit("{2, 'V'}"), None);
        assert_eq!(number_with_unit("\u{e9}"), None);
    }
}
