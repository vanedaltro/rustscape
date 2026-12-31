//! A question about the best design, as rows of fields and as the file that the
//! command line reads. `docs/command-line.md` describes the file.
//!
//! The rows have texts of a type `T`: strings, or fields of the window.

use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::answer::quantity;

/// The declared unit of something in the model.
pub type Unit<'u> = &'u dyn Fn(&str) -> Option<String>;

/// The largest question that is read.
const MOST: usize = 200;

/// All of a question.
#[derive(Clone, Debug, PartialEq)]
pub struct Problem<T> {
    pub vary: Vec<Choice<T>>,
    pub goals: Vec<Goal<T>>,
    pub limits: Vec<Limit<T>>,
    pub cases: Vec<Case<T>>,
}

/// What can be chosen for a parameter.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Values {
    #[default]
    Range,
    Whole,
    List,
}

impl Values {
    pub const ALL: [Self; 3] = [Self::Range, Self::Whole, Self::List];

    pub fn title(self) -> &'static str {
        match self {
            Self::Range => "any value from",
            Self::Whole => "whole numbers from",
            Self::List => "one of",
        }
    }
}

/// Something that the search may change.
#[derive(Clone, Debug, PartialEq)]
pub enum Choice<T> {
    /// A parameter with its ends or a list, and where the search starts.
    Values { name: T, values: Values, low: T, high: T, list: T, from: T },
    /// Parts with values of their own, as they are in the file. They are written
    /// there and only shown here.
    Parts(Value),
    /// A text of a file that is not understood.
    Other(T),
}

/// What is measured in a run.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Kind {
    #[default]
    End,
    Largest,
    Smallest,
    Mean,
    Integral,
    Reaches,
    Rises,
    Falls,
}

impl Kind {
    pub const ALL: [Self; 8] = [
        Self::End,
        Self::Largest,
        Self::Smallest,
        Self::Mean,
        Self::Integral,
        Self::Reaches,
        Self::Rises,
        Self::Falls,
    ];

    pub fn title(self) -> &'static str {
        match self {
            Self::End => "value at the end of",
            Self::Largest => "highest value of",
            Self::Smallest => "lowest value of",
            Self::Mean => "mean of",
            Self::Integral => "integral over time of",
            Self::Reaches => "time to reach for",
            Self::Rises => "time to rise to for",
            Self::Falls => "time to fall to for",
        }
    }

    fn word(self) -> &'static str {
        match self {
            Self::End => "",
            Self::Largest => "max",
            Self::Smallest => "min",
            Self::Mean => "mean",
            Self::Integral => "integral",
            Self::Reaches => "reaches",
            Self::Rises => "rises",
            Self::Falls => "falls",
        }
    }

    /// Whether it is the time at which a variable has a certain value.
    pub fn is_time(self) -> bool {
        matches!(self, Self::Reaches | Self::Rises | Self::Falls)
    }

    /// The unit of the measure of a variable in this unit.
    pub fn unit(self, own: &str) -> String {
        match (self, own) {
            (Self::Integral, "1") => "s".to_owned(),
            (Self::Integral, own) if own.contains(['*', '/', '^', ' ']) => format!("({own})*s"),
            (Self::Integral, own) => format!("{own}*s"),
            (own, _) if own.is_time() => "s".to_owned(),
            (_, own) => own.to_owned(),
        }
    }
}

/// A measure of a variable. Only times have a level.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Measure<T> {
    pub kind: Kind,
    pub name: T,
    pub level: T,
}

/// Which of the cases counts.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum Over {
    /// The worst for a goal, and each of them for a limit.
    #[default]
    All,
    Mean,
    Case(String),
}

/// What the design is for.
#[derive(Clone, Debug, PartialEq)]
pub enum Goal<T> {
    Measured { largest: bool, measure: Measure<T>, over: Over },
    Other(T),
}

