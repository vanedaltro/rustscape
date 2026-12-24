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
    /// Cases ran and none pass, or the feature is refused on purpose.
    Unsupported,
    /// No case compares with documented behaviour, so nothing is claimed.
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
    /// How many of them only show a rule of our own, where the guides leave
    /// the behaviour open.
    pub own_rules: usize,
    /// Whether the feature is refused on purpose.
    pub refused: bool,
    /// What is known to be missing.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub missing: String,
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
            .filter(|case| !matches!(case.outcome, Outcome::Passed { .. } | Outcome::NotRun))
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
            let _ = writeln!(out, "\n## {area}\n\n| Feature | Status | Cases passing | Notes |");
            out.push_str("|---|---|---|---|\n");
            for feature in self.features.iter().filter(|feature| feature.area == area) {
                let _ = writeln!(
                    out,
                    "| {} | {} | {}/{} | {} |",
                    feature.title,
                    feature.status.label(),
                    feature.passed,
                    feature.cases,
                    note(feature)
                );
            }
        }
        out.push_str("\n## Cases\n\n");
        if self.cases.is_empty() {
            out.push_str("There are no cases yet.\n");
        }
        for case in &self.cases {
            let _ = writeln!(out, "- `{}`: {}", case.name, describe(&case.outcome));
            if let Some(rule) = &case.own_rule {
                let _ = writeln!(out, "  - Our own rule: {rule}");
            }
        }
        out
    }
}

fn note(feature: &FeatureStatus) -> String {
    if feature.refused {
        return match (feature.cases, feature.passed) {
            (0, _) => "to be refused with an error",
            (all, passed) if all == passed => "refused with an error, as planned",
            _ => "not always refused with an error, as planned",
        }
        .to_owned();
    }
    if !feature.missing.is_empty() {
        return format!("missing, with an error: {}", feature.missing);
    }
    match feature.own_rules {
        0 => String::new(),
        own if own == feature.cases => {
            "only our own rule is shown; the guides leave it open".into()
        }
        1 => "1 case only shows our own rule".to_owned(),
        own => format!("{own} cases only show our own rule"),
    }
}

/// Describes an outcome in one line, or in several if messages have more.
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
        Outcome::Different { problems } => format!("failed; {}", problems.join("; ")),
        Outcome::Error { message } => format!("error; {message}"),
        Outcome::NotRun => "not run; no engine supports this model yet".to_owned(),
    }
}

fn feature_status(feature: &Feature, cases: &[CaseResult]) -> FeatureStatus {
    let covering: Vec<&CaseResult> =
        cases.iter().filter(|case| case.features.contains(&feature.id)).collect();
    let passed = covering.iter().filter(|c| matches!(c.outcome, Outcome::Passed { .. })).count();
    let ran = covering.iter().filter(|c| c.outcome != Outcome::NotRun).count();
    let own_rules = covering.iter().filter(|case| case.own_rule.is_some()).count();
    // Rules of our own neither prove nor disprove compatibility.
    let evidence = || covering.iter().filter(|case| case.own_rule.is_none());
    let proven = evidence().any(|case| matches!(case.outcome, Outcome::Passed { .. }));
    let tried = evidence().any(|case| case.outcome != Outcome::NotRun);
    let status = match (passed, ran) {
        (_, 0) => Status::Unverified,
        (0, _) => Status::Unsupported,
        _ if feature.refused => Status::Unsupported,
        _ if !tried => Status::Unverified,
        _ if !proven => Status::Unsupported,
        _ if passed < covering.len() || !feature.missing.is_empty() => Status::Partial,
        _ => Status::Supported,
    };
    FeatureStatus {
        id: feature.id.clone(),
        area: feature.area.clone(),
        title: feature.title.clone(),
        status,
        passed,
        cases: covering.len(),
        own_rules,
        refused: feature.refused,
        missing: feature.missing.clone(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn status(refused: bool, cases: &[(Outcome, Option<&str>)]) -> FeatureStatus {
        let [id, area, title] = ["a", "b", "c"].map(str::to_owned);
        let missing = String::new();
        let feature = Feature { id: id.clone(), area, title, refused, missing };
        let cases: Vec<CaseResult> = cases
            .iter()
            .map(|(outcome, rule)| CaseResult {
                name: "case".to_owned(),
                features: vec![id.clone()],
                own_rule: rule.map(str::to_owned),
                outcome: outcome.clone(),
            })
            .collect();
        feature_status(&feature, &cases)
    }

    #[test]
    fn our_own_rules_are_no_evidence_of_compatibility() {
        let passed = Outcome::Passed { largest_error: None };
        let failed = Outcome::Different { problems: Vec::new() };
        let only = status(false, &[(passed.clone(), Some("ours"))]);
        assert_eq!((only.status, only.own_rules), (Status::Unverified, 1));
        assert!(note(&only).contains("open"));
        let mixed = status(false, &[(passed.clone(), Some("ours")), (passed.clone(), None)]);
        assert_eq!(mixed.status, Status::Supported);
        assert_eq!(note(&mixed), "1 case only shows our own rule");
        let partial = status(false, &[(failed.clone(), Some("ours")), (passed.clone(), None)]);
        assert_eq!(partial.status, Status::Partial);
        let disproven = status(false, &[(failed, None), (passed.clone(), Some("ours"))]);
        assert_eq!(disproven.status, Status::Unsupported);
        let untried = status(false, &[(Outcome::NotRun, None), (passed, Some("ours"))]);
        assert_eq!(untried.status, Status::Unverified);
    }

    #[test]
    fn a_feature_with_something_missing_is_partial() {
        let [id, area, title, missing] = ["a", "b", "c", "wings"].map(str::to_owned);
        let feature = Feature { id: id.clone(), area, title, refused: false, missing };
        let case = CaseResult {
            name: "case".to_owned(),
            features: vec![id],
            own_rule: None,
            outcome: Outcome::Passed { largest_error: None },
        };
        let status = feature_status(&feature, &[case]);
        assert_eq!(status.status, Status::Partial);
        assert_eq!(note(&status), "missing, with an error: wings");
    }

    #[test]
    fn a_refused_feature_is_never_supported() {
        let refused = status(true, &[(Outcome::Passed { largest_error: None }, None)]);
        assert_eq!((refused.status, refused.passed), (Status::Unsupported, 1));
        assert_eq!(note(&refused), "refused with an error, as planned");
        let accepted = status(true, &[(Outcome::Different { problems: Vec::new() }, None)]);
        assert_eq!(accepted.status, Status::Unsupported);
        assert!(note(&accepted).starts_with("not always"));
        assert!(note(&status(true, &[])).starts_with("to be"));
    }
}
