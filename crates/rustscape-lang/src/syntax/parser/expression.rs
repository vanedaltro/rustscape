//! Expressions.

use super::super::error::{ErrorCode, SyntaxError};
use super::super::kind::SyntaxKind;
use super::{Closer, Contents, Layout, Parser};

/// Binding strength of `:`; the operands of a range bind tighter.
const RANGE: u8 = 6;

/// Binding strength of a binary operator. Powers are handled apart.
pub(super) fn strength(kind: SyntaxKind) -> Option<u8> {
    Some(match kind {
        SyntaxKind::OrOr => 1,
        SyntaxKind::AndAnd => 2,
        SyntaxKind::Or => 3,
        SyntaxKind::And => 4,
        _ if kind.is_relational() => 5,
        SyntaxKind::Colon => RANGE,
        SyntaxKind::Plus | SyntaxKind::Minus => 7,
        SyntaxKind::Star
        | SyntaxKind::Slash
        | SyntaxKind::Backslash
        | SyntaxKind::DotStar
        | SyntaxKind::DotSlash
        | SyntaxKind::DotBackslash => 8,
        _ => return None,
    })
}

const fn is_prefix(kind: SyntaxKind) -> bool {
    matches!(kind, SyntaxKind::Plus | SyntaxKind::Minus | SyntaxKind::Not)
}

impl<'s> Parser<'s> {
    /// Parses one expression. If there is none, reports it and adds a node
    /// that stands for it.
    pub(super) fn expression(&mut self) {
        self.binary(0);
    }

    fn binary(&mut self, weakest: u8) {
        let start = self.checkpoint();
        let mut links = 0;
        self.prefixed();
        while let Some(strength) = strength(self.peek()) {
            if strength < weakest || self.operator_starts_element() {
                break;
            }
            if strength == RANGE {
                self.open_at(start, SyntaxKind::Range);
                self.bump();
                self.binary(RANGE + 1);
                if self.at(SyntaxKind::Colon) {
                    self.bump();
                    self.binary(RANGE + 1);
                }
            } else {
                self.open_at(start, SyntaxKind::Binary);
                self.bump();
                self.binary(strength + 1);
            }
            self.close_link(&mut links);
        }
    }

    /// In an array, `[a -b]` has two elements, while `[a - b]` and `[a-b]`
    /// have one.
    fn operator_starts_element(&self) -> bool {
        self.layout == Layout::Array
            && is_prefix(self.peek())
            && self.spaced(0)
            && !self.tokens[self.ahead(0) + 1].kind.is_trivia()
    }

    fn prefixed(&mut self) {
        if !is_prefix(self.peek()) {
            self.power();
            return;
        }
        let ends = [SyntaxKind::Comma, SyntaxKind::RightBracket, SyntaxKind::RightParen];
        if self.at(SyntaxKind::Not) && ends.contains(&self.nth(1)) {
            self.open(SyntaxKind::Placeholder);
            self.bump();
            self.close();
            return;
        }
        self.open(SyntaxKind::Unary);
        self.bump();
        self.nested(Self::prefixed);
        self.close();
    }

    /// Powers and transposes, which bind equally and from the left.
    fn power(&mut self) {
        let start = self.checkpoint();
        let mut links = 0;
        self.postfix();
        loop {
            match self.peek() {
                SyntaxKind::Caret | SyntaxKind::DotCaret => {
                    self.open_at(start, SyntaxKind::Binary);
                    self.bump();
                    self.exponent();
                }
                SyntaxKind::Transpose | SyntaxKind::DotTranspose => {
                    self.open_at(start, SyntaxKind::TransposeExpression);
                    self.bump();
                }
                _ => break,
            }
            self.close_link(&mut links);
        }
    }

    /// The right side of a power, which may have a sign: `10^-3`.
    fn exponent(&mut self) {
        if is_prefix(self.peek()) {
            self.open(SyntaxKind::Unary);
            self.bump();
            self.nested(Self::exponent);
            self.close();
        } else {
            self.postfix();
        }
    }

