//! Questions about designs, as people write them in files and options, and answers
//! for people and programs.

pub(super) mod answer;
mod fit;
mod similar;

use std::collections::BTreeMap;

use serde_json::{Map, Value};

use super::{
    CompiledModel, DesignCase, DesignParameter, DesignProblem, DesignValues, Goal, Limit, Measure,
    MeasureKind, Model, Optimum, Outcome, Over, Part, Way,
};
use crate::Diagnostic;
use crate::units::{Registry, Temperature, Unit};

pub use answer::AnswerFormat;
#[cfg(feature = "site")]
pub(super) use answer::{machine_readable, plural};
pub(super) use answer::{quantity, short};
#[cfg(feature = "site")]
pub(super) use fit::chance_of_ratio;
pub use fit::{
    FitChecks, FitError, FitInput, FitPoint, FitQuestion, FitSeries, FitTexts, FitTrial,
    FittedSeries, FoundFit, PointUse, TrialChecks, TrialTexts,
};
pub(super) use similar::similar;

type Read<T> = Result<T, Diagnostic>;

/// An error about how a question is written. Others are about what the model does
/// not have.
fn badly_written(text: impl Into<String>) -> Diagnostic {
    Diagnostic::error("invalid-question", text)
}

fn wrong<T>(text: impl Into<String>) -> Read<T> {
    Err(badly_written(text))
}

/// A question about a design as texts, from options or a file. `docs/command-line.md`
/// describes how they are written, and the file.
///
/// ```
/// use rustscape::session::{
///     AnswerFormat, CompileOptions, DesignStudy, DesignTexts, Options, Project,
/// };
///
/// let text = "
/// component load
///   parameters
///     R = {1, 'Ohm'};
///   end
///   variables
///     P = {0, 'mW'};
///   end
///   equations
///     P == R*({1, 'V'}/(R + {50, 'Ohm'}))^2;
///   end
/// end";
/// let project = Project::from_text("load.scape", text);
/// let model = project.model(None, &[])?;
/// let compiled = model.compile(&CompileOptions::default())?;
///
/// let mut texts = DesignTexts::default();
/// texts.read(r#"{"vary": ["R = 0.001 .. 1 kOhm"], "goals": ["largest P"]}"#)?;
/// let question = texts.question(&model, &compiled, false)?;
/// let study = DesignStudy {
///     problem: question.problem().clone(),
///     run: Options::until(0.0),
///     ..DesignStudy::default()
/// };
/// let found = project.optimise(&study)?;
/// assert_eq!(question.write(&found, AnswerFormat::Csv).lines().next(), Some("R [Ohm],largest P [mW],kept,decides"));
/// assert!((found.best().value("R").unwrap() - 50.0).abs() < 1e-2);
/// # Ok::<(), rustscape::session::Error>(())
/// ```
#[derive(Debug, Clone, Default)]
pub struct DesignTexts {
    /// What can be chosen: texts, and objects with parts.
    vary: Vec<Value>,
    goals: Vec<String>,
    limits: Vec<String>,
    cases: Vec<String>,
}

impl DesignTexts {
    /// Adds what a file in JSON has.
    ///
    /// Numbers are read as exactly as `serde_json` does, so programs that need the
    /// last bit switch on its feature `float_roundtrip`.
    ///
    /// # Errors
    ///
    /// Fails if the text is no such file.
    pub fn read(&mut self, text: &str) -> Outcome<()> {
        let all: Map<String, Value> = match serde_json::from_str(text) {
            Ok(all) => all,
            Err(problem) => return Ok(wrong(format!("the file with the problem: {problem}"))?),
        };
        for (name, value) in all {
            let Value::Array(list) = value else {
                let text = format!("`{name}` in the file with the problem must be a list");
                return Ok(wrong(text)?);
            };
            let texts = || -> Read<Vec<String>> {
                let text = |own: &Value| match own {
                    Value::String(text) => Ok(text.clone()),
                    _ => wrong(format!("`{name}` in the file with the problem has only texts")),
                };
                list.iter().map(text).collect()
            };
            match &*name {
                "vary" => self.vary.extend(list),
                "goals" => self.goals.extend(texts()?),
                "limits" => self.limits.extend(texts()?),
                "cases" => self.cases.extend(texts()?),
                _ => {
                    return Ok(wrong(format!(
                        "`{name}` has no meaning in a file with a problem; there are `vary`, \
                         `goals`, `limits` and `cases`"
                    ))?);
                }
            }
        }
        Ok(())
    }

