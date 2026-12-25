//! The compiler directives.

use rustscape_ir::Diagnostic;

use super::keywords::EDITIONS;
use super::{Condition, ImplicitNets, Preprocessor, Settings};
use crate::literal::{number, string};
use crate::token::{Token, TokenKind};

/// The names of all directives apart from `__FILE__` and `__LINE__`.
const DIRECTIVES: [&str; 22] = [
    "begin_keywords",
    "celldefine",
    "default_discipline",
    "default_nettype",
    "default_transition",
    "define",
    "else",
    "elsif",
    "end_keywords",
    "endcelldefine",
    "endif",
    "ifdef",
    "ifndef",
    "include",
    "line",
    "nounconnected_drive",
    "pragma",
    "resetall",
    "timescale",
    "unconnected_drive",
    "undef",
    "__FILE__",
];

/// The types of nets, from which `default_nettype` chooses.
const DIGITAL_NETS: [&str; 9] =
    ["tri0", "tri1", "wand", "triand", "wor", "trior", "trireg", "uwire", "wreal"];

impl Preprocessor<'_> {
    pub(super) fn is_directive(name: &str) -> bool {
        DIRECTIVES.contains(&name) || name == "__LINE__"
    }

    /// Handles a name after a grave accent.
    pub(super) fn accent(&mut self, token: Token) {
        let name = self.text(token)[1..].to_owned();
        match name.as_str() {
            "ifdef" | "ifndef" => self.open_condition(token, name == "ifdef"),
            "elsif" | "else" | "endif" => self.next_condition(token, &name),
            _ if !self.active() => self.emit_as(token, TokenKind::Skipped),
            "__FILE__" | "__LINE__" => self.replace(token),
            _ if Self::is_directive(&name) => {
                self.emit_as(token, TokenKind::Directive);
                self.directive(token, &name);
            }
            _ => self.replace(token),
        }
    }

    fn directive(&mut self, token: Token, name: &str) {
        let outside = matches!(
            name,
            "begin_keywords"
                | "end_keywords"
                | "resetall"
                | "timescale"
                | "default_nettype"
                | "default_transition"
        );
        if outside && self.element {
            let message =
                format!("`{name}` cannot stand within a module or another design element");
            self.error("misplaced", token, message);
            self.expanded_line(token);
            return;
        }
        match name {
            "define" => self.define(token),
            "undef" => self.undefine(token),
            "include" => {
                if let Some(name) = self.include_name(token) {
                    self.include(&name, token);
                }
            }
            "begin_keywords" => self.begin_keywords(token),
            "end_keywords" => {
                if self.editions.pop().is_none() {
                    self.error("unexpected", token, "there is no `begin_keywords` before");
                }
            }
            "line" => self.renumber(token),
            "timescale" => self.timescale(token),
            "default_nettype" => self.default_nettype(token),
            "default_transition" => self.default_transition(token),
            "default_discipline" => {
                let line = self.expanded_line(token);
                self.current.discipline = line.first().map(|name| self.text(*name).into());
                self.settle();
            }
            // Has no effect here.
            "pragma" => {
                self.expanded_line(token);
            }
            "unconnected_drive" => {
                let line = self.expanded_line(token);
                let Some(first) = line.first() else { return };
                match self.text(*first) {
                    word @ ("pull0" | "pull1") => {
                        self.current.unconnected = Some(word == "pull1");
                        self.settle();
                    }
                    _ => self.error("unexpected", *first, "expected `pull0` or `pull1`"),
                }
            }
            "nounconnected_drive" => {
                self.current.unconnected = None;
                self.settle();
            }
            "celldefine" | "endcelldefine" => {
                self.current.cell = name == "celldefine";
                self.settle();
            }
            "resetall" => {
                self.current = Settings::default();
                self.settle();
            }
            _ => {}
        }
    }

    /// The next token on the line of a directive. The end of the line stays.
    pub(super) fn line_token(&mut self) -> Option<Token> {
        let token = self.next_in_file()?;
        if token.kind == TokenKind::LineEnd {
            self.returned = Some(token);
            return None;
        }
        self.emit_as(token, TokenKind::Directive);
        Some(token)
    }

    /// The next token on the line that is not white space, or an error.
    pub(super) fn word(&mut self, directive: Token, wanted: &str) -> Option<Token> {
        while let Some(token) = self.line_token() {
            if !matches!(token.kind, TokenKind::Space | TokenKind::Comment) {
                return Some(token);
            }
        }
        let message = format!("expected {wanted} before the end of the line");
        self.error("unexpected", directive, message);
        None
    }

    /// The rest of the line with macros replaced, without white space.
    pub(super) fn expanded_line(&mut self, directive: Token) -> Vec<Token> {
        let mut tokens = Vec::new();
        while let Some(token) = self.line_token() {
            if !self.count(0) {
                break;
            }
            match token.kind {
                TokenKind::Space | TokenKind::Comment => {}
                TokenKind::Accent => {
                    // `replace` puts it there again.
                    if !token.replaced {
                        self.out.tokens.pop();
                    }
                    let before = self.out.tokens.len();
                    self.replace(token);
                    // `__LINE__` and `__FILE__` go directly to the result.
                    for index in before..self.out.tokens.len() {
                        let made = self.out.tokens[index];
                        if !made.kind.is_trivia() {
                            tokens.push(made);
                            self.out.tokens[index].kind = TokenKind::Directive;
                        }
                    }
                }
                _ => tokens.push(token),
            }
        }
        if tokens.is_empty()
            && !matches!(&self.text(directive)[1..], "default_discipline" | "pragma")
        {
            self.error("unexpected", directive, "expected more before the end of the line");
        }
        tokens
    }

    fn undefine(&mut self, directive: Token) {
        let Some(token) = self.word(directive, "the name of a macro") else { return };
        let name = self.text(token).trim_start_matches('\\').to_owned();
        if self.macros.get(&*name).is_some_and(|found| found.fixed) {
            let message = format!("the predefined macro `{name}` stays defined");
            self.report(Diagnostic::warning("reserved-name", message), token, "");
        } else {
            self.macros.remove(&*name);
        }
    }

    fn open_condition(&mut self, token: Token, wanted: bool) {
        self.emit_as(token, TokenKind::Directive);
        let outer = self.active();
        let name = self.word(token, "the name of a macro");
        let defined = name.is_some_and(|name| self.is_defined_token(name));
        let active = outer && name.is_some() && defined == wanted;
        self.conditions.push(Condition { at: token, active, done: active, outer, otherwise: None });
    }

    fn is_defined_token(&self, name: Token) -> bool {
        self.is_defined(self.text(name).trim_start_matches('\\'))
    }

    fn next_condition(&mut self, token: Token, name: &str) {
        self.emit_as(token, TokenKind::Directive);
        let own = self.frames.iter().rev().find_map(|frame| frame.file.as_ref());
        if self.conditions.len() <= own.map_or(0, |file| file.conditions) {
            let message = format!("there is no `ifdef` before this `{name}` in the file");
            self.error("unexpected", token, message);
            return;
        }
        let word = if name == "elsif" { self.word(token, "the name of a macro") } else { None };
        let defined = word.is_some_and(|word| self.is_defined_token(word));
        if name == "endif" {
            self.conditions.pop();
            return;
        }
        let Some(condition) = self.conditions.last_mut() else { return };
        let late = condition.otherwise.is_some();
        condition.active = condition.outer && !condition.done && (name == "else" || defined);
        condition.done |= condition.active;
        if name == "else" {
            condition.otherwise = Some(token);
        }
        if late {
            self.error("unexpected", token, format!("`{name}` stands after `else`"));
        }
    }

    fn begin_keywords(&mut self, token: Token) {
        let line = self.expanded_line(token);
        let Some(first) = line.first() else { return };
        let text = string(self.text(*first));
        // An unknown edition also needs its `end_keywords`.
        let found = EDITIONS.iter().find(|(name, _)| *name == text);
        let edition = found.map_or(super::Edition::Ams2023, |(_, edition)| *edition);
        self.editions.push((token, edition));
        if found.is_none() {
            let names: Vec<_> = EDITIONS.iter().map(|(name, _)| format!("\"{name}\"")).collect();
            let error = Diagnostic::error("unknown-edition", "there is no such edition")
                .help(format!("the editions are {}", names.join(", ")));
            self.report(error, *first, "");
        }
    }

    fn renumber(&mut self, token: Token) {
        let line = self.expanded_line(token);
        let number = line.first().and_then(|first| self.text(*first).parse::<u32>().ok());
        let name = line.get(1).filter(|name| name.kind == TokenKind::String);
        match (number, name) {
            (Some(number), Some(name)) if line.len() <= 3 => {
                let name = string(self.text(*name));
                self.out.sources.renumber(token.span, Some(name.into()), number);
            }
            _ if line.is_empty() => {}
            _ => self.error("unexpected", token, "expected a line number and the name of a file"),
        }
    }

    fn timescale(&mut self, token: Token) {
        let line = self.expanded_line(token);
        if line.is_empty() {
            return;
        }
        let text: String = line.iter().map(|token| self.text(*token)).collect();
        let time = |text: &str| {
            let units = [
                ("fs", 1e-15),
                ("ps", 1e-12),
                ("ns", 1e-9),
                ("us", 1e-6),
                ("ms", 1e-3),
                ("s", 1.0),
            ];
            let (digits, unit) = text.split_at(text.find(|c: char| !c.is_ascii_digit())?);
            let (_, scale) = units.iter().find(|(name, _)| *name == unit)?;
            let count = match digits {
                "1" => 1.0,
                "10" => 10.0,
                "100" => 100.0,
                _ => return None,
            };
            Some(count * scale)
        };
        match text.split_once('/').and_then(|(unit, step)| Some((time(unit)?, time(step)?))) {
            Some((unit, step)) if step <= unit => {
                self.current.timescale = Some((unit, step));
                self.settle();
            }
            Some(_) => self.error("invalid-value", token, "the precision is coarser than the unit"),
            None => {
                let error = Diagnostic::error("invalid-value", "expected a unit and a precision")
                    .help(
                        "write both as 1, 10 or 100 and s, ms, us, ns, ps or fs, such as 1ns/10ps",
                    );
                self.report(error, token, "");
            }
        }
    }

    fn default_nettype(&mut self, token: Token) {
        let line = self.expanded_line(token);
        let Some(first) = line.first() else { return };
        self.current.implicit_nets = match self.text(*first) {
            "wire" | "tri" => ImplicitNets::Wire,
            "none" => ImplicitNets::Forbidden,
            text => {
                if let Some(kind) = DIGITAL_NETS.iter().find(|kind| **kind == text) {
                    self.current.implicit_nets = ImplicitNets::Digital(kind);
                    self.settle();
                    return;
                }
                let message = format!("`{text}` is no type of nets");
                self.error("unexpected", *first, message);
                return;
            }
        };
        self.settle();
    }

    fn default_transition(&mut self, token: Token) {
        let line = self.expanded_line(token);
        if line.is_empty() {
            return;
        }
        match self.calculate(&line) {
            Some(time) if time >= 0.0 && time.is_finite() => {
                self.current.transition = Some(time);
                self.settle();
            }
            Some(_) => self.error("invalid-value", token, "a transition time cannot be negative"),
            None => {
                let error = Diagnostic::error("unexpected", "expected a time in seconds")
                    .help("numbers, parentheses and the signs + - * / can be used");
                self.report(error, token, "");
            }
        }
    }

    /// Calculates an expression of numbers. No names are known at this place,
    /// so this is all that a constant expression can contain.
    fn calculate(&self, tokens: &[Token]) -> Option<f64> {
        fn apply(values: &mut Vec<f64>, sign: &str) -> Option<()> {
            let right = values.pop()?;
            let value = match sign {
                "minus" => -right,
                "plus" => right,
                _ => {
                    let left = values.pop()?;
                    match sign {
                        "+" => left + right,
                        "-" => left - right,
                        "*" => left * right,
                        _ => left / right,
                    }
                }
            };
            values.push(value);
            Some(())
        }
        let rank = |sign: &str| match sign {
            "(" => 0,
            "+" | "-" => 1,
            "*" | "/" => 2,
            _ => 3,
        };
        let (mut values, mut signs) = (Vec::new(), Vec::<&str>::new());
        let mut value_before = false;
        for token in tokens {
            let text = self.text(*token);
            match (token.kind, text, value_before) {
                (TokenKind::Integer | TokenKind::Real, _, false) => {
                    values.push(number(text)?);
                    value_before = true;
                }
                (_, "(", false) => signs.push("("),
                (_, "-", false) => signs.push("minus"),
                (_, "+", false) => signs.push("plus"),
                (_, "+" | "-" | "*" | "/", true) => {
                    while signs.last().is_some_and(|last| rank(last) >= rank(text)) {
                        apply(&mut values, signs.pop()?)?;
                    }
                    signs.push(text);
                    value_before = false;
                }
                (_, ")", true) => loop {
                    match signs.pop()? {
                        "(" => break,
                        sign => apply(&mut values, sign)?,
                    }
                },
                _ => return None,
            }
        }
        while let Some(sign) = signs.pop() {
            if sign == "(" {
                return None;
            }
            apply(&mut values, sign)?;
        }
        if values.len() == 1 { values.pop() } else { None }
    }
}
