//! Modules, their items, and functions.

use super::super::kind::Kind;
use super::Parser;
use crate::token::TokenKind;

const GATES: [&str; 26] = [
    "and", "nand", "or", "nor", "xor", "xnor", "buf", "not", "bufif0", "bufif1", "notif0",
    "notif1", "cmos", "rcmos", "nmos", "pmos", "rnmos", "rpmos", "tran", "rtran", "tranif0",
    "tranif1", "rtranif0", "rtranif1", "pulldown", "pullup",
];

impl Parser<'_> {
    /// `module` up to `endmodule`.
    pub(super) fn module(&mut self) {
        self.node(Kind::Module, |p| {
            let start = p.position;
            p.bump();
            p.expect_name("the name of the module");
            if p.at("#") {
                p.module_parameters();
            }
            if p.at("(") {
                p.ports();
            }
            p.end_statement();
            p.items(Self::module_item);
            p.close_block("endmodule", start);
        });
    }

    fn module_parameters(&mut self) {
        self.node(Kind::ModuleParameters, |p| {
            p.bump();
            if !p.expect("(") {
                return;
            }
            p.list(|p| {
                p.attributes();
                if matches!(p.text(), "parameter" | "localparam") {
                    p.parameter(true);
                } else {
                    p.expected("`parameter`");
                }
            });
            p.expect(")");
        });
    }

    fn ports(&mut self) {
        self.node(Kind::Ports, |p| {
            p.bump();
            if p.eat(")") {
                return;
            }
            p.list(|p| {
                let start = p.position;
                p.attributes();
                if matches!(p.text(), "input" | "output" | "inout") {
                    p.port_declaration();
                    return;
                }
                if p.position > start {
                    p.expected("`input`, `output` or `inout`");
                }
                p.node(Kind::Port, |p| match p.text() {
                    "," | ")" => {}
                    "." => {
                        p.bump();
                        p.expect_name("the name of a port");
                        if p.expect("(") {
                            if !p.at(")") {
                                p.port_expression();
                            }
                            p.expect(")");
                        }
                    }
                    _ => p.port_expression(),
                });
            });
            if !p.eat(")") {
                p.expected("`,` or `)`");
            }
        });
    }

    fn port_expression(&mut self) {
        if self.at("{") {
            self.primary();
        } else {
            self.hierarchical_name();
        }
    }

    /// One item of a module or a generate block.
    pub(super) fn module_item(&mut self) {
        self.attributes();
        let start = self.position;
        if self.common_declaration() {
            return;
        }
        let word = if self.kind() == Some(TokenKind::Keyword) { self.text() } else { "" };
        match word {
            "input" | "output" | "inout" => {
                self.port_declaration();
                self.end_statement();
            }
            "aliasparam" => self.alias(),
            "defparam" => self.defparam(),
            "specparam" => self.specparam(),
            "branch" => self.branches(),
            "analog" => self.analog(),
            "initial" | "always" => {
                let kind = if word == "initial" { Kind::Initial } else { Kind::Always };
                self.node(kind, |p| {
                    p.bump();
                    p.statement();
                });
            }
            "assign" => self.node(Kind::ContinuousAssign, |p| {
                p.bump();
                p.strength_and_delay();
                p.list(|p| {
                    p.primary();
                    if p.expect("=") {
                        p.expression();
                    }
                });
                p.end_statement();
            }),
            "function" => self.function(Kind::Function, "endfunction"),
            "task" => self.function(Kind::Task, "endtask"),
            "specify" => self.specify(),
            "generate" => self.node(Kind::Generate, |p| {
                p.bump();
                p.items(Self::module_item);
                p.close_block("endgenerate", start);
            }),
            "begin" | "if" | "case" | "for" => self.generate_item(),
            _ if GATES.contains(&word) => self.gate(),
            _ if self.at_net_type() => self.nets(),
            _ if self.at_name() => self.instances_or_nets(),
            _ => self.skip_unexpected("an item of a module"),
        }
    }

    fn generate_item(&mut self) {
        self.nested(|p| match p.text() {
            "begin" => p.block(Kind::Block, "end", Self::module_item),
            "if" => p.if_chain(Self::generated),
            "case" => p.case(Self::generated),
            _ => p.for_loop(Self::generated),
        });
    }

    /// What a generate construct contains: an item or `;`.
    fn generated(&mut self) {
        if self.at(";") {
            self.node(Kind::Empty, Self::bump);
        } else if self.at_boundary() || self.at_end() {
            self.expected("an item of a module");
        } else {
            // Attributes belong to the item; both stand in one node.
            self.module_item();
        }
    }

    /// Two names after each other declare nets, unless a list of connections
    /// or parameters follows.
    fn instances_or_nets(&mut self) {
        let instance = match self.text_at(1) {
            "#" | "(" => true,
            _ if self.is_name_at(1) => {
                let mut distance = 2;
                loop {
                    let after = self.after_group(distance);
                    if self.text_at(distance) != "[" || after == distance {
                        break;
                    }
                    distance = after;
                }
                self.text_at(distance) == "("
            }
            _ => false,
        };
        let nets = matches!(self.text_at(1), "[" | "signed") || self.is_name_at(1);
        if instance {
            self.instances();
        } else if nets {
            self.nets();
        } else {
            self.bump_unknown_item();
        }
    }

    fn bump_unknown_item(&mut self) {
        self.node(Kind::Error, Self::bump);
        self.expected("a name or `(` after the name of a module or discipline");
        self.skip_statement();
    }

    fn instances(&mut self) {
        self.node(Kind::Instantiation, |p| {
            p.bump();
            if p.at("#") {
                p.parameter_values();
            }
            p.strength_and_delay();
            p.list(Self::instance);
            p.end_statement();
        });
    }

    /// `#(...)` after the name of a module. Without parentheses it is the
    /// delay of a digital primitive.
    pub(super) fn parameter_values(&mut self) {
        if self.text_at(1) != "(" {
            self.delay();
            return;
        }
        self.node(Kind::ParameterValues, |p| {
            p.bump();
            p.connections();
        });
    }

    fn instance(&mut self) {
        self.node(Kind::Instance, |p| {
            if p.at_name() {
                p.bump();
                while p.at("[") {
                    p.dimension();
                }
            }
            if p.at("(") {
                p.connections();
            } else {
                p.expected("`(`");
            }
        });
    }

    fn connections(&mut self) {
        self.bump();
        if self.eat(")") {
            return;
        }
        self.list(|p| {
            p.attributes();
            p.node(Kind::Connection, |p| match p.text() {
                "," | ")" => {}
                "." => {
                    p.bump();
                    if p.kind() == Some(TokenKind::SystemName) {
                        p.bump();
                    } else {
                        p.expect_name("the name of a port or parameter");
                    }
                    if p.expect("(") {
                        if !p.at(")") {
                            p.min_typ_max();
                        }
                        p.expect(")");
                    }
                }
                _ => p.expression(),
            });
        });
        if !self.eat(")") {
            self.expected("`,` or `)`");
        }
    }

    fn gate(&mut self) {
        self.node(Kind::GateInstantiation, |p| {
            p.bump();
            p.strength_and_delay();
            p.list(Self::instance);
            p.end_statement();
        });
    }

    pub(super) fn alias(&mut self) {
        self.node(Kind::AliasParameter, |p| {
            p.bump();
            p.expect_name("the other name of a parameter");
            if p.expect("=") {
                if p.kind() == Some(TokenKind::SystemName) {
                    p.bump();
                } else {
                    p.expect_name("the name of a parameter");
                }
            }
            p.end_statement();
        });
    }

    fn defparam(&mut self) {
        self.node(Kind::Defparam, |p| {
            p.bump();
            p.list(|p| {
                p.node(Kind::DefparamAssignment, |p| {
                    p.hierarchical_name();
                    if p.expect("=") {
                        p.min_typ_max();
                    }
                });
            });
            p.end_statement();
        });
    }

    fn analog(&mut self) {
        if self.text_at(1) == "function" {
            self.function(Kind::AnalogFunction, "endfunction");
            return;
        }
        self.node(Kind::Analog, |p| {
            p.bump();
            p.eat("initial");
            p.statement();
        });
    }

    /// Functions and tasks have the same form.
    fn function(&mut self, kind: Kind, end: &str) {
        self.node(kind, |p| {
            let start = p.position;
            if kind == Kind::AnalogFunction {
                p.bump();
            }
            p.bump();
            p.eat("automatic");
            p.eat("signed");
            if p.at("[") {
                p.dimension();
            } else if p.at_variable_type() {
                p.bump();
            }
            p.expect_name("the name of the function");
            if p.at("(") {
                p.ports();
            }
            p.end_statement();
            p.items(|p| {
                p.attributes();
                if matches!(p.text(), "input" | "output" | "inout") {
                    p.port_declaration();
                    p.end_statement();
                } else {
                    p.block_item();
                }
            });
            p.close_block(end, start);
        });
    }
}