    /// Adds something that can be chosen, such as `damping = 1 .. 40 N*s/m`.
    pub fn vary(&mut self, text: impl Into<String>) {
        self.vary.push(Value::String(text.into()));
    }

    /// Adds a goal, such as `smallest max(x)`.
    pub fn goal(&mut self, text: impl Into<String>) {
        self.goals.push(text.into());
    }

    /// Adds a limit, such as `max(x) <= 1.05 m`.
    pub fn limit(&mut self, text: impl Into<String>) {
        self.limits.push(text.into());
    }

    /// Adds a case, such as `heavy: load = 5 kg`.
    pub fn case(&mut self, text: impl Into<String>) {
        self.cases.push(text.into());
    }

    /// How many choices and goals there are.
    #[must_use]
    pub fn counts(&self) -> (usize, usize) {
        (self.vary.len(), self.goals.len())
    }

    /// Whether there are goals or cases, which a search for a site has from its table.
    #[cfg(feature = "site")]
    pub(super) fn has_goals_or_cases(&self) -> bool {
        !(self.goals.is_empty() && self.cases.is_empty())
    }

    /// The question for a model. With `only_si`, answers are in SI units and not in
    /// those of the declarations.
    ///
    /// # Errors
    ///
    /// Fails with the code `invalid-question` if a text is not written like a
    /// question, and with others if it does not fit the model.
    pub fn question(
        &self,
        model: &Model,
        compiled: &CompiledModel,
        only_si: bool,
    ) -> Outcome<DesignQuestion> {
        Ok(Names::new(model, compiled, only_si).question(self)?)
    }
}

/// The unit of something and how its values are shown.
#[derive(Debug, Clone)]
pub(super) struct Scale {
    pub unit: String,
    own: Option<Unit>,
}

impl Scale {
    /// Of numbers that are shown as they are.
    fn plain(unit: &str) -> Self {
        Self { unit: unit.to_owned(), own: None }
    }

    fn new(own: &Unit, si: &str, only_si: bool) -> Self {
        if only_si {
            return Self::plain(si);
        }
        Self { unit: own.to_string(), own: Some(own.clone()) }
    }

    /// Converts a value from SI units.
    pub fn show(&self, value: f64) -> f64 {
        self.own.as_ref().map_or(value, |own| own.from_si(value, kind(own, own)))
    }

    /// Converts a difference of two values from SI units.
    pub fn difference(&self, value: f64) -> f64 {
        self.own.as_ref().map_or(value, |own| own.from_si(value, Temperature::Difference))
    }
}

/// Whether a conversion between two units is about differences.
fn kind(from: &Unit, to: &Unit) -> Temperature {
    if [from, to].iter().any(|unit| unit.to_string().starts_with("delta")) {
        Temperature::Difference
    } else {
        Temperature::Absolute
    }
}

/// What can be named in a question, with units.
pub(super) struct Names {
    registry: Registry,
    /// The declared unit and the text of the SI unit.
    units: BTreeMap<String, (Unit, String)>,
    only_si: bool,
}

/// A question about a design of a certain model, and how to show its answer.
#[derive(Debug, Clone)]
pub struct DesignQuestion {
    problem: DesignProblem,
    /// For each parameter.
    parameters: Vec<Scale>,
    goals: Vec<(String, Scale)>,
    limits: Vec<(String, Scale)>,
}

impl DesignQuestion {
    /// The question for [`DesignStudy::problem`](super::DesignStudy::problem).
    #[must_use]
    pub fn problem(&self) -> &DesignProblem {
        &self.problem
    }

    /// The units in which the answer has parameters, goals and limits, in this
    /// order. That of a choice of parts is empty.
    #[must_use]
    pub fn units(&self) -> [Vec<String>; 3] {
        let units = |list: &[(String, Scale)]| -> Vec<String> {
            list.iter().map(|(_, own)| own.unit.clone()).collect()
        };
        let parameters = self.parameters.iter().map(|own| own.unit.clone());
        [parameters.collect(), units(&self.goals), units(&self.limits)]
    }

