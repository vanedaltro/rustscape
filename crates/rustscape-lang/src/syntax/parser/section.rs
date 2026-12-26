//! Sections of components, domains, mode charts and modes.

use super::super::error::{ErrorCode, SyntaxError};
use super::super::kind::SyntaxKind;
use super::super::span::Span;
use super::{Closer, Container, Contents, Parser, words};

impl<'s> Parser<'s> {
    /// Parses one section of a component, a domain, a loop, a mode chart or a
    /// mode.
    pub(super) fn section(&mut self) {
        match self.peek() {
            SyntaxKind::IfKeyword => {
                self.check_control("if");
                self.conditional(SyntaxKind::IfSection, Self::section, Closer::Clause);
            }
            SyntaxKind::ForKeyword => {
                self.check_control("for");
                self.for_section();
            }
            SyntaxKind::FunctionKeyword => self.inner_function(),
            SyntaxKind::ForeignKeyword => self.foreign_statement(),
            SyntaxKind::Ident => self.named_section(),
            _ => {
                self.expected("a section such as `equations`, or `end`");
                self.skip_statement();
            }
        }
    }

    /// Checks that `if` or `for` may group sections here.
    fn check_control(&mut self, word: &str) {
        let place = match self.container {
            Container::File | Container::Component | Container::Mechanism => return,
            Container::Loop if word == "for" => return,
            Container::Loop => "a `for` section",
            Container::Domain => "a domain",
            Container::ModeChart => "a mode chart",
            Container::Mode => "a mode",
            Container::Fault => "a fault",
            Container::Function | Container::Class => "a function",
        };
        let message = format!("`{word}` cannot group sections in {place}");
        let help = match (self.container, word) {
            (Container::Loop, _) => "put the `for` section inside the conditional section",
            _ => "",
        };
        self.error(ErrorCode::Misplaced, message, help);
    }

    fn named_section(&mut self) {
        let word = self.nth_text(0);
        let allowed: &[&str] = match self.container {
            Container::File | Container::Component => &words::SECTIONS,
            Container::Mechanism => &words::MECHANISM_SECTIONS,
            Container::Domain => &words::DOMAIN_SECTIONS,
            Container::Loop => &words::LOOP_SECTIONS,
            Container::ModeChart => &words::CHART_SECTIONS,
            Container::Mode => &words::MODE_SECTIONS,
            Container::Fault => &words::FAULT_SECTIONS,
            Container::Function | Container::Class => &[],
        };
        if allowed.contains(&word) {
            self.section_body(word);
            return;
        }
        let known = words::SECTIONS.contains(&word)
            || words::CHART_SECTIONS.contains(&word)
            || words::MECHANISM_PARTS.contains(&word)
            || matches!(word, "entry" | "changes");
        if known && self.block_header_follows() {
            self.misplaced_section(word, allowed);
            self.section_body(word);
            return;
        }
        if matches!(self.nth(1), SyntaxKind::Assign | SyntaxKind::Colon | SyntaxKind::Dot) {
            let message = "this is outside of a section";
            let help = "put it into a section such as `parameters ... end`";
            self.error(ErrorCode::Misplaced, message, help);
            self.skip_statement();
            return;
        }
        let message = format!("`{word}` is not a section");
        if let Some(meant) = words::closest(word, allowed)
            && matches!(self.nth(1), SyntaxKind::Newline | SyntaxKind::LeftParen)
        {
            self.error(ErrorCode::UnknownSection, message, &format!("did you mean `{meant}`?"));
            self.section_body(meant);
            return;
        }
        self.error(ErrorCode::UnknownSection, message, &format!("use {}", list(allowed)));
        if self.block_header_follows() {
            self.skip_block();
        } else {
            self.skip_statement();
        }
    }

