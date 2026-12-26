//! Statements: equations, assignments and what groups them.

use super::super::error::{ErrorCode, SyntaxError};
use super::super::kind::SyntaxKind;
use super::super::span::Span;
use super::expression::strength;
use super::{Closer, Contents, Parser};

impl<'s> Parser<'s> {
    /// Parses a statement of an `equations` section that may have a name in
    /// front, as in `law : v == i*R`.
    pub(super) fn named_equation(&mut self) {
        if !self.at(SyntaxKind::Ident) || self.nth(1) != SyntaxKind::Colon {
            return self.equation();
        }
        self.scape_only("a name of an equation");
        self.open(SyntaxKind::NamedStatement);
        self.name("the name of the equation");
        self.bump();
        self.equation();
        self.close();
    }

    /// Parses a statement of an `equations` section.
    pub(super) fn equation(&mut self) {
        match self.peek() {
            SyntaxKind::Ident if self.nth(1) == SyntaxKind::Colon && !self.in_procedure => {
                let message = "this statement cannot have a name";
                let help = "a name can stand only before a whole statement of a component or fault";
                self.error(ErrorCode::Misplaced, message, help);
                self.skip_statement();
            }
            SyntaxKind::IfKeyword if !self.block_is_operand() => {
                self.conditional(SyntaxKind::IfStatement, Self::equation, Closer::Clause);
            }
            SyntaxKind::LetKeyword if !self.block_is_operand() => {
                self.let_block(SyntaxKind::LetStatement, Self::equation);
            }
            SyntaxKind::ForKeyword => {
                let message = "`for` cannot repeat equations";
                let help = "write one equation between arrays";
                self.error(ErrorCode::Unsupported, message, help);
                self.for_statement(Self::equation);
            }
            SyntaxKind::ForeignKeyword => self.foreign_statement(),
            _ => self.equality(),
        }
    }

    /// Whether the `if` or `let` starting here is on the left side of an
    /// equation. That is so if its `end` is followed by an operator.
    fn block_is_operand(&self) -> bool {
        let mut depth = 0_usize;
        let mut brackets = 0_usize;
        for index in self.ahead(0)..self.tokens.len() {
            match self.tokens[index].kind {
                SyntaxKind::LeftParen => brackets += 1,
                SyntaxKind::RightParen => brackets = brackets.saturating_sub(1),
                SyntaxKind::IfKeyword | SyntaxKind::LetKeyword if brackets == 0 => depth += 1,
                SyntaxKind::EndKeyword if brackets == 0 => {
                    depth = depth.saturating_sub(1);
                    if depth == 0 {
                        let after = self.tokens[self.solid_from(index + 1)].kind;
                        return strength(after).is_some()
                            || matches!(after, SyntaxKind::Caret | SyntaxKind::DotCaret);
                    }
                }
                // The branches of an operand are written on one line.
                SyntaxKind::Newline => return false,
                _ => {}
            }
        }
        false
    }

    fn equality(&mut self) {
        let start = self.checkpoint();
        let first = self.here();
        let errors = self.errors.len();
        self.expression();
        if self.at(SyntaxKind::Assign) {
            let message = "`=` does not state an equation";
            self.error(ErrorCode::WrongEquals, message, "write `==`");
            self.open_at(start, SyntaxKind::Equation);
            self.bump();
            self.expression();
            self.close();
            return;
        }
        let Some(node) = self.tree.last() else { return };
        let kind = match self.tree.kind(node) {
            SyntaxKind::Binary if self.comparison(node).is_some() => {
                self.check_equation(node);
                SyntaxKind::Equation
            }
            SyntaxKind::Call if self.calls(node, "assert") => SyntaxKind::Assert,
            _ => SyntaxKind::ExpressionStatement,
        };
        self.open_at(start, kind);
        self.close();
        if kind == SyntaxKind::ExpressionStatement && self.errors.len() == errors {
            self.not_an_equation(first);
        }
    }

    fn not_an_equation(&mut self, first: Span) {
        if self.in_procedure {
            return;
        }
        let end = self.tokens[self.position - 1].span;
        let help = if ["across", "through"].contains(&self.text(first)) {
            "state the relation in `equations` with `==`, and the flow in `branches`"
        } else {
            "write `left == right`, or `assert(condition)`"
        };
        let message = "this is not an equation";
        self.report(SyntaxError::new(ErrorCode::NotAnEquation, first.to(end), message).help(help));
    }

    /// The comparison operator of a binary node.
    fn comparison(&self, node: usize) -> Option<usize> {
        self.tree.tokens_below(node).find(|index| self.tokens[*index].kind.is_relational())
    }