/// How a limit compares.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Sign {
    #[default]
    Most,
    Least,
    Between,
    Equal,
}

impl Sign {
    pub const ALL: [Self; 4] = [Self::Most, Self::Least, Self::Between, Self::Equal];

    pub fn title(self) -> &'static str {
        match self {
            Self::Most => "at most",
            Self::Least => "at least",
            Self::Between => "between",
            Self::Equal => "equal to",
        }
    }
}

/// What must hold.
#[derive(Clone, Debug, PartialEq)]
pub enum Limit<T> {
    Measured {
        measure: Measure<T>,
        sign: Sign,
        low: T,
        high: T,
        /// How far the measure may be beyond.
        within: T,
        over: Over,
    },
    Other(T),
}

/// A situation in which the design has to work.
#[derive(Clone, Debug, PartialEq)]
pub enum Case<T> {
    Values { name: T, values: Vec<(T, T)> },
    Other(T),
}

/// The texts of a question, in the form of the file.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Written {
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub vary: Vec<Value>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub goals: Vec<String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub limits: Vec<String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub cases: Vec<String>,
}

/// Splits `4.7 kOhm` into a number and a unit. Something else is not split.
pub fn split(text: &str) -> Option<(&str, &str)> {
    let text = text.trim();
    // The longest number wins, so that `1e3 V` is not `1` in `e3 V`.
    let ends = (1..=text.len()).rev().filter(|end| text.is_char_boundary(*end));
    let mut numbers = ends.filter(|end| {
        let own = &text[..*end];
        own.ends_with(|own: char| own.is_ascii_digit() || own == '.') && own.parse::<f64>().is_ok()
    });
    numbers.next().map(|end| (&text[..end], text[end..].trim()))
}

/// A number with this unit if it has none.
pub fn with(text: &str, unit: Option<&str>) -> String {
    match (split(text), unit) {
        (Some((number, "")), Some(unit)) if unit != "1" => format!("{number} {unit}"),
        _ => text.trim().to_owned(),
    }
}

/// The unit of a number without one: that of the last value of its line, as in a file,
/// or the declared one.
pub fn usual(last: &str, declared: Option<&str>) -> Option<String> {
    let own = split(last.rsplit(',').next().unwrap_or_default()).map(|own| own.1);
    own.filter(|own| !own.is_empty()).or(declared).map(str::to_owned)
}

/// Two values with a sign between them. The unit stands once if both have it.
pub fn both(low: &str, high: &str, unit: Option<&str>) -> String {
    let (low, high) = (with(low, usual(high, unit).as_deref()), with(high, unit));
    match (split(&low), split(&high)) {
        (Some((number, own)), Some((_, other))) if own == other => format!("{number} .. {high}"),
        _ => format!("{low} .. {high}"),
    }
}

/// The two ends of `1 .. 40 kOhm`, each with its unit.
pub fn ends(text: &str) -> Option<(String, String)> {
    let (low, high) = text.split_once("..")?;
    let unit = split(high).map(|own| own.1).filter(|own| !own.is_empty());
    Some((with(low, unit), high.trim().to_owned()))
}

/// The case at the end of a text.
fn in_case<'t>(text: &'t str, cases: &[String]) -> (&'t str, Over) {
    let text = text.trim();
    let found = cases.iter().find_map(|own| {
        let rest = text.strip_suffix(&**own).filter(|_| !own.is_empty())?;
        Some((rest.strip_suffix(' ')?.trim_end().strip_suffix(" in")?, own))
    });
    found.map_or((text, Over::All), |(rest, own)| (rest, Over::Case(own.clone())))
}

/// The parts of a text between commas, except those in names such as `k(1,2)`.
fn outside(text: &str) -> Vec<&str> {
    let mut depth = 0_i32;
    let parts = text.split(move |own: char| {
        depth += i32::from(own == '(') - i32::from(own == ')');
        own == ',' && depth <= 0
    });
    parts.map(str::trim).filter(|own| !own.is_empty()).collect()
}

