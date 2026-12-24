//! The syntax of Scape: lexer, parser, typed tree and formatter.
//!
//! [`parse`] turns the text of one file into a [`Parse`]. It always succeeds:
//! errors are collected, and the [`SyntaxTree`] holds every byte of the file
//! whether it is valid or not. [`Parse::ast`] gives the same content as plain
//! data for the passes that work on meaning.
//!
//! Two [`Profile`]s share the parser. `.ssc` files are read with
//! [`Profile::Compatible`], which rejects the few additions of Scape so that
//! the files stay portable. `.scape` files are read with [`Profile::Native`].
//! The additions are listed in `docs/language/grammar.md`.
//!
//! ```
//! use rustscape_lang::syntax::{Profile, parse};
//!
//! let text = "component Ground\n  nodes\n    p = foundation.electrical.electrical;\n  end\nend\n";
//! let file = parse("Ground.ssc", text, Profile::Compatible);
//! assert!(file.is_valid());
//! assert_eq!(file.tree().to_string(), text);
//! ```

pub mod ast;
mod error;
mod format;
mod kind;
mod lexer;
mod lower;
mod parser;
mod span;
mod tree;

use std::path::Path;
use std::sync::Arc;

use rustscape_ir::{Diagnostic, Origin};

pub use error::{ErrorCode, SyntaxError};
pub use format::{FormatError, format};
pub use kind::SyntaxKind;
pub use lexer::{Token, tokenize};
pub use span::Span;
pub use tree::{SyntaxElement, SyntaxNode, SyntaxToken, SyntaxTree};

use span::LineIndex;

/// The editions of Scape that this version can read.
pub const EDITIONS: [u32; 1] = [2026];

/// The greatest height of a syntax tree. Functions that call themselves once
/// for each level can rely on it. Deeper text is reported and has no nodes.
pub const MAX_HEIGHT: usize = 500;

/// The greatest number of operators in a chain such as `a + b + c`.
pub const MAX_CHAIN: usize = 200;

/// Longest source line shown in a message.
const LINE_LENGTH: usize = 200;

/// Which language a file is written in.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Profile {
    /// Only what the Simscape language has: `.ssc` files, and `.m` files that
    /// define enumerations.
    Compatible,
    /// Scape with all its additions: `.scape` files.
    Native,
}

impl Profile {
    /// Chooses the profile from the extension of a file name.
    #[must_use]
    pub fn of_file(path: impl AsRef<Path>) -> Option<Self> {
        match path.as_ref().extension()?.to_str()? {
            "ssc" | "m" => Some(Self::Compatible),
            "scape" => Some(Self::Native),
            _ => None,
        }
    }
}

/// The result of parsing one file.
#[derive(Debug, Clone)]
pub struct Parse {
    file: Arc<str>,
    profile: Profile,
    tree: SyntaxTree,
    errors: Vec<SyntaxError>,
    lines: LineIndex,
    /// The place and line that all messages are about, if nobody wrote this text.
    place: Option<(Origin, String)>,
}

/// Parses the text of a file. The name is used only in messages.
#[must_use]
pub fn parse(file: &str, source: &str, profile: Profile) -> Parse {
    parse_as(file, source, profile, false)
}

/// Parses a text that a program made, in which names can contain `#`.
pub(crate) fn parse_generated(file: &str, source: &str) -> Parse {
    parse_as(file, source, Profile::Native, true)
}

fn parse_as(file: &str, source: &str, profile: Profile, generated: bool) -> Parse {
    let source: Arc<str> = source.into();
    let lines = LineIndex::new(&source);
    let (tree, errors) = parser::parse(&source, &lines, profile, generated);
    Parse { file: file.into(), profile, tree, errors, lines, place: None }
}