    /// Calls, indices and fields. Also used where `:` is not a range.
    pub(super) fn postfix(&mut self) {
        let start = self.checkpoint();
        let mut callable = self.at(SyntaxKind::Ident);
        let mut links = 0;
        let is_number = self.at(SyntaxKind::Number);
        self.operand();
        loop {
            // In an array, `[a (1)]` has two elements.
            let joined = self.layout != Layout::Array || !self.spaced(0);
            match self.peek() {
                SyntaxKind::LeftParen if callable && joined => {
                    self.open_at(start, SyntaxKind::Call);
                    self.nested(|parser| parser.arguments(SyntaxKind::Arguments));
                }
                SyntaxKind::Dot if joined => {
                    if is_number && links == 0 {
                        let message = "a number has no members";
                        self.error(
                            ErrorCode::Unexpected,
                            message,
                            "check the number before the dot",
                        );
                    }
                    self.open_at(start, SyntaxKind::Field);
                    self.bump();
                    if self.at(SyntaxKind::LeftParen) {
                        let help = "write the name of the member after the dot";
                        let message = "computed member names are not supported";
                        self.error(ErrorCode::Unsupported, message, help);
                    } else {
                        self.name("a name after the dot");
                    }
                    callable = true;
                }
                SyntaxKind::LeftBrace if callable && joined => {
                    let help = "use parentheses to index";
                    let message = "cell arrays are not supported";
                    self.error(ErrorCode::Unsupported, message, help);
                    self.open_at(start, SyntaxKind::Error);
                    self.nested(Self::braces);
                }
                _ => break,
            }
            self.close_link(&mut links);
        }
    }

    fn operand(&mut self) {
        match self.peek() {
            SyntaxKind::Number | SyntaxKind::SingleString | SyntaxKind::DoubleString => {
                self.leaf(SyntaxKind::Literal);
            }
            SyntaxKind::Ident => self.leaf(SyntaxKind::Name),
            SyntaxKind::EndKeyword if self.in_index && !self.at_block_end() => {
                self.leaf(SyntaxKind::Last);
            }
            SyntaxKind::LeftParen => self.nested(Self::parentheses),
            SyntaxKind::LeftBracket => self.nested(Self::matrix),
            SyntaxKind::LeftBrace => self.nested(Self::braces),
            SyntaxKind::IfKeyword => self.nested(|parser| parser.if_expression(Closer::Clause)),
            SyntaxKind::DotIf => self.nested(|parser| parser.if_expression(Closer::DotClause)),
            SyntaxKind::LetKeyword => self.nested(Self::let_expression),
            SyntaxKind::At => {
                let help = "define a function in this file and call it by name";
                self.error(ErrorCode::Unsupported, "function handles are not supported", help);
                self.open(SyntaxKind::Error);
                self.bump();
                if self.at(SyntaxKind::LeftParen) {
                    self.arguments(SyntaxKind::Arguments);
                }
                self.close();
                if self.peek().starts_expression() {
                    self.nested(Self::postfix);
                }
            }
            _ => {
                let message = format!("expected an expression, found {}", self.describe());
                self.error(ErrorCode::MissingExpression, message, "");
                self.missing();
            }
        }
    }

    /// Whether an `end` is alone on its line. It then closes a block, even
    /// where an unclosed bracket would make it an index.
    fn at_block_end(&self) -> bool {
        let next = self.ahead(0);
        let mut before = self.tokens[..next].iter().rev().map(|token| token.kind);
        let before = before.find(|kind| *kind == SyntaxKind::Newline || !kind.is_trivia());
        self.tokens[next].kind == SyntaxKind::EndKeyword
            && before == Some(SyntaxKind::Newline)
            && matches!(
                self.tokens[self.solid[next + 1]].kind,
                SyntaxKind::Newline | SyntaxKind::EndOfFile
            )
    }

    /// Whether an expression can begin here.
    fn at_expression(&self) -> bool {
        self.peek().starts_expression()
            || (self.in_index && self.at(SyntaxKind::EndKeyword) && !self.at_block_end())
    }

