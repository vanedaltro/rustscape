//! The question of a fit in the form of its file, which `rustscape fit --problem` reads.
//!
//! Fields have texts as somebody writes them. What stands in a file and has no field is
//! kept as it is, so that a file is the same question after it was shown.

use serde::Serialize;
use serde_json::{Map, Value};

use crate::design::problem::{both, ends, usual, with};

/// What stands between several values of one field.
const BETWEEN: &str = "; ";

/// A parameter to find. All its values can be empty: then it can have any value, and the
/// search begins with that of the model.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Unknown<T> {
    pub name: T,
    pub low: T,
    pub high: T,
    pub from: T,
}

/// What a column of a table is.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Use<T> {
    /// How the engine finds the column.
    pub key: String,
    /// `time`, a variable or an input, or nothing.
    pub name: T,
    pub unit: T,
    pub deviation: T,
}

/// A table and what to do with it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Trial<T> {
    pub name: Option<String>,
    pub file: String,
    pub only_checks: bool,
    /// How the table is read, without the texts for missing values.
    pub reading: Map<String, Value>,
    pub missing: T,
    pub columns: Vec<Use<T>>,
    /// What is said about columns that nobody has found in the table yet.
    pub others: Vec<String>,
    pub start: T,
    pub set: T,
    pub leave_out: T,
    pub check: T,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Problem<T> {
    pub vary: Vec<Unknown<T>>,
    pub trials: Vec<Trial<T>>,
}

/// The file.
#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct Written {
    pub vary: Vec<String>,
    pub trials: Vec<WrittenTrial>,
}

/// A trial of the file. What is empty is left out.
#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct WrittenTrial {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    pub file: String,
    #[serde(rename = "use", skip_serializing_if = "str::is_empty")]
    pub purpose: &'static str,
    #[serde(skip_serializing_if = "Map::is_empty")]
    pub reading: Map<String, Value>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub columns: Vec<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub start: Option<String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub set: Vec<String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub leave_out: Vec<String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub check: Vec<String>,
}

impl Written {
    pub fn file(&self) -> String {
        if self.vary.is_empty() && self.trials.is_empty() {
            return String::new();
        }
        serde_json::to_string_pretty(self).unwrap_or_default() + "\n"
    }
}

/// The unit of a name, if it is known.
pub type Unit<'f> = &'f dyn Fn(&str) -> Option<String>;

fn all(text: &str) -> Vec<String> {
    let all = text.split(BETWEEN.trim()).map(str::trim).filter(|own| !own.is_empty());
    all.map(str::to_owned).collect()
}

impl Unknown<String> {
    fn read(text: &str) -> Self {
        let own = |own: &str| own.trim().to_owned();
        let (rest, from) = text.split_once(" from ").unwrap_or((text, ""));
        let (name, range) = rest.split_once('=').unwrap_or((rest, ""));
        // What is no range stays to be seen, and the engine says what is wrong with it.
        let (low, high) = ends(range).unwrap_or_else(|| (own(range), String::new()));
        Self { name: own(name), low, high, from: own(from) }
    }

    fn write(&self, unit: Unit<'_>) -> String {
        let name = self.name.trim();
        let own = unit(name);
        let own = own.as_deref();
        let mut text = name.to_owned();
        if !(self.low.trim().is_empty() && self.high.trim().is_empty()) {
            text = format!("{name} = {}", both(&self.low, &self.high, own));
        }
        if !self.from.trim().is_empty() {
            text = format!("{text} from {}", with(&self.from, usual(&self.high, own).as_deref()));
        }
        text
    }
}

impl Use<String> {
    /// What a text says about a column with this key, if it is about it.
    pub fn read(text: &str, key: &str, title: &str) -> Option<Self> {
        let (name, rest) = text.split_once('=')?;
        let rest = rest.trim();
        let (rest, deviation) = match ["+-", "\u{b1}"].iter().find_map(|own| rest.rsplit_once(own))
        {
            Some((rest, own)) if rest.trim() != "" => (rest.trim(), own.trim()),
            _ => (rest, ""),
        };
        let is_it = |own: &str| own == key || own == title;
        let (column, unit) = match rest.rsplit_once(" in ") {
            Some((column, unit)) if !is_it(rest) => (column.trim(), unit.trim()),
            _ => (rest, ""),
        };
        is_it(column).then(|| Self {
            key: key.to_owned(),
            name: name.trim().to_owned(),
            unit: unit.to_owned(),
            deviation: deviation.to_owned(),
        })
    }

    /// Nothing if the column is not used.
    fn write(&self) -> Option<String> {
        let name = self.name.trim();
        if name.is_empty() {
            return None;
        }
        let mut text = format!("{name} = {}", self.key);
        if !self.unit.trim().is_empty() {
            text = format!("{text} in {}", self.unit.trim());
        }
        if !self.deviation.trim().is_empty() {
            // Without a unit, the engine takes that of the column.
            text = format!("{text} +- {}", self.deviation.trim());
        }
        Some(text)
    }
}

