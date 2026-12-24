//! Expressions, names and calls.

use super::super::kind::Kind;
use super::Parser;
use crate::token::TokenKind;

/// Reserved words that are functions.
const FUNCTIONS: [&str; 57] = [
    "above",
    "abs",
    "absdelay",
    "absdelta",
    "ac_stim",
    "acos",
    "acosh",
    "analysis",
    "asin",
    "asinh",
    "atan",
    "atan2",
    "atanh",
    "ceil",
    "cos",
    "cosh",
    "cross",
    "ddt",
    "ddx",
    "exp",
    "expm1",
    "flicker_noise",
    "floor",
    "flow",
    "hypot",
    "idt",
    "idtmod",
    "laplace_nd",
    "laplace_np",
    "laplace_zd",
    "laplace_zp",
    "last_crossing",
    "limexp",
    "ln",
    "ln1p",
    "log",
    "max",
    "min",
    "noise_table",
    "noise_table_log",
    "potential",
    "pow",
    "sin",
    "sinh",
    "slew",
    "sqrt",
    "tan",
    "tanh",
    "timer",
    "transition",
    "white_noise",
    "zi_nd",
    "zi_np",
    "zi_zd",
    "zi_zp",
    "driver_update",
    "abstol",
];

/// Reserved words that can stand after a point.
const MEMBERS: [&str; 8] =
    ["potential", "flow", "abstol", "access", "units", "ddt_nature", "idt_nature", "branch"];

/// The rank of an operator between two operands; a higher one binds closer.
fn rank(text: &str) -> usize {
    match text {
        "||" => 1,
        "&&" => 2,
        "|" => 3,
        "^" | "^~" | "~^" => 4,
        "&" => 5,
        "==" | "!=" | "===" | "!==" => 6,
        "<" | "<=" | ">" | ">=" => 7,
        "<<" | ">>" | "<<<" | ">>>" => 8,
        "+" | "-" => 9,
        "*" | "/" | "%" => 10,
        "**" => 11,
        _ => 0,
    }
}

fn is_sign(text: &str) -> bool {
    matches!(text, "+" | "-" | "!" | "~" | "&" | "~&" | "|" | "~|" | "^" | "~^" | "^~")
}

