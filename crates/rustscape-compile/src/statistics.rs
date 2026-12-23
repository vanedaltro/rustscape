//! Counts that describe a compiled system.

use std::fmt;

use rustscape_ir::Origin;

/// One counted item.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
    /// Hierarchical name or description.
    pub name: String,
    /// Where it was declared or written.
    pub origin: Origin,
}

/// What a system consists of. Each count is the length of a list that names
/// the parts of the model behind it.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Statistics {
    /// Scalar unknowns of the model.
    pub variables: Vec<Entry>,
    /// Scalar equations of the model, named by the component they belong to.
    pub equations: Vec<Entry>,
    /// Quantities that are integrated.
    pub states: Vec<Entry>,
    /// Groups of unknowns that must be solved together.
    pub loops: Vec<Vec<Entry>>,
    /// Conditions that can cause an event.
    pub conditions: Vec<Entry>,
    /// Unknowns that were replaced by simpler expressions.
    pub eliminated: Vec<Entry>,
}

/// Writes the counts, and names for all but the longest lists.
impl fmt::Display for Statistics {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let names = |entries: &[Entry]| {
            entries.iter().map(|entry| entry.name.as_str()).collect::<Vec<_>>().join(", ")
        };
        writeln!(f, "variables: {}", self.variables.len())?;
        writeln!(f, "equations: {}", self.equations.len())?;
        for (title, entries) in [
            ("states", &self.states),
            ("event conditions", &self.conditions),
            ("eliminated", &self.eliminated),
        ] {
            write!(f, "{title}: {}", entries.len())?;
            if entries.is_empty() || entries.len() > 20 {
                writeln!(f)?;
            } else {
                writeln!(f, " ({})", names(entries))?;
            }
        }
        writeln!(f, "algebraic loops: {}", self.loops.len())?;
        for entries in self.loops.iter().take(20) {
            if entries.len() > 20 {
                writeln!(f, "  {} unknowns", entries.len())?;
            } else {
                writeln!(f, "  {}", names(entries))?;
            }
        }
        Ok(())
    }
}