impl Measure<String> {
    fn read(text: &str) -> Self {
        let text = text.trim();
        let inside = text.strip_suffix(')').and_then(|own| own.split_once('('));
        let found = inside.and_then(|(word, inside)| {
            let kind = Kind::ALL.into_iter().skip(1).find(|own| own.word() == word.trim())?;
            let (name, level) =
                if kind.is_time() { inside.rsplit_once(',')? } else { (inside, "") };
            let own = |own: &str| own.trim().to_owned();
            Some(Self { kind, name: own(name), level: own(level) })
        });
        found.unwrap_or_else(|| Self { name: text.to_owned(), ..Self::default() })
    }

    fn write(&self, unit: Unit<'_>) -> String {
        let name = self.name.trim();
        match self.kind {
            Kind::End => name.to_owned(),
            own if own.is_time() => {
                format!("{}({name}, {})", own.word(), with(&self.level, unit(name).as_deref()))
            }
            own => format!("{}({name})", own.word()),
        }
    }

    /// The unit of what is measured, if the variable is known.
    pub fn unit(&self, unit: Unit<'_>) -> Option<String> {
        unit(self.name.trim()).map(|own| self.kind.unit(&own))
    }
}

impl<T> Measure<T> {
    fn map<U>(&self, make: &mut impl FnMut(&T) -> U) -> Measure<U> {
        Measure { kind: self.kind, name: make(&self.name), level: make(&self.level) }
    }
}

impl<T> Choice<T> {
    /// The field with the value whose unit others have too, if they are without one.
    fn end(&self) -> Option<&T> {
        match self {
            Self::Values { values: Values::Range, high, .. } => Some(high),
            Self::Values { values: Values::List, list, .. } => Some(list),
            _ => None,
        }
    }

    /// The unit of its numbers without one.
    pub fn unit(&self, text: impl Fn(&T) -> String, declared: Option<&str>) -> Option<String> {
        usual(&self.end().map_or_default(text), declared)
    }
}

impl Choice<String> {
    fn read(text: &str) -> Self {
        let found = text.split_once('=').and_then(|(name, values)| {
            let (values, from) = values.split_once(" from ").unwrap_or((values, ""));
            let (values, from) = (values.trim(), from.trim());
            let (kind, low, high, list) = if let Some(range) = values.strip_prefix("whole ") {
                let (low, high) = range.split_once("..")?;
                (Values::Whole, low.trim().to_owned(), high.trim().to_owned(), String::new())
            } else if let Some((low, high)) = ends(values) {
                (Values::Range, low, high, String::new())
            } else {
                (Values::List, String::new(), String::new(), values.to_owned())
            };
            // Without a unit, the start has that of the last value.
            let end = if kind == Values::Range { &high } else { values };
            let from = with(from, usual(end, None).as_deref());
            Some(Self::Values { name: name.trim().to_owned(), values: kind, low, high, list, from })
        });
        found.unwrap_or_else(|| Self::Other(text.to_owned()))
    }

    fn write(&self, unit: Unit<'_>) -> Value {
        match self {
            Self::Parts(own) => own.clone(),
            Self::Other(text) => text.trim().into(),
            Self::Values { name, values, low, high, list, from } => {
                let name = name.trim();
                let own = unit(name);
                let own = own.as_deref();
                let text = match values {
                    Values::Range => both(low, high, own),
                    Values::Whole => format!("whole {} .. {}", low.trim(), high.trim()),
                    Values::List => match list.rsplit_once(',') {
                        Some((others, last)) => format!("{}, {}", others.trim(), with(last, own)),
                        None => with(list, own),
                    },
                };
                if from.trim().is_empty() {
                    format!("{name} = {text}").into()
                } else {
                    let own = self.unit(String::clone, own);
                    format!("{name} = {text} from {}", with(from, own.as_deref())).into()
                }
            }
        }
    }
}

