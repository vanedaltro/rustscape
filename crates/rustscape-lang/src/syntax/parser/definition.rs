//! Files and the definitions in them.

use super::super::error::{ErrorCode, SyntaxError};
use super::super::kind::SyntaxKind;
use super::super::span::Span;
use super::super::{EDITIONS, Profile};
use super::{Closer, Container, Contents, Parser, words};

/// What was found in a file so far.
#[derive(Default)]
struct Seen {
    /// Name of the main definition.
    main: Option<Span>,
    /// Whether anything but white space was found.
    any: bool,
    /// Whether a section was found outside of a component. An `end` that
    /// closes nothing is then no further error.
    section: bool,
}

impl Parser<'_> {
    pub(super) fn file(&mut self) {
        self.tree.open(SyntaxKind::File);
        let mut seen = Seen::default();
        while !self.at(SyntaxKind::EndOfFile) {
            if self.at_separator() {
                self.bump();
                continue;
            }
            let before = self.position;
            self.top_level(&mut seen);
            seen.any = true;
            if self.position == before {
                self.bump();
            } else if !self.statement_ended() {
                self.expected("the end of the line");
                self.skip_statement();
            }
        }
        if seen.main.is_none() && self.errors.is_empty() {
            let message = "the file defines nothing";
            let error = SyntaxError::new(ErrorCode::Unexpected, Span::new(0, 0), message);
            self.report(error.help("start with `component`, `domain` or `function`"));
        }
        self.flush_trivia();
        // The end of the file is a token without text.
        self.tree.token();
        self.close();
    }

    fn top_level(&mut self, seen: &mut Seen) {
        let word = self.nth_text(0);
        match self.peek() {
            SyntaxKind::FunctionKeyword => {
                seen.main.get_or_insert(self.span_at(1));
                self.function();
            }
            SyntaxKind::EndKeyword => {
                if !seen.section {
                    self.stray_end(ErrorCode::StrayEnd, "this `end` closes nothing");
                }
                self.open(SyntaxKind::Error);
                self.bump();
                self.close();
            }
            SyntaxKind::Ident if word == "edition" => self.edition(seen.any),
            SyntaxKind::Ident if word == "import" => self.import(seen.main.is_some()),
            SyntaxKind::Ident if words::DEFINITIONS.contains(&word) => {
                self.definition(word, seen);
            }
            SyntaxKind::Ident if words::SECTIONS.contains(&word) && self.block_header_follows() => {
                if !seen.section {
                    let message = format!("`{word}` is outside of a component");
                    self.stray_end(ErrorCode::Misplaced, &message);
                }
                seen.section = true;
                self.section();
            }
            SyntaxKind::Ident => {
                if let Some(meant) = words::closest(word, &words::DEFINITIONS)
                    && self.nth(1) == SyntaxKind::Ident
                {
                    let help = format!("did you mean `{meant}`?");
                    self.error(ErrorCode::Unexpected, format!("unexpected `{word}`"), &help);
                    self.definition(meant, seen);
                } else {
                    self.expected("a definition such as `component`");
                    self.skip_statement();
                }
            }
            _ => {
                self.expected("a definition such as `component`");
                self.skip_top_level();
            }
        }
    }

    /// Reports text that is outside because of an `end` before it.
    fn stray_end(&mut self, code: ErrorCode, message: &str) {
        let mut error = SyntaxError::new(code, self.here(), message);
        if let Some(end) = self.early_end.take() {
            error = error.related(end, "this `end` closes a block that is indented less");
        }
        self.report(error.help("remove an `end` that comes too soon"));
    }

    fn skip_top_level(&mut self) {
        let before = self.position;
        self.skip_statement();
        if self.position == before {
            self.bump();
        }
    }

    /// Parses a component, domain or enumeration.
    fn definition(&mut self, word: &str, seen: &mut Seen) {
        let name = self.span_at(1);
        let is_enumeration = word == "enumeration";
        if let Some(first) = seen.main {
            // Native files may add enumerations for their own use. In others
            // the enumeration itself is reported.
            if !is_enumeration {
                let message = "a file holds only one definition";
                let error = SyntaxError::new(ErrorCode::Misplaced, self.here(), message)
                    .related(first, format!("`{}` is defined first", self.text(first)))
                    .help("move it to a file of its own");
                self.report(error);
            }
        } else {
            seen.main = Some(name);
        }
        match word {
            "component" => self.component(Container::Component),
            "mechanism" => {
                self.scape_only("`mechanism`");
                self.component(Container::Mechanism);
            }
            "domain" => self.domain(),
            "classdef" => self.enumeration_class(),
            _ => self.enumeration(),
        }
    }

    /// Reports syntax that only native files may use.
    pub(super) fn scape_only(&mut self, what: &str) {
        if self.profile == Profile::Compatible {
            let message = format!("{what} is not part of the Simscape language");
            self.error(ErrorCode::ScapeOnly, message, "rename the file to `.scape` to use it");
        }
    }

    fn edition(&mut self, late: bool) {
        self.scape_only("`edition`");
        if late {
            let message = "`edition` must come first";
            self.error(ErrorCode::Misplaced, message, "move it to the top of the file");
        }
        self.open(SyntaxKind::Edition);
        self.bump();
        if self.at(SyntaxKind::Number) {
            let text = self.nth_text(0);
            if !EDITIONS.iter().any(|edition| edition.to_string() == text) {
                let known: Vec<_> = EDITIONS.iter().map(ToString::to_string).collect();
                let message = format!("edition `{text}` is not known");
                let help = format!("this version supports {}", known.join(", "));
                self.error(ErrorCode::UnknownEdition, message, &help);
            }
            self.bump();
        } else {
            self.expected("the year of an edition");
        }
        self.close();
    }

    fn import(&mut self, late: bool) {
        if late {
            let message = "`import` must come before the definition";
            self.error(ErrorCode::Misplaced, message, "move it to the top of the file");
        }
        self.open(SyntaxKind::Import);
        self.bump();
        self.path("a name to import");
        // `a.b.*` ends in the elementwise operator `.*`.
        let wildcard = self.accept(SyntaxKind::DotStar);
        if !wildcard && self.at(SyntaxKind::Ident) && self.nth_text(0) == "as" {
            self.scape_only("`as` in an import");
            self.bump();
            self.name("the name to use in this file");
        }
        self.close();
    }

    /// Parses a component, or a mechanism, which is one with more sections.
    fn component(&mut self, container: Container) {
        let word = if container == Container::Mechanism { "mechanism" } else { "component" };
        self.open(SyntaxKind::Component);
        let start = self.here();
        self.bump();
        self.attributes();
        self.name(&format!("the name of the {word}"));
        if self.at(SyntaxKind::Less) {
            self.open(SyntaxKind::Extends);
            self.bump();
            self.path("the name of the base component");
            if self.at(SyntaxKind::LeftParen) {
                self.arguments(SyntaxKind::Arguments);
            }
            self.close();
        }
        self.sections(start, word, container);
        self.close();
    }

    fn domain(&mut self) {
        self.open(SyntaxKind::Domain);
        let start = self.here();
        self.bump();
        self.attributes();
        self.name("the name of the domain");
        if self.at(SyntaxKind::Less) {
            let message = "a domain cannot extend another one";
            self.error(ErrorCode::Unsupported, message, "repeat its sections instead");
            self.skip_statement();
        }
        self.sections(start, "domain", Container::Domain);
        self.close();
    }

    fn sections(&mut self, start: Span, name: &str, container: Container) {
        if !self.at_separator() && !self.at(SyntaxKind::EndKeyword) {
            self.expected("the end of the line");
            self.skip_statement();
        }
        self.container = container;
        self.body(Self::section, Closer::End, Contents::Sections);
        self.container = Container::File;
        self.end_block(start, name);
    }

    /// Parses `function [outputs] = name(inputs) ... end`.
    pub(super) fn function(&mut self) {
        self.open(SyntaxKind::Function);
        let start = self.here();
        self.bump();
        let mut has_result = true;
        if self.at(SyntaxKind::LeftBracket) {
            has_result = self.nth(1) != SyntaxKind::RightBracket;
            self.outputs();
        } else if self.nth(1) == SyntaxKind::Assign {
            self.open(SyntaxKind::Outputs);
            self.name("the name of an output");
            self.close();
            self.bump();
        } else {
            has_result = false;
        }
        let is_setup = self.at_word("setup");
        if self.container == Container::File && !is_setup && !has_result {
            let help = "write `function result = name(...)`";
            self.error(ErrorCode::Unexpected, "the function has no result", help);
        }
        self.name("the name of the function");
        if self.at(SyntaxKind::LeftParen) {
            self.inputs();
        }
        if is_setup || self.container == Container::Class {
            self.steps();
        } else {
            let before = std::mem::replace(&mut self.container, Container::Function);
            self.body(Self::definitions, Closer::End, Contents::Sections);
            self.container = before;
        }
        self.end_block(start, "function");
        self.close();
    }

    /// Parses the body of a function whose statements run in order.
    fn steps(&mut self) {
        let before = std::mem::replace(&mut self.in_procedure, true);
        self.body(Self::step, Closer::End, Contents::Statements);
        self.in_procedure = before;
    }

    fn outputs(&mut self) {
        self.open(SyntaxKind::Outputs);
        self.name_list(SyntaxKind::RightBracket, "]");
        self.close();
        if !self.accept(SyntaxKind::Assign) {
            self.expected("`=` after the outputs");
        }
    }

    fn inputs(&mut self) {
        self.open(SyntaxKind::Inputs);
        self.name_list(SyntaxKind::RightParen, ")");
        self.close();
    }

    fn name_list(&mut self, closing: SyntaxKind, text: &str) {
        let start = self.here();
        self.bump();
        while self.at(SyntaxKind::Ident) {
            self.name("a name");
            // Outputs may be separated by white space alone.
            if !self.accept(SyntaxKind::Comma) && closing == SyntaxKind::RightParen {
                break;
            }
        }
        self.close_bracket(start, closing, text);
    }

    /// Parses the `definitions` block, the only content of a function.
    fn definitions(&mut self) {
        if !self.at_word("definitions") {
            let message = "a function holds only a `definitions` block";
            let help = "write `definitions`, the assignments, and `end`";
            self.error(ErrorCode::Misplaced, message, help);
            self.assignment();
            return;
        }
        self.open(SyntaxKind::Definitions);
        let start = self.here();
        self.bump();
        self.body(Self::assignment, Closer::End, Contents::Statements);
        self.end_block(start, "definitions");
        self.close();
    }

    /// Parses `enumeration NAME ... end`.
    fn enumeration(&mut self) {
        self.scape_only("`enumeration` outside of `classdef`");
        self.open(SyntaxKind::Enumeration);
        let start = self.here();
        self.bump();
        self.name("the name of the enumeration");
        self.body(Self::enumeration_member, Closer::End, Contents::Names);
        self.end_block(start, "enumeration");
        self.close();
    }

    /// Parses `name`, `name = value` or `name (value)`.
    fn enumeration_member(&mut self) {
        self.open(SyntaxKind::EnumerationMember);
        self.name("the name of a member");
        if self.accept(SyntaxKind::Assign) {
            self.expression();
        } else if self.at(SyntaxKind::LeftParen) {
            let start = self.here();
            self.arguments(SyntaxKind::Arguments);
            self.check_member_value(start);
        }
        self.close();
    }

    /// The parentheses after the name of a member hold one value.
    fn check_member_value(&mut self, start: Span) {
        let Some(list) = self.tree.last() else { return };
        let values: Vec<_> =
            self.tree.nodes_below(list).map(|value| self.tree.kind(value)).collect();
        let is_value = |kind: &SyntaxKind| {
            !matches!(kind, SyntaxKind::Named | SyntaxKind::All | SyntaxKind::Reference)
        };
        if values.len() != 1 || !values.iter().all(is_value) {
            let message = "a member of an enumeration has one number in parentheses";
            let error = SyntaxError::new(ErrorCode::Unexpected, start, message);
            self.report(error.help("write `name (1)`"));
        }
    }

    /// Parses `classdef NAME < int32 ... end`, the form that MATLAB uses for
    /// enumerations.
    fn enumeration_class(&mut self) {
        self.open(SyntaxKind::EnumerationClass);
        let start = self.here();
        self.bump();
        self.attributes();
        self.name("the name of the enumeration");
        if self.accept(SyntaxKind::Less) {
            self.path("the name of the base class");
        }
        self.container = Container::Class;
        self.body(Self::class_block, Closer::End, Contents::Sections);
        self.container = Container::File;
        self.end_block(start, "classdef");
        self.close();
    }

    fn class_block(&mut self) {
        let start = self.here();
        match (self.peek(), self.nth_text(0)) {
            (SyntaxKind::Ident, "enumeration") => {
                self.open(SyntaxKind::EnumerationBlock);
                self.bump();
                self.body(Self::enumeration_member, Closer::End, Contents::Names);
                self.end_block(start, "enumeration");
                self.close();
            }
            (SyntaxKind::Ident, "methods") => {
                self.open(SyntaxKind::Methods);
                self.bump();
                if self.at(SyntaxKind::LeftParen) {
                    self.arguments(SyntaxKind::Arguments);
                }
                self.body(Self::method, Closer::End, Contents::Sections);
                self.end_block(start, "methods");
                self.close();
            }
            _ => {
                let message = format!("{} is not supported in a class", self.describe());
                let help = "only classes with `enumeration` and `methods` can be read";
                self.error(ErrorCode::Unsupported, message, help);
                if self.at(SyntaxKind::Ident) && self.block_header_follows() {
                    self.skip_block();
                } else {
                    self.skip_statement();
                }
            }
        }
    }

    fn method(&mut self) {
        if self.at(SyntaxKind::FunctionKeyword) {
            // Methods run in order, like the obsolete `setup`.
            self.function();
        } else {
            self.expected("`function`");
            self.skip_statement();
        }
    }
}
