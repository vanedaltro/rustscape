//! Whole models that show how parts of the library are used.

use std::collections::BTreeSet;
use std::path::Path;

use rustscape::compiler::{Options, compile};
use rustscape::language::model::Project;
use rustscape::language::syntax::ast::{Definition, Expr, ExprKind, File, MemberClass, Section};
use rustscape::solver::{Settings, Simulator};
use rustscape::units::{Registry, Temperature, Unit};

use crate::library::{Library, names, parsed, read};

/// A value that a variable must have at the end of a run.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Expectation {
    /// The name of the variable.
    pub variable: String,
    /// The number as it was written. Its last digit says how exact it is.
    pub value: String,
    /// The unit, or nothing.
    pub unit: String,
}

/// A model with a duration and results. Two kinds of lines in the comment
/// after the header of its component say them:
///
/// ```text
/// % Run: 20 ms
/// % Expect: meter.V = 3.30 V
/// ```
#[derive(Debug, Clone)]
pub struct Example {
    /// The name of the component.
    pub name: String,
    /// The path of the file below `examples`.
    pub path: String,
    /// What it shows, in a few words.
    pub title: String,
    /// The text of the file without the lines about the run.
    pub text: String,
    /// The full names of the library components in it.
    pub uses: BTreeSet<String>,
    /// How long it runs, such as `20 ms`.
    pub duration: String,
    /// The results.
    pub expected: Vec<Expectation>,
}

/// A number and a unit.
fn quantity(text: &str) -> (&str, &str) {
    let (number, unit) = text.trim().split_once(' ').unwrap_or((text.trim(), ""));
    (number, unit.trim())
}

/// One in the last written digit of a number.
fn last_digit(number: &str) -> f64 {
    let (digits, exponent) = number.split_once(['e', 'E']).unwrap_or((number, "0"));
    let decimals = digits.split_once('.').map_or(0, |(_, decimals)| decimals.len());
    let exponent = exponent.parse::<i32>().unwrap_or(0);
    10.0_f64.powi(exponent - i32::try_from(decimals).unwrap_or(0))
}

/// The unit of a quantity, where nothing means a plain number.
fn parse_unit(unit: &str) -> Result<Unit, String> {
    let unit = if unit.is_empty() { "1" } else { unit };
    Registry::standard().parse(unit).map_err(|error| error.to_string())
}

/// A quantity in SI units, and how far a result may be from it: half of one in
/// its last digit, so that it is what the result is rounded to.
fn in_si(number: &str, unit: &str) -> Result<(f64, f64), String> {
    let value: f64 = number.parse().map_err(|_| format!("`{number}` is not a number"))?;
    let unit = parse_unit(unit)?;
    let si = |value| unit.to_si(value, Temperature::Absolute);
    // Results exactly in the middle may be rounded either way.
    let allowed = 0.500_001 * last_digit(number);
    Ok((si(value), (si(value + allowed) - si(value)).abs()))
}

/// The full name behind one in a file.
fn resolve(name: &str, file: &File, library: &Library) -> Option<String> {
    if library.contains(name) {
        return Some(name.to_owned());
    }
    let mut wide = None;
    for import in &file.imports {
        let path = import.path.text();
        if import.wildcard {
            wide = wide.or(Some(format!("{path}.{name}")).filter(|full| library.contains(full)));
        } else {
            let own = import.alias.as_ref().or(import.path.names.last());
            if own.is_some_and(|own| own.text == name) && library.contains(&path) {
                return Some(path);
            }
        }
    }
    wide
}

/// A name with dots, as in `foundation.signal.sources.step`.
fn dotted(expr: &Expr) -> Option<String> {
    match &expr.kind {
        ExprKind::Name(name) => Some(name.clone()),
        ExprKind::Field(object, name) => Some(format!("{}.{}", dotted(object)?, name.text)),
        ExprKind::Call(callee, arguments) => {
            let callee = dotted(callee)?;
            let repeated = arguments.first().filter(|_| callee == "repmat");
            repeated.map_or(Some(callee), |argument| dotted(&argument.value))
        }
        _ => None,
    }
}