impl Over {
    fn write(&self) -> String {
        match self {
            Self::All => String::new(),
            Self::Mean => " on average".to_owned(),
            Self::Case(own) => format!(" in {own}"),
        }
    }
}

impl Goal<String> {
    fn read(text: &str, cases: &[String]) -> Self {
        let (largest, rest) = match text.trim().split_once(' ') {
            Some(("smallest", rest)) => (false, rest),
            Some(("largest", rest)) => (true, rest),
            // Nobody has chosen a variable yet.
            None if text.trim() == "smallest" => (false, ""),
            None if text.trim() == "largest" => (true, ""),
            _ => return Self::Other(text.to_owned()),
        };
        let (rest, over) = match rest.trim_end().strip_suffix(" on average") {
            Some(rest) => (rest, Over::Mean),
            None => in_case(rest, cases),
        };
        Self::Measured { largest, measure: Measure::read(rest), over }
    }

    fn write(&self, unit: Unit<'_>) -> String {
        match self {
            Self::Other(text) => text.trim().to_owned(),
            Self::Measured { largest, measure, over } => {
                let way = if *largest { "largest" } else { "smallest" };
                format!("{way} {}{}", measure.write(unit), over.write())
            }
        }
    }
}

impl Limit<String> {
    fn read(text: &str, cases: &[String]) -> Self {
        let (rest, over) = in_case(text, cases);
        let (rest, within) = rest.split_once(" within ").unwrap_or((rest, ""));
        let found = ["<=", ">=", "="].iter().find_map(|sign| Some((sign, rest.split_once(sign)?)));
        let Some((sign, (measure, value))) = found else { return Self::Other(text.to_owned()) };
        let one = value.trim().to_owned();
        let (sign, low, high) = match (*sign, ends(value)) {
            ("<=", _) => (Sign::Most, one, String::new()),
            (">=", _) => (Sign::Least, one, String::new()),
            (_, Some((low, high))) => (Sign::Between, low, high),
            _ => (Sign::Equal, one, String::new()),
        };
        let within = within.trim().to_owned();
        Self::Measured { measure: Measure::read(measure), sign, low, high, within, over }
    }

    fn write(&self, unit: Unit<'_>) -> String {
        match self {
            Self::Other(text) => text.trim().to_owned(),
            Self::Measured { measure, sign, low, high, within, over } => {
                let own = measure.unit(unit);
                let own = own.as_deref();
                let value = match sign {
                    Sign::Most => format!("<= {}", with(low, own)),
                    Sign::Least => format!(">= {}", with(low, own)),
                    Sign::Between => format!("= {}", both(low, high, own)),
                    Sign::Equal => format!("= {}", with(low, own)),
                };
                let within = match within.trim() {
                    "" => String::new(),
                    text => {
                        let last = if *sign == Sign::Between { high } else { low };
                        format!(" within {}", with(text, usual(last, own).as_deref()))
                    }
                };
                format!("{} {value}{within}{}", measure.write(unit), over.write())
            }
        }
    }
}

impl Case<String> {
    fn read(text: &str) -> Self {
        let found = text.split_once(':').and_then(|(name, values)| {
            let own = |own: &str| own.trim().to_owned();
            let value =
                |text: &str| text.split_once('=').map(|(name, text)| (own(name), own(text)));
            let values = outside(values).into_iter().map(value).collect::<Option<_>>()?;
            Some(Self::Values { name: own(name), values })
        });
        found.unwrap_or_else(|| Self::Other(text.to_owned()))
    }

    fn write(&self, unit: Unit<'_>) -> String {
        match self {
            Self::Other(text) => text.trim().to_owned(),
            Self::Values { name, values } => {
                let value = |(name, text): &(String, String)| {
                    let name = name.trim();
                    format!("{name} = {}", with(text, unit(name).as_deref()))
                };
                let values: Vec<String> = values.iter().map(value).collect();
                format!("{}: {}", name.trim(), values.join(", "))
            }
        }
    }