    /// Whether a call node calls the given name.
    fn calls(&self, node: usize, name: &str) -> bool {
        let first = self.tree.token_range(node).start;
        let callee = self.tree.nodes_below(node).next();
        callee.is_some_and(|callee| self.tree.kind(callee) == SyntaxKind::Name)
            && self.text(self.tokens[first].span) == name
    }

    /// An equation has exactly one comparison outside of parentheses, and it
    /// is `==`.
    fn check_equation(&mut self, node: usize) {
        let Some(operator) = self.comparison(node) else { return };
        let inner = self.tree.nodes_below(node).find(|side| {
            self.tree.kind(*side) == SyntaxKind::Binary && self.comparison(*side).is_some()
        });
        let token = self.tokens[operator];
        if let Some(inner) = inner.and_then(|side| self.comparison(side)) {
            let message = "it is not clear which comparison states the equation";
            let error = SyntaxError::new(ErrorCode::AmbiguousEquation, token.span, message)
                .related(self.tokens[inner].span, "the other comparison")
                .help("put one side in parentheses, as in `a == (b == c)`");
            self.report(error);
        } else if token.kind != SyntaxKind::EqualEqual && !self.in_procedure {
            let message = format!("`{}` does not state an equation", self.text(token.span));
            let error = SyntaxError::new(ErrorCode::NotAnEquation, token.span, message);
            self.report(error.help("write `==`, or `assert(condition)` to check a condition"));
        }
    }

    /// Parses `target = value` where names are defined: in `let` and in
    /// `definitions`.
    pub(super) fn assignment(&mut self) {
        match self.peek() {
            SyntaxKind::IfKeyword => {
                self.conditional(SyntaxKind::IfStatement, Self::assignment, Closer::Clause);
            }
            SyntaxKind::ForeignKeyword | SyntaxKind::ForKeyword => self.foreign_statement(),
            _ => self.assign(SyntaxKind::Assignment, false),
        }
    }

    /// Parses `target = value` where an event changes values.
    pub(super) fn update(&mut self) {
        if self.at(SyntaxKind::IfKeyword) {
            let message = "`if` cannot group changes of values";
            let help = "write `x = if condition, a else b end`";
            self.error(ErrorCode::Unsupported, message, help);
        }
        self.assignment();
    }

    /// Parses `target = value` into a node of the given kind. The value of
    /// some members may be left out.
    pub(super) fn assign(&mut self, kind: SyntaxKind, optional: bool) {
        let start = self.checkpoint();
        let first = self.here();
        self.expression();
        let Some(node) = self.tree.last() else { return };
        if self.at(SyntaxKind::Assign) {
            self.check_target(node, first);
            self.open_at(start, kind);
            self.bump();
            self.expression();
            self.close();
            return;
        }
        let target = self.tree.kind(node);
        let closers = [Closer::Clause, Closer::In, Closer::When];
        if target == SyntaxKind::Binary
            && let Some(operator) = self.comparison(node)
            && self.tokens[operator].kind == SyntaxKind::EqualEqual
        {
            let message = "`==` does not define a value";
            let error =
                SyntaxError::new(ErrorCode::WrongEquals, self.tokens[operator].span, message);
            self.report(error.help("write `=`"));
        } else if target != SyntaxKind::Missing
            && !(optional && target == SyntaxKind::Name)
            && (self.at_separator() || closers.into_iter().any(|closer| self.at_closer(closer)))
        {
            let last = self.tokens[self.tree.token_range(node).end - 1].span;
            let span = first.to(last);
            let text = super::shorten(self.text(span));
            let message = format!("`{text}` has no value");
            let error = SyntaxError::new(ErrorCode::MissingExpression, span, message);
            self.report(error.help(format!("write `{text} = value`")));
        }
        self.open_at(start, kind);
        self.close();
    }

    /// Names, array elements and lists of names can be assigned.
    fn check_target(&mut self, node: usize, first: Span) {
        let good = match self.tree.kind(node) {
            SyntaxKind::Name | SyntaxKind::Missing => true,
            SyntaxKind::Call => {
                let callee = self.tree.nodes_below(node).next();
                self.in_procedure
                    || callee.is_some_and(|callee| self.tree.kind(callee) == SyntaxKind::Name)
            }
            SyntaxKind::Field => self.in_procedure,
            SyntaxKind::Matrix => self.is_name_list(node, true),
            _ => false,
        };
        if !good {
            let end = self.tokens[self.position - 1].span;
            let message = "this cannot be given a value";
            let error = SyntaxError::new(ErrorCode::InvalidTarget, first.to(end), message);
            self.report(error.help("write a name, or names in `[` and `]`, before `=`"));
        }
    }