impl Example {
    pub(crate) fn read(root: &Path, path: &Path, library: &Library) -> Result<Self, String> {
        let (_, file) = parsed(path)?;
        let at = |message: &str| format!("{}: {message}", path.display());
        let Some(Definition::Component(component)) = &file.definition else {
            return Err(at("an example must be a component"));
        };
        let mut uses = BTreeSet::new();
        for section in &component.sections {
            let Section::Members(section) = section else { continue };
            if section.class == MemberClass::Components {
                let values = section.members.iter().filter_map(|member| member.value.as_ref());
                uses.extend(values.filter_map(|v| resolve(&dotted(v)?, &file, library)));
            }
        }
        let (mut duration, mut expected) = (None, Vec::new());
        for comment in &component.description {
            if let Some(text) = comment.text.strip_prefix("Run:") {
                duration = Some(text.trim().to_owned());
            }
            if let Some(text) = comment.text.strip_prefix("Expect:") {
                let parts = text.split_once('=');
                let (variable, value) =
                    parts.ok_or_else(|| at("`Expect:` needs `name = value`"))?;
                let (value, unit) = quantity(value);
                expected.push(Expectation {
                    variable: variable.trim().to_owned(),
                    value: value.to_owned(),
                    unit: unit.to_owned(),
                });
            }
        }
        let title = component.description.first().map(|comment| comment.text.clone());
        let own = |line: &&str| !["% Run:", "% Expect:"].iter().any(|s| line.starts_with(s));
        if expected.is_empty() {
            return Err(at("an example needs a line `% Expect: name = value`"));
        }
        Ok(Self {
            name: component.name.text.clone(),
            path: format!("{}.scape", names(root, path).join("/")),
            title: title.ok_or_else(|| at("an example needs a title in a comment"))?,
            text: read(path)?
                .lines()
                .filter(own)
                .collect::<Vec<_>>()
                .join("\n")
                .replace("%\n  ", "  "),
            uses,
            duration: duration.ok_or_else(|| at("an example needs a line `% Run: 1 s`"))?,
            expected,
        })
    }

    /// Builds the model, runs it and compares the results.
    ///
    /// # Errors
    ///
    /// Says what cannot be built, run or found, and which result differs.
    pub fn run(&self) -> Result<(), String> {
        let joined = |errors: Vec<rustscape::Diagnostic>| {
            let errors: Vec<_> = errors.iter().map(ToString::to_string).collect();
            format!("{}: {}", self.path, errors.join("\n"))
        };
        let project = Project::new().source(format!("{}.scape", self.name), self.text.clone());
        let model = project.model(&self.name, &[]).map_err(joined)?;
        if !model.warnings.is_empty() {
            return Err(joined(model.warnings));
        }
        let compiled = compile(&model, &Options::default()).map_err(joined)?;
        let settings = Settings { relative_tolerance: 1e-7, ..Settings::default() };
        let mut run = Simulator::new(compiled.into(), settings).map_err(joined)?;
        let (number, unit) = quantity(&self.duration);
        run.advance(in_si(number, unit)?.0).map_err(joined)?;
        let mut problems = Vec::new();
        for Expectation { variable, value, unit } in &self.expected {
            let model = run.model().model();
            let own = model.variable(variable).map(|id| &model.variables[id.index()].unit);
            let given = parse_unit(unit)?;
            if let Some(own) = own.filter(|own| !own.is_commensurate(&given)) {
                problems.push(format!("{}: `{variable}` is in {own}, not {unit}", self.path));
                continue;
            }
            let (wanted, allowed) = in_si(value, unit)?;
            match run.value(variable) {
                Some(found) if (found - wanted).abs() <= allowed => {}
                Some(found) => {
                    let (path, scale) = (&self.path, in_si("1", unit)?.0 - in_si("0", unit)?.0);
                    let found = (found - in_si("0", unit)?.0) / scale;
                    problems.push(format!("{path}: `{variable}` is {found} {unit}, not {value}"));
                }
                None => problems.push(format!("{}: there is no `{variable}`", self.path)),
            }
        }
        if problems.is_empty() { Ok(()) } else { Err(problems.join("\n")) }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_last_digit_says_how_exact_a_number_is() {
        for (number, digit) in [("3.30", 0.01), ("12", 1.0), ("-1.5e-3", 1e-4), ("2e3", 1e3)] {
            assert!((last_digit(number) / digit - 1.0).abs() < 1e-12, "{number}");
        }
        assert_eq!(in_si("20", "ms").unwrap().0, 0.02);
        assert!(in_si("x", "ms").is_err() && in_si("1", "nonsense").is_err());
    }
}
