//! The published compatibility report.

use std::fmt::Write as _;

use serde::Serialize;

use crate::suite::{CaseResult, Feature, Outcome};

/// How well a feature is proven to work.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum Status {
    /// Every case passes.
    Supported,
    /// Some cases pass.
    Partial,
    /// Cases ran and none pass.
    Unsupported,
    /// No case has run, so nothing is claimed.
    Unverified,
}

/// A feature with the status derived from its cases.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct FeatureStatus {
    /// Stable identifier.
    pub id: String,
    /// Group heading.
    pub area: String,
    /// Human-readable name.
    pub title: String,
    /// Derived status.
    pub status: Status,
    /// Number of passing cases.
    pub passed: usize,
    /// Number of cases covering the feature.
    pub cases: usize,
}

/// The complete report for one platform.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Report {
    /// Operating system and processor.
    pub platform: String,
    /// Status of every tracked feature.
    pub features: Vec<FeatureStatus>,
    /// Outcome of every case.
    pub cases: Vec<CaseResult>,
}

impl Status {
    fn label(self) -> &'static str {
        match self {
            Self::Supported => "supported",
            Self::Partial => "partial",
            Self::Unsupported => "unsupported",
            Self::Unverified => "unverified",
        }
    }
}

impl Report {
    /// Derives the status of each feature from the case results.
    #[must_use]
    pub fn new(platform: &str, features: &[Feature], cases: Vec<CaseResult>) -> Self {
        let features = features.iter().map(|feature| feature_status(feature, &cases)).collect();
        Self { platform: platform.to_owned(), features, cases }
    }

    /// Cases that ran and did not pass.
    pub fn failures(&self) -> impl Iterator<Item = &CaseResult> {
        self.cases
            .iter()
            .filter(|case| matches!(case.outcome, Outcome::Failed { .. } | Outcome::Error { .. }))
    }

    /// Formats the report as JSON.
    ///
    /// # Errors
    ///
    /// Returns the serialiser's message; not expected for a valid report.
    pub fn to_json(&self) -> Result<String, String> {
        serde_json::to_string_pretty(self).map(|text| text + "\n").map_err(|e| e.to_string())
    }

    /// Formats the report as Markdown.
    #[must_use]
    pub fn to_markdown(&self) -> String {
        let mut out = format!("# Compatibility report\n\nPlatform: {}\n", self.platform);
        let mut areas: Vec<&str> = Vec::new();
        for feature in &self.features {
            if !areas.contains(&feature.area.as_str()) {
                areas.push(&feature.area);
            }
        }
        for area in areas {
            let _ =
                write!(out, "\n## {area}\n\n| Feature | Status | Cases passing |\n|---|---|---|\n");
            for feature in self.features.iter().filter(|feature| feature.area == area) {
                let _ = writeln!(
                    out,
                    "| {} | {} | {}/{} |",
                    feature.title,
                    feature.status.label(),
                    feature.passed,
                    feature.cases
                );
            }
        }
        out.push_str("\n## Cases\n\n");
        if self.cases.is_empty() {
            out.push_str("There are no cases yet.\n");
        }
        for case in &self.cases {
            let _ = writeln!(out, "- `{}`: {}", case.name, describe(&case.outcome));
        }
        out
    }
}

/// Describes an outcome in one line.
#[must_use]
pub fn describe(outcome: &Outcome) -> String {
    match outcome {
        Outcome::Passed { largest_error: Some(sample) } => format!(
            "passed; largest error {:.3e} in `{}` at t = {}",
            sample.error.unwrap_or(f64::NAN),
            sample.signal,
            sample.time
        ),
        Outcome::Passed { largest_error: None } => "passed".to_owned(),
        Outcome::Failed { violations } => {
            let list: Vec<String> = violations
                .iter()
                .map(|sample| {
                    let actual = sample
                        .actual
                        .map_or_else(|| "no finite value".to_owned(), |value| value.to_string());
                    format!(
                        "`{}` at t = {}: expected {}, got {actual} (allowed difference {:.3e})",
                        sample.signal, sample.time, sample.expected, sample.allowed
                    )
                })
                .collect();
            format!("failed; {}", list.join("; "))
        }
        Outcome::Error { message } => format!("error; {message}"),
        Outcome::NotRun => "not run; no engine supports this model yet".to_owned(),
    }
}

fn feature_status(feature: &Feature, cases: &[CaseResult]) -> FeatureStatus {
    let covering: Vec<&Outcome> = cases
        .iter()
        .filter(|case| case.features.contains(&feature.id))
        .map(|case| &case.outcome)
        .collect();
    let passed = covering.iter().filter(|o| matches!(o, Outcome::Passed { .. })).count();
    let ran = covering.iter().filter(|o| !matches!(o, Outcome::NotRun)).count();
    let status = match (passed, ran) {
        (_, 0) => Status::Unverified,
        (0, _) => Status::Unsupported,
        _ if passed == covering.len() => Status::Supported,
        _ => Status::Partial,
    };
    FeatureStatus {
        id: feature.id.clone(),
        area: feature.area.clone(),
        title: feature.title.clone(),
        status,
        passed,
        cases: covering.len(),
    }
}