    fn misplaced_section(&mut self, word: &str, allowed: &[&str]) {
        let place = match self.container {
            Container::File | Container::Component => "directly in a component",
            Container::Mechanism => "in a mechanism",
            Container::Domain => "in a domain",
            Container::Loop => "in a `for` section",
            Container::ModeChart => "directly in a mode chart",
            Container::Mode => "in a mode",
            Container::Fault => "in a fault",
            Container::Function | Container::Class => "in a function",
        };
        let message = format!("`{word}` is not allowed {place}");
        let help =
            if self.container == Container::Component && words::MECHANISM_PARTS.contains(&word) {
                "start the definition with `mechanism` instead of `component`".to_owned()
            } else {
                format!("use {}", list(allowed))
            };
        self.error(ErrorCode::Misplaced, message, &help);
    }

    /// Parses the section that a word names. The word itself may be misspelt.
    fn section_body(&mut self, section: &str) {
        if section == "faults" {
            self.scape_only("`faults`");
        }
        let statements = Contents::Statements;
        let (kind, item, contents): (SyntaxKind, super::Item<'s>, Contents) = match section {
            "inputs" | "outputs" => (SyntaxKind::MemberSection, Self::signal, statements),
            "branches" => (SyntaxKind::BranchSection, Self::branch, statements),
            "connections" => (SyntaxKind::ConnectionSection, Self::connection, statements),
            "equations" => (SyntaxKind::EquationSection, self.equation_item(), statements),
            "faults" => (SyntaxKind::FaultSection, Self::fault, Contents::Modes),
            "changes" => (SyntaxKind::ChangeSection, Self::assignment, statements),
            "events" => (SyntaxKind::EventSection, Self::when, statements),
            "annotations" => (SyntaxKind::AnnotationSection, Self::annotation, statements),
            "modecharts" => (SyntaxKind::ModeChartSection, Self::mode_chart, statements),
            "modes" => (SyntaxKind::ModeSection, Self::mode, Contents::Modes),
            "entry" => (SyntaxKind::EntrySection, Self::update, statements),
            "transitions" => (SyntaxKind::TransitionSection, Self::transition, statements),
            "initial" => (SyntaxKind::InitialSection, Self::initial_mode, statements),
            _ => (SyntaxKind::MemberSection, Self::member, statements),
        };
        self.open(kind);
        let start = self.here();
        let name = self.nth_text(0);
        self.bump();
        if words::SECTIONS.contains(&section) {
            self.attributes();
        }
        self.body(item, Closer::End, contents);
        self.end_block(start, name);
        self.close();
    }

    fn for_section(&mut self) {
        self.open(SyntaxKind::ForSection);
        let start = self.here();
        self.bump();
        self.loop_header();
        let container = std::mem::replace(&mut self.container, Container::Loop);
        self.body(Self::section, Closer::End, Contents::Sections);
        self.container = container;
        self.end_block(start, "for");
        self.close();
    }

    /// A function inside a component can only be the obsolete `setup`.
    fn inner_function(&mut self) {
        if self.nth_text(1) != "setup" {
            let message = "a function cannot be inside of a component or domain";
            self.error(ErrorCode::Misplaced, message, "put it after the last `end` of the file");
        }
        self.function();
    }

    /// Reports `if` or `for` inside of a section that holds only declarations
    /// and skips its block. They group whole sections instead.
    fn misplaced_control(&mut self) -> bool {
        if !matches!(self.peek(), SyntaxKind::IfKeyword | SyntaxKind::ForKeyword) {
            return false;
        }
        let word = self.nth_text(0);
        let message = format!("`{word}` cannot be inside of this section");
        let in_chart = matches!(self.container, Container::ModeChart | Container::Mode);
        let help = if in_chart {
            String::new()
        } else {
            format!("put the whole section inside of the `{word}`")
        };
        self.error(ErrorCode::Misplaced, message, &help);
        self.skip_block();
        true
    }

    fn member(&mut self) {
        if self.misplaced_control() {
            return;
        }
        self.assign(SyntaxKind::Member, false);
    }

