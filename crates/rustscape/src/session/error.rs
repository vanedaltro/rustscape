//! Errors with everything that a user needs to find the cause.

use std::fmt;
use std::sync::Arc;

use super::faults::blame;
use crate::{Diagnostic, HostError, HostFailure, Level, Origin, Severity};

/// Why something failed.
///
/// The fields [`code`](Self::code) to [`time`](Self::time) are about the first
/// error; [`messages`](Self::messages) has all of them and the warnings that
/// came with them.
#[derive(Debug, Clone)]
pub struct Error {
    messages: Vec<Diagnostic>,
    time: Option<f64>,
}

/// The result of an operation of this module.
pub type Outcome<T> = Result<T, Error>;

/// The code of an error that has none of its own.
const GENERAL: &str = "general";

impl Error {
    /// An error with a code from `docs/language/diagnostics.md`.
    pub(super) fn new(message: Diagnostic) -> Self {
        Self::from(vec![message])
    }

    pub(super) fn at_time(mut self, time: f64) -> Self {
        self.time.get_or_insert(time);
        self
    }

    /// Notes what is known about the chosen faults.
    pub(super) fn with_faults(mut self, faults: Vec<(String, String)>) -> Self {
        self.messages = blame(self.messages, faults.into_iter());
        self
    }

    /// The first message that is an error.
    fn main(&self) -> Option<&Diagnostic> {
        let error = self.messages.iter().find(|message| message.severity == Severity::Error);
        error.or(self.messages.first())
    }

    /// The kind of problem, such as `unit-mismatch`. `docs/language/diagnostics.md`
    /// lists the codes. A few errors have no kind of their own; their code is
    /// `general`.
    #[must_use]
    pub fn code(&self) -> &str {
        self.main().and_then(|message| message.code.as_deref()).unwrap_or(GENERAL)
    }

    /// What is wrong, in one sentence.
    #[must_use]
    pub fn message(&self) -> &str {
        self.main().map_or("", |message| &message.message)
    }

    fn place(&self) -> Option<(&str, u32, u32)> {
        match &self.main()?.labels.first()?.0 {
            Origin::Source { file, line, column } => Some((file, *line, *column)),
            Origin::Generated { .. } => None,
        }
    }

    /// The file that the error is about.
    #[must_use]
    pub fn file(&self) -> Option<&str> {
        self.place().map(|(file, ..)| file)
    }

    /// The line in this file, counted from one.
    #[must_use]
    pub fn line(&self) -> Option<u32> {
        self.place().map(|(_, line, _)| line)
    }

    /// The column in this line, counted in characters from one.
    #[must_use]
    pub fn column(&self) -> Option<u32> {
        self.place().map(|(.., column)| column)
    }

    /// Advice.
    #[must_use]
    pub fn help(&self) -> Option<&str> {
        self.main()?.help.as_deref()
    }

    /// The time in seconds: for a function of the program the time it was asked
    /// about, for other errors in a run the time that the run reached.
    #[must_use]
    pub fn time(&self) -> Option<f64> {
        self.failure().map(|failure| failure.time).or(self.time)
    }

    fn failure(&self) -> Option<&HostFailure> {
        self.messages.iter().find_map(|message| message.cause.as_deref())
    }

    /// The error of a function of the program that stopped the run, as this
    /// function returned it.
    #[must_use]
    pub fn cause(&self) -> Option<&HostError> {
        self.failure().map(|failure| &failure.error)
    }

    /// The original value of [`cause`](Self::cause), if it has this type.
    #[must_use]
    pub fn original<T: std::any::Any + Send + Sync>(&self) -> Option<Arc<T>> {
        self.cause()?.shared()
    }

    /// All messages, each with its places, code and severity.
    #[must_use]
    pub fn messages(&self) -> &[Diagnostic] {
        &self.messages
    }

    /// Adds source lines to the messages.
    pub(super) fn explained(mut self, explain: impl Fn(Diagnostic) -> Diagnostic) -> Self {
        self.messages = self.messages.into_iter().map(explain).collect();
        self
    }
}

impl From<Vec<Diagnostic>> for Error {
    fn from(messages: Vec<Diagnostic>) -> Self {
        Self { messages, time: None }
    }
}

impl From<Diagnostic> for Error {
    fn from(message: Diagnostic) -> Self {
        Self::new(message)
    }
}

/// Writes all messages as the command line does.
impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        for (k, message) in self.messages.iter().enumerate() {
            let line = if k == 0 { "" } else { "\n" };
            write!(f, "{line}{}", readable(message))?;
        }
        Ok(())
    }
}

impl std::error::Error for Error {}

/// The name of a severity: `error`, `warning` or `note`.
#[must_use]
pub fn severity(message: &Diagnostic) -> &'static str {
    match message.severity {
        Severity::Error => "error",
        Severity::Warning => "warning",
        Severity::Note => "note",
    }
}

/// The error for a function of the program that failed while it computed a sample
/// of [`sweep_with`](super::Simulation::sweep_with) at a time. Its
/// [`original`](Error::original) is the value of the program.
#[must_use]
pub fn sample_failed(error: HostError, time: f64) -> Error {
    let text = format!("the function for a sample failed: {}", error.message());
    Diagnostic::error("host-function-failed", text).caused_by(error, time).into()
}

/// The name of the level of something that a model wrote: `output`, `info`,
/// `warning`, `error` or `fatal`.
#[must_use]
pub const fn level(level: Level) -> &'static str {
    match level {
        Level::Output => "output",
        Level::Info => "info",
        Level::Warning => "warning",
        Level::Error => "error",
        Level::Fatal => "fatal",
    }
}

/// A message with its code, places and source line, as the command line shows
/// it.
#[must_use]
pub fn readable(message: &Diagnostic) -> String {
    let text = message.to_string();
    let name = severity(message);
    match (&message.code, text.strip_prefix(name)) {
        (Some(code), Some(rest)) => format!("{name}[{code}]{rest}"),
        _ => text,
    }
}
