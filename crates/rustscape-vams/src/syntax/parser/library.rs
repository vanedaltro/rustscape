//! What stands beside modules: natures, disciplines, sets of parameters,
//! connection rules and configurations.

use super::super::kind::Kind;
use super::Parser;
use crate::token::TokenKind;

impl Parser<'_> {
    /// The whole program.
    pub(super) fn program(&mut self) {
        self.tree.open(Kind::Root);
        while !self.at_end() {
            let before = self.position;
            self.attributes();
            match self.text() {
                "module" | "macromodule" | "connectmodule" => self.module(),
                "primitive" => self.primitive(),
                "nature" => self.nature(),
                "discipline" => self.discipline(),
                "connectrules" => self.connect_rules(),
                "paramset" => self.paramset(),
                "config" => self.config(),
                _ => {}
            }
            if self.position == before || self.position > before && self.at_stray() {
                self.stray();
            }
        }
        self.tree.close();
    }

    /// Whether the next token can begin nothing here.
    fn at_stray(&self) -> bool {
        let known = [
            "module",
            "macromodule",
            "connectmodule",
            "primitive",
            "nature",
            "discipline",
            "connectrules",
            "paramset",
            "config",
            "(*",
        ];
        !self.at_end() && !known.contains(&self.text())
    }

    /// Skips to the next description.
    fn stray(&mut self) {
        self.expected("a module, nature, discipline or paramset");
        self.node(Kind::Error, |p| {
            p.bump();
            while p.at_stray() {
                p.bump();
            }
        });
    }

    fn nature(&mut self) {
        self.node(Kind::Nature, |p| {
            let start = p.position;
            p.bump();
            p.expect_name("the name of the nature");
            if p.eat(":") {
                p.hierarchical_name();
            }
            p.eat(";");
            p.items(Self::nature_item);
            p.close_block("endnature", start);
        });
    }

    fn nature_item(&mut self) {
        self.node(Kind::NatureItem, |p| {
            // Some of the names are reserved words.
            if matches!(p.text(), "abstol" | "access" | "ddt_nature" | "idt_nature" | "units") {
                p.bump();
            } else if !p.expect_name("the name of an attribute") {
                p.skip_statement();
                return;
            }
            if p.expect("=") {
                p.expression();
            }
            p.end_statement();
        });
    }

    fn discipline(&mut self) {
        self.node(Kind::Discipline, |p| {
            let start = p.position;
            p.bump();
            p.expect_name("the name of the discipline");
            p.eat(";");
            p.items(|p| {
                p.node(Kind::DisciplineItem, |p| match p.text() {
                    "potential" | "flow" => {
                        p.bump();
                        if p.eat(".") {
                            p.nature_item();
                        } else {
                            p.expect_name("the name of a nature");
                            p.end_statement();
                        }
                    }
                    "domain" => {
                        p.bump();
                        if !p.eat("discrete") && !p.eat("continuous") {
                            p.expected("`continuous` or `discrete`");
                        }
                        p.end_statement();
                    }
                    _ => p.skip_unexpected("`potential`, `flow` or `domain`"),
                });
            });
            p.close_block("enddiscipline", start);
        });
    }

    fn connect_rules(&mut self) {
        self.node(Kind::ConnectRules, |p| {
            let start = p.position;
            p.bump();
            p.expect_name("the name of the rules");
            p.end_statement();
            p.items(|p| {
                if p.at("connect") {
                    p.node(Kind::ConnectItem, Self::connect_item);
                } else {
                    p.skip_unexpected("`connect`");
                }
            });
            p.close_block("endconnectrules", start);
        });
    }

    fn connect_item(&mut self) {
        self.bump();
        self.expect_name("the name of a module or discipline");
        if !self.eat("merged") {
            self.eat("split");
        }
        if self.at("#") {
            self.parameter_values();
        }
        if !self.at(";") {
            self.eat(",");
            self.list(|p| {
                if !p.eat("input") && !p.eat("output") {
                    p.eat("inout");
                }
                p.expect_name("the name of a discipline");
            });
            if self.eat("resolveto") && !self.eat("exclude") {
                self.expect_name("the name of a discipline or `exclude`");
            }
        }
        self.end_statement();
    }

    fn paramset(&mut self) {
        self.node(Kind::Paramset, |p| {
            let start = p.position;
            p.bump();
            p.expect_name("the name of the paramset");
            p.expect_name("the name of a module or paramset");
            p.end_statement();
            p.items(|p| {
                p.attributes();
                match p.text() {
                    "aliasparam" => p.alias(),
                    "." => p.paramset_assignment(),
                    _ => p.block_item(),
                }
            });
            p.close_block("endparamset", start);
        });
    }

    fn paramset_assignment(&mut self) {
        self.node(Kind::ParamsetAssignment, |p| {
            p.bump();
            if p.kind() == Some(TokenKind::SystemName) {
                p.bump();
            } else {
                p.expect_name("the name of a parameter");
            }
            if p.expect("=") {
                p.expression();
            }
            p.end_statement();
        });
    }

    fn config(&mut self) {
        self.node(Kind::Config, |p| {
            let start = p.position;
            p.bump();
            p.expect_name("the name of the configuration");
            p.end_statement();
            p.items(|p| {
                let known = matches!(p.text(), "design" | "default" | "instance" | "cell");
                if !known {
                    p.skip_unexpected("`design`, `default`, `instance` or `cell`");
                    return;
                }
                p.node(Kind::ConfigRule, |p| {
                    p.bump();
                    while !p.at_end() && !p.at_boundary() && !p.at(";") {
                        match p.text() {
                            "liblist" | "use" => p.bump(),
                            ":" if p.text_at(1) == "config" => {
                                p.bump();
                                p.bump();
                            }
                            _ if p.at_name() => p.hierarchical_name(),
                            _ => break,
                        }
                    }
                    p.end_statement();
                });
            });
            p.close_block("endconfig", start);
        });
    }
}