    /// Inputs and outputs may be declared without a value.
    fn signal(&mut self) {
        if self.misplaced_control() {
            return;
        }
        self.assign(SyntaxKind::Member, true);
    }

    /// Parses `variable : from -> to`.
    fn branch(&mut self) {
        if self.misplaced_control() {
            return;
        }
        self.open(SyntaxKind::Branch);
        self.postfix();
        if self.accept(SyntaxKind::Colon) {
            self.branch_end();
            if self.accept(SyntaxKind::Arrow) {
                self.branch_end();
            } else {
                self.expected("`->` and where the variable flows to");
            }
        } else {
            self.expected("`:` and a flow such as `p.i -> n.i`");
        }
        self.close();
    }

    fn branch_end(&mut self) {
        if self.at(SyntaxKind::Star) {
            self.open(SyntaxKind::Reference);
            self.bump();
            self.close();
        } else {
            self.postfix();
        }
    }

    fn connection(&mut self) {
        if self.misplaced_control() {
            return;
        }
        let start = self.here();
        let is_connect = self.at_word("connect") && self.nth(1) == SyntaxKind::LeftParen;
        if !is_connect {
            let message = format!("expected `connect(...)`, found {}", self.describe());
            self.report(SyntaxError::new(ErrorCode::Unexpected, start, message));
            self.skip_statement();
            return;
        }
        self.postfix();
    }

    fn when(&mut self) {
        if self.misplaced_control() {
            return;
        }
        if !self.at_word("when") {
            let message = format!("expected `when`, found {}", self.describe());
            self.error(ErrorCode::Unexpected, message, "`events` holds only `when` blocks");
            self.skip_statement();
            return;
        }
        self.open(SyntaxKind::When);
        let start = self.here();
        loop {
            self.open(SyntaxKind::Clause);
            self.bump();
            self.condition();
            self.body(Self::update, Closer::When, Contents::Statements);
            self.close();
            if !self.at_word("elsewhen") {
                break;
            }
        }
        self.end_block(start, "when");
        self.close();
    }

    /// Parses `name = modechart ... end`.
    fn mode_chart(&mut self) {
        if self.misplaced_control() {
            return;
        }
        self.open(SyntaxKind::ModeChart);
        let found = self.name("the name of a mode chart")
            && if self.accept(SyntaxKind::Assign) && self.at_word("modechart") {
                true
            } else {
                self.expected("`= modechart`");
                false
            };
        if found {
            let start = self.here();
            self.bump();
            let container = std::mem::replace(&mut self.container, Container::ModeChart);
            self.body(Self::section, Closer::End, Contents::Sections);
            self.container = container;
            self.end_block(start, "modechart");
        } else {
            self.skip_statement();
        }
        self.close();
    }

    fn mode(&mut self) {
        if self.misplaced_control() {
            return;
        }
        if !self.at_word("mode") {
            let message = format!("expected `mode`, found {}", self.describe());
            self.error(ErrorCode::Unexpected, message, "`modes` holds only `mode` blocks");
            self.skip_statement();
            return;
        }
        self.open(SyntaxKind::Mode);
        let start = self.here();
        self.bump();
        self.name("the name of the mode");
        let container = std::mem::replace(&mut self.container, Container::Mode);
        self.body(Self::section, Closer::End, Contents::Mode);
        self.container = container;
        self.end_block(start, "mode");
        self.close();
    }

