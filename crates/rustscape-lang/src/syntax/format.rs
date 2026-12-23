//! Writes a file in a uniform style.
//!
//! Only white space changes: tokens and comments stay, in the same order and
//! on the same lines. The rules are listed in `docs/language/grammar.md`. The
//! result is parsed again and compared with the original, so a mistake here
//! cannot change what a file means.

use std::fmt;

use rustscape_ir::Diagnostic;

use super::kind::SyntaxKind;
use super::tree::{SyntaxElement, SyntaxNode, SyntaxToken};
use super::{Parse, parse};

/// Spaces for each level of indentation.
const INDENT: usize = 4;

/// Why a file was not formatted.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FormatError {
    /// The file has syntax errors, so its structure is not certain.
    Syntax(Vec<Diagnostic>),
    /// The result would not mean the same. This is a fault of the formatter.
    Changed,
}

impl fmt::Display for FormatError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Syntax(errors) => {
                f.write_str("files with syntax errors cannot be formatted")?;
                errors.iter().try_for_each(|error| write!(f, "\n{error}"))
            }
            Self::Changed => {
                f.write_str("formatting would change the meaning of the file; please report this")
            }
        }
    }
}

impl std::error::Error for FormatError {}

/// Returns the text of a file in the standard style.
///
/// Formatting the result again changes nothing.
///
/// # Errors
///
/// Fails if the file has syntax errors.
pub fn format(file: &Parse) -> Result<String, FormatError> {
    if !file.is_valid() {
        return Err(FormatError::Syntax(file.diagnostics()));
    }
    let mut writer = Writer::default();
    writer.node(file.tree().root(), SyntaxKind::File, None);
    writer.end_line();
    let text = render(&writer.lines);
    let again = parse(&file.file, &text, file.profile());
    if again.is_valid() && content(file) == content(&again) {
        Ok(text)
    } else {
        Err(FormatError::Changed)
    }
}

/// What must stay the same: the outline of the tree, and the comments.
fn content(file: &Parse) -> (String, Vec<String>) {
    let root = file.tree().root();
    let comments = root
        .tokens()
        .filter(|token| token.kind().is_comment() || token.kind() == SyntaxKind::Continuation)
        .map(|token| unix_lines(token.text()).trim_end().to_owned())
        .collect();
    (format!("{root:?}"), comments)
}

fn unix_lines(text: &str) -> String {
    text.replace("\r\n", "\n").replace('\r', "\n")
}

/// One line of the result.
#[derive(Debug, Default)]
struct Line {
    level: usize,
    code: String,
    /// A comment after the code.
    comment: Option<String>,
}

/// A part of the tree whose lines are indented.
#[derive(Debug)]
struct Frame {
    parent: Option<usize>,
    /// The line of the opening bracket; `None` for the body of a block.
    bracket: Option<usize>,
}

/// A token and the kinds of the two nodes around it.
#[derive(Debug, Clone, Copy)]
struct Piece<'t> {
    token: SyntaxToken<'t>,
    parent: SyntaxKind,
    grandparent: SyntaxKind,
}

#[derive(Debug, Default)]
struct Writer<'t> {
    lines: Vec<Line>,
    /// The line being written.
    line: Line,
    /// The last token on the current line.
    previous: Option<Piece<'t>>,
    frames: Vec<Frame>,
    /// Whether the line before ended in `...`.
    continued: bool,
}

const fn is_bracketed(kind: SyntaxKind) -> bool {
    matches!(
        kind,
        SyntaxKind::Paren
            | SyntaxKind::Arguments
            | SyntaxKind::Attributes
            | SyntaxKind::Inputs
            | SyntaxKind::Outputs
            | SyntaxKind::Matrix
            | SyntaxKind::Braces
    )
}

const fn is_opening(kind: SyntaxKind) -> bool {
    matches!(kind, SyntaxKind::LeftParen | SyntaxKind::LeftBracket | SyntaxKind::LeftBrace)
}

impl<'t> Writer<'t> {
    fn node(&mut self, node: SyntaxNode<'t>, parent: SyntaxKind, outer: Option<usize>) {
        let kind = node.kind();
        let frame = if kind == SyntaxKind::Body {
            self.frames.push(Frame { parent: outer, bracket: None });
            Some(self.frames.len() - 1)
        } else if is_bracketed(kind) {
            // The line is known only once the bracket is written.
            self.frames.push(Frame { parent: outer, bracket: Some(usize::MAX) });
            Some(self.frames.len() - 1)
        } else {
            outer
        };
        for child in node.children() {
            match child {
                SyntaxElement::Node(child) => self.node(child, kind, frame),
                SyntaxElement::Token(token) => {
                    self.token(Piece { token, parent: kind, grandparent: parent }, frame);
                }
            }
        }
    }