    fn leaf(&mut self, kind: SyntaxKind) {
        self.open(kind);
        self.bump();
        self.close();
    }

    fn with_layout(&mut self, layout: Layout, parse: impl FnOnce(&mut Self)) {
        let before = std::mem::replace(&mut self.layout, layout);
        parse(self);
        if !self.stopped {
            self.layout = before;
        }
    }

    fn parentheses(&mut self) {
        self.open(SyntaxKind::Paren);
        self.with_layout(Layout::Free, |parser| {
            let start = parser.here();
            parser.bump();
            parser.expression();
            parser.close_bracket(start, SyntaxKind::RightParen, ")");
        });
        self.close();
    }

    /// Consumes a closing bracket, or reports what is there instead.
    pub(super) fn close_bracket(&mut self, start: super::Span, kind: SyntaxKind, text: &str) {
        if self.accept(kind) {
            return;
        }
        let opening = self.text(start);
        if self.peek().is_closing() {
            let message = format!("expected `{text}`, found {}", self.describe());
            let error = SyntaxError::new(ErrorCode::Unexpected, self.here(), message)
                .related(start, format!("to close this `{opening}`"));
            self.report(error);
            self.bump();
            self.accept(kind);
            return;
        }
        let message = format!("this `{opening}` is not closed");
        let found = format!("`{text}` was expected before {}", self.describe());
        let error = SyntaxError::new(ErrorCode::UnclosedBracket, start, message)
            .related(self.here(), found)
            .help(format!("add `{text}`"));
        self.report(error);
    }

    /// Parses `(a, name = b, ...)`: arguments, indices or attributes.
    pub(super) fn arguments(&mut self, kind: SyntaxKind) {
        self.open(kind);
        let in_index = std::mem::replace(&mut self.in_index, kind == SyntaxKind::Arguments);
        self.with_layout(Layout::Free, |parser| {
            let start = parser.here();
            parser.bump();
            while !parser.at(SyntaxKind::RightParen) && !parser.at_block_end() {
                parser.argument(kind);
                if !parser.accept(SyntaxKind::Comma) {
                    break;
                }
                if parser.at(SyntaxKind::RightParen) {
                    parser.expected("another argument after the comma");
                }
            }
            parser.close_bracket(start, SyntaxKind::RightParen, ")");
        });
        self.in_index = in_index;
        self.close();
    }

    fn argument(&mut self, list: SyntaxKind) {
        let ends = matches!(self.nth(1), SyntaxKind::Comma | SyntaxKind::RightParen);
        if ends && self.at(SyntaxKind::Colon) {
            self.leaf(SyntaxKind::All);
        } else if ends && self.at(SyntaxKind::Star) {
            self.leaf(SyntaxKind::Reference);
        } else {
            let position = self.here();
            let is_attribute = list == SyntaxKind::Attributes;
            let has_name = self.nth(1) == SyntaxKind::Assign;
            let named = self.maybe_named();
            if is_attribute && !(named && has_name) {
                let message = "expected an attribute of the form `Name = value`";
                self.report(SyntaxError::new(ErrorCode::Unexpected, position, message));
            }
        }
    }

    /// Parses `name = value` or a plain expression; returns whether it was
    /// named.
    fn maybe_named(&mut self) -> bool {
        let start = self.checkpoint();
        let position = self.here();
        self.expression();
        if !self.at(SyntaxKind::Assign) {
            return false;
        }
        match self.tree.last() {
            Some(node) if self.is_path(node) => {}
            Some(node) if self.tree.kind(node) == SyntaxKind::Field => {
                let message = "expected a name such as `a.b` before `=`";
                let error = SyntaxError::new(ErrorCode::InvalidTarget, position, message);
                self.report(error.help("write only names and dots"));
            }
            _ => {
                let message = "expected a name before `=`";
                let error = SyntaxError::new(ErrorCode::WrongEquals, position, message);
                self.report(error.help("write `==` to compare"));
            }
        }
        self.open_at(start, SyntaxKind::Named);
        self.bump();
        self.expression();
        self.close();
        true
    }

