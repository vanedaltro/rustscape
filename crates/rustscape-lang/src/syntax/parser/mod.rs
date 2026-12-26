//! The parser: recursive descent over the tokens of one file.
//!
//! The parser never fails. It reports what is wrong, puts the text it cannot
//! use into an error node, and continues at the next statement or section.

mod definition;
mod expression;
mod section;
mod statement;
mod words;

use std::cmp::Ordering;
use std::sync::Arc;

use super::error::{ErrorCode, SyntaxError};
use super::kind::SyntaxKind;
use super::lexer::{Token, split};
use super::span::{LineIndex, Span};
use super::tree::{Checkpoint, SyntaxTree, TreeBuilder};
use super::{MAX_CHAIN, MAX_HEIGHT, Profile};

/// Blocks and brackets that may be nested. Lower than `MAX_HEIGHT`, because
/// one level takes several nodes.
const MAX_NESTING: usize = 100;

/// Parses a file.
pub(super) fn parse(
    source: &Arc<str>,
    lines: &LineIndex,
    profile: Profile,
    generated: bool,
) -> (SyntaxTree, Vec<SyntaxError>) {
    let (tokens, mut errors) = split(source, generated);
    let (builder, parser_errors) = {
        let mut parser = Parser::new(source, &tokens, lines, profile);
        parser.file();
        (parser.tree, parser.errors)
    };
    errors.extend(parser_errors);
    // The lexer comes first, because its message about a place is more exact.
    errors.sort_by_key(|error| error.span.start);
    errors.dedup_by_key(|error| error.span.start);
    (builder.finish(Arc::clone(source), tokens), errors)
}

/// What the end of a line and white space mean at the current place.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Layout {
    /// A line end ends the statement.
    Line,
    /// Neither has a meaning, as in parentheses.
    Free,
    /// White space separates elements and line ends separate rows.
    Array,
}

/// What the sections being parsed belong to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Container {
    File,
    Component,
    Mechanism,
    Domain,
    Loop,
    ModeChart,
    Mode,
    /// One of the `faults` of a component.
    Fault,
    /// The body of a function.
    Function,
    /// An enumeration written as a MATLAB class.
    Class,
}

/// What ends a block, apart from `end`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Closer {
    End,
    /// `elseif` or `else`.
    Clause,
    /// `.elseif`, `.else` or `.end`.
    DotClause,
    /// `in`
    In,
    /// `elsewhen`
    When,
}

/// Which blocks starting here mean that an `end` is missing before them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Contents {
    /// The block holds statements: any section ends it.
    Statements,
    /// The block holds the members of an enumeration, which can have the
    /// names of sections: only a new definition ends it.
    Names,
    /// The block holds sections: only a new definition ends it.
    Sections,
    /// The block holds the modes of a chart.
    Modes,
    /// The block holds the sections of one mode.
    Mode,
    /// The block holds the sections of one fault.
    Fault,
}

type Item<'s> = fn(&mut Parser<'s>);

struct Parser<'s> {
    source: &'s str,
    tokens: &'s [Token],
    lines: &'s LineIndex,
    profile: Profile,
    /// For each token, the first one from there that is not trivia. Line ends
    /// count as trivia in the second list only.
    solid: Vec<usize>,
    solid_across_lines: Vec<usize>,
    /// For each token, whether it is a bracket that is closed later.
    closed: Vec<bool>,
    position: usize,
    tree: TreeBuilder,
    errors: Vec<SyntaxError>,
    layout: Layout,
    /// Whether `end` stands for the last index.
    in_index: bool,
    container: Container,
    /// Whether this is an obsolete function, written as a sequence of steps.
    in_procedure: bool,
    nesting: usize,
    /// Set once parsing was given up; suppresses further errors.
    stopped: bool,
    /// The first block whose `end` is indented less than its beginning.
    suspect: Option<(Span, Span)>,
    /// The first `end` that is indented more than the beginning of its block.
    early_end: Option<Span>,
}

