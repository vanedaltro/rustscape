//! Finds cases, runs them and collects outcomes.

use std::collections::BTreeSet;
use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::compare::{Sample, compare};
use crate::manifest::Case;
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
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct FeatureFile {
    feature: Vec<Feature>,
}

/// Simulates the model of a case.
pub trait Runner {
    /// Whether this runner can simulate the given model file.
    fn supports(&self, model: &Path) -> bool;

    /// Simulates the case.
    ///
    /// # Errors
    ///
    /// Returns the engine's message if the model does not compile or run.
    fn run(&self, case: &Case) -> Result<Trajectories, String>;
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

/// Runs each case with the first runner that supports its model.
#[must_use]
pub fn run_cases(cases: &[Case], runners: &[&dyn Runner]) -> Vec<CaseResult> {
    cases
        .iter()
        .map(|case| CaseResult {
            name: case.name.clone(),
            features: case.manifest.features.clone(),
            outcome: run_case(case, runners),
        })
        .collect()
}

fn run_case(case: &Case, runners: &[&dyn Runner]) -> Outcome {
    let Some(runner) = runners.iter().find(|runner| runner.supports(&case.manifest.model)) else {
        return Outcome::NotRun;
    };
    let results = case.reference().and_then(|reference| Ok((reference, runner.run(case)?)));
    match results {
        Err(message) => Outcome::Error { message },
        Ok((reference, actual)) => {
            let comparison = compare(&reference, &actual, case.manifest.tolerance);
            if comparison.passed() {
                Outcome::Passed { largest_error: comparison.largest }
            } else {
                Outcome::Failed { violations: comparison.violations }
            }
        }
    }
}
