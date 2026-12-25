//! Functions that the program supplies while a model runs.

use rustscape_ir::{Diagnostic, Expr, ExprKind};

use super::access::is_operator;
use super::elaborate::Elaborator;
use super::report::{Outcome, Reported};
use super::term::{Run, Term, Varies};
use crate::syntax::ast::Argument;
use crate::syntax::{Span, SyntaxKind, tokenize};
use crate::value::{self, Array};

/// What equations must know about a function of the program.
#[derive(Debug, Clone)]
pub(super) struct Signature {
    pub name: String,
    /// The unit of each argument.
    pub arguments: Vec<String>,
    /// The unit of the result.
    pub result: String,
}

impl Signature {
    /// Checks that equations could call it.
    pub fn new(name: &str, arguments: &[&str], result: &str) -> Result<Self, Diagnostic> {
        let mut letters = name.chars();
        let begins = letters.next().is_some_and(|first| first.is_ascii_alphabetic());
        if !begins || !letters.all(|own| own.is_ascii_alphanumeric() || own == '_') {
            let text = format!("`{name}` cannot be the name of a function");
            return Err(Diagnostic::error("invalid-name", text)
                .help("use letters, digits and `_`, with a letter first"));
        }
        if tokenize(name).0.first().is_none_or(|own| own.kind != SyntaxKind::Ident) {
            let text = format!("`{name}` is a word of the language and cannot name a function");
            return Err(Diagnostic::error("invalid-name", text).help("choose another name"));
        }
        if value::function(name).is_some() || is_operator(name) {
            let text = format!("`{name}` is already a function of the language");
            return Err(Diagnostic::error("duplicate-name", text).help("choose another name"));
        }
        for unit in arguments.iter().chain([&result]) {
            super::units().parse(unit).map_err(|problem| {
                Diagnostic::error("invalid-unit", format!("function `{name}`: {problem}"))
            })?;
        }
        let arguments = arguments.iter().map(|unit| (*unit).to_owned()).collect();
        Ok(Self { name: name.to_owned(), arguments, result: result.to_owned() })
    }
}

impl<'p> Elaborator<'_, 'p> {
    /// Whether the program supplies a function with this name.
    pub fn is_of_program(&self, name: &str) -> bool {
        self.session.index.hosts.iter().any(|own| own.name == name)
    }

    /// Calls a function of the program. Its value is known only during a run.
    pub fn call_program(
        &mut self,
        name: &str,
        arguments: &'p [Argument],
        span: Span,
    ) -> Outcome<Term> {
        self.running_operator(name, span)?;
        let index = self.session.index;
        let own = index.hosts.iter().find(|own| own.name == name).ok_or(Reported)?;
        let operands = self.plain_operands(arguments)?;
        if operands.len() != own.arguments.len() {
            let count = own.arguments.len();
            let plural = if count == 1 { "" } else { "s" };
            let message =
                format!("`{name}` takes {count} argument{plural}, not {}", operands.len());
            return Err(self.fail("argument-count", span, message, "called here"));
        }
        let mut values = Vec::new();
        for ((operand, unit), argument) in operands.iter().zip(&own.arguments).zip(arguments) {
            let run = self.run(&operand.term, argument.value.span)?;
            let (items, found) = (*run).clone().into_numbers(&operand.origin);
            let expected = super::units().parse(unit).map_err(|_| Reported)?;
            if found.dimension() != expected.dimension() {
                let message = format!("`{name}` needs a value with unit {unit} here");
                let label = format!("is {}", operand.term.describe());
                return Err(self.fail("unit-mismatch", argument.value.span, message, label));
            }
            let Some(item) = items.single() else {
                let message = format!("`{name}` takes single values");
                let label = format!("is {}", operand.term.describe());
                return Err(self.fail("size-mismatch", argument.value.span, message, label));
            };
            values.push(item.clone());
        }
        let unit = super::units().parse(&own.result).map_err(|_| Reported)?;
        let host = self.session.host(own)?;
        let items = Array::scalar(Expr::new(ExprKind::Call(host, values), self.origin(span)));
        Ok(Term::running(Run { items, unit: Some(unit) }, Varies::Always))
    }
}