    pub fn name(&self) -> Option<&str> {
        match self {
            Self::Values { name, .. } => Some(name.trim()),
            Self::Other(_) => None,
        }
    }
}

impl<T> Default for Problem<T> {
    fn default() -> Self {
        Self { vary: Vec::new(), goals: Vec::new(), limits: Vec::new(), cases: Vec::new() }
    }
}

impl<T> Problem<T> {
    pub fn is_empty(&self) -> bool {
        self.vary.is_empty()
            && self.goals.is_empty()
            && self.limits.is_empty()
            && self.cases.is_empty()
    }

    /// The same with other texts.
    pub fn map<U>(&self, mut make: impl FnMut(&T) -> U) -> Problem<U> {
        let make = &mut make;
        let choice = |own: &Choice<T>, make: &mut dyn FnMut(&T) -> U| match own {
            Choice::Parts(own) => Choice::Parts(own.clone()),
            Choice::Other(own) => Choice::Other(make(own)),
            Choice::Values { name, values, low, high, list, from } => Choice::Values {
                name: make(name),
                values: *values,
                low: make(low),
                high: make(high),
                list: make(list),
                from: make(from),
            },
        };
        let vary = self.vary.iter().map(|own| choice(own, make)).collect();
        let goals = self.goals.iter().map(|own| match own {
            Goal::Other(own) => Goal::Other(make(own)),
            Goal::Measured { largest, measure, over } => {
                Goal::Measured { largest: *largest, measure: measure.map(make), over: over.clone() }
            }
        });
        let goals = goals.collect();
        let limits = self.limits.iter().map(|own| match own {
            Limit::Other(own) => Limit::Other(make(own)),
            Limit::Measured { measure, sign, low, high, within, over } => Limit::Measured {
                measure: measure.map(make),
                sign: *sign,
                low: make(low),
                high: make(high),
                within: make(within),
                over: over.clone(),
            },
        });
        let limits = limits.collect();
        let cases = self.cases.iter().map(|own| match own {
            Case::Other(own) => Case::Other(make(own)),
            Case::Values { name, values } => Case::Values {
                name: make(name),
                values: values.iter().map(|(name, own)| (make(name), make(own))).collect(),
            },
        });
        let cases = cases.collect();
        Problem { vary, goals, limits, cases }
    }
}

impl Problem<String> {
    /// Reads a file. The error is why it is none, in words.
    pub fn read(text: &str) -> Result<Self, String> {
        let wrong = "This is no question about a design";
        // An empty list would do as one without lines.
        if !text.trim_start().starts_with('{') {
            return Err(wrong.to_owned());
        }
        let all: Written =
            serde_json::from_str(text).map_err(|problem| format!("{wrong}: {problem}"))?;
        let count = all.vary.len() + all.goals.len() + all.limits.len() + all.cases.len();
        if count > MOST {
            return Err(format!("The question has {count} lines, and the editor shows {MOST}"));
        }
        let cases: Vec<Case<String>> = all.cases.iter().map(|own| Case::read(own)).collect();
        let names: Vec<String> = cases.iter().filter_map(Case::name).map(str::to_owned).collect();
        let choice = |own: &Value| match own {
            Value::String(text) => Choice::read(text),
            own => Choice::Parts(own.clone()),
        };
        Ok(Self {
            vary: all.vary.iter().map(choice).collect(),
            goals: all.goals.iter().map(|own| Goal::read(own, &names)).collect(),
            limits: all.limits.iter().map(|own| Limit::read(own, &names)).collect(),
            cases,
        })
    }

    /// The texts of the file. Numbers without a unit get the declared one.
    pub fn written(&self, unit: Unit<'_>) -> Written {
        Written {
            vary: self.vary.iter().map(|own| own.write(unit)).collect(),
            goals: self.goals.iter().map(|own| own.write(unit)).collect(),
            limits: self.limits.iter().map(|own| own.write(unit)).collect(),
            cases: self.cases.iter().map(|own| own.write(unit)).collect(),
        }
    }

