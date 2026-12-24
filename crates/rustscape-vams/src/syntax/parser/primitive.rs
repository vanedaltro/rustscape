//! Digital primitives, their tables, and the delays of modules.

use super::super::kind::Kind;
use super::Parser;
use crate::token::TokenKind;

impl Parser<'_> {
    /// `primitive` up to `endprimitive`.
    pub(super) fn primitive(&mut self) {
        self.node(Kind::Primitive, |p| {
            let start = p.position;
            p.bump();
            p.expect_name("the name of the primitive");
            if p.expect("(") {
                p.list(|p| {
                    p.attributes();
                    if matches!(p.text(), "input" | "output") {
                        p.port_declaration();
                    } else {
                        p.node(Kind::Port, |p| {
                            p.expect_name("the name of a port");
                        });
                    }
                });
                p.expect(")");
            }
            p.end_statement();
            p.items(|p| {
                p.attributes();
                match p.text() {
                    "input" | "output" => {
                        p.port_declaration();
                        p.end_statement();
                    }
                    "initial" => p.node(Kind::Initial, |p| {
                        p.bump();
                        p.statement();
                    }),
                    "table" => p.table(),
                    _ => {
                        if !p.common_declaration() {
                            p.skip_unexpected("a port or `table`");
                        }
                    }
                }
            });
            p.close_block("endprimitive", start);
        });
    }

    fn table(&mut self) {
        self.node(Kind::Table, |p| {
            let start = p.position;
            p.bump();
            while !p.at_end() && !p.at_boundary() {
                let known = p.kind() == Some(TokenKind::TableSign)
                    || matches!(p.text(), "(" | ")" | ":" | ";");
                if !known {
                    p.expected("a sign of the table");
                }
                p.bump();
            }
            p.close_block("endtable", start);
        });
    }

    pub(super) fn specparam(&mut self) {
        self.node(Kind::SpecParameter, |p| {
            p.bump();
            if p.at("[") {
                p.dimension();
            }
            p.list(|p| {
                p.expect_name("the name of a parameter");
                if !p.expect("=") {
                    return;
                }
                let pulse = p.at("(") && {
                    let after = p.after_group(0);
                    matches!(p.text_at(after), "," | ";") && p.text_at(1) != "("
                };
                if pulse {
                    p.bump();
                    p.list(Self::min_typ_max);
                    p.expect(")");
                } else {
                    p.min_typ_max();
                }
            });
            p.end_statement();
        });
    }

    /// `specify` up to `endspecify`.
    pub(super) fn specify(&mut self) {
        self.node(Kind::Specify, |p| {
            let start = p.position;
            p.bump();
            p.items(|p| match p.text() {
                "specparam" => p.specparam(),
                "pulsestyle_onevent"
                | "pulsestyle_ondetect"
                | "showcancelled"
                | "noshowcancelled" => p.node(Kind::SpecifyItem, |p| {
                    p.bump();
                    p.list(Self::hierarchical_name);
                    p.end_statement();
                }),
                "if" | "ifnone" | "(" => p.node(Kind::SpecifyItem, Self::path),
                _ if p.kind() == Some(TokenKind::SystemName) => {
                    p.node(Kind::SpecifyItem, Self::timing_check);
                }
                _ => p.skip_unexpected("a path, a timing check or `specparam`"),
            });
            p.close_block("endspecify", start);
        });
    }

    /// `if (condition) (inputs => outputs) = delays;`
    fn path(&mut self) {
        if self.eat("if") {
            if self.expect("(") {
                self.expression();
                self.expect(")");
            }
        } else {
            self.eat("ifnone");
        }
        if self.expect("(") {
            if !self.eat("posedge") {
                self.eat("negedge");
            }
            self.list(Self::hierarchical_name);
            self.polarity();
            if !self.eat("=>") {
                self.expect("*>");
            }
            if self.eat("(") {
                self.list(Self::hierarchical_name);
                self.polarity();
                if !self.eat("+:") && !self.eat("-:") {
                    self.expect(":");
                }
                self.expression();
                self.expect(")");
            } else {
                self.list(Self::hierarchical_name);
            }
            self.expect(")");
        }
        if self.expect("=") {
            let after = self.after_group(0);
            if self.at("(") && self.text_at(after) == ";" {
                self.bump();
                self.list(Self::min_typ_max);
                self.expect(")");
            } else {
                self.list(Self::min_typ_max);
            }
        }
        self.end_statement();
    }

    fn polarity(&mut self) {
        if !self.eat("+") {
            self.eat("-");
        }
    }

    /// `$setup(data, posedge clock &&& enable, limit);`
    fn timing_check(&mut self) {
        self.bump();
        if self.expect("(") {
            self.list(|p| {
                if matches!(p.text(), "," | ")") {
                    return;
                }
                if p.eat("edge") {
                    if p.eat("[") {
                        while p.kind() == Some(TokenKind::TableSign) || p.at(",") {
                            p.bump();
                        }
                        p.expect("]");
                    }
                } else if !p.eat("posedge") {
                    p.eat("negedge");
                }
                p.min_typ_max();
                if p.eat("&&&") {
                    p.expression();
                }
            });
            self.expect(")");
        }
        self.end_statement();
    }
}
