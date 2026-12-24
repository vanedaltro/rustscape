//! Declarations of parameters, variables, nets and branches.

use super::super::kind::Kind;
use super::Parser;
use crate::token::TokenKind;

/// Types of nets.
const NET_TYPES: [&str; 13] = [
    "wire", "tri", "supply0", "supply1", "tri0", "tri1", "triand", "trior", "trireg", "uwire",
    "wand", "wor", "wreal",
];

const STRENGTHS: [&str; 13] = [
    "supply0", "supply1", "strong0", "strong1", "pull0", "pull1", "weak0", "weak1", "highz0",
    "highz1", "small", "medium", "large",
];

/// Types of variables.
const VARIABLE_TYPES: [&str; 6] = ["integer", "real", "string", "time", "realtime", "reg"];

impl Parser<'_> {
    fn eat_any(&mut self, words: &[&str]) -> bool {
        let found = self.kind() == Some(TokenKind::Keyword) && words.contains(&self.text());
        if found {
            self.bump();
        }
        found
    }

    pub(super) fn at_net_type(&self) -> bool {
        self.kind() == Some(TokenKind::Keyword) && NET_TYPES.contains(&self.text())
            || self.at("ground")
    }

    pub(super) fn at_variable_type(&self) -> bool {
        self.kind() == Some(TokenKind::Keyword) && VARIABLE_TYPES.contains(&self.text())
    }

    /// Declarations that can stand in a module, a block or a function. Returns
    /// whether there was one.
    pub(super) fn common_declaration(&mut self) -> bool {
        match self.text() {
            "parameter" | "localparam" => {
                self.parameter(false);
                self.end_statement();
            }
            "event" | "genvar" => {
                let kind =
                    if self.at("event") { Kind::EventDeclaration } else { Kind::GenvarDeclaration };
                self.node(kind, |p| {
                    p.bump();
                    p.list(Self::declarator);
                    p.end_statement();
                });
            }
            _ if self.at_variable_type() => self.variables(),
            _ => return false,
        }
        true
    }

    /// `parameter` or `localparam` without the `;`. In the head of a module a
    /// comma can also be followed by the next declaration.
    pub(super) fn parameter(&mut self, head: bool) {
        self.node(Kind::Parameter, |p| {
            p.bump();
            p.eat("signed");
            p.eat_any(&VARIABLE_TYPES);
            if p.at("[") {
                p.dimension();
            }
            loop {
                p.declarator();
                let next = matches!(p.text_at(1), "parameter" | "localparam" | "(*");
                if !p.at(",") || head && next {
                    return;
                }
                p.bump();
            }
        });
    }

    fn variables(&mut self) {
        self.node(Kind::VariableDeclaration, |p| {
            p.bump();
            p.type_name();
            p.eat("signed");
            if p.at("[") {
                p.dimension();
            }
            p.list(Self::declarator);
            p.end_statement();
        });
    }

    /// Whether the next name is the discipline in a declaration, and not
    /// what is declared.
    fn at_type_name(&self) -> bool {
        if !self.at_name() {
            return false;
        }
        let after = self.after_group(1);
        // Other words may begin a new declaration after a missing `;`.
        let word = matches!(self.text_at(after), "signed" | "reg" | "vectored" | "scalared")
            || NET_TYPES.contains(&self.text_at(after));
        self.is_name_at(after) || word || self.text_at(1) == "#"
    }

    fn is_direction(&self, distance: usize) -> bool {
        matches!(self.text_at(distance), "input" | "output" | "inout")
    }

    fn type_name(&mut self) {
        if self.at_type_name() {
            self.node(Kind::TypeName, Self::bump);
        }
    }

    fn strength(&mut self) {
        if self.at("(") && STRENGTHS.contains(&self.text_at(1)) {
            self.node(Kind::Strength, |p| {
                p.bump();
                p.list(|p| {
                    if !p.eat_any(&STRENGTHS) {
                        p.expected("a strength");
                    }
                });
                p.expect(")");
            });
        }
    }

    /// `#delay` or `#(rise, fall, off)`
    pub(super) fn delay(&mut self) {
        if !self.at("#") {
            return;
        }
        self.node(Kind::Delay, |p| {
            p.bump();
            if p.eat("(") {
                p.list(Self::min_typ_max);
                p.expect(")");
            } else {
                p.primary();
            }
        });
    }

    pub(super) fn strength_and_delay(&mut self) {
        self.strength();
        self.delay();
    }

    /// Nets, by a type of net, a discipline or `ground`.
    pub(super) fn nets(&mut self) {
        self.node(Kind::NetDeclaration, |p| {
            if p.at_net_type() {
                p.bump();
                p.type_name();
            } else {
                p.node(Kind::TypeName, Self::bump);
            }
            p.strength();
            p.eat_any(&["vectored", "scalared"]);
            p.eat("signed");
            if p.at("[") {
                p.dimension();
            }
            p.delay();
            p.list(Self::declarator);
            p.end_statement();
        });
    }

    /// `input`, `output` or `inout` without the `;`. In a head a comma can
    /// also be followed by the next declaration.
    pub(super) fn port_declaration(&mut self) {
        self.node(Kind::PortDeclaration, |p| {
            p.bump();
            p.type_name();
            if !p.eat_any(&NET_TYPES) {
                p.eat_any(&VARIABLE_TYPES);
            }
            p.eat("signed");
            if p.at("[") {
                p.dimension();
            }
            loop {
                p.declarator();
                if !p.at(",") || p.is_direction(1) || p.text_at(1) == "(*" {
                    return;
                }
                p.bump();
            }
        });
    }

    /// `branch (a, b) name;`
    pub(super) fn branches(&mut self) {
        self.node(Kind::BranchDeclaration, |p| {
            p.bump();
            if !p.expect("(") {
                p.skip_statement();
                return;
            }
            p.node(Kind::Terminals, |p| {
                if p.at("<") {
                    p.port_access();
                } else {
                    p.hierarchical_name();
                    if p.eat(",") {
                        p.hierarchical_name();
                    }
                }
            });
            if p.expect(")") {
                p.list(Self::declarator);
            }
            p.end_statement();
        });
    }

    /// `[first:last]`
    pub(super) fn dimension(&mut self) {
        self.node(Kind::Dimension, |p| {
            p.bump();
            p.nested(|p| {
                p.expression();
                if p.expect(":") {
                    p.expression();
                }
            });
            p.expect("]");
        });
    }

    /// A declared name with its dimensions, value and ranges.
    pub(super) fn declarator(&mut self) {
        self.node(Kind::Declarator, |p| {
            if !p.expect_name("a name") {
                return;
            }
            // A net of another module can be given a discipline.
            while p.eat(".") {
                p.expect_name("a name after the point");
            }
            while p.at("[") {
                p.dimension();
            }
            if p.eat("=") {
                p.min_typ_max();
            }
            while matches!(p.text(), "from" | "exclude") {
                p.value_range();
            }
        });
    }

    fn value_range(&mut self) {
        self.node(Kind::ValueRange, |p| {
            let range = matches!(p.text_at(1), "[" | "(") && p.has_colon();
            p.bump();
            if !range {
                p.expression();
                return;
            }
            p.bump();
            p.nested(|p| {
                p.expression();
                if p.expect(":") {
                    p.expression();
                }
            });
            if !p.eat(")") && !p.eat("]") {
                p.expected("`)` or `]`");
            }
        });
    }

    /// Whether a colon separates two values in the bracket after this word.
    fn has_colon(&self) -> bool {
        let (mut depth, mut questions) = (0_usize, 0_usize);
        for distance in 1.. {
            match self.text_at(distance) {
                "(" | "[" | "{" | "'{" => depth += 1,
                ")" | "]" | "}" if depth <= 1 => return self.text_at(1) == "[",
                ")" | "]" | "}" => depth -= 1,
                "?" if depth == 1 => questions += 1,
                ":" if depth == 1 && questions == 0 => return true,
                ":" if depth == 1 => questions -= 1,
                ";" => return false,
                _ if self.peek(distance).is_none() => return false,
                _ => {}
            }
        }
        false
    }
}
