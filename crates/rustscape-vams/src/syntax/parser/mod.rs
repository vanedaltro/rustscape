//! The parser: recursive descent over the tokens of the program.
//!
//! The parser never fails. It reports what is wrong, puts the text it cannot
//! use into an error node, and continues at the next statement or item.

mod declaration;
mod expression;
mod library;
mod module;
mod primitive;
mod statement;
#[cfg(test)]
mod tests;

use rustscape_ir::Diagnostic;

use super::MAX_NESTING;
use super::kind::Kind;
use super::tree::{Builder, Checkpoint, SyntaxTree};
use crate::preprocess::{Preprocessed, is_reserved};
use crate::report::{Reports, locate, shorten};
use crate::source::{Sources, to_u32};
use crate::token::{Expansions, Token, TokenKind};

/// Parses the tokens of a program.
pub(crate) fn parse(input: Preprocessed) -> (SyntaxTree, Reports) {
    let Preprocessed { sources, expansions, tokens, reports, .. } = input;
    let (builder, reports) = {
        let solid = tokens.iter().enumerate().filter(|(_, token)| !token.kind.is_trivia());
        let solid = solid.map(|(index, token)| Solid {
            index: to_u32(index),
            kind: token.kind,
            text: sources.text(token.span),
        });
        let mut parser = Parser {
            sources: &sources,
            expansions: &expansions,
            all: &tokens,
            tokens: solid.collect(),
            position: 0,
            tree: Builder::default(),
            reports,
            depth: 0,
            failed_at: usize::MAX,
        };
        parser.program();
        (parser.tree, parser.reports)
    };
    (builder.finish(sources, expansions, tokens), reports)
}

#[derive(Clone, Copy)]
struct Solid<'t> {
    index: u32,
    kind: TokenKind,
    text: &'t str,
}

struct Parser<'t> {
    sources: &'t Sources,
    expansions: &'t Expansions,
    all: &'t [Token],
    tokens: Vec<Solid<'t>>,
    position: usize,
    tree: Builder,
    reports: Reports,
    /// How many blocks and brackets are open.
    depth: usize,
    /// The token at which the last error was found. A second one there would
    /// be a consequence of the first.
    failed_at: usize,
}

/// Words that end a block. The text that is skipped after an error stops
/// before them.
const CLOSERS: [&str; 16] = [
    "end",
    "endmodule",
    "endcase",
    "endfunction",
    "endtask",
    "endgenerate",
    "endspecify",
    "endprimitive",
    "endtable",
    "endnature",
    "enddiscipline",
    "endparamset",
    "endconnectrules",
    "endconfig",
    "join",
    "module",
];

