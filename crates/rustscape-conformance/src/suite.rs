//! Finds cases, runs them and collects outcomes.

use std::collections::BTreeSet;
use std::path::Path;
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};

use serde::{Deserialize, Serialize};

use crate::compare::{Sample, compare};
use crate::manifest::{Case, Expected, Manifest, Reference, Severity};
use crate::trajectory::Trajectories;

/// A language feature or engine capability whose status is published.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Feature {
    /// Stable identifier used in case manifests.
    pub id: String,
    /// Group heading in the report.
    pub area: String,
    /// Human-readable name.
    pub title: String,
    /// Whether the feature is refused on purpose. Its cases then prove that an
    /// error says so.
    #[serde(default)]
    pub refused: bool,
    /// What is still missing, although all cases pass. Some of them prove that
    /// an error says so.
    #[serde(default)]
    pub missing: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct FeatureFile {
    feature: Vec<Feature>,
}

/// Simulates the model of a case.
pub trait Runner: Sync {
    /// Whether this runner can simulate the model of a case.
    fn supports(&self, manifest: &Manifest) -> bool;

    /// Simulates the case.
    ///
    /// # Errors
    ///
    /// Returns a message if the case itself cannot be used. Errors of the
    /// model are part of the result.
    fn run(&self, case: &Case) -> Result<Observed, String>;
}

/// What an engine did with a model.
#[derive(Debug, Clone, PartialEq)]
pub struct Observed {
    /// All messages of the compiler and the run.
    pub messages: Vec<Message>,
    /// How it ended.
    pub end: End,
}

/// How the simulation of a model ended.
#[derive(Debug, Clone, PartialEq)]
pub enum End {
    /// The run reached the end.
    Reached(Trajectories),
    /// The run stopped at this time.
    Stopped(f64),
    /// The model could not be built or started.
    NotBuilt,
}

/// A message of an engine.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Message {
    /// How serious it is.
    pub severity: Severity,
    /// Names the kind of problem.
    pub code: Option<String>,
    /// The places involved, each a file and a line such as `pump.ssc:7`.
    pub places: Vec<String>,
    /// The complete text.
    pub text: String,
}

impl Message {
    /// Whether this is the message that a case expects.
    fn fits(&self, expected: &Expected) -> bool {
        self.severity == expected.severity
            && (expected.code.is_none() || self.code == expected.code)
            && expected.place.as_ref().is_none_or(|place| self.places.contains(place))
            && expected.contains.iter().all(|part| self.text.contains(part.as_str()))
    }
}

/// What happened to one case.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(tag = "status", rename_all = "kebab-case")]
pub enum Outcome {
    /// Every sample was within tolerance.
    Passed {
        /// The sample with the largest difference.
        largest_error: Option<Sample>,
    },
    /// At least one sample was outside tolerance.
    Failed {
        /// The first violation of each failing signal.
        violations: Vec<Sample>,
    },
    /// The messages or the end of the run were not the expected ones.
    Different {
        /// Each difference.
        problems: Vec<String>,
    },
    /// The engine reported an error.
    Error {
        /// The engine's message.
        message: String,
    },
    /// No runner supports this kind of model.
    NotRun,
}

/// The outcome of one case.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct CaseResult {
    /// Case name.
    pub name: String,
    /// Features the case covers.
    pub features: Vec<String>,
    /// The rule of our own that the case shows, if the guides leave it open.
    pub own_rule: Option<String>,
    /// What happened.
    pub outcome: Outcome,
}

/// Reads the list of tracked features.
///
/// # Errors
///
/// Returns a message if the file is malformed or an identifier is repeated.
pub fn load_features(path: &Path) -> Result<Vec<Feature>, String> {
    let context = |e: &dyn std::fmt::Display| format!("{}: {e}", path.display());
    let text = std::fs::read_to_string(path).map_err(|e| context(&e))?;
    let features = toml::from_str::<FeatureFile>(&text).map_err(|e| context(&e))?.feature;
    let mut seen = BTreeSet::new();
    match features.iter().find(|feature| !seen.insert(&feature.id)) {
        Some(repeated) => Err(context(&format!("feature `{}` is listed twice", repeated.id))),
        None => Ok(features),
    }
}

