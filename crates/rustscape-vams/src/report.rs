//! Collecting messages, so that one run reports every independent error.

use std::collections::{HashMap, HashSet};

use rustscape_ir::{Diagnostic, Origin, Severity};

use crate::source::{Sources, Span};
use crate::token::{Expansions, Token, places};

/// Errors kept in one run, and as many warnings and notes.
const LIMIT: usize = 500;

/// Messages of one kind at one place, of which each instance may have one.
const REPEATED: usize = 3;

/// Stands for an error that has been reported already. Whatever depends on
/// the failed part is skipped without another message.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Reported;

/// The result of a step that reports its own errors.
pub(crate) type Outcome<T = ()> = Result<T, Reported>;

#[derive(Debug, Clone, Default)]
pub(crate) struct Reports {
    list: Vec<Diagnostic>,
    /// How many errors were found, and how many other messages.
    found: [usize; 2],
    seen: HashSet<String>,
    /// How many messages of one kind a place has.
    places: HashMap<String, usize>,
    /// All errors, also those that are known already.
    errors: usize,
}

impl Reports {
    /// Keeps a message unless the same one is there already: several
    /// instances of one module have the same mistakes.
    pub fn push(&mut self, diagnostic: Diagnostic) -> Reported {
        self.errors += usize::from(diagnostic.severity == Severity::Error);
        if let Some((origin, _)) = diagnostic.labels.first() {
            let kind = diagnostic.code.as_deref().unwrap_or_default();
            let count = self.places.entry(format!("{kind} {origin}")).or_default();
            *count += 1;
            if *count > REPEATED {
                return Reported;
            }
        }
        let found = &mut self.found[usize::from(diagnostic.severity != Severity::Error)];
        if *found <= LIMIT {
            if self.seen.insert(diagnostic.to_string()) {
                *found += 1;
                if *found <= LIMIT {
                    self.list.push(diagnostic);
                }
            }
        } else {
            *found += 1;
        }
        Reported
    }

    pub fn extend(&mut self, other: impl IntoIterator<Item = Diagnostic>) {
        for diagnostic in other {
            self.push(diagnostic);
        }
    }

    pub fn has_errors(&self) -> bool {
        self.found[0] > 0
    }

    /// How many errors were found, those included that are not kept.
    pub fn error_count(&self) -> usize {
        self.errors
    }

    /// Whether further errors are only counted.
    pub fn is_full(&self) -> bool {
        self.found[0] > LIMIT
    }

    #[cfg(test)]
    pub fn list(&self) -> &[Diagnostic] {
        &self.list
    }

    /// The messages in the order of files and lines, with a note if some were
    /// left out. Those without a place come first.
    pub fn into_list(mut self) -> Vec<Diagnostic> {
        self.list.sort_by_cached_key(|diagnostic| match diagnostic.labels.first() {
            Some((Origin::Source { file, line, column }, _)) => {
                Some((file.to_string(), *line, *column))
            }
            _ => None,
        });
        for (found, what) in self.found.into_iter().zip(["errors", "warnings and notes"]) {
            if found > LIMIT {
                let message = format!("only the first {LIMIT} {what} are shown");
                self.list.push(Diagnostic::note("more-messages", message));
            }
        }
        self.list
    }
}

/// Adds the place of a token to a message: where the user wrote it and, if it
/// comes from a macro, where that is defined.
pub(crate) fn locate(
    diagnostic: Diagnostic,
    sources: &Sources,
    expansions: &Expansions,
    token: Token,
    label: &str,
) -> Diagnostic {
    /// The way to an included file is shown up to this many steps.
    const SHOWN: usize = 4;
    let first = diagnostic.labels.is_empty();
    let places = places(sources, expansions, token);
    let mut result = diagnostic;
    if first {
        result = result.with_excerpt(sources.excerpt(places[0].0));
    }
    let including = |span: &Span| sources.included(span.file);
    let way: Vec<Span> = std::iter::successors(including(&places[0].0), including).collect();
    for (index, (span, text)) in places.into_iter().enumerate() {
        let text = match (index, label.is_empty(), text.is_empty()) {
            (0, false, true) => label.to_owned(),
            (0, false, false) => format!("{label}, {text}"),
            (0, true, true) => "here".to_owned(),
            _ => text,
        };
        result = result.at(&sources.origin(span), text);
    }
    if first {
        for span in way.into_iter().take(SHOWN) {
            result = result.at(&sources.origin(span), "which is included here".to_owned());
        }
    }
    result
}

/// A text for use in a message, shortened if it is long.
pub(crate) fn shorten(text: &str) -> String {
    const LONGEST: usize = 40;
    let line = text.lines().next().unwrap_or_default();
    if line.chars().count() <= LONGEST && line.len() == text.len() {
        return text.to_owned();
    }
    let start: String = line.chars().take(LONGEST).collect();
    format!("{start}...")
}

/// The candidate whose spelling is closest to a name, if any is close.
pub(crate) fn closest<'c>(
    name: &str,
    candidates: impl IntoIterator<Item = &'c str>,
) -> Option<&'c str> {
    const LONGEST: usize = 40;
    let allowed = match name.len() {
        0..=2 => 0,
        3..=5 => 1,
        6..=LONGEST => 2,
        _ => return None,
    };
    let lower = name.to_lowercase();
    candidates
        .into_iter()
        .filter(|other| other.len() <= LONGEST && *other != name)
        .map(|other| (distance(lower.as_bytes(), other.to_lowercase().as_bytes()), other))
        .filter(|(distance, _)| *distance <= allowed)
        .min_by(|a, b| (a.0, a.1).cmp(&(b.0, b.1)))
        .map(|(_, other)| other)
}

/// Number of letters to insert, drop or replace.
fn distance(a: &[u8], b: &[u8]) -> usize {
    let mut previous: Vec<usize> = (0..=b.len()).collect();
    for (i, left) in a.iter().enumerate() {
        let mut row = vec![i + 1];
        for (j, right) in b.iter().enumerate() {
            let replace = previous[j] + usize::from(left != right);
            row.push(replace.min(previous[j + 1] + 1).min(row[j] + 1));
        }
        previous = row;
    }
    previous[b.len()]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_close_names() {
        let names = ["resistor", "R", "voltage", "gate"];
        assert_eq!(closest("resistr", names), Some("resistor"));
        assert_eq!(closest("Voltage", names), Some("voltage"));
        assert_eq!(closest("r", names), Some("R"));
        assert_eq!(closest("Q", names), None);
        assert_eq!(closest(&"x".repeat(100), names), None);
    }

    #[test]
    fn keeps_a_limited_number_of_messages() {
        let mut reports = Reports::default();
        for index in 0..=LIMIT {
            reports.push(Diagnostic::error("unexpected", format!("{index}")));
            reports.push(Diagnostic::error("unexpected", format!("{index}")));
        }
        let list = reports.into_list();
        assert_eq!(list.len(), LIMIT + 1);
        assert_eq!(list[LIMIT].code.as_deref(), Some("more-messages"));
    }
}
