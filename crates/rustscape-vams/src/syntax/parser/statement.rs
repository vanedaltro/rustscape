//! Statements of analog and digital procedures.

use super::super::kind::Kind;
use super::Parser;
use crate::token::TokenKind;

impl Parser<'_> {
    /// One statement with its attributes, or `;`.
    pub(super) fn statement(&mut self) {
        self.attributes();
        let deep = self.depth >= super::MAX_NESTING;
        self.nested(Self::bare_statement);
        if deep {
            self.eat(";");
        }
    }

    fn bare_statement(&mut self) {
        let word = if self.kind() == Some(TokenKind::Keyword) { self.text() } else { "" };
        match word {
            "begin" => self.block(Kind::Block, "end", Self::block_item),
            "fork" => self.block(Kind::Fork, "join", Self::block_item),
            "if" => self.if_chain(Self::statement),
            "case" | "casex" | "casez" => self.case(Self::statement),
            "for" => self.for_loop(Self::statement),
            "while" => self.loop_with(Kind::While),
            "repeat" => self.loop_with(Kind::Repeat),
            "wait" => self.loop_with(Kind::Wait),
            "forever" => self.node(Kind::Forever, |p| {
                p.bump();
                p.statement();
            }),
            "disable" => self.node(Kind::Disable, |p| {
                p.bump();
                p.hierarchical_name();
                p.end_statement();
            }),
            "return" => self.node(Kind::Return, |p| {
                p.bump();
                if !p.at(";") {
                    p.expression();
                }
                p.end_statement();
            }),
            "break" | "continue" => {
                let kind = if word == "break" { Kind::Break } else { Kind::Continue };
                self.node(kind, |p| {
                    p.bump();
                    p.end_statement();
                });
            }
            "assign" | "deassign" | "force" | "release" => self.node(Kind::Force, |p| {
                p.bump();
                p.primary();
                if matches!(word, "assign" | "force") && p.expect("=") {
                    p.expression();
                }
                p.end_statement();
            }),
            _ => self.other_statement(),
        }
    }

    fn other_statement(&mut self) {
        match self.text() {
            ";" => self.node(Kind::Empty, Self::bump),
            "@" => self.node(Kind::AtEvent, |p| {
                p.event_control();
                p.statement();
            }),
            "#" => self.node(Kind::AfterDelay, |p| {
                p.delay();
                p.statement();
            }),
            "->" => self.node(Kind::Trigger, |p| {
                p.bump();
                p.hierarchical_name();
                p.end_statement();
            }),
            _ => self.assignment_or_call(),
        }
    }

    fn assignment_or_call(&mut self) {
        let starts = matches!(
            self.kind(),
            Some(
                TokenKind::Identifier
                    | TokenKind::EscapedIdentifier
                    | TokenKind::SystemName
                    | TokenKind::Unknown
            )
        ) || matches!(self.text(), "{" | "'{")
            || matches!(self.text(), "potential" | "flow") && self.text_at(1) == "(";
        if !starts {
            self.skip_unexpected("a statement");
            return;
        }
        let start = self.tree.checkpoint();
        self.primary();
        match self.text() {
            "=" | "<=" => self.node_at(start, Kind::Assignment, |p| {
                p.assigned_value();
                p.end_statement();
            }),
            "<+" => self.node_at(start, Kind::Contribution, |p| {
                p.bump();
                p.expression();
                p.end_statement();
            }),
            ":" => self.node_at(start, Kind::Indirect, |p| {
                p.bump();
                p.primary();
                if p.expect("==") {
                    p.expression();
                }
                p.end_statement();
            }),
            _ => self.node_at(start, Kind::CallStatement, |p| {
                if !p.eat(";") {
                    p.expected("`=`, `<+` or `;`");
                    p.skip_statement();
                }
            }),
        }
    }

    /// The part of an assignment from its sign on, without the `;`.
    fn assigned_value(&mut self) {
        self.bump();
        match self.text() {
            "#" => self.delay(),
            "@" => self.node(Kind::AtEvent, Self::event_control),
            "repeat" => self.node(Kind::Repeat, |p| {
                p.bump();
                p.condition();
                p.event_control();
            }),
            _ => {}
        }
        self.expression();
    }

    /// An assignment in the head of a loop.
    fn loop_assignment(&mut self) {
        self.node(Kind::Assignment, |p| {
            p.primary();
            if p.at("=") {
                p.assigned_value();
            } else {
                p.expected("`=`");
            }
        });
    }

    /// An expression in parentheses, without a node for them.
    fn condition(&mut self) {
        if self.expect("(") {
            self.expression();
            self.expect(")");
        }
    }

    fn loop_with(&mut self, kind: Kind) {
        self.node(kind, |p| {
            p.bump();
            p.condition();
            p.statement();
        });
    }

    pub(super) fn for_loop(&mut self, body: fn(&mut Self)) {
        self.node(Kind::For, |p| {
            p.bump();
            if p.expect("(") {
                p.loop_assignment();
                p.expect(";");
                p.expression();
                p.expect(";");
                p.loop_assignment();
                p.expect(")");
            }
            body(p);
        });
    }

    /// `if` and all `else if` after it in one node, so that a long chain is
    /// not nested deep.
    pub(super) fn if_chain(&mut self, body: fn(&mut Self)) {
        self.node(Kind::If, |p| {
            loop {
                p.bump();
                p.condition();
                body(p);
                if !p.eat("else") {
                    return;
                }
                if !p.at("if") {
                    body(p);
                    return;
                }
            }
        });
    }

    pub(super) fn case(&mut self, body: fn(&mut Self)) {
        self.node(Kind::Case, |p| {
            let start = p.position;
            p.bump();
            p.condition();
            while !p.at_end() && !p.at_boundary() {
                let before = p.position;
                p.node(Kind::CaseItem, |p| {
                    if p.eat("default") {
                        p.eat(":");
                    } else {
                        p.list(Self::expression);
                        if !p.expect(":") {
                            p.skip_statement();
                            return;
                        }
                    }
                    body(p);
                });
                if p.position == before {
                    p.skip_unexpected("a case");
                }
            }
            p.close_block("endcase", start);
        });
    }

    /// `begin` or `fork` with a name and items up to the word that ends it.
    pub(super) fn block(&mut self, kind: Kind, end: &str, item: fn(&mut Self)) {
        self.node(kind, |p| {
            let start = p.position;
            p.bump();
            if p.eat(":") {
                p.expect_name("the name of the block");
            }
            p.items(item);
            p.close_block(end, start);
        });
    }

    /// Repeats `item` up to a word that ends a block. Always makes progress.
    pub(super) fn items(&mut self, item: fn(&mut Self)) {
        while !self.at_end() && !self.at_boundary() {
            let before = self.position;
            item(self);
            if self.position == before {
                self.skip_unexpected("a statement");
            }
        }
    }

    /// A declaration or a statement.
    pub(super) fn block_item(&mut self) {
        self.attributes();
        if !self.common_declaration() {
            self.statement();
        }
    }

    /// `@` and what follows it before the statement.
    fn event_control(&mut self) {
        self.expect("@");
        self.node(Kind::Events, |p| {
            if p.eat("*") {
                return;
            }
            if !p.at("(") {
                p.hierarchical_name();
                return;
            }
            p.bump();
            loop {
                p.event();
                if !p.eat("or") && !p.eat(",") {
                    break;
                }
            }
            p.expect(")");
        });
    }

    fn event(&mut self) {
        match self.text() {
            "*" => self.bump(),
            "posedge" | "negedge" | "driver_update" => self.node(Kind::EdgeEvent, |p| {
                p.bump();
                p.expression();
            }),
            "initial_step" | "final_step" => self.node(Kind::StepEvent, |p| {
                p.bump();
                if p.at("(") {
                    p.arguments();
                }
            }),
            _ => self.expression(),
        }
    }
}