    /// Whether a matrix node is one row of names, such as `[a, b]`. With
    /// `skips`, `~` can stand for a name.
    pub(super) fn is_name_list(&self, matrix: usize, skips: bool) -> bool {
        let rows: Vec<_> = self.tree.nodes_below(matrix).collect();
        let [row] = rows[..] else { return false };
        let names: Vec<_> = self.tree.nodes_below(row).map(|node| self.tree.kind(node)).collect();
        names.contains(&SyntaxKind::Name)
            && names.iter().all(|kind| {
                *kind == SyntaxKind::Name || (skips && *kind == SyntaxKind::Placeholder)
            })
    }

    /// Parses a statement of an obsolete function, which runs in order.
    pub(super) fn step(&mut self) {
        match self.peek() {
            SyntaxKind::IfKeyword => {
                self.conditional(SyntaxKind::IfStatement, Self::step, Closer::Clause);
            }
            SyntaxKind::ForKeyword => self.for_statement(Self::step),
            SyntaxKind::ForeignKeyword => self.foreign_statement(),
            _ => {
                let start = self.checkpoint();
                self.expression();
                if self.at(SyntaxKind::Assign) {
                    self.open_at(start, SyntaxKind::Assignment);
                    self.bump();
                    self.expression();
                } else {
                    self.open_at(start, SyntaxKind::ExpressionStatement);
                }
                self.close();
            }
        }
    }

    fn for_statement(&mut self, item: super::Item<'s>) {
        self.open(SyntaxKind::ForStatement);
        let start = self.here();
        self.bump();
        self.loop_header();
        self.body(item, Closer::End, Contents::Statements);
        self.end_block(start, "for");
        self.close();
    }

    /// Parses `i = 1:N` or `(i = 1:N)` after `for`.
    pub(super) fn loop_header(&mut self) {
        let start = self.here();
        let parentheses = self.accept(SyntaxKind::LeftParen);
        self.name("the name of the loop index");
        if self.accept(SyntaxKind::Assign) {
            self.expression();
        } else {
            self.expected("`=` and a range such as `1:N`");
        }
        if parentheses {
            self.close_bracket(start, SyntaxKind::RightParen, ")");
        }
    }

    /// Reports a MATLAB statement that has no meaning here and skips its
    /// block.
    pub(super) fn foreign_statement(&mut self) {
        let word = self.nth_text(0);
        let help = match word {
            "switch" | "case" | "otherwise" => "use `if`, `elseif` and `else`",
            "while" | "parfor" | "break" | "continue" => {
                "equations are not steps; use events to change values during a run"
            }
            _ => "",
        };
        let message = format!("`{word}` is not part of the language");
        self.error(ErrorCode::Unsupported, message, help);
        if matches!(word, "while" | "switch" | "try" | "parfor" | "spmd" | "for") {
            self.skip_block();
        } else {
            self.skip_statement();
        }
    }

    /// Puts a block that starts here into an error node, up to its `end`.
    pub(super) fn skip_block(&mut self) {
        self.open(SyntaxKind::Error);
        let mut depth = 0_usize;
        let mut brackets = 0_usize;
        let mut first = true;
        while !self.at(SyntaxKind::EndOfFile) {
            let kind = self.peek();
            match kind {
                SyntaxKind::LeftParen => brackets += 1,
                SyntaxKind::RightParen => brackets = brackets.saturating_sub(1),
                SyntaxKind::Newline => brackets = 0,
                _ => {}
            }
            let word = self.nth_text(0);
            let opens = first
                || matches!(
                    kind,
                    SyntaxKind::IfKeyword
                        | SyntaxKind::ForKeyword
                        | SyntaxKind::LetKeyword
                        | SyntaxKind::FunctionKeyword
                )
                || (kind == SyntaxKind::ForeignKeyword
                    && ["while", "switch", "try", "parfor", "spmd"].contains(&word))
                || (kind == SyntaxKind::Ident && ["when", "modechart"].contains(&word))
                || self.at_foreign_block(Contents::Statements);
            first = false;
            let closes = kind == SyntaxKind::EndKeyword && brackets == 0;
            self.bump();
            if opens {
                depth += 1;
            } else if closes {
                depth -= 1;
                if depth == 0 {
                    break;
                }
            }
        }
        self.close();
    }
}