    /// A value of a parameter in the unit of the answer.
    ///
    /// # Panics
    ///
    /// Panics if there is no parameter with this position.
    #[must_use]
    pub fn parameter(&self, position: usize, value: f64) -> f64 {
        self.parameters[position].show(value)
    }

    /// A value of a goal in the unit of the answer.
    ///
    /// # Panics
    ///
    /// Panics if there is no goal with this position.
    #[must_use]
    pub fn goal(&self, position: usize, value: f64) -> f64 {
        self.goals[position].1.show(value)
    }

    /// The same question about another problem with one goal, which has a name for people
    /// and the unit of a variable.
    #[cfg(feature = "site")]
    pub(super) fn with_goal(
        self,
        problem: DesignProblem,
        name: String,
        variable: &str,
        compiled: &CompiledModel,
    ) -> Outcome<Self> {
        let known = compiled.variables();
        let own = known.iter().find(|own| own.name == variable);
        let own = own.map(|own| Ok::<_, Diagnostic>((super::quantity::parse(&own.unit)?, own)));
        let scale = own.transpose()?.map(|(unit, own)| Scale::new(&unit, &own.si_unit, false));
        let goals = vec![(name, scale.unwrap_or_else(|| Scale::plain("W")))];
        Ok(Self { problem, goals, ..self })
    }

    /// Writes an answer to this question.
    #[must_use]
    pub fn write(&self, found: &Optimum, format: AnswerFormat) -> String {
        answer::Answer { question: self, found }.write(format)
    }
}

impl Names {
    pub fn new(model: &Model, compiled: &CompiledModel, only_si: bool) -> Self {
        let registry = Registry::standard();
        let mut units = BTreeMap::new();
        for own in
            model.parameters().into_iter().chain(compiled.inputs()).chain(compiled.variables())
        {
            if let Ok(unit) = registry.parse(&own.unit) {
                units.insert(own.name, (unit, own.si_unit));
            }
        }
        Self { registry, units, only_si }
    }

    fn question(&self, texts: &DesignTexts) -> Read<DesignQuestion> {
        let cases: Vec<DesignCase> =
            texts.cases.iter().map(|text| self.case(text)).collect::<Read<_>>()?;
        let mut parameters = Vec::new();
        let mut scales = Vec::new();
        for own in &texts.vary {
            let own = match own {
                Value::String(text) => self.parameter(text)?,
                Value::Object(own) => self.parts(own)?,
                other => return wrong(format!("`{other}` in `vary` is no text and no object")),
            };
            scales.push(match own.values {
                DesignValues::Parts(_) => Scale::plain(""),
                _ => self.scale(&own.name)?,
            });
            parameters.push(own);
        }
        let mut problem = DesignProblem { parameters, cases, ..DesignProblem::default() };
        let (mut goals, mut limits) = (Vec::new(), Vec::new());
        for text in &texts.goals {
            let own = self.goal(text, &problem.cases)?;
            goals.push((tidy(text), self.scale_of(&own.measure)?));
            problem.goals.push(own);
        }
        for text in &texts.limits {
            let own = self.limit(text, &problem.cases)?;
            limits.push((tidy(text), self.scale_of(&own.measure)?));
            problem.limits.push(own);
        }
        Ok(DesignQuestion { problem, parameters: scales, goals, limits })
    }

    fn unit(&self, name: &str) -> Read<&(Unit, String)> {
        self.units.get(name).ok_or_else(|| {
            let text = format!("there is no parameter, input or variable `{name}`");
            let error = Diagnostic::error("unknown-name", text);
            match similar(name, self.units.keys().map(String::as_str)).as_slice() {
                [] => error,
                near => error.help(format!("similar names: `{}`", near.join("`, `"))),
            }
        })
    }

    pub fn scale(&self, name: &str) -> Read<Scale> {
        let (own, si) = self.unit(name)?;
        Ok(Scale::new(own, si, self.only_si))
    }