    fn token(&mut self, piece: Piece<'t>, frame: Option<usize>) {
        let text = piece.token.text();
        match piece.token.kind() {
            SyntaxKind::Whitespace | SyntaxKind::EndOfFile => {}
            SyntaxKind::Newline => {
                self.end_line();
                self.continued = false;
            }
            SyntaxKind::LineComment if !self.line.code.is_empty() => {
                self.line.comment = Some(text.trim_end().to_owned());
            }
            SyntaxKind::LineComment | SyntaxKind::BlockComment => {
                self.start_line(piece, frame);
                unix_lines(text).trim_end().clone_into(&mut self.line.code);
            }
            SyntaxKind::Continuation => {
                if self.line.code.is_empty() {
                    self.start_line(piece, frame);
                } else {
                    self.line.code.push(' ');
                }
                self.line.code.push_str(text.trim_end());
                self.end_line();
                self.continued = true;
            }
            _ => self.solid(piece, frame),
        }
    }

    fn solid(&mut self, piece: Piece<'t>, frame: Option<usize>) {
        match self.previous {
            None => self.start_line(piece, frame),
            Some(previous) if needs_space(previous, piece) => self.line.code.push(' '),
            Some(_) => {}
        }
        if let Some(Frame { bracket: Some(line), .. }) =
            frame.and_then(|frame| self.frames.get_mut(frame))
            && *line == usize::MAX
        {
            *line = self.lines.len();
        }
        self.line.code.push_str(piece.token.text());
        self.previous = Some(piece);
    }

    fn end_line(&mut self) {
        self.lines.push(std::mem::take(&mut self.line));
        self.previous = None;
    }

    /// Chooses the indentation of a line from its first token.
    fn start_line(&mut self, piece: Piece<'t>, frame: Option<usize>) {
        let kind = piece.token.kind();
        let closes = kind.is_closing();
        let mut current = frame;
        // A bracket is not inside of itself.
        if closes || is_opening(kind) {
            current = current.and_then(|frame| self.frames[frame].parent);
        }
        let mut level = 0;
        let mut in_bracket = false;
        let mut in_body = false;
        // Brackets opened on one line indent only once.
        let mut counted = None;
        while let Some(frame) = current {
            let Frame { parent, bracket } = self.frames[frame];
            match bracket {
                None => {
                    level += 1;
                    in_body = true;
                }
                Some(line) => {
                    in_bracket |= !in_body;
                    if counted != Some(line) {
                        level += 1;
                        counted = Some(line);
                    }
                }
            }
            current = parent;
        }
        if self.continued && !in_bracket && !closes {
            level += 1;
        }
        self.line.level = level;
    }
}

/// Whether two tokens on one line have a space between them.
fn needs_space(left: Piece<'_>, right: Piece<'_>) -> bool {
    use SyntaxKind as Kind;
    let (before, after) = (left.token.kind(), right.token.kind());
    // `2. ^x` without the space would read as `2 .^ x`.
    if before == Kind::Number && left.token.text().ends_with('.') {
        let text = right.token.text();
        if text.starts_with(['.', '*', '/', '\\', '^', '\'']) {
            return true;
        }
    }
    if matches!(after, Kind::Comma | Kind::Semicolon) {
        return false;
    }
    if matches!(before, Kind::Comma | Kind::Semicolon) {
        return true;
    }
    let quote = matches!(after, Kind::Transpose | Kind::DotTranspose);
    if is_opening(before) || quote || after.is_closing() || left.parent == Kind::Unary {
        return false;
    }
    if after == Kind::LeftParen {
        return match right.parent {
            // `component (Hidden = true) Name`, but `nodes(Access = private)`.
            Kind::Attributes => {
                matches!(right.grandparent, Kind::Component | Kind::Domain | Kind::EnumerationClass)
            }
            Kind::Arguments => right.grandparent == Kind::EnumerationMember,
            Kind::Inputs => false,
            _ => !is_tight(left),
        };
    }
    !(is_tight(left) || is_tight(right))
}

/// Whether a token is written without spaces around it.
fn is_tight(piece: Piece<'_>) -> bool {
    match piece.token.kind() {
        SyntaxKind::Dot | SyntaxKind::Caret | SyntaxKind::DotCaret => true,
        SyntaxKind::Colon => piece.parent == SyntaxKind::Range,
        SyntaxKind::DotStar => piece.parent == SyntaxKind::Import,
        _ => false,
    }
}

/// Joins the lines, aligns comments and removes repeated blank lines.
fn render(lines: &[Line]) -> String {
    let width = |line: &Line| line.level * INDENT + line.code.chars().count();
    let mut text = String::new();
    let mut blank = false;
    let mut column = 0;
    for (index, line) in lines.iter().enumerate() {
        if line.code.is_empty() {
            blank = true;
            continue;
        }
        if blank && !text.is_empty() {
            text.push('\n');
        }
        blank = false;
        text.extend(std::iter::repeat_n(' ', line.level * INDENT));
        text.push_str(&line.code);
        if let Some(comment) = &line.comment {
            let starts = index == 0 || lines[index - 1].comment.is_none();
            if starts {
                let group = lines[index..].iter().take_while(|line| line.comment.is_some());
                column = group.map(width).max().unwrap_or(0) + 2;
            }
            text.extend(std::iter::repeat_n(' ', column - width(line)));
            text.push_str(comment);
        }
        text.push('\n');
    }
    text
}