/// Loads every case directory below `directory`, in name order.
///
/// # Errors
///
/// Returns every problem found, so all invalid cases can be fixed at once.
pub fn load_cases(directory: &Path, features: &[Feature]) -> Result<Vec<Case>, Vec<String>> {
    let context = |e: std::io::Error| vec![format!("{}: {e}", directory.display())];
    let mut paths = Vec::new();
    for entry in std::fs::read_dir(directory).map_err(context)? {
        let path = entry.map_err(context)?.path();
        if path.is_dir() {
            paths.push(path);
        }
    }
    paths.sort();

    let known: BTreeSet<&str> = features.iter().map(|feature| feature.id.as_str()).collect();
    let (mut cases, mut problems) = (Vec::new(), Vec::new());
    for path in paths {
        match Case::load(&path) {
            Ok(case) => {
                for id in &case.manifest.features {
                    if !known.contains(id.as_str()) {
                        problems.push(format!("{}: unknown feature `{id}`", case.name));
                    }
                }
                cases.push(case);
            }
            Err(problem) => problems.push(problem),
        }
    }
    if problems.is_empty() { Ok(cases) } else { Err(problems) }
}

/// Runs each case with the first runner that supports its model, several at a
/// time. The results have the order of the cases.
#[must_use]
pub fn run_cases(cases: &[Case], runners: &[&dyn Runner]) -> Vec<CaseResult> {
    let next = AtomicUsize::new(0);
    let done = Mutex::new(Vec::with_capacity(cases.len()));
    let work = || {
        while let Some((index, case)) = {
            let index = next.fetch_add(1, Ordering::Relaxed);
            cases.get(index).map(|case| (index, case))
        } {
            let result = CaseResult {
                name: case.name.clone(),
                features: case.manifest.features.clone(),
                own_rule: case.manifest.own_rule.clone(),
                outcome: run_case(case, runners),
            };
            if let Ok(mut done) = done.lock() {
                done.push((index, result));
            }
        }
    };
    let threads = std::thread::available_parallelism().map_or(1, usize::from).min(cases.len());
    std::thread::scope(|scope| {
        for _ in 0..threads {
            scope.spawn(work);
        }
    });
    let mut done = done.into_inner().unwrap_or_default();
    done.sort_by_key(|(index, _)| *index);
    done.into_iter().map(|(_, result)| result).collect()
}

fn run_case(case: &Case, runners: &[&dyn Runner]) -> Outcome {
    let Some(runner) = runners.iter().find(|runner| runner.supports(&case.manifest)) else {
        return Outcome::NotRun;
    };
    match case.reference().and_then(|reference| Ok((reference, runner.run(case)?))) {
        Err(message) => Outcome::Error { message },
        Ok((reference, observed)) => judge(case, reference.as_ref(), &observed),
    }
}

fn judge(case: &Case, reference: Option<&Trajectories>, observed: &Observed) -> Outcome {
    let errors = || {
        let errors = observed.messages.iter().filter(|m| m.severity == Severity::Error);
        errors.map(|m| m.text.clone()).collect::<Vec<_>>().join("\n")
    };
    let mut problems = Vec::new();
    let expected_stop = match case.manifest.reference {
        Reference::Error { time, .. } => time,
        _ => None,
    };
    let compared = match (&observed.end, reference, expected_stop) {
        (End::NotBuilt | End::Stopped(_), Some(_), _) => {
            return Outcome::Error { message: errors() };
        }
        (End::Reached(actual), Some(reference), _) => Some((reference.clone(), actual.clone())),
        (End::NotBuilt, None, None) => None,
        (End::Stopped(actual), None, Some(expected)) => {
            // The end of the run is compared like any other value.
            let end = |time: f64| {
                let signals = [("end of the run".to_owned(), vec![time])].into();
                Trajectories::new(vec![expected], signals)
            };
            match (end(expected), end(*actual)) {
                (Ok(expected), Ok(actual)) => Some((expected, actual)),
                (Err(message), _) | (_, Err(message)) => return Outcome::Error { message },
            }
        }
        (End::Reached(_), None, _) => {
            problems.push("there was no error, although one is expected".to_owned());
            None
        }
        (End::Stopped(_), None, None) => {
            problems.push("the model was built, although an error is expected".to_owned());
            None
        }
        (End::NotBuilt, None, Some(time)) => {
            problems.push(format!("the model could not be run up to t = {time}"));
            None
        }
    };
    if let Some((reference, actual)) = &compared {
        let known = actual.signals();
        let absent = reference.signals().keys().filter(|name| !known.contains_key(*name));
        problems.extend(absent.map(|name| {
            let names: Vec<&str> = known.keys().map(String::as_str).collect();
            format!("the results have no signal `{name}`, only {}", names.join(", "))
        }));
    }
    problems.extend(differences(&case.manifest.messages, &observed.messages));
    if !problems.is_empty() {
        return Outcome::Different { problems };
    }
    let (Some((reference, actual)), Some(tolerance)) = (compared, case.manifest.tolerance) else {
        return Outcome::Passed { largest_error: None };
    };
    let comparison = compare(&reference, &actual, tolerance);
    if comparison.passed() {
        Outcome::Passed { largest_error: comparison.largest }
    } else {
        Outcome::Failed { violations: comparison.violations }
    }
}