    /// The unit of a measure and the text of its SI unit.
    fn measured(&self, measure: &Measure) -> Read<(Unit, String)> {
        let times = |unit: &str| {
            let simple = !unit.contains(['*', '/', '^', ' ']);
            let text = if simple { format!("{unit}*s") } else { format!("({unit})*s") };
            self.registry.parse(&text).ok()
        };
        let seconds = || self.registry.parse("s").unwrap_or_else(|_| Unit::one());
        let (own, si) = self.unit(&measure.variable)?;
        Ok(match measure.kind {
            MeasureKind::Reaches { .. } => (seconds(), "s".to_owned()),
            MeasureKind::Integral if own.to_string() == "1" => (seconds(), "s".to_owned()),
            MeasureKind::Integral => {
                let base = times(si).unwrap_or_else(seconds);
                let own = times(&own.to_string()).filter(|_| own.offset() == 0.0);
                (own.unwrap_or_else(|| base.clone()), base.to_string())
            }
            _ => (own.clone(), si.clone()),
        })
    }

    pub fn scale_of(&self, measure: &Measure) -> Read<Scale> {
        let (own, si) = self.measured(measure)?;
        Ok(Scale::new(&own, &si, self.only_si))
    }

    /// How the values of a limit are shown: in the unit that its text ends with, or
    /// else in that of the measure.
    pub fn scale_in(&self, text: &str, measure: &Measure) -> Read<Scale> {
        let usual = self.scale_of(measure)?;
        let (own, _) = self.measured(measure)?;
        let rest = text.split_once(" within ").map_or(text, |(rest, _)| rest);
        let value = rest.rsplit_once('=').map_or("", |(_, value)| value);
        let last = value.rsplit("..").next().unwrap_or(value);
        let unit = split(last).filter(|(_, unit)| !unit.is_empty());
        let unit = unit.and_then(|(_, unit)| self.registry.parse(unit).ok());
        let fits = |unit: &Unit| unit.is_commensurate(&own) && kind(&own, unit) == kind(unit, unit);
        let unit = unit.filter(|unit| !self.only_si && fits(unit));
        Ok(unit.map_or(usual, |unit| Scale::new(&unit, "", false)))
    }

    /// Numbers of which each has a unit, or that of the last one, in SI units.
    fn values(&self, texts: &[&str], own: &Unit, what: &str) -> Read<Vec<f64>> {
        let mut parts = Vec::new();
        for text in texts {
            let Some(own) = split(text) else {
                return wrong(format!("`{}` is not a number with a unit for {what}", text.trim()));
            };
            parts.push(own);
        }
        let last = parts.last().map_or("", |(_, unit)| *unit);
        let convert = |(value, unit): &(f64, &str)| {
            let unit = if unit.is_empty() { last } else { unit };
            if unit.is_empty() {
                // Without a unit it is clear only for plain numbers.
                return if is_plain(own) {
                    Ok(*value)
                } else {
                    wrong(format!("`{value}` needs a unit such as `{own}` for {what}"))
                };
            }
            let unit = self.registry.parse(unit).map_err(|problem| {
                Diagnostic::error("invalid-unit", format!("`{unit}` is not a unit: {problem}"))
            })?;
            if !unit.is_commensurate(own) {
                let text = format!("{what} is in `{own}`, which cannot be converted to `{unit}`");
                let help = "choose a unit of the same dimension";
                return Err(Diagnostic::error("unit-mismatch", text).help(help));
            }
            Ok(unit.to_si(*value, kind(own, &unit)))
        };
        parts.iter().map(convert).collect()
    }

    pub fn value(&self, name: &str, text: &str) -> Read<f64> {
        let (own, _) = self.unit(name)?;
        Ok(self.values(&[text], own, &format!("`{name}`"))?[0])
    }

    /// How far something in a unit may be away, in SI units.
    fn far(&self, text: &str, own: &Unit, what: &str) -> Read<f64> {
        let zero = self.values(&[&zero_like(text)], own, what)?[0];
        // The difference to zero has no offset.
        Ok(self.values(&[text], own, what)?[0] - zero)
    }

    /// How far a variable may be away from something, in SI units.
    pub fn distance(&self, name: &str, text: &str) -> Read<f64> {
        self.far(text, &self.unit(name)?.0, &format!("`{name}`"))
    }

    /// Converts values in a unit, such as that of a file, to SI units.
    pub fn values_in(&self, name: &str, unit: &str, values: &mut [f64]) -> Read<()> {
        let (own, _) = self.unit(name)?;
        let from = self.registry.parse(unit).ok().filter(|from| from.is_commensurate(own));
        let Some(from) = from else {
            let text = format!("`{name}` is in `{own}`, which cannot be converted to `{unit}`");
            return Err(Diagnostic::error("unit-mismatch", text));
        };
        for value in values {
            *value = from.to_si(*value, kind(own, &from));
        }
        Ok(())
    }

