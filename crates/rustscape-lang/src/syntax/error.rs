//! Syntax errors.

use std::fmt;

use super::span::Span;

/// Identifies the kind of a syntax error, for tools and for tests.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum ErrorCode {
    /// The file is not UTF-8 text.
    InvalidEncoding,
    /// A character that has no meaning in the language.
    InvalidCharacter,
    /// A name with characters that names may not contain.
    InvalidName,
    /// A number that cannot be read.
    InvalidNumber,
    /// A string or comment that does not end.
    Unterminated,
    /// Something else was expected here.
    Unexpected,
    /// A value is missing.
    MissingExpression,
    /// A bracket that is never closed.
    UnclosedBracket,
    /// A block without its `end`.
    MissingEnd,
    /// An `end` that closes nothing.
    StrayEnd,
    /// A conditional without the required `else`.
    MissingElse,
    /// A word that is not the name of a section.
    UnknownSection,
    /// A section or declaration where it is not allowed.
    Misplaced,
    /// A statement in `equations` that is not an equation.
    NotAnEquation,
    /// Several comparisons in one equation.
    AmbiguousEquation,
    /// `=` in place of `==`, or the reverse.
    WrongEquals,
    /// The left side of an assignment cannot be assigned.
    InvalidTarget,
    /// MATLAB syntax that the language does not have.
    Unsupported,
    /// Scape syntax in a Simscape-compatible file.
    ScapeOnly,
    /// An edition that this version does not know.
    UnknownEdition,
    /// Nesting beyond the limit.
    TooDeep,
}

impl ErrorCode {
    /// The stable name of the code.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::InvalidEncoding => "invalid-encoding",
            Self::InvalidCharacter => "invalid-character",
            Self::InvalidName => "invalid-name",
            Self::InvalidNumber => "invalid-number",
            Self::Unterminated => "unterminated",
            Self::Unexpected => "unexpected",
            Self::MissingExpression => "missing-expression",
            Self::UnclosedBracket => "unclosed-bracket",
            Self::MissingEnd => "missing-end",
            Self::StrayEnd => "stray-end",
            Self::MissingElse => "missing-else",
            Self::UnknownSection => "unknown-section",
            Self::Misplaced => "misplaced",
            Self::NotAnEquation => "not-an-equation",
            Self::AmbiguousEquation => "ambiguous-equation",
            Self::WrongEquals => "wrong-equals",
            Self::InvalidTarget => "invalid-target",
            Self::Unsupported => "unsupported",
            Self::ScapeOnly => "scape-only",
            Self::UnknownEdition => "unknown-edition",
            Self::TooDeep => "too-deep",
        }
    }
}

impl fmt::Display for ErrorCode {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// A problem in the syntax of a file.
///
/// `Parse::diagnostics` gives the same errors with file, line and column.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SyntaxError {
    /// The kind of error.
    pub code: ErrorCode,
    /// The offending text.
    pub span: Span,
    /// What is wrong.
    pub message: String,
    /// Other places that explain it.
    pub related: Vec<(Span, String)>,
    /// How to fix it.
    pub help: Option<String>,
}

impl SyntaxError {
    pub(crate) fn new(code: ErrorCode, span: Span, message: impl Into<String>) -> Self {
        Self { code, span, message: message.into(), related: Vec::new(), help: None }
    }

    pub(crate) fn help(mut self, text: impl Into<String>) -> Self {
        self.help = Some(text.into());
        self
    }

    pub(crate) fn related(mut self, span: Span, text: impl Into<String>) -> Self {
        self.related.push((span, text.into()));
        self
    }
}