/// Messages that are missing and those that nobody expects.
fn differences(expected: &[Expected], actual: &[Message]) -> Vec<String> {
    let missing = expected.iter().filter(|e| !actual.iter().any(|m| m.fits(e))).map(|e| {
        let code = e.code.as_ref().map_or_default(|code| format!(" `{code}`"));
        let place = e.place.as_ref().map_or_default(|place| format!(" at {place}"));
        let parts: Vec<String> = e.contains.iter().map(|part| format!("`{part}`")).collect();
        let parts =
            if parts.is_empty() { String::new() } else { format!(" with {}", parts.join(", ")) };
        format!("missing {}{code}{place}{parts}", label(e.severity))
    });
    let surplus = actual.iter().filter(|m| !expected.iter().any(|e| m.fits(e)));
    let surplus = surplus.map(|m| {
        let code = m.code.as_ref().map_or_default(|code| format!(" `{code}`"));
        format!("unexpected{code} {}", m.text)
    });
    let mut problems: Vec<String> = missing.chain(surplus).collect();
    // One entry could hide a second message that looks like the first.
    if problems.is_empty() && expected.len() != actual.len() {
        let texts: Vec<&str> = actual.iter().map(|m| m.text.as_str()).collect();
        let (listed, given) = (expected.len(), actual.len());
        problems
            .push(format!("{listed} messages are listed, but {given} given: {}", texts.join("; ")));
    }
    problems
}

fn label(severity: Severity) -> &'static str {
    match severity {
        Severity::Error => "error",
        Severity::Warning => "warning",
        Severity::Note => "note",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn message(severity: Severity, code: &str, place: &str) -> Message {
        let (code, places) = (Some(code.to_owned()), vec![place.to_owned()]);
        Message { severity, code, places, text: "a message".to_owned() }
    }

    fn expected(severity: Severity, code: &str, place: &str) -> Expected {
        let (code, place) = (Some(code.to_owned()), Some(place.to_owned()));
        Expected { severity, code, place, contains: vec!["message".to_owned()] }
    }

    #[test]
    fn messages_fit_only_with_code_place_severity_and_text() {
        let wanted = [expected(Severity::Warning, "odd", "m.ssc:3")];
        let odd = message(Severity::Warning, "odd", "m.ssc:3");
        assert_eq!(differences(&wanted, std::slice::from_ref(&odd)).len(), 0);
        for other in [
            message(Severity::Error, "odd", "m.ssc:3"),
            message(Severity::Warning, "even", "m.ssc:3"),
            message(Severity::Warning, "odd", "m.ssc:33"),
            Message { text: "nothing".to_owned(), ..odd.clone() },
        ] {
            assert_eq!(differences(&wanted, &[other]).len(), 2, "one missing and one surplus");
        }
        let missing = &differences(&wanted, &[])[0];
        assert_eq!(missing, "missing warning `odd` at m.ssc:3 with `message`");
        let twice = [odd.clone(), odd.clone()];
        assert!(differences(&wanted, &twice)[0].starts_with("1 messages are listed, but 2 given"));
        assert!(differences(&[], &[odd])[0].starts_with("unexpected `odd`"));
    }
}