/// Reads the contents of a file as text.
///
/// # Errors
///
/// Returns a message with the position of the first byte that is not UTF-8.
pub fn decode<'b>(file: &str, bytes: &'b [u8]) -> Result<&'b str, Diagnostic> {
    std::str::from_utf8(bytes).map_err(|error| {
        let valid = std::str::from_utf8(&bytes[..error.valid_up_to()]).unwrap_or_default();
        let (line, column) = LineIndex::new(valid).position(valid.len());
        let origin = Origin::Source { file: file.into(), line, column };
        let byte = bytes.get(error.valid_up_to()).copied().unwrap_or_default();
        Diagnostic::error("invalid-encoding", "the file is not UTF-8 text")
            .at(&origin, format!("byte 0x{byte:02X}"))
            .help("save the file with the encoding UTF-8")
    })
}

impl Parse {
    /// Makes the text stand for something at another place, which messages are
    /// then about.
    pub(crate) fn instead_of(self, place: Origin, line: String) -> Self {
        Self { place: Some((place, line)), ..self }
    }

    /// The syntax tree, which holds the whole text.
    #[must_use]
    pub fn tree(&self) -> &SyntaxTree {
        &self.tree
    }

    /// The profile the file was parsed with.
    #[must_use]
    pub fn profile(&self) -> Profile {
        self.profile
    }

    /// The content of the file as plain data. Parts with errors are left out
    /// or contain [`ast::ExprKind::Missing`].
    #[must_use]
    pub fn ast(&self) -> ast::File {
        lower::file(&self.tree)
    }

    /// The errors in source order.
    #[must_use]
    pub fn errors(&self) -> &[SyntaxError] {
        &self.errors
    }

    /// Whether the file has no syntax errors.
    #[must_use]
    pub fn is_valid(&self) -> bool {
        self.errors.is_empty()
    }

    /// The file, line and column where a span begins, for use in messages.
    #[must_use]
    pub fn origin(&self, span: Span) -> Origin {
        if let Some((place, _)) = &self.place {
            return place.clone();
        }
        let (line, column) = self.lines.position(span.start.min(self.tree.source().len()));
        Origin::Source { file: Arc::clone(&self.file), line, column }
    }

    /// The text of a span, or nothing if it is not a span of this file.
    #[must_use]
    pub fn text(&self, span: Span) -> &str {
        self.tree.source().get(span.start..span.end).unwrap_or_default()
    }

    /// The whole line in which a span begins, for use in messages. Only its
    /// beginning if it is very long.
    #[must_use]
    pub fn line(&self, span: Span) -> &str {
        if let Some((_, line)) = &self.place {
            return line;
        }
        self.line_from(self.lines.line_start(span.start.min(self.tree.source().len())))
    }

    /// A line by its number, counted from one.
    pub(crate) fn line_number(&self, line: u32) -> &str {
        self.lines.start_of(line).map_or("", |start| self.line_from(start))
    }

    fn line_from(&self, start: usize) -> &str {
        let source = self.tree.source();
        let line = source.get(start..).unwrap_or_default().trim_start_matches('\u{feff}');
        // Only as far as needed: every error of a long line comes here.
        let mut characters = line.char_indices().enumerate();
        let end =
            characters.find(|(count, (_, c))| *count == LINE_LENGTH || matches!(c, '\n' | '\r'));
        let end = end.map_or(line.len(), |(_, (end, _))| end);
        line[..end].trim_end()
    }

    /// The errors as messages with file, line, column and offending text.
    #[must_use]
    pub fn diagnostics(&self) -> Vec<Diagnostic> {
        self.errors.iter().map(|error| self.diagnostic(error)).collect()
    }

    /// One error as a message.
    #[must_use]
    pub fn diagnostic(&self, error: &SyntaxError) -> Diagnostic {
        let text = parser::shorten(self.text(error.span));
        let label = if text.trim().is_empty() { "here".to_owned() } else { format!("`{text}`") };
        let mut diagnostic = Diagnostic::error(error.code.as_str(), error.message.clone())
            .at(&self.origin(error.span), label)
            .with_excerpt(self.line(error.span));
        for (span, text) in &error.related {
            diagnostic = diagnostic.at(&self.origin(*span), text.clone());
        }
        match &error.help {
            Some(help) => diagnostic.help(help.clone()),
            None => diagnostic,
        }
    }
}
