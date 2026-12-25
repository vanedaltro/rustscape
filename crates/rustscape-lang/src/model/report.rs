//! Collecting messages, so that one run reports every independent error.

use std::collections::HashSet;

use rustscape_ir::{Diagnostic, Severity};

/// Errors kept in one run, and as many warnings and notes. Whatever follows is
/// hardly ever read, but it is counted.
const LIMIT: usize = 500;

/// Stands for an error that has been reported already. Whatever depends on the
/// failed part is skipped without another message.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Reported;

/// The result of a step that reports its own errors.
pub(super) type Outcome<T = ()> = Result<T, Reported>;

/// The help of an error about a member that only exists with other values.
pub(super) const NOT_CHOSEN: &str = "the condition of the section that declares it does not hold";

/// Whether an error can be due to nothing but the value of a parameter.
fn follows_from_values(error: &Diagnostic) -> bool {
    match error.code.as_deref() {
        Some("unknown-name") => error.help.as_deref() == Some(NOT_CHOSEN),
        Some("index-out-of-range" | "size-mismatch" | "invalid-value" | "invalid-range") => true,
        _ => false,
    }
}

/// Which messages are kept.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Attention {
    /// All.
    Full,
    /// All but wrong units and sizes. This is for components that leave the
    /// size and unit of an input open when nothing is connected to it.
    Untyped,
    /// Only errors about names that exist nowhere, and about functions that
    /// cannot work with any arguments. This is for branches that are not used
    /// with the current parameter values: a wrong size there may be the very
    /// reason for the condition, a wrong name is a mistake.
    Names,
    /// None.
    Nothing,
}

#[derive(Debug)]
pub(super) struct Reports {
    /// The messages, each with what makes it different from others.
    list: Vec<(String, Diagnostic)>,
    /// How many errors were found, and how many other messages.
    found: [usize; 2],
    seen: HashSet<String>,
    attention: Attention,
    /// What members are evaluated with, whoever needs them first.
    pub base: Attention,
}

impl Reports {
    pub fn new() -> Self {
        Self {
            list: Vec::new(),
            found: [0; 2],
            seen: HashSet::new(),
            attention: Attention::Full,
            base: Attention::Full,
        }
    }

    /// Changes what is kept and returns the previous setting.
    pub fn attend(&mut self, attention: Attention) -> Attention {
        std::mem::replace(&mut self.attention, attention)
    }

    pub fn attention(&self) -> Attention {
        self.attention
    }

    /// Keeps a message unless the same one is there already: several instances
    /// of one component have the same mistakes.
    pub fn push(&mut self, diagnostic: Diagnostic) {
        let key = diagnostic.to_string();
        self.push_as(key, diagnostic);
    }

    /// Like [`Reports::push`], but takes messages with the same key for the
    /// same.
    pub fn push_as(&mut self, key: String, diagnostic: Diagnostic) {
        let wanted = match self.attention {
            Attention::Full => true,
            Attention::Untyped => !matches!(
                diagnostic.code.as_deref(),
                Some("unit-mismatch" | "size-mismatch" | "equation-count")
            ),
            Attention::Names => matches!(
                diagnostic.code.as_deref(),
                Some(
                    "unknown-name"
                        | "unknown-function"
                        | "not-available"
                        | "ambiguous-name"
                        | "time-dependent"
                        | "recursion"
                        | "undefined-result"
                )
            ),
            Attention::Nothing => false,
        };
        if wanted && self.seen.insert(key.clone()) {
            let found = &mut self.found[usize::from(diagnostic.severity != Severity::Error)];
            *found += 1;
            if *found <= LIMIT {
                self.list.push((key, diagnostic));
            }
        }
    }

    pub fn extend(&mut self, diagnostics: impl IntoIterator<Item = Diagnostic>) {
        diagnostics.into_iter().for_each(|diagnostic| self.push(diagnostic));
    }

    /// The number of messages so far, for [`Reports::explain`].
    pub fn count(&self) -> usize {
        self.list.len()
    }

    /// Puts messages before those since `mark` that they are the reason of.
    /// Errors that only follow from the values of parameters are left out.
    pub fn explain(&mut self, mark: usize, reasons: Vec<Diagnostic>) {
        let later = self.list.split_off(mark.min(self.list.len()));
        self.extend(reasons);
        for (key, diagnostic) in later {
            if diagnostic.severity == Severity::Error && follows_from_values(&diagnostic) {
                self.found[0] -= 1;
                self.seen.remove(&key);
            } else {
                self.list.push((key, diagnostic));
            }
        }
    }

    /// Reports for the members of a definition.
    pub fn attend_base(&mut self) -> Attention {
        self.attend(self.base)
    }

    pub fn has_errors(&self) -> bool {
        self.found[0] > 0
    }

    /// The messages since the last call, each with its key.
    pub fn take(&mut self) -> Vec<(String, Diagnostic)> {
        std::mem::take(&mut self.list)
    }

    /// The messages, with a note if some were left out.
    pub fn into_list(self) -> Vec<Diagnostic> {
        let mut list: Vec<Diagnostic> = self.list.into_iter().map(|(_, found)| found).collect();
        for (found, what) in self.found.into_iter().zip(["errors", "warnings and notes"]) {
            if found > LIMIT {
                let message = format!("only {LIMIT} of {found} {what} are shown");
                list.push(Diagnostic::note("more-messages", message));
            }
        }
        list
    }
}