impl<'s> Parser<'s> {
    fn new(source: &'s str, tokens: &'s [Token], lines: &'s LineIndex, profile: Profile) -> Self {
        let next = |skip: fn(SyntaxKind) -> bool| {
            let mut list = vec![0; tokens.len()];
            let mut target = tokens.len() - 1;
            for (index, token) in tokens.iter().enumerate().rev() {
                if !skip(token.kind) {
                    target = index;
                }
                list[index] = target;
            }
            list
        };
        Self {
            source,
            tokens,
            lines,
            profile,
            solid: next(|kind| kind.is_trivia() && kind != SyntaxKind::Newline),
            solid_across_lines: next(SyntaxKind::is_trivia),
            closed: closed_brackets(tokens),
            position: 0,
            tree: TreeBuilder::default(),
            errors: Vec::new(),
            layout: Layout::Line,
            in_index: false,
            container: Container::File,
            in_procedure: false,
            nesting: 0,
            stopped: false,
            suspect: None,
            early_end: None,
        }
    }

    // Looking ahead.

    fn solid_from(&self, index: usize) -> usize {
        let list = if self.layout == Layout::Free { &self.solid_across_lines } else { &self.solid };
        list.get(index).copied().unwrap_or(self.tokens.len() - 1)
    }

    /// Index of the token that comes `count` tokens after the next one.
    fn ahead(&self, count: usize) -> usize {
        let mut index = self.solid_from(self.position);
        for _ in 0..count {
            index = self.solid_from(index + 1);
        }
        index
    }

    fn peek(&self) -> SyntaxKind {
        self.nth(0)
    }

    fn nth(&self, count: usize) -> SyntaxKind {
        self.tokens[self.ahead(count)].kind
    }

    fn at(&self, kind: SyntaxKind) -> bool {
        self.peek() == kind
    }