    /// A parameter such as `damping = 1 .. 40 N*s/m from 5 N*s/m`, `R = 1, 2.2, 4.7
    /// kOhm` or `teeth = whole 12 .. 40`.
    fn parameter(&self, text: &str) -> Read<DesignParameter> {
        let Some((name, values)) = text.split_once('=') else {
            return wrong(format!(
                "`{text}` does not say what can be chosen; write `NAME = 1 .. 40 UNIT`, \
                 `NAME = 1, 2.2, 4.7 UNIT` or `NAME = whole 2 .. 9`"
            ));
        };
        let name = name.trim();
        let (own, _) = self.unit(name)?;
        let what = format!("`{name}`");
        let (values, guess) = match values.split_once(" from ") {
            Some((values, guess)) => (values.trim(), Some(guess)),
            None => (values.trim(), None),
        };
        let mut unit = "";
        let found = if let Some(range) = values.strip_prefix("whole ") {
            let ends = range.split_once("..").and_then(|(lower, upper)| {
                Some((lower.trim().parse().ok()?, upper.trim().parse().ok()?))
            });
            let Some((lower, upper)) = ends else {
                return wrong(format!("`{text}` needs two whole numbers, as in `whole 2 .. 9`"));
            };
            if !is_plain(own) {
                return wrong(format!(
                    "`{name}` is in `{own}` and no plain number; write a list for it, as in \
                     `{name} = 1, 2, 3 {own}`"
                ));
            }
            DesignParameter::whole(name, lower, upper)
        } else if let Some((lower, upper)) = values.split_once("..") {
            unit = split(upper).map_or("", |(_, unit)| unit);
            let ends = self.values(&[lower, upper], own, &what)?;
            DesignParameter::between(name, ends[0], ends[1])
        } else {
            let list: Vec<&str> = values.split(',').collect();
            unit = list.last().and_then(|own| split(own)).map_or("", |(_, unit)| unit);
            DesignParameter::list(name, &self.values(&list, own, &what)?)
        };
        let Some(guess) = guess else { return Ok(found) };
        let guess = match split(guess) {
            Some((_, "")) => format!("{guess} {unit}"),
            _ => guess.to_owned(),
        };
        Ok(found.from(self.values(&[&guess], own, &what)?[0]))
    }

    /// Parts from a file, each with a name and values.
    fn parts(&self, given: &Map<String, Value>) -> Read<DesignParameter> {
        let form = "write `{\"name\": ..., \"parts\": [{\"name\": ..., \"values\": {...}}, ...]}`";
        let known = |own: &Map<String, Value>, names: &[&str]| {
            own.keys().all(|name| names.contains(&name.as_str()))
        };
        let (Some(Value::String(name)), Some(Value::Array(list)), true) =
            (given.get("name"), given.get("parts"), known(given, &["name", "parts", "from"]))
        else {
            return wrong(format!("a choice of parts is not complete; {form}"));
        };
        let mut parts = Vec::new();
        for own in list {
            let own = own.as_object().filter(|own| known(own, &["name", "values"]));
            let title = own.and_then(|own| own.get("name")).and_then(Value::as_str);
            let values = own.and_then(|own| own.get("values")).and_then(Value::as_object);
            let (Some(title), Some(values)) = (title, values) else {
                return wrong(format!("a part of `{name}` is not complete; {form}"));
            };
            let mut part = Part::new(title, &[]);
            for (name, value) in values {
                let text = match value {
                    Value::String(text) => text.clone(),
                    Value::Number(number) => number.to_string(),
                    _ => return wrong(format!("`{name}` of `{title}` needs a text or a number")),
                };
                // Others are constant expressions, as for `--set`.
                if self.units.contains_key(name) && split(&text).is_some() {
                    part.values.push((name.clone(), self.value(name, &text)?));
                } else {
                    part.settings.push((name.clone(), text));
                }
            }
            parts.push(part);
        }
        let mut found = DesignParameter::parts(name, parts);
        if let Some(first) = given.get("from") {
            let place = list.iter().position(|own| own.get("name") == Some(first));
            let Some(place) = place else {
                return wrong(format!("`{name}` has no part {first} to start from"));
            };
            found.guess = u32::try_from(place).ok().map(f64::from);
        }
        Ok(found)
    }