impl<T> Unknown<T> {
    pub fn map<U>(&self, make: &mut impl FnMut(&T) -> U) -> Unknown<U> {
        Unknown {
            name: make(&self.name),
            low: make(&self.low),
            high: make(&self.high),
            from: make(&self.from),
        }
    }
}

impl<T> Use<T> {
    pub fn map<U>(&self, make: &mut impl FnMut(&T) -> U) -> Use<U> {
        Use {
            key: self.key.clone(),
            name: make(&self.name),
            unit: make(&self.unit),
            deviation: make(&self.deviation),
        }
    }
}

impl<T> Trial<T> {
    pub fn map<U>(&self, make: &mut impl FnMut(&T) -> U) -> Trial<U> {
        Trial {
            name: self.name.clone(),
            file: self.file.clone(),
            only_checks: self.only_checks,
            reading: self.reading.clone(),
            missing: make(&self.missing),
            columns: self.columns.iter().map(|own| own.map(make)).collect(),
            others: self.others.clone(),
            start: make(&self.start),
            set: make(&self.set),
            leave_out: make(&self.leave_out),
            check: make(&self.check),
        }
    }
}

impl<T> Problem<T> {
    pub fn map<U>(&self, mut make: impl FnMut(&T) -> U) -> Problem<U> {
        Problem {
            vary: self.vary.iter().map(|own| own.map(&mut make)).collect(),
            trials: self.trials.iter().map(|own| own.map(&mut make)).collect(),
        }
    }
}

/// Whether somebody meant a file to have a question about measurements.
pub fn is_meant(file: &[u8]) -> bool {
    serde_json::from_slice::<Map<String, Value>>(file).is_ok_and(|own| own.contains_key("trials"))
}

fn texts(own: Option<&Value>, name: &str) -> Result<Vec<String>, String> {
    let Some(own) = own else { return Ok(Vec::new()) };
    let all = own.as_array().map(|own| own.iter().map(|own| own.as_str().map(str::to_owned)));
    all.and_then(Iterator::collect::<Option<_>>)
        .ok_or_else(|| format!("`{name}` in the question must be a list of texts"))
}

impl Trial<String> {
    pub fn new(file: &str) -> Self {
        Self { file: file.to_owned(), ..Self::default() }
    }

    fn read(own: &Map<String, Value>) -> Result<Self, String> {
        const KNOWN: [&str; 9] =
            ["name", "file", "use", "reading", "columns", "start", "set", "leave_out", "check"];
        if let Some(name) = own.keys().find(|own| !KNOWN.contains(&&***own)) {
            return Err(format!("`{name}` has no meaning for a trial"));
        }
        let text = |name: &str| match own.get(name) {
            None => Ok(None),
            Some(Value::String(own)) => Ok(Some(own.clone())),
            Some(_) => Err(format!("`{name}` of a trial in the question must be a text")),
        };
        let list = |name: &str| texts(own.get(name), name);
        let mut reading = match own.get("reading") {
            None => Map::new(),
            Some(Value::Object(own)) => own.clone(),
            Some(_) => return Err("`reading` of a trial must be an object".to_owned()),
        };
        let missing = match reading.remove("missing") {
            Some(Value::Array(own)) => texts(Some(&Value::Array(own)), "missing")?,
            Some(Value::String(own)) => vec![own],
            Some(own) => vec![own.to_string()],
            None => Vec::new(),
        };
        let only_checks = match text("use")?.as_deref() {
            None | Some("fit") => false,
            Some("check") => true,
            Some(own) => return Err(format!("`use` of a trial is `fit` or `check`, not `{own}`")),
        };
        Ok(Self {
            name: text("name")?,
            file: text("file")?.ok_or("each trial in the question needs a `file`")?,
            only_checks,
            reading,
            missing: missing.join(BETWEEN),
            columns: Vec::new(),
            others: list("columns")?,
            start: text("start")?.unwrap_or_default(),
            set: list("set")?.join(BETWEEN),
            leave_out: list("leave_out")?.join(BETWEEN),
            check: list("check")?.join(BETWEEN),
        })
    }

    pub fn written(&self, unit: Unit<'_>) -> WrittenTrial {
        let mut columns: Vec<String> = self.columns.iter().filter_map(Use::write).collect();
        columns.extend(self.others.iter().cloned());
        let mut reading = self.reading.clone();
        let missing = all(&self.missing);
        if !missing.is_empty() {
            reading.insert("missing".to_owned(), missing.into());
        }
        let set = all(&self.set).into_iter().map(|own| match own.split_once('=') {
            Some((name, value)) => {
                format!("{} = {}", name.trim(), with(value, unit(name.trim()).as_deref()))
            }
            None => own,
        });
        WrittenTrial {
            name: self.name.clone(),
            file: self.file.clone(),
            purpose: if self.only_checks { "check" } else { "" },
            reading,
            columns,
            start: Some(self.start.trim().to_owned()).filter(|own| !own.is_empty()),
            set: set.collect(),
            leave_out: all(&self.leave_out),
            check: all(&self.check),
        }
    }
}