    /// The names of the cases.
    pub fn names(&self) -> Vec<String> {
        let names = self.cases.iter().filter_map(Case::name);
        names.filter(|own| !own.is_empty()).map(str::to_owned).collect()
    }
}

impl Written {
    /// The file, or nothing if there is no question.
    pub fn file(&self) -> String {
        if *self == Self::default() {
            return String::new();
        }
        serde_json::to_string_pretty(self).unwrap_or_default() + "\n"
    }

    /// The values of a case, as names and texts.
    pub fn case(&self, number: usize) -> Vec<(String, String)> {
        match self.cases.get(number).map(|own| Case::read(own)) {
            Some(Case::Values { values, .. }) => values,
            _ => Vec::new(),
        }
    }

    /// The value of a choice in words. That of a choice of parts is the number of the
    /// part.
    pub fn shown(&self, choice: usize, value: Option<f64>, unit: &str) -> String {
        let parts = self.vary.get(choice).map_or_default(|own| parts(own).1);
        #[expect(clippy::cast_possible_truncation, clippy::cast_sign_loss, reason = "a place")]
        let part = value.and_then(|own| parts.get(own as usize).cloned());
        part.unwrap_or_else(|| quantity(value, unit))
    }

    /// The values of a part that a choice of parts offers.
    pub fn part(&self, choice: usize, name: &str) -> Vec<(String, String)> {
        let parts = self.vary.get(choice).and_then(|own| own["parts"].as_array());
        let part = parts.and_then(|own| own.iter().find(|own| own["name"] == name));
        let text = |own: &Value| own.as_str().map_or_else(|| own.to_string(), str::to_owned);
        let values = part.and_then(|own| own["values"].as_object());
        values
            .map_or_default(|own| own.iter().map(|(name, own)| (name.clone(), text(own))).collect())
    }
}