    /// A case such as `heavy: load = 5 kg, u = 2 V`.
    fn case(&self, text: &str) -> Read<DesignCase> {
        let (name, values) = case_texts(text)?;
        let mut found = DesignCase::new(name, &[]);
        for (name, value) in values {
            found.values.push((name.to_owned(), self.value(name, value)?));
        }
        Ok(found)
    }

    /// A measure such as `x`, `max(x)` or `reaches(x, 3 m)`.
    fn measure(&self, text: &str) -> Read<Measure> {
        let text = text.trim();
        if self.units.contains_key(text) {
            return Ok(Measure::end(text));
        }
        let inside = text.strip_suffix(')').and_then(|own| own.split_once('('));
        let Some((word, inside)) = inside else {
            return self.unit(text).map(|_| Measure::end(text));
        };
        let name = inside.trim();
        let simple = |make: fn(&str) -> Measure| self.unit(name).map(|_| make(name));
        let way = match word.trim() {
            "max" => return simple(Measure::largest),
            "min" => return simple(Measure::smallest),
            "mean" => return simple(Measure::mean),
            "integral" => return simple(Measure::integral),
            "reaches" => Way::Either,
            "rises" => Way::Rising,
            "falls" => Way::Falling,
            _ => return self.unit(text).map(|_| Measure::end(text)),
        };
        // The name can have commas too, as in `cell(1,2).T`.
        let Some((name, level)) = inside.rsplit_once(',') else {
            return wrong(format!("`{text}` needs a name and a value, as in `reaches(x, 3 m)`"));
        };
        let name = name.trim();
        Ok(Measure::reaches_from(name, self.value(name, level)?, way))
    }

    /// A goal such as `smallest max(x) in heavy` or `largest eta on average`.
    fn goal(&self, text: &str, cases: &[DesignCase]) -> Read<Goal> {
        let words = text.trim().split_once(' ');
        let (make, rest): (fn(Measure) -> Goal, &str) = match words {
            Some(("smallest", rest)) => (Goal::small, rest),
            Some(("largest", rest)) => (Goal::large, rest),
            _ => {
                return wrong(format!(
                    "`{text}` is no goal such as `smallest max(x)` or `largest eta`"
                ));
            }
        };
        if let Some(rest) = rest.trim_end().strip_suffix(" on average") {
            return Ok(make(self.measure(rest)?).over(Over::Mean));
        }
        let (rest, case) = in_case(rest, cases);
        Ok(make(self.measure(rest)?).over(case.map_or(Over::Worst, Over::Case)))
    }

    /// A limit such as `max(x) <= 1.05 m within 1 mm in heavy` or `T = 20 .. 30 K`.
    pub fn limit(&self, text: &str, cases: &[DesignCase]) -> Read<Limit> {
        let (rest, case) = in_case(text, cases);
        let (rest, tolerance) = match rest.split_once(" within ") {
            Some((rest, tolerance)) => (rest, Some(tolerance)),
            None => (rest, None),
        };
        let parts = ["<=", ">=", "="].iter().find_map(|sign| {
            let (measure, value) = rest.split_once(sign)?;
            Some((measure, *sign, value))
        });
        let Some((measure, sign, value)) = parts else {
            return wrong(format!(
                "`{text}` is no limit such as `max(x) <= 3 m`, `eta >= 0.9` or `T = 20 .. 30 K`"
            ));
        };
        let measure = self.measure(measure)?;
        let (own, _) = self.measured(&measure)?;
        let what = format!("`{text}`");
        let ends: Vec<&str> = match value.split_once("..").filter(|_| sign == "=") {
            Some((lower, upper)) => vec![lower, upper],
            None => vec![value],
        };
        let values = self.values(&ends, &own, &what)?;
        let mut found = match sign {
            "<=" => Limit::at_most(measure, values[0]),
            ">=" => Limit::at_least(measure, values[0]),
            _ => Limit::between(measure, values[0], values[values.len() - 1]),
        };
        if let Some(tolerance) = tolerance {
            found.tolerance = Some(self.far(tolerance, &own, &what)?);
        }
        found.case = case;
        Ok(found)
    }
}