    fn nth_text(&self, count: usize) -> &'s str {
        self.text(self.span_at(count))
    }

    fn at_word(&self, word: &str) -> bool {
        self.at(SyntaxKind::Ident) && self.nth_text(0) == word
    }

    fn span_at(&self, count: usize) -> Span {
        self.tokens[self.ahead(count)].span
    }

    /// The span of the next token.
    fn here(&self) -> Span {
        self.span_at(0)
    }

    fn text(&self, span: Span) -> &'s str {
        &self.source[span.start..span.end]
    }

    /// Whether white space, a comment or a continuation precedes the token
    /// that is `count` tokens ahead.
    fn spaced(&self, count: usize) -> bool {
        let index = self.ahead(count);
        index == 0 || self.tokens[index - 1].kind.is_trivia()
    }

    /// Whether a statement can end here.
    fn at_separator(&self) -> bool {
        matches!(
            self.peek(),
            SyntaxKind::Newline | SyntaxKind::Semicolon | SyntaxKind::Comma | SyntaxKind::EndOfFile
        )
    }

    /// Whether a statement ends here, or ended with the line before. The
    /// latter happens after a block without `end`.
    fn statement_ended(&self) -> bool {
        let mut before = self.tokens[..self.position].iter().rev().map(|token| token.kind);
        self.at_separator()
            || before.find(|kind| *kind == SyntaxKind::Newline || !kind.is_trivia())
                == Some(SyntaxKind::Newline)
    }

    // Building the tree.

    fn flush_trivia(&mut self) {
        let next = self.solid_from(self.position);
        while self.position < next {
            self.tree.token();
            self.position += 1;
        }
    }

    /// Adds the next token to the current node.
    fn bump(&mut self) {
        self.flush_trivia();
        if self.tokens[self.position].kind != SyntaxKind::EndOfFile {
            self.tree.token();
            self.position += 1;
        }
    }

    /// Adds the next token if it is of the given kind.
    fn accept(&mut self, kind: SyntaxKind) -> bool {
        let found = self.at(kind);
        if found {
            self.bump();
        }
        found
    }

    fn open(&mut self, kind: SyntaxKind) {
        self.flush_trivia();
        self.tree.open(kind);
    }

    fn checkpoint(&mut self) -> Checkpoint {
        self.flush_trivia();
        self.tree.checkpoint()
    }

    fn open_at(&mut self, checkpoint: Checkpoint, kind: SyntaxKind) {
        self.tree.open_at(checkpoint, kind);
    }

    fn close(&mut self) {
        if self.tree.close() > MAX_HEIGHT {
            self.flatten_last("this is nested too deeply");
        }
    }

    /// Closes a node that is part of a chain such as `a + b + c`, of which
    /// `links` were closed before.
    fn close_link(&mut self, links: &mut usize) {
        *links += 1;
        if *links > MAX_CHAIN {
            self.tree.close();
            self.flatten_last("this expression is too long");
            *links = 0;
        } else {
            self.close();
        }
    }

    fn flatten_last(&mut self, message: &str) {
        self.tree.flatten_last();
        if let Some(node) = self.tree.last() {
            let start = self.tokens[self.tree.token_range(node).start].span.start;
            let error = SyntaxError::new(ErrorCode::TooDeep, Span::new(start, start + 1), message)
                .help("name parts of it with `let` or in an `intermediates` section");
            self.report(error);
        }
    }

    fn missing(&mut self) {
        self.open(SyntaxKind::Missing);
        self.close();
    }

    // Reporting.

    fn report(&mut self, error: SyntaxError) {
        // Of several errors at one place, only the first is useful.
        let repeated = self.errors.last().is_some_and(|last| last.span.start == error.span.start);
        if !self.stopped && !repeated {
            self.errors.push(error);
        }
    }

    fn error(&mut self, code: ErrorCode, message: impl Into<String>, help: &str) {
        let error = SyntaxError::new(code, self.here(), message);
        self.report(if help.is_empty() { error } else { error.help(help) });
    }

    /// Reports that something else was expected at the next token.
    fn expected(&mut self, what: &str) {
        let message = format!("expected {what}, found {}", self.describe());
        self.error(ErrorCode::Unexpected, message, "");
    }

    /// The next token, for use in a message.
    fn describe(&self) -> String {
        match self.peek() {
            SyntaxKind::Newline => "the end of the line".to_owned(),
            SyntaxKind::EndOfFile => "the end of the file".to_owned(),
            _ => format!("`{}`", shorten(self.nth_text(0))),
        }
    }

    // Recovering.

    /// Puts the rest of the statement into an error node.
    fn skip_statement(&mut self) {
        let layout = std::mem::replace(&mut self.layout, Layout::Line);
        self.open(SyntaxKind::Error);
        let mut depth = 0_usize;
        while !matches!(self.peek(), SyntaxKind::Newline | SyntaxKind::EndOfFile) {
            match self.peek() {
                SyntaxKind::LeftParen | SyntaxKind::LeftBracket | SyntaxKind::LeftBrace => {
                    depth += 1;
                }
                kind if kind.is_closing() => depth = depth.saturating_sub(1),
                SyntaxKind::Semicolon | SyntaxKind::EndKeyword if depth == 0 => break,
                _ => {}
            }
            self.bump();
        }
        self.close();
        self.layout = layout;
    }

    /// Gives up: puts the rest of the file into an error node.
    fn stop(&mut self) {
        self.stopped = true;
        self.layout = Layout::Line;
        self.open(SyntaxKind::Error);
        while !self.at(SyntaxKind::EndOfFile) {
            self.bump();
        }
        self.close();
    }

    /// Parses something that can contain itself, within the nesting limit.
    fn nested(&mut self, parse: impl FnOnce(&mut Self)) {
        if self.nesting >= MAX_NESTING {
            let message = format!("nesting is limited to {MAX_NESTING} levels");
            self.error(ErrorCode::TooDeep, message, "the rest of the file was not checked");
            self.stop();
            return;
        }
        self.nesting += 1;
        parse(self);
        self.nesting -= 1;
    }

    // Blocks.

    fn at_closer(&self, closer: Closer) -> bool {
        match (self.peek(), closer) {
            (SyntaxKind::EndKeyword, _)
            | (SyntaxKind::ElseKeyword | SyntaxKind::ElseifKeyword, Closer::Clause)
            | (
                SyntaxKind::DotElse | SyntaxKind::DotElseif | SyntaxKind::DotEnd,
                Closer::DotClause,
            ) => true,
            (SyntaxKind::Ident, Closer::In) => {
                self.nth_text(0) == "in" && self.nth(1) != SyntaxKind::Assign
            }
            (SyntaxKind::Ident, Closer::When) => self.nth_text(0) == "elsewhen",
            _ => false,
        }
    }

    /// Whether a block starts here that cannot be inside the current one.
    fn at_foreign_block(&self, contents: Contents) -> bool {
        if self.at(SyntaxKind::FunctionKeyword) {
            return match (contents, self.container) {
                (Contents::Sections, Container::File | Container::Class) => false,
                // An indented function was put into the component on purpose,
                // and `setup` can stand nowhere else.
                (
                    Contents::Sections,
                    Container::Component | Container::Mechanism | Container::Domain,
                ) => self.indentation(self.here().start) == 0 && self.nth_text(1) != "setup",
                _ => true,
            };
        }
        if !self.at(SyntaxKind::Ident) {
            return false;
        }
        let word = self.nth_text(0);
        if words::DEFINITIONS.contains(&word) && self.nth(1) == SyntaxKind::Ident {
            return true;
        }
        // Outside of a mode chart these words are ordinary names.
        let in_chart = matches!(self.container, Container::ModeChart | Container::Mode);
        let chart = in_chart && words::CHART_SECTIONS.contains(&word);
        let entry = in_chart && word == "entry";
        let change = self.container == Container::Fault && word == "changes";
        let section = match contents {
            Contents::Statements => {
                let part = self.container == Container::Mechanism
                    && words::MECHANISM_PARTS.contains(&word);
                chart || entry || part || change || words::SECTIONS.contains(&word)
            }
            Contents::Modes => chart || words::SECTIONS.contains(&word),
            Contents::Mode => chart,
            Contents::Sections | Contents::Names | Contents::Fault => false,
        };
        let mode = matches!(contents, Contents::Statements | Contents::Mode)
            && word == "mode"
            && self.nth(1) == SyntaxKind::Ident;
        let fault = matches!(contents, Contents::Statements | Contents::Fault)
            && self.container == Container::Fault
            && word == "fault"
            && self.nth(1) == SyntaxKind::Ident;
        mode || fault || (section && self.block_header_follows())
    }

    /// Whether the text after a word looks like the header of a block, not
    /// like the rest of a statement.
    fn block_header_follows(&self) -> bool {
        match self.nth(1) {
            SyntaxKind::Newline | SyntaxKind::EndOfFile => true,
            SyntaxKind::LeftParen => {
                self.nth(2) == SyntaxKind::Ident && self.nth(3) == SyntaxKind::Assign
            }
            _ => false,
        }
    }

    /// Parses the items of a block up to what ends it.
    fn body(&mut self, item: Item<'s>, closer: Closer, contents: Contents) {
        // White space after the header belongs to the body, so that comments
        // before the first item do too.
        self.tree.open(SyntaxKind::Body);
        loop {
            match self.peek() {
                SyntaxKind::EndOfFile => break,
                SyntaxKind::Newline | SyntaxKind::Semicolon | SyntaxKind::Comma => self.bump(),
                _ if self.at_closer(closer) || self.at_foreign_block(contents) => break,
                SyntaxKind::ElseKeyword
                | SyntaxKind::ElseifKeyword
                | SyntaxKind::DotElse
                | SyntaxKind::DotElseif
                | SyntaxKind::DotEnd => self.stray_clause(closer),
                _ => {
                    let before = self.position;
                    self.nested(item);
                    let moved = self.position > before;
                    if moved && (self.statement_ended() || self.at_closer(closer)) {
                        continue;
                    }
                    self.expected("the end of the statement");
                    self.skip_statement();
                    if self.position == before {
                        self.bump();
                    }
                }
            }
        }
        self.flush_trivia();
        self.close();
    }

    fn stray_clause(&mut self, closer: Closer) {
        let message = format!("{} without `if`", self.describe());
        let help = match (closer, self.peek()) {
            (Closer::When, _) => "write `elsewhen` and the event that it waits for",
            (_, SyntaxKind::DotElse | SyntaxKind::DotElseif | SyntaxKind::DotEnd) => {
                "it belongs to an element-wise conditional, which starts with `.if`"
            }
            _ => "an earlier `end` may close the conditional too soon",
        };
        self.error(ErrorCode::Misplaced, message, help);
        self.skip_statement();
    }

    /// Consumes the `end` of a block, or reports that it is missing.
    fn end_block(&mut self, start: Span, name: &str) {
        if self.at(SyntaxKind::EndKeyword) {
            let end = self.here();
            if self.lines.line(start.start) != self.lines.line(end.start) {
                match self.indentation(end.start).cmp(&self.indentation(start.start)) {
                    Ordering::Less => _ = self.suspect.get_or_insert((start, end)),
                    Ordering::Equal => {}
                    Ordering::Greater => _ = self.early_end.get_or_insert(end),
                }
            }
            self.bump();
            return;
        }
        let mut error =
            SyntaxError::new(ErrorCode::MissingEnd, start, format!("`{name}` has no `end`"));
        if self.at(SyntaxKind::EndOfFile) {
            if let Some((start, end)) = self.suspect.take() {
                let text = format!("this may lack its own `end`: `{}`", self.text(start));
                error = error
                    .related(start, text)
                    .related(end, "this `end` closes it, but is indented less");
            }
        } else {
            error = error.related(self.here(), "it must end before this");
        }
        self.report(error.help("add `end`"));
    }

    /// Width of the white space at the start of the line of an offset.
    fn indentation(&self, offset: usize) -> usize {
        let start = self.lines.line_start(offset);
        self.source[start..offset].chars().take_while(|c| c.is_whitespace()).count()
    }

    // Small pieces.

    /// Parses a name into a node of its own.
    fn name(&mut self, what: &str) -> bool {
        if self.at(SyntaxKind::Ident) {
            self.open(SyntaxKind::Name);
            self.bump();
            self.close();
            return true;
        }
        self.expected(what);
        false
    }

    /// Parses names separated by dots.
    fn path(&mut self, what: &str) {
        self.open(SyntaxKind::Path);
        if self.name(what) {
            while self.accept(SyntaxKind::Dot) {
                self.name("a name after the dot");
            }
        }
        self.close();
    }

    /// Parses `(name = value, ...)` after a keyword, if present.
    fn attributes(&mut self) {
        if self.at(SyntaxKind::LeftParen) {
            self.arguments(SyntaxKind::Attributes);
        }
    }
}

