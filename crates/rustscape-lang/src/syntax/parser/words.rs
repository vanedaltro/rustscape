//! Words with a meaning in some places, and suggestions for misspelt ones.

/// Sections of a component or domain.
pub(super) const SECTIONS: [&str; 13] = [
    "annotations",
    "branches",
    "components",
    "connections",
    "equations",
    "events",
    "inputs",
    "intermediates",
    "modecharts",
    "nodes",
    "outputs",
    "parameters",
    "variables",
];

/// Sections of a domain.
pub(super) const DOMAIN_SECTIONS: [&str; 5] =
    ["equations", "intermediates", "nodes", "parameters", "variables"];

/// Sections that a `for` loop can repeat.
pub(super) const LOOP_SECTIONS: [&str; 3] = ["components", "connections", "nodes"];

/// Sections of a mode chart.
pub(super) const CHART_SECTIONS: [&str; 3] = ["initial", "modes", "transitions"];

/// Sections of a mode.
pub(super) const MODE_SECTIONS: [&str; 2] = ["entry", "equations"];

/// Definitions that start with a name, not a reserved word.
pub(super) const DEFINITIONS: [&str; 4] = ["classdef", "component", "domain", "enumeration"];

/// The candidate that a misspelt word most likely stands for.
pub(super) fn closest<'c>(word: &str, candidates: &[&'c str]) -> Option<&'c str> {
    // Long words cannot be close, and comparing them would take long.
    if word.len() > 24 {
        return None;
    }
    let word = word.to_ascii_lowercase();
    let allowed = if word.len() < 5 { 1 } else { 2 };
    candidates
        .iter()
        .map(|candidate| (distance(&word, candidate), *candidate))
        .filter(|(distance, _)| *distance <= allowed)
        .min()
        .map(|(_, candidate)| candidate)
}

/// Number of characters to insert, remove, replace or swap.
fn distance(left: &str, right: &str) -> usize {
    let (left, right) = (left.as_bytes(), right.as_bytes());
    let mut rows = vec![vec![0; right.len() + 1]; left.len() + 1];
    for i in 0..=left.len() {
        for j in 0..=right.len() {
            if i == 0 || j == 0 {
                rows[i][j] = i + j;
                continue;
            }
            let replaced = rows[i - 1][j - 1] + usize::from(left[i - 1] != right[j - 1]);
            let mut best = replaced.min(rows[i - 1][j] + 1).min(rows[i][j - 1] + 1);
            if i > 1 && j > 1 && left[i - 1] == right[j - 2] && left[i - 2] == right[j - 1] {
                best = best.min(rows[i - 2][j - 2] + 1);
            }
            rows[i][j] = best;
        }
    }
    rows[left.len()][right.len()]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn suggests_only_close_words() {
        assert_eq!(closest("paramters", &SECTIONS), Some("parameters"));
        assert_eq!(closest("Equations", &SECTIONS), Some("equations"));
        assert_eq!(closest("ndoes", &SECTIONS), Some("nodes"));
        assert_eq!(closest("setup", &SECTIONS), None);
        assert_eq!(closest("x", &SECTIONS), None);
    }
}