impl<'t> Parser<'t> {
    fn peek(&self, distance: usize) -> Option<Solid<'t>> {
        self.tokens.get(self.position + distance).copied()
    }

    /// The text of the next token; nothing at the end and for a name that only
    /// looks like a word of the language: an escaped one, or a word that the
    /// chosen edition does not reserve.
    fn text(&self) -> &'t str {
        self.text_at(0)
    }

    fn text_at(&self, distance: usize) -> &'t str {
        self.peek(distance)
            .filter(|token| match token.kind {
                TokenKind::EscapedIdentifier => false,
                TokenKind::Identifier => !is_reserved(token.text),
                _ => true,
            })
            .map_or("", |token| token.text)
    }

    fn kind(&self) -> Option<TokenKind> {
        self.peek(0).map(|token| token.kind)
    }

    fn at(&self, text: &str) -> bool {
        self.text() == text
    }

    fn at_end(&self) -> bool {
        self.position >= self.tokens.len()
    }

    fn is_name_at(&self, distance: usize) -> bool {
        let kind = self.peek(distance).map(|token| token.kind);
        // An unknown macro may have stood for a name.
        matches!(
            kind,
            Some(TokenKind::Identifier | TokenKind::EscapedIdentifier | TokenKind::Unknown)
        )
    }

    fn at_name(&self) -> bool {
        self.is_name_at(0)
    }

    /// Takes the next token into the tree.
    fn bump(&mut self) {
        if let Some(token) = self.peek(0) {
            self.tree.token(token.index);
            self.position += 1;
        }
    }

    fn eat(&mut self, text: &str) -> bool {
        let found = self.at(text);
        if found {
            self.bump();
        }
        found
    }

    /// Runs `inner` and puts what it takes into a node.
    fn node(&mut self, kind: Kind, inner: impl FnOnce(&mut Self)) {
        self.tree.open(kind);
        inner(self);
        self.tree.close();
    }

    /// Like `node`, but the node begins at an earlier place.
    fn node_at(&mut self, start: Checkpoint, kind: Kind, inner: impl FnOnce(&mut Self)) {
        self.tree.open_at(start, kind);
        inner(self);
        self.tree.close();
    }

    /// The next token as it is named in messages.
    fn found(&self) -> String {
        self.peek(0).map_or_else(
            || "the end of the text".into(),
            |token| {
                let word = if token.kind == TokenKind::Keyword { "the keyword " } else { "" };
                format!("{word}`{}`", shorten(token.text))
            },
        )
    }

    fn token(&self, position: usize) -> Option<Token> {
        let solid = self.tokens.get(position).or(self.tokens.last())?;
        Some(self.all[solid.index as usize])
    }

    /// Reports an error at the next token, unless there was one already.
    fn error(&mut self, code: &'static str, message: impl Into<String>, help: &str) {
        let silent = self.failed_at == self.position || self.kind() == Some(TokenKind::Unknown);
        self.failed_at = self.position;
        if silent || self.reports.is_full() {
            return;
        }
        let mut error = Diagnostic::error(code, message);
        if !help.is_empty() {
            error = error.help(help);
        }
        if let Some(token) = self.token(self.position) {
            error = locate(error, self.sources, self.expansions, token, "");
        }
        self.reports.push(error);
    }

    fn expected(&mut self, what: &str) {
        self.expected_help(what, "");
    }

    fn expected_help(&mut self, what: &str, help: &str) {
        let message = format!("expected {what}, found {}", self.found());
        self.error("unexpected", message, help);
    }

    /// Takes a sign or word, or reports that it is missing.
    fn expect(&mut self, text: &str) -> bool {
        let found = self.eat(text);
        if !found {
            self.expected(&format!("`{text}`"));
        }
        found
    }

    /// Takes a name that the program declares.
    fn expect_name(&mut self, what: &str) -> bool {
        if self.at_name() {
            self.bump();
            return true;
        }
        let help = if self.kind() == Some(TokenKind::Keyword) {
            "a reserved word can be a name only with a backslash before and a space after it"
        } else {
            ""
        };
        self.expected_help(what, help);
        false
    }

    /// Takes the word that ends a block, or reports the word that began it.
    fn close_block(&mut self, word: &str, start: usize) {
        if self.eat(word) {
            return;
        }
        let silent = self.failed_at == self.position || self.reports.is_full();
        self.failed_at = self.position;
        if silent {
            return;
        }
        let Some(token) = self.token(start) else { return };
        let begin = self.sources.text(token.span);
        let message = format!("`{begin}` has no `{word}`");
        let mut error = Diagnostic::error("missing-end", message);
        error = locate(error, self.sources, self.expansions, token, "begins here");
        if let (Some(token), false) = (self.token(self.position), self.at_end()) {
            let label = format!("`{word}` is missing before this");
            error = locate(error, self.sources, self.expansions, token, &label);
        }
        self.reports.push(error);
    }

    /// Ends a statement or item: takes the `;`, or skips to the next one.
    fn end_statement(&mut self) {
        if !self.eat(";") {
            self.expected("`;`");
            self.skip_statement();
        }
    }

    /// Whether skipping must stop here, since a block ends or begins.
    fn at_boundary(&self) -> bool {
        self.kind() == Some(TokenKind::Keyword) && CLOSERS.contains(&self.text())
    }

    /// Puts the rest of a statement and its `;` into an error node.
    fn skip_statement(&mut self) {
        if self.at_end() || self.at_boundary() {
            return;
        }
        self.node(Kind::Error, |p| {
            while !p.at_end() && !p.at_boundary() {
                if p.eat(";") {
                    break;
                }
                p.bump();
            }
        });
    }

    /// Reports the next token and skips it with the rest of its statement.
    /// Always makes progress.
    fn skip_unexpected(&mut self, what: &str) {
        self.expected(what);
        if self.at_boundary() {
            self.node(Kind::Error, Self::bump);
        } else {
            self.skip_statement();
        }
    }

    /// Runs `inner` one level deeper. Text that is nested too deep is skipped
    /// up to the `;` of its statement.
    fn nested(&mut self, inner: impl FnOnce(&mut Self)) {
        if self.depth >= MAX_NESTING {
            let message = format!("more than {MAX_NESTING} blocks or brackets are nested");
            self.error("too-deep", message, "divide the expression or statement into several");
            self.node(Kind::Error, |p| {
                while !p.at_end() && !p.at_boundary() && !p.at(";") {
                    p.bump();
                }
            });
            // The brackets around it cannot be closed.
            self.failed_at = self.position;
            return;
        }
        self.depth += 1;
        inner(self);
        self.depth -= 1;
    }

    /// Repeats `item` with commas between.
    fn list(&mut self, mut item: impl FnMut(&mut Self)) {
        loop {
            item(self);
            if !self.eat(",") {
                return;
            }
        }
    }

    /// The distance after a group in brackets that begins at a distance, or
    /// the same distance if there is none. Stops at `;`.
    fn after_group(&self, start: usize) -> usize {
        let mut depth = 0_usize;
        for distance in start.. {
            match self.text_at(distance) {
                "[" | "(" | "{" | "'{" => depth += 1,
                "]" | ")" | "}" => depth = depth.saturating_sub(1),
                ";" => return distance,
                _ if self.peek(distance).is_none() => return distance,
                _ => {}
            }
            if depth == 0 {
                return if distance == start { start } else { distance + 1 };
            }
        }
        start
    }

    /// `(* name = value, ... *)`, any number of times.
    fn attributes(&mut self) {
        while self.at("(*") {
            self.node(Kind::Attributes, |p| {
                p.bump();
                p.list(|p| {
                    p.node(Kind::Attribute, |p| {
                        // Reserved words such as `units` can be names here.
                        if p.kind() == Some(TokenKind::Keyword) {
                            p.bump();
                        } else {
                            p.expect_name("the name of an attribute");
                        }
                        if p.eat("=") {
                            p.expression();
                        }
                    });
                });
                if !p.eat("*)") {
                    p.expected("`,` or `*)`");
                    while !p.at_end() && !p.at(";") && !p.at_boundary() {
                        let end = p.at("*)");
                        p.bump();
                        if end {
                            break;
                        }
                    }
                }
            });
        }
    }
}
