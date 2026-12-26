//! Words with a meaning in some places, and suggestions for misspelt ones.

/// Sections of a component or domain.
pub(super) const SECTIONS: [&str; 14] = [
    "annotations",
    "branches",
    "components",
    "connections",
    "equations",
    "events",
    "faults",
    "inputs",
    "intermediates",
    "modecharts",
    "nodes",
    "outputs",
    "parameters",
    "variables",
];

/// Sections that only a mechanism has.
pub(super) const MECHANISM_PARTS: [&str; 6] =
    ["bodies", "constraints", "contacts", "joints", "ports", "sensors"];

/// All sections of a mechanism.
pub(super) const MECHANISM_SECTIONS: [&str; 18] = [
    "annotations",
    "bodies",
    "branches",
    "constraints",
    "contacts",
    "equations",
    "events",
    "faults",
    "inputs",
    "intermediates",
    "joints",
    "modecharts",
    "nodes",
    "outputs",
    "parameters",
    "ports",
    "sensors",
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

/// Sections of a fault.
pub(super) const FAULT_SECTIONS: [&str; 3] = ["changes", "equations", "parameters"];

/// Definitions that start with a name, not a reserved word.
pub(super) const DEFINITIONS: [&str; 5] =
    ["classdef", "component", "domain", "enumeration", "mechanism"];

/// The candidate that a misspelt word most likely stands for.
pub(super) fn closest(word: &str, candidates: &[&'static str]) -> Option<&'static str> {
    crate::spelling::closest(word, candidates.iter().copied())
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