    /// Whether a node is a name or names separated by dots.
    fn is_path(&self, mut node: usize) -> bool {
        while self.tree.kind(node) == SyntaxKind::Field {
            let Some(object) = self.tree.nodes_below(node).next() else { return false };
            node = object;
        }
        self.tree.kind(node) == SyntaxKind::Name
    }

    fn matrix(&mut self) {
        self.array(SyntaxKind::Matrix, SyntaxKind::RightBracket, "]");
    }

    fn braces(&mut self) {
        self.array(SyntaxKind::Braces, SyntaxKind::RightBrace, "}");
    }

    fn array(&mut self, kind: SyntaxKind, closing: SyntaxKind, text: &str) {
        self.open(kind);
        self.with_layout(Layout::Array, |parser| {
            let start = parser.here();
            // The name of a section can be an element if the bracket is closed.
            let is_closed = parser.closed[parser.ahead(0)];
            parser.bump();
            // Whether `name = value` cannot follow, so that it must be the
            // next statement after an array without its closing bracket.
            let mut unnamed = kind == SyntaxKind::Matrix;
            loop {
                if unnamed
                    && parser.statement_ended()
                    && parser.at(SyntaxKind::Ident)
                    && parser.nth(1) == SyntaxKind::Assign
                {
                    break;
                }
                match parser.peek() {
                    SyntaxKind::Semicolon | SyntaxKind::Newline => parser.bump(),
                    SyntaxKind::Comma => {
                        parser.expected("an element");
                        parser.bump();
                    }
                    _ if !parser.at_expression() => break,
                    _ if !is_closed && parser.at_foreign_block(Contents::Statements) => break,
                    _ => {
                        unnamed |= parser.nth(1) != SyntaxKind::Assign;
                        parser.row(kind);
                    }
                }
            }
            parser.close_bracket(start, closing, text);
        });
        self.close();
        if kind == SyntaxKind::Braces {
            self.check_fields();
        }
    }

    /// Reports the first element without a name if others have one, as in
    /// `{value = 1, 'm'}`.
    fn check_fields(&mut self) {
        let Some(braces) = self.tree.last() else { return };
        let is_named = |node: &usize| self.tree.kind(*node) == SyntaxKind::Named;
        let elements: Vec<_> =
            self.tree.nodes_below(braces).flat_map(|row| self.tree.nodes_below(row)).collect();
        let unnamed = elements.iter().find(|node| !is_named(node));
        if let Some(unnamed) = unnamed
            && elements.iter().any(is_named)
        {
            let range = self.tree.token_range(*unnamed);
            let span = self.tokens[range.start].span.to(self.tokens[range.end - 1].span);
            let message = "this field has no name, but others have one";
            let error = SyntaxError::new(ErrorCode::Unexpected, span, message);
            self.report(error.help("write `name = value`"));
        }
    }

    fn row(&mut self, array: SyntaxKind) {
        self.open(SyntaxKind::Row);
        loop {
            let position = self.here();
            if self.maybe_named() && array == SyntaxKind::Matrix {
                let message = "an element of a matrix cannot have a name";
                let error = SyntaxError::new(ErrorCode::Unexpected, position, message);
                self.report(error.help("use `{` and `}` for named fields"));
            }
            let comma = self.accept(SyntaxKind::Comma);
            // Elements also follow each other without a comma: `[1 2]`, and
            // even `[a'b']`.
            if !self.at_expression() {
                if comma && self.at(SyntaxKind::Comma) {
                    self.expected("an element");
                    self.bump();
                    if self.at_expression() {
                        continue;
                    }
                }
                break;
            }
        }
        self.close();
    }

    fn if_expression(&mut self, closer: Closer) {
        let in_index = std::mem::replace(&mut self.in_index, false);
        self.with_layout(Layout::Line, |parser| {
            parser.conditional(SyntaxKind::IfExpression, Self::expression, closer);
        });
        self.in_index = in_index;
    }