    /// What stands in `equations`: only there a fault can replace something.
    fn equation_item(&self) -> super::Item<'s> {
        match self.container {
            Container::File | Container::Component | Container::Mechanism | Container::Fault => {
                Self::named_equation
            }
            _ => Self::equation,
        }
    }

    /// Parses `fault NAME ... end`.
    fn fault(&mut self) {
        if self.misplaced_control() {
            return;
        }
        if !self.at_word("fault") {
            let message = format!("expected `fault`, found {}", self.describe());
            self.error(ErrorCode::Unexpected, message, "`faults` holds only `fault` blocks");
            self.skip_statement();
            return;
        }
        self.open(SyntaxKind::Fault);
        let start = self.here();
        self.bump();
        self.name("the name of the fault");
        let container = std::mem::replace(&mut self.container, Container::Fault);
        self.body(Self::section, Closer::End, Contents::Fault);
        self.container = container;
        self.end_block(start, "fault");
        self.close();
    }

    /// Parses `from -> to : condition`, with at most one mode between.
    fn transition(&mut self) {
        if self.misplaced_control() {
            return;
        }
        self.open(SyntaxKind::Transition);
        let start = self.here();
        let mut modes = 1;
        self.name("the name of a mode");
        while self.accept(SyntaxKind::Arrow) {
            self.name("the name of a mode");
            modes += 1;
        }
        if modes == 1 {
            self.expected("`->` and the next mode");
        } else if modes > 3 {
            let message = "a transition passes through at most one other mode";
            let error = SyntaxError::new(ErrorCode::Unsupported, start, message);
            self.report(error.help("split it into several transitions"));
        }
        self.colon_condition();
        self.close();
    }

    fn initial_mode(&mut self) {
        if self.misplaced_control() {
            return;
        }
        self.open(SyntaxKind::InitialMode);
        self.name("the name of a mode");
        self.colon_condition();
        self.close();
    }

    fn colon_condition(&mut self) {
        if self.accept(SyntaxKind::Colon) {
            self.condition();
        } else {
            self.expected("`:` and a condition");
        }
    }

    /// Parses `members : name = value, ...` or `name = value`.
    fn annotation(&mut self) {
        if self.misplaced_control() {
            return;
        }
        self.open(SyntaxKind::Annotation);
        let first = self.here();
        self.postfix();
        self.check_annotated(first);
        if self.accept(SyntaxKind::Colon) {
            loop {
                self.setting();
                if !self.at(SyntaxKind::Comma) || self.nth(1) != SyntaxKind::Ident {
                    break;
                }
                self.bump();
            }
        } else if self.accept(SyntaxKind::Assign) {
            self.expression();
        } else {
            self.expected("`:` or `=`");
        }
        self.close();
    }

    /// Only names of members can stand before `:`, and only the name of an
    /// annotation before `=`.
    fn check_annotated(&mut self, first: Span) {
        let Some(node) = self.tree.last() else { return };
        let (good, help) = match (self.peek(), self.tree.kind(node)) {
            (_, SyntaxKind::Name | SyntaxKind::Missing) => return,
            (SyntaxKind::Colon, SyntaxKind::Matrix) => {
                (self.is_name_list(node, false), "write names of members, as in `[a, b] : ...`")
            }
            (SyntaxKind::Colon, _) => (false, "write names of members, as in `[a, b] : ...`"),
            (SyntaxKind::Assign, _) => (false, "write `Icon = value` or `member : Name = value`"),
            _ => return,
        };
        if !good {
            let end = self.tokens[self.position - 1].span;
            let message = "this cannot have an annotation";
            let error = SyntaxError::new(ErrorCode::InvalidTarget, first.to(end), message);
            self.report(error.help(help));
        }
    }

    fn setting(&mut self) {
        self.open(SyntaxKind::Named);
        if self.name("the name of an annotation") {
            if self.accept(SyntaxKind::Assign) {
                self.expression();
            } else {
                self.expected("`=` and a value");
            }
        }
        self.close();
    }
}

/// Writes words as a list for a message.
fn list(words: &[&str]) -> String {
    let quoted: Vec<_> = words.iter().map(|word| format!("`{word}`")).collect();
    match &quoted[..] {
        [] => String::new(),
        [only] => only.clone(),
        [first @ .., last] => format!("{} or {last}", first.join(", ")),
    }
}
