//! What went wrong in one operation.

use std::fmt;

use rustscape_ir::{Diagnostic, Origin, Severity};

/// An error or warning about one operation, not yet tied to source text.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Problem {
    diagnostic: Box<Diagnostic>,
    operands: Vec<(usize, String)>,
}

impl Problem {
    pub(crate) fn new(message: impl Into<String>) -> Self {
        let diagnostic = Diagnostic::error("invalid-value", message);
        Self { diagnostic: Box::new(diagnostic), operands: Vec::new() }
    }

    pub(crate) fn warning(message: impl Into<String>) -> Self {
        let diagnostic = Diagnostic::new(Severity::Warning, message).with_code("suspicious-value");
        Self { diagnostic: Box::new(diagnostic), operands: Vec::new() }
    }

    /// Adds what is special about an operand, counted from zero.
    pub(crate) fn on(mut self, operand: usize, text: impl Into<String>) -> Self {
        self.operands.push((operand, text.into()));
        self
    }

    pub(crate) fn help(mut self, text: impl Into<String>) -> Self {
        self.diagnostic.help = Some(text.into());
        self
    }

    /// Names the kind of problem; see [`Diagnostic::code`].
    pub(crate) fn code(mut self, code: &'static str) -> Self {
        self.diagnostic.code = Some(code.into());
        self
    }

    /// Renumbers the operands of an operation that is part of a call.
    pub(crate) fn shifted(mut self, by: usize) -> Self {
        for (operand, _) in &mut self.operands {
            *operand += by;
        }
        self
    }

    /// What is wrong.
    #[must_use]
    pub fn message(&self) -> &str {
        &self.diagnostic.message
    }

    /// The operands involved, counted from zero, and what is there.
    ///
    /// Operands are the two sides of an operator, the arguments of a function,
    /// the parts of a range in source order, or the elements of a bracket in
    /// source order. For an index, zero is the array and the subscripts follow.
    #[must_use]
    pub fn operands(&self) -> &[(usize, String)] {
        &self.operands
    }

    /// Points at the operands involved, or at the whole operation if none is
    /// to blame or its place is not given.
    #[must_use]
    pub fn locate(self, whole: &Origin, operands: &[Origin]) -> Diagnostic {
        let mut diagnostic = *self.diagnostic;
        for (operand, text) in self.operands {
            diagnostic = diagnostic.at(operands.get(operand).unwrap_or(whole), text);
        }
        if diagnostic.labels.is_empty() { diagnostic.at(whole, "here") } else { diagnostic }
    }
}

/// A message without locations.
impl From<Problem> for Diagnostic {
    fn from(problem: Problem) -> Self {
        *problem.diagnostic
    }
}

impl fmt::Display for Problem {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.diagnostic.fmt(f)
    }
}

impl std::error::Error for Problem {}