/// The name of a case such as `heavy: load = 5 kg, u = 2 V`, and its names with
/// their values as they are written.
pub(super) fn case_texts(text: &str) -> Read<(&str, Vec<(&str, &str)>)> {
    let form = || badly_written(format!("`{text}` is no case such as `heavy: load = 5 kg`"));
    let (name, values) = text.split_once(':').ok_or_else(form)?;
    if name.trim().is_empty() {
        return Err(form());
    }
    let own = outside(values).into_iter().filter(|own| !own.trim().is_empty());
    let own = own
        .map(|own| own.split_once('=').map(|(name, value)| (name.trim(), value)).ok_or_else(form));
    Ok((name.trim(), own.collect::<Read<_>>()?))
}

/// Whether numbers in a unit need no unit after them.
fn is_plain(unit: &Unit) -> bool {
    unit.dimension() == Unit::one().dimension() && unit.scale() == 1.0
}

/// The parts of a text between commas, except those in brackets, as in `k(1,2)`.
fn outside(text: &str) -> Vec<&str> {
    let (mut parts, mut start, mut depth) = (Vec::new(), 0, 0_i32);
    for (place, letter) in text.char_indices() {
        match letter {
            '(' | '[' | '{' => depth += 1,
            ')' | ']' | '}' => depth -= 1,
            ',' if depth <= 0 => {
                parts.push(&text[start..place]);
                start = place + 1;
            }
            _ => {}
        }
    }
    parts.push(&text[start..]);
    parts
}

/// Zero in the unit of a text.
fn zero_like(text: &str) -> String {
    format!("0 {}", split(text).map_or("", |(_, unit)| unit))
}

/// Takes the name of a case from the end of a text. It must be a known one, since
/// `in` is also a unit.
pub(super) fn in_case<'t>(text: &'t str, cases: &[DesignCase]) -> (&'t str, Option<String>) {
    for own in cases {
        let rest = text.trim_end().strip_suffix(&*own.name).and_then(|rest| {
            rest.trim_end().strip_suffix(" in").filter(|own| own.len() + 3 < rest.len())
        });
        if let Some(rest) = rest {
            return (rest, Some(own.name.clone()));
        }
    }
    (text, None)
}

/// A number and the unit after it, which can be missing.
fn split(text: &str) -> Option<(f64, &str)> {
    let text = text.trim();
    // The longest number wins: the `e` of `1e3 s` belongs to it.
    let ends = (1..=text.len()).rev().filter(|end| text.is_char_boundary(*end));
    let mut found = ends.filter_map(|end| Some((end, text[..end].trim().parse::<f64>().ok()?)));
    let (end, number) = found.next().filter(|(_, number)| number.is_finite())?;
    Some((number, text[end..].trim()))
}

/// A text with single spaces.
pub(super) fn tidy(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

#[cfg(test)]
mod tests {
    use super::{DesignCase, in_case, outside, split};

    #[test]
    fn numbers_end_where_units_begin() {
        for (text, expected) in [
            ("4.7 kOhm", Some((4.7, "kOhm"))),
            ("1e3s", Some((1e3, "s"))),
            (" -2 ", Some((-2.0, ""))),
            ("inf m", None),
            ("open", None),
            ("", None),
        ] {
            assert_eq!(split(text), expected, "{text}");
        }
    }

    #[test]
    fn names_keep_their_commas() {
        assert_eq!(outside(" k(1,2) = 5 N, u = 2 V"), [" k(1,2) = 5 N", " u = 2 V"]);
        assert_eq!(outside(""), [""]);
    }

    #[test]
    fn cases_are_not_mixed_up_with_inches() {
        let cases = [DesignCase::new("heavy", &[]), DesignCase::new("very heavy", &[])];
        assert_eq!(in_case("x <= 3 in", &cases), ("x <= 3 in", None));
        assert_eq!(in_case("x <= 3 in in heavy", &cases), ("x <= 3 in", Some("heavy".into())));
        let found = in_case("x <= 3 m in very heavy", &cases);
        assert_eq!(found, ("x <= 3 m", Some("very heavy".into())));
        assert_eq!(in_case("x <= 3 m in light", &cases), ("x <= 3 m in light", None));
    }
}