/// The name of a choice of parts and those of the parts.
pub fn parts(own: &Value) -> (String, Vec<String>) {
    let name = |own: &Value| own["name"].as_str().unwrap_or("?").to_owned();
    let parts = own["parts"].as_array().map_or_default(|all| all.iter().map(name).collect());
    (name(own), parts)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn unit(name: &str) -> Option<String> {
        let own = match name {
            "damping" => "N*s/m",
            "x" | "k(1,2)" => "m",
            "teeth" => "1",
            _ => return None,
        };
        Some(own.to_owned())
    }

    #[test]
    fn a_file_is_the_same_after_it_was_shown() {
        let text = r#"{
  "vary": [
    "damping = 1 .. 40 N*s/m",
    "damping = 0.1 kN*s/m .. 200 N*s/m from 5 N*s/m",
    "teeth = whole 12 .. 40",
    "damping = 1, 2.2, 4.7 N*s/m",
    {
      "name": "spring",
      "parts": [
        {
          "name": "soft",
          "values": {
            "damping": "50 N*s/m",
            "teeth": 3
          }
        }
      ]
    },
    "what is this"
  ],
  "goals": [
    "smallest reaches(x, 0.9 m)",
    "largest mean(k(1,2)) on average",
    "largest x in very heavy"
  ],
  "limits": [
    "max(x) <= 1.05 m",
    "integral(x) >= 3 m*s",
    "x = 0.99 .. 1.01 m within 1 mm in heavy",
    "teeth = 3",
    "x"
  ],
  "cases": [
    "heavy: damping = 5 N*s/m, k(1,2) = 2 m",
    "very heavy: x = 3 mm"
  ]
}
"#;
        let own = Problem::read(text).unwrap();
        assert_eq!(own.written(&unit).file(), text);
        // The names of the cases tell where a text ends.
        let Goal::Measured { over, .. } = &own.goals[2] else { panic!() };
        assert_eq!(*over, Over::Case("very heavy".to_owned()));
        assert_eq!(own.vary[5], Choice::Other("what is this".to_owned()));
        assert_eq!(own.map(String::clone), own);
        let written = own.written(&unit);
        let value = |name: &str, own: &str| (name.to_owned(), own.to_owned());
        assert_eq!(written.part(4, "soft"), [value("damping", "50 N*s/m"), value("teeth", "3")]);
        assert_eq!(written.case(1), [value("x", "3 mm")]);
        assert_eq!(parts(&written.vary[4]), ("spring".to_owned(), vec!["soft".to_owned()]));
        for wrong in ["", "[]", r#"{"goal": []}"#, r#"{"goals": [3]}"#] {
            assert!(Problem::read(wrong).unwrap_err().contains("no question"), "{wrong}");
        }
        assert_eq!(Problem::<String>::default().written(&unit).file(), "");
    }

    #[test]
    fn numbers_get_the_declared_unit() {
        let text = r#"{"vary": ["damping = 1 .. 40 from 3", "teeth = 2, 3", "damping = 1, 2", "new = 1"],
            "goals": ["smallest rises(x, 0.9)"], "limits": ["integral(x) = 1 .. 2 within 1",
            "falls(x, 1 mm) <= 3"], "cases": ["a: x = 1, teeth = 3"]}"#;
        let own = Problem::read(text).unwrap().written(&unit);
        let vary: Vec<&str> = own.vary.iter().map(|own| own.as_str().unwrap()).collect();
        assert_eq!(
            vary,
            [
                "damping = 1 .. 40 N*s/m from 3 N*s/m",
                "teeth = 2, 3",
                "damping = 1, 2 N*s/m",
                "new = 1"
            ]
        );
        assert_eq!(own.goals, ["smallest rises(x, 0.9 m)"]);
        assert_eq!(own.limits, ["integral(x) = 1 .. 2 m*s within 1 m*s", "falls(x, 1 mm) <= 3 s"]);
        assert_eq!(own.cases, ["a: x = 1 m, teeth = 3"]);
        // A value without a unit means the same in the window as in the file, also
        // while nobody knows the declared unit.
        let mut own =
            Problem::read(r#"{"vary": ["damping = 1 .. 2"], "limits": ["x = 1 .. 2"]}"#).unwrap();
        let Choice::Values { high, from, .. } = &mut own.vary[0] else { panic!() };
        (*high, *from) = ("40 kN*s/m".to_owned(), "3".to_owned());
        let Limit::Measured { high, within, .. } = &mut own.limits[0] else { panic!() };
        (*high, *within) = ("2 km".to_owned(), "0.1".to_owned());
        for units in [&unit as Unit<'_>, &|_: &str| None] {
            let written = own.written(units);
            assert_eq!(written.vary, ["damping = 1 .. 40 kN*s/m from 3 kN*s/m"]);
            assert_eq!(written.limits, ["x = 1 .. 2 km within 0.1 km"]);
            assert_eq!(Problem::read(&written.file()).unwrap().written(&unit), written);
        }
        // A goal without a variable stays a line with fields.
        let own = Problem::read(r#"{"goals": ["largest"]}"#).unwrap();
        assert!(matches!(own.goals[0], Goal::Measured { largest: true, .. }), "{own:?}");
        // A start without a unit has that of the values.
        let own = Problem::read(
            r#"{"vary": ["damping = 1 .. 2 kN*s/m from 1.5", "damping = 1, 2 kN*s/m from 1"]}"#,
        );
        let own = own.unwrap().written(&unit);
        assert_eq!(own.vary[0], "damping = 1 .. 2 kN*s/m from 1.5 kN*s/m");
        assert_eq!(own.vary[1], "damping = 1, 2 kN*s/m from 1 kN*s/m");
    }
}