/// For each token, whether it is an opening bracket with a closing one.
fn closed_brackets(tokens: &[Token]) -> Vec<bool> {
    let mut closed = vec![false; tokens.len()];
    let mut open: Vec<(usize, usize)> = Vec::new();
    // How many of each kind are open, so that a stray one is found at once.
    let mut counts = [0_usize; 3];
    for (index, token) in tokens.iter().enumerate() {
        let slot = match token.kind {
            SyntaxKind::LeftParen | SyntaxKind::RightParen => 0,
            SyntaxKind::LeftBracket | SyntaxKind::RightBracket => 1,
            SyntaxKind::LeftBrace | SyntaxKind::RightBrace => 2,
            _ => continue,
        };
        if !token.kind.is_closing() {
            open.push((index, slot));
            counts[slot] += 1;
        } else if counts[slot] > 0 {
            // Brackets inside that are still open are not closed.
            while let Some((start, inner)) = open.pop() {
                counts[inner] -= 1;
                if inner == slot {
                    closed[start] = true;
                    break;
                }
            }
        }
    }
    closed
}

/// Cuts text that is too long for a message.
pub(super) fn shorten(text: &str) -> String {
    let line = text.lines().next().unwrap_or_default();
    if line.chars().count() <= 40 {
        return line.to_owned();
    }
    line.chars().take(37).chain("...".chars()).collect()
}