impl Parser<'_> {
    /// An expression, with `?` and `:` as its weakest operators.
    pub(super) fn expression(&mut self) {
        let start = self.tree.checkpoint();
        self.binary(1);
        if !self.at("?") {
            return;
        }
        self.node_at(start, Kind::Conditional, |p| {
            while p.eat("?") {
                p.attributes();
                p.nested(Self::expression);
                if !p.expect(":") {
                    return;
                }
                p.attributes();
                p.binary(1);
            }
        });
    }

    /// An expression, or three of them separated by colons.
    pub(super) fn min_typ_max(&mut self) {
        let start = self.tree.checkpoint();
        self.expression();
        if self.at(":") {
            self.node_at(start, Kind::MinTypMax, |p| {
                p.bump();
                p.expression();
                if p.expect(":") {
                    p.expression();
                }
            });
        }
    }

    /// Operands with operators of at least a rank between them.
    fn binary(&mut self, least: usize) {
        let start = self.tree.checkpoint();
        self.unary();
        loop {
            let level = rank(self.text());
            if level < least || self.kind() != Some(TokenKind::Symbol) {
                return;
            }
            self.node_at(start, Kind::Binary, |p| {
                while rank(p.text()) == level {
                    p.bump();
                    p.attributes();
                    p.binary(level + 1);
                }
            });
        }
    }

    fn unary(&mut self) {
        if self.kind() == Some(TokenKind::Symbol) && is_sign(self.text()) {
            self.node(Kind::Unary, |p| {
                while is_sign(p.text()) {
                    p.bump();
                }
                p.attributes();
                p.primary();
            });
        } else {
            self.primary();
        }
    }

    pub(super) fn primary(&mut self) {
        let Some(token) = self.peek(0) else {
            self.expected("an expression");
            return;
        };
        match (token.kind, token.text) {
            (TokenKind::Integer | TokenKind::Real | TokenKind::Base, _) => self.number(),
            (TokenKind::String, _) => self.node(Kind::Text, Self::bump),
            (TokenKind::Identifier | TokenKind::EscapedIdentifier | TokenKind::Unknown, _) => {
                self.name_or_call();
            }
            (TokenKind::SystemName, "$root") => self.name_or_call(),
            (TokenKind::SystemName, _) => self.node(Kind::Call, |p| {
                p.bump();
                if p.at("(") {
                    p.arguments();
                }
            }),
            (TokenKind::Keyword, "inf") => self.node(Kind::Infinity, Self::bump),
            (TokenKind::Keyword, word) if FUNCTIONS.contains(&word) && self.text_at(1) == "(" => {
                self.node(Kind::Call, |p| {
                    p.bump();
                    p.arguments();
                });
            }
            // In a paramset: a variable of the module.
            (TokenKind::Symbol, ".") => self.node(Kind::Name, |p| {
                p.bump();
                p.expect_name("the name of a variable");
            }),
            (TokenKind::Symbol, "(") => self.node(Kind::Paren, |p| {
                p.bump();
                p.nested(Self::min_typ_max);
                p.expect(")");
            }),
            (TokenKind::Symbol, "{") => {
                self.braces(Kind::Concat, Kind::Replicate);
            }
            (TokenKind::Symbol, "'{") => {
                self.braces(Kind::Pattern, Kind::PatternReplicate);
            }
            _ => self.expected("an expression"),
        }
    }

    fn number(&mut self) {
        self.node(Kind::Number, |p| {
            if p.kind() != Some(TokenKind::Base) {
                p.bump();
            }
            if p.kind() == Some(TokenKind::Base) {
                p.bump();
                // Digits from a macro may look like something else.
                let digits = matches!(
                    p.kind(),
                    Some(TokenKind::Digits | TokenKind::Integer | TokenKind::Identifier)
                );
                if digits {
                    p.bump();
                } else {
                    p.expected("the digits of the number");
                }
            }
        });
    }

    /// Values in braces, or a count and such values.
    fn braces(&mut self, plain: Kind, repeated: Kind) {
        let start = self.tree.checkpoint();
        self.bump();
        let mut kind = plain;
        self.nested(|p| {
            if p.at("}") {
                p.expected("a value");
                return;
            }
            // A list of initial potentials can have gaps.
            let element = |p: &mut Self| {
                if plain == Kind::Pattern && matches!(p.text(), "," | "}") {
                    p.node(Kind::Empty, |_| {});
                } else {
                    p.expression();
                }
            };
            element(p);
            if p.at("{") {
                kind = repeated;
                p.bump();
                p.list(Self::expression);
                p.expect("}");
            } else if p.eat(",") {
                p.list(element);
            }
        });
        self.expect("}");
        self.node_at(start, kind, |_| {});
    }

    fn name_or_call(&mut self) {
        let start = self.tree.checkpoint();
        self.hierarchical_name();
        // Attributes may stand between the name and the arguments.
        let attributes = self.at("(*") && {
            let mut distance = 0;
            while !matches!(self.text_at(distance), "*)" | ";") && self.peek(distance).is_some() {
                distance += 1;
            }
            self.text_at(distance + 1) == "("
        };
        if self.at("(") || attributes {
            self.node_at(start, Kind::Call, |p| {
                p.attributes();
                p.arguments();
            });
        }
    }

    /// A name with parts separated by points, each perhaps with indices.
    pub(super) fn hierarchical_name(&mut self) {
        self.node(Kind::Name, |p| {
            if p.at("$root") {
                p.bump();
            } else {
                p.expect_name("a name");
            }
            loop {
                if p.at("[") {
                    p.index();
                } else if p.eat(".") {
                    let member = MEMBERS.contains(&p.text())
                        || p.kind() == Some(TokenKind::SystemName) && !p.at("$root");
                    if member {
                        p.bump();
                    } else if !p.expect_name("a name after the point") {
                        return;
                    }
                } else {
                    return;
                }
            }
        });
    }

    fn index(&mut self) {
        self.node(Kind::Index, |p| {
            p.bump();
            p.nested(|p| {
                p.expression();
                if matches!(p.text(), ":" | "+:" | "-:") {
                    p.bump();
                    p.expression();
                }
            });
            p.expect("]");
        });
    }

    /// Arguments in parentheses. Some of them may be missing.
    pub(super) fn arguments(&mut self) {
        self.node(Kind::Arguments, |p| {
            p.bump();
            if p.eat(")") {
                return;
            }
            p.nested(|p| {
                p.list(|p| match p.text() {
                    "," | ")" => p.node(Kind::Empty, |_| {}),
                    "<" => p.port_access(),
                    _ => p.expression(),
                });
            });
            if !p.eat(")") {
                p.expected("`,` or `)`");
            }
        });
    }

    /// `<port>`
    pub(super) fn port_access(&mut self) {
        self.node(Kind::PortAccess, |p| {
            p.bump();
            p.hierarchical_name();
            p.expect(">");
        });
    }
}
