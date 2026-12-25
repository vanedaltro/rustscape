//! Components that a program describes, whose equations call its functions.
//!
//! This is how simulation units of other tools become components: a program
//! writes a text in Scape for each, with functions that only this text can
//! call. Names in it can contain `#`, so that they differ from all names of
//! people and stay out of results.

use std::sync::Arc;

use rustscape_ir::{Expr, ExprKind, HostId};

use super::elaborate::Elaborator;
use super::report::Outcome;
use super::session::Session;
use super::term::{Run, Term, Varies};
use crate::syntax::Span;
use crate::syntax::ast::Argument;
use crate::value::Array;
use rustscape_units::Unit;

/// A function of the program that an external component calls. Its arguments
/// and results are numbers without a unit.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExternalFunction {
    /// Its name in the text.
    pub name: String,
    /// Its name in the model, from which the program knows it again.
    pub host: String,
    /// The number of its arguments.
    pub arguments: usize,
    /// For each argument the position of the function that gives the derivative
    /// by it, among the functions of the same component. It has the same
    /// arguments.
    pub partials: Vec<Option<usize>>,
}

/// A component that a program describes.
#[derive(Debug, Clone)]
pub(super) struct External {
    pub name: String,
    pub path: String,
    pub text: String,
    pub functions: Arc<[ExternalFunction]>,
}

impl Session<'_> {
    /// Declares a function when it is first called, so that a model contains
    /// only those that it needs.
    fn external_host(&mut self, file: usize, position: usize) -> Option<HostId> {
        if let Some(known) = self.externals.get(&(file, position)) {
            return Some(*known);
        }
        let function = self.index.files[file].functions.get(position)?;
        // A derivative has no derivatives itself, so this ends.
        let partials: Vec<Option<HostId>> = function
            .partials
            .iter()
            .map(|partial| partial.and_then(|other| self.derivative(file, other)))
            .collect();
        self.declare(file, position, &partials)
    }

    fn derivative(&mut self, file: usize, position: usize) -> Option<HostId> {
        if let Some(known) = self.externals.get(&(file, position)) {
            return Some(*known);
        }
        let count = self.index.files[file].functions.get(position)?.arguments;
        self.declare(file, position, &vec![None; count])
    }

    fn declare(
        &mut self,
        file: usize,
        position: usize,
        partials: &[Option<HostId>],
    ) -> Option<HostId> {
        let function = self.index.files[file].functions.get(position)?;
        let units = vec!["1"; function.arguments];
        let made = self.library.add_host_function(&function.host, &units, "1", partials).ok()?;
        self.externals.insert((file, position), made);
        Some(made)
    }
}

impl<'p> Elaborator<'_, 'p> {
    /// The position of a function that the program supplies for this file.
    pub fn external(&self, name: &str) -> Option<usize> {
        self.file().functions.iter().position(|function| function.name == name)
    }

    pub fn call_external(
        &mut self,
        position: usize,
        arguments: &'p [Argument],
        span: Span,
    ) -> Outcome<Term> {
        let operands = self.operands(arguments.iter().map(|argument| &argument.value))?;
        let mut varies = Varies::Never;
        let mut given = Vec::new();
        for operand in &operands {
            let run = self.run(&operand.term, span)?;
            varies = varies.max(operand.term.varies);
            let (items, _) = run.as_ref().clone().into_numbers(&operand.origin);
            given.extend(items.items().iter().cloned());
        }
        let function = &self.file().functions[position];
        let file = self.file_index();
        let host = self.session.external_host(file, position);
        let Some(host) = host.filter(|_| given.len() == function.arguments) else {
            let message = format!("`{}` has {} arguments", function.name, function.arguments);
            return Err(self.fail("argument-count", span, message, "called here"));
        };
        let items = Array::scalar(Expr::new(ExprKind::Call(host, given), self.origin(span)));
        Ok(Term::running(Run { items, unit: Some(Unit::one()) }, varies))
    }
}