impl Problem<String> {
    /// Reads a file. The error says what is wrong with it.
    pub fn read(text: &str) -> Result<Self, String> {
        let all: Map<String, Value> = serde_json::from_str(text)
            .map_err(|own| format!("This is no question about measurements: {own}"))?;
        if let Some(name) = all.keys().find(|own| !["vary", "trials"].contains(&&***own)) {
            return Err(format!("`{name}` has no meaning in a question about measurements"));
        }
        let vary = texts(all.get("vary"), "vary")?;
        let trials = match all.get("trials") {
            None => &[][..],
            Some(Value::Array(own)) => own,
            Some(_) => return Err("`trials` in the question must be a list".to_owned()),
        };
        let trials = trials.iter().map(|own| {
            Trial::read(own.as_object().ok_or("each trial in the question must be an object")?)
        });
        Ok(Self {
            vary: vary.iter().map(|own| Unknown::read(own)).collect(),
            trials: trials.collect::<Result<_, String>>()?,
        })
    }

    /// The question with units for numbers without one.
    pub fn written(&self, unit: Unit<'_>) -> Written {
        let vary = self.vary.iter().filter(|own| !own.name.trim().is_empty());
        Written {
            vary: vary.map(|own| own.write(unit)).collect(),
            trials: self.trials.iter().map(|own| own.written(unit)).collect(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn unit(name: &str) -> Option<String> {
        ["R", "T"].contains(&name).then(|| if name == "R" { "kOhm" } else { "degC" }.to_owned())
    }

    #[test]
    fn a_file_is_the_same_question_after_it_was_shown() {
        let text = r#"{"vary": ["R = 1 .. 40 kOhm from 5 kOhm", "C", "L from 2 mH"],
            "trials": [{"name": "a", "file": "x/a.csv", "use": "check",
            "reading": {"decimal": ",", "missing": ["-999", "x"], "names": 3},
            "columns": ["time = t in ms", "T = in in degC +- 0.5 K", "u = b"], "start": "first",
            "set": ["load = 5 kg", "k = 3"], "leave_out": ["1 .. 2 s", "9 s .."],
            "check": ["3 .. 4 s"]}, {"file": "b.csv"}]}"#;
        let mut own = Problem::read(text).unwrap();
        let first: Value = serde_json::from_str(&own.written(&|_| None).file()).unwrap();
        assert_eq!(first, serde_json::from_str::<Value>(text).unwrap());
        // The same after its columns were found, as far as they are there.
        let trial = &mut own.trials[0];
        let texts = std::mem::take(&mut trial.others);
        for (key, title) in [("t", "t [ms]"), ("in", "in"), ("column 3", "b")] {
            let found = texts.iter().find_map(|own| Use::read(own, key, title));
            trial.columns.push(found.unwrap());
        }
        assert_eq!(trial.columns[1].deviation, "0.5 K");
        let now = own.written(&|_| None).trials.remove(0).columns;
        assert_eq!(now, ["time = t in ms", "T = in in degC +- 0.5 K", "u = column 3"]);
        assert_eq!(Problem::<String>::default().written(&|_| None).file(), "");
    }

    #[test]
    fn numbers_get_units() {
        let own = |own: &str| own.to_owned();
        let one = Unknown { name: own("R"), low: own("1"), high: own("4"), from: own("2") };
        assert_eq!(one.write(&unit), "R = 1 .. 4 kOhm from 2 kOhm");
        let free = Unknown { name: own(" R "), ..Unknown::default() };
        assert_eq!(free.write(&unit), "R");
        let some = Use { key: own("a"), name: own("T"), deviation: own("0.5"), ..Use::default() };
        assert_eq!(some.write().unwrap(), "T = a +- 0.5");
        assert_eq!(Use { name: own(" "), ..some }.write(), None);
    }

    #[test]
    fn other_files_are_refused_with_a_reason() {
        for (text, part) in [
            ("[]", "no question"),
            (r#"{"goals": []}"#, "goals"),
            (r#"{"vary": [1]}"#, "list of texts"),
            (r#"{"trials": [{}]}"#, "needs a `file`"),
            (r#"{"trials": [{"file": "a", "use": "x"}]}"#, "not `x`"),
            (r#"{"trials": [{"file": "a", "colums": []}]}"#, "colums"),
        ] {
            let why = Problem::read(text).unwrap_err();
            assert!(why.contains(part), "{why}");
        }
        assert!(is_meant(br#"{"trials": 1}"#) && !is_meant(br#"{"vary": []}"#));
    }
}
