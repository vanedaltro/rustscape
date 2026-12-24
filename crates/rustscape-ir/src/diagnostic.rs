//! Source locations and messages.

use std::borrow::Cow;
use std::fmt;
use std::panic::Location;
use std::sync::Arc;

use serde::{Deserialize, Serialize};

/// Where a part of a model came from.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum Origin {
    /// Text in a model file, or a builder call in a Rust file.
    Source {
        /// File name.
        file: Arc<str>,
        /// Line, counted from one.
        line: u32,
        /// Column, counted from one.
        column: u32,
    },
    /// Produced by the compiler from other parts of the model.
    Generated {
        /// What it expresses, for example `conservation of i`.
        reason: String,
        /// Hierarchical names of the parts it was made from.
        from: Vec<String>,
    },
}

impl Origin {
    /// The Rust source line that called the annotated function.
    #[must_use]
    #[track_caller]
    pub fn caller() -> Self {
        let location = Location::caller();
        Self::Source {
            file: location.file().into(),
            line: location.line(),
            column: location.column(),
        }
    }
}

impl fmt::Display for Origin {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Source { file, line, column } => write!(f, "{file}:{line}:{column}"),
            Self::Generated { reason, from } => write!(f, "{reason} at {}", from.join(", ")),
        }
    }
}

/// How serious a message is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Severity {
    /// The model cannot be used.
    Error,
    /// The model can be used but is probably wrong.
    Warning,
    /// Information about how the model is handled.
    Note,
}

/// A message about a model, pointing at the places involved.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Diagnostic {
    /// How serious it is.
    pub severity: Severity,
    /// Names the kind of problem, for tools and tests. It stays the same when
    /// the wording of the message changes. `docs/language/diagnostics.md` lists
    /// them.
    #[serde(default)]
    pub code: Option<Cow<'static, str>>,
    /// What is wrong.
    pub message: String,
    /// The places involved and what is there.
    pub labels: Vec<(Origin, String)>,
    /// The source line of the first place, if a front end knows it.
    #[serde(default)]
    pub excerpt: Option<Box<str>>,
    /// How to fix it.
    pub help: Option<String>,
}

impl Diagnostic {
    /// Creates a message without locations.
    #[must_use]
    pub fn new(severity: Severity, message: impl Into<String>) -> Self {
        Self {
            severity,
            code: None,
            message: message.into(),
            labels: Vec::new(),
            excerpt: None,
            help: None,
        }
    }

    /// Creates an error with a code; see [`Diagnostic::code`].
    #[must_use]
    pub fn error(code: &'static str, message: impl Into<String>) -> Self {
        Self::new(Severity::Error, message).with_code(code)
    }

    /// Creates a warning with a code; see [`Diagnostic::code`].
    #[must_use]
    pub fn warning(code: &'static str, message: impl Into<String>) -> Self {
        Self::new(Severity::Warning, message).with_code(code)
    }

    /// Creates a note with a code; see [`Diagnostic::code`].
    #[must_use]
    pub fn note(code: &'static str, message: impl Into<String>) -> Self {
        Self::new(Severity::Note, message).with_code(code)
    }

    /// Sets the code; see [`Diagnostic::code`].
    #[must_use]
    pub fn with_code(mut self, code: &'static str) -> Self {
        self.code = Some(Cow::Borrowed(code));
        self
    }

    /// Shows the source line of the first place.
    #[must_use]
    pub fn with_excerpt(mut self, line: impl Into<Box<str>>) -> Self {
        self.excerpt = Some(line.into());
        self
    }

    /// Adds a place and a description of what is there.
    #[must_use]
    pub fn at(mut self, origin: &Origin, text: impl Into<String>) -> Self {
        self.labels.push((origin.clone(), text.into()));
        self
    }

    /// Adds advice.
    #[must_use]
    pub fn help(mut self, text: impl Into<String>) -> Self {
        self.help = Some(text.into());
        self
    }
}

impl fmt::Display for Diagnostic {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let severity = match self.severity {
            Severity::Error => "error",
            Severity::Warning => "warning",
            Severity::Note => "note",
        };
        write!(f, "{severity}: {}", self.message)?;
        for (index, (origin, text)) in self.labels.iter().enumerate() {
            write!(f, "\n  {origin}: {text}")?;
            if let (0, Some(line), Origin::Source { column, .. }) = (index, &self.excerpt, origin) {
                // Tabs are kept, so that the mark stands below its text.
                let before = line.chars().take(column.saturating_sub(1) as usize);
                let margin: String = before.map(|c| if c == '\t' { c } else { ' ' }).collect();
                write!(f, "\n    | {line}\n    | {margin}^")?;
            }
        }
        if let Some(help) = &self.help {
            write!(f, "\n  help: {help}")?;
        }
        Ok(())
    }
}

impl std::error::Error for Diagnostic {}