    /// Parses `if`, its branches and `end`. The branches hold `item`s.
    pub(super) fn conditional(&mut self, kind: SyntaxKind, item: super::Item<'s>, closer: Closer) {
        self.open(kind);
        let start = self.here();
        let name = self.text(start);
        let contents =
            if kind == SyntaxKind::IfSection { Contents::Sections } else { Contents::Statements };
        let mut has_else = false;
        loop {
            let keyword = self.peek();
            let is_else = matches!(keyword, SyntaxKind::ElseKeyword | SyntaxKind::DotElse);
            if has_else {
                let message = format!("{} after `else`", self.describe());
                self.error(ErrorCode::Misplaced, message, "`else` must come last");
            }
            has_else |= is_else;
            self.open(SyntaxKind::Clause);
            self.bump();
            if !is_else {
                self.condition();
            }
            self.body(item, closer, contents);
            if kind == SyntaxKind::IfExpression && self.at_closer(closer) {
                self.check_values("a value for this case");
            }
            self.close();
            let more = match closer {
                Closer::DotClause => {
                    matches!(self.peek(), SyntaxKind::DotElse | SyntaxKind::DotElseif)
                }
                _ => matches!(self.peek(), SyntaxKind::ElseKeyword | SyntaxKind::ElseifKeyword),
            };
            if !more {
                break;
            }
        }
        if closer == Closer::DotClause && self.at(SyntaxKind::DotEnd) {
            self.bump();
        } else if closer == Closer::DotClause && self.at(SyntaxKind::EndKeyword) {
            self.error(ErrorCode::Unexpected, "`.if` ends with `.end`", "write `.end`");
            self.bump();
        } else {
            self.end_block(start, name);
        }
        let needs_else = matches!(kind, SyntaxKind::IfExpression | SyntaxKind::IfStatement);
        if needs_else && !has_else && !self.in_procedure {
            let word = if closer == Closer::DotClause { ".else" } else { "else" };
            let message = format!("`{name}` has no `{word}`");
            let help = format!("every case needs a value or equation; add an `{word}` branch");
            self.report(SyntaxError::new(ErrorCode::MissingElse, start, message).help(help));
        }
        self.close();
    }

    /// Reports a list of values that was closed last and is empty.
    fn check_values(&mut self, what: &str) {
        let is_empty =
            self.tree.last().is_some_and(|body| self.tree.nodes_below(body).next().is_none());
        if is_empty {
            let message = format!("expected {what}, found {}", self.describe());
            self.error(ErrorCode::MissingExpression, message, "");
        }
    }

    /// Parses the condition of `if` or `when`.
    pub(super) fn condition(&mut self) {
        let start = self.checkpoint();
        self.expression();
        if self.at(SyntaxKind::Assign) {
            self.error(ErrorCode::WrongEquals, "`=` in a condition", "write `==` to compare");
            self.open_at(start, SyntaxKind::Error);
            self.bump();
            self.expression();
            self.close();
        }
    }

    fn let_expression(&mut self) {
        let in_index = std::mem::replace(&mut self.in_index, false);
        self.with_layout(Layout::Line, |parser| {
            parser.let_block(SyntaxKind::LetExpression, Self::expression);
        });
        self.in_index = in_index;
    }

    /// Parses `let declarations in items end`.
    pub(super) fn let_block(&mut self, kind: SyntaxKind, item: super::Item<'s>) {
        self.open(kind);
        let start = self.here();
        self.bump();
        self.body(Self::assignment, Closer::In, Contents::Statements);
        if self.at_word("in") {
            self.bump();
            self.body(item, Closer::End, Contents::Statements);
            if kind == SyntaxKind::LetExpression && self.at_closer(Closer::End) {
                self.check_values("a value after `in`");
            }
        } else {
            let error = SyntaxError::new(ErrorCode::Unexpected, start, "`let` has no `in`");
            self.report(error.help("write `let`, definitions, `in`, equations, `end`"));
        }
        self.end_block(start, "let");
        self.close();
    }
}
