//! Names that `let` defines.

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

use super::elaborate::Elaborator;
use super::report::{Outcome, Reported};
use super::scope::{Frame, Slot};
use super::term::Term;
use super::unsupported;
use crate::syntax::Span;
use crate::syntax::ast::{self, Let, Statement};

impl<'p> Elaborator<'_, 'p> {
    pub fn let_values(&mut self, block: &'p Let<ast::Expr>, count: usize) -> Outcome<Vec<Term>> {
        self.with_definitions(&block.definitions, |this| this.list(&block.items, count))
    }

    /// Runs `step` with the names that `let` defines.
    pub fn with_definitions<T>(
        &mut self,
        definitions: &'p [Statement],
        step: impl FnOnce(&mut Self) -> Outcome<T>,
    ) -> Outcome<T> {
        let mut names = HashMap::new();
        for definition in definitions {
            for name in defined(definition) {
                if names.insert(name.text.as_str(), Slot::Waiting(definition)).is_some()
                    && !matches!(definition, Statement::If(_))
                {
                    let message = format!("`{}` is defined twice", name.text);
                    return Err(self.fail(
                        "duplicate-name",
                        name.span,
                        message,
                        "defined again here",
                    ));
                }
            }
        }
        let all: Vec<&'p ast::Name> = definitions.iter().flat_map(defined).collect();
        let outer = self.scope.clone();
        let frame = Rc::new(Frame { names: RefCell::new(names), outer: outer.clone() });
        self.scope = Some(Rc::clone(&frame));
        let result = step(self);
        // Mistakes in definitions count even if nothing uses them.
        let mut failed = false;
        for name in all {
            failed |= self.slot(&frame, &name.text, name.span).is_err();
        }
        self.scope = outer;
        if failed { Err(Reported) } else { result }
    }

    /// The value of a name that `let` or a loop defines.
    pub fn slot(&mut self, frame: &Rc<Frame<'p>>, name: &'p str, span: Span) -> Outcome<Term> {
        let slot = frame.names.borrow().get(name).cloned();
        let definition = match slot {
            Some(Slot::Ready(term)) => return Ok(term),
            Some(Slot::Waiting(definition)) => definition,
            Some(Slot::Busy) => {
                let message = format!("the definition of `{name}` depends on itself");
                return Err(self.fail("cyclic-value", span, message, "is needed here"));
            }
            Some(Slot::Failed) | None => return Err(Reported),
        };
        let names: Vec<&'p str> =
            defined(definition).into_iter().map(|n| n.text.as_str()).collect();
        for name in &names {
            frame.names.borrow_mut().insert(name, Slot::Busy);
        }
        let scope = Some(Rc::clone(frame));
        let ends = std::mem::take(&mut self.ends);
        let values = self.within(self.layer, scope, |this| {
            this.nested(span, |this| this.definition(definition, &names))
        });
        self.ends = ends;
        let mut result = Err(Reported);
        for (position, other) in names.iter().enumerate() {
            let slot = values.as_ref().map_or(Slot::Failed, |v| Slot::Ready(v[position].clone()));
            if let (true, Slot::Ready(term)) = (*other == name, &slot) {
                result = Ok(term.clone());
            }
            frame.names.borrow_mut().insert(other, slot);
        }
        result
    }

    /// The values that a definition gives to `names`.
    fn definition(&mut self, definition: &'p Statement, names: &[&'p str]) -> Outcome<Vec<Term>> {
        match definition {
            Statement::Assignment(assignment) => match &assignment.target {
                ast::Target::Name(_) => Ok(vec![self.expr(&assignment.value)?]),
                ast::Target::List(targets) => {
                    let all = self.results(&assignment.value, targets.len())?;
                    let wanted = targets.iter().zip(all).filter(|(target, _)| target.is_some());
                    Ok(wanted.map(|(_, term)| term).collect())
                }
                ast::Target::Element(name, _) => {
                    let message = "`let` defines whole values, not single elements";
                    Err(self.fail("invalid-name", name.span, message, "has an index"))
                }
                ast::Target::Other(expr) => {
                    Err(self.fail("invalid-name", expr.span, "expected a name to define", "here"))
                }
            },
            Statement::If(conditional) => {
                if conditional.elementwise {
                    self.not_yet(unsupported::ELEMENTWISE, conditional.span);
                    return Err(Reported);
                }
                let found = self.branches(conditional, |this, items| {
                    this.with_definitions(items, |this| {
                        let frame = this.scope.clone().ok_or(Reported)?;
                        let value = |name: &&'p str| {
                            if frame.names.borrow().contains_key(name) {
                                return this.slot(&frame, name, conditional.span);
                            }
                            let message = format!("`{name}` is not defined in every branch");
                            Err(this.fail(
                                "unknown-name",
                                conditional.span,
                                message,
                                "in this conditional",
                            ))
                        };
                        names.iter().map(value).collect::<Outcome<Vec<Term>>>()
                    })
                })?;
                (0..names.len())
                    .map(|position| self.merge(&found, position, conditional.span))
                    .collect()
            }
            other => {
                let span = statement_span(other);
                Err(self.fail(
                    "misplaced",
                    span,
                    "`let` contains only definitions",
                    "is something else",
                ))
            }
        }
    }
}

/// The names that a statement in `let` defines.
fn defined(statement: &Statement) -> Vec<&ast::Name> {
    match statement {
        Statement::Assignment(assignment) => match &assignment.target {
            ast::Target::Name(name) | ast::Target::Element(name, _) => vec![name],
            ast::Target::List(names) => names.iter().flatten().collect(),
            ast::Target::Other(_) => Vec::new(),
        },
        Statement::If(conditional) => {
            let mut names: Vec<&ast::Name> = Vec::new();
            let branches = conditional.clauses.iter().map(|clause| &clause.items);
            for name in branches.chain(&conditional.otherwise).flatten().flat_map(defined) {
                if !names.iter().any(|other| other.text == name.text) {
                    names.push(name);
                }
            }
            names
        }
        _ => Vec::new(),
    }
}

/// Where a statement is.
pub(super) fn statement_span(statement: &Statement) -> Span {
    match statement {
        Statement::Equation(equation) => equation.span,
        Statement::Assert(assert) => assert.span,
        Statement::If(conditional) => conditional.span,
        Statement::Let(block) => block.span,
        Statement::Assignment(assignment) => assignment.span,
        Statement::For(block) => block.span,
        Statement::Expression(expr) => expr.span,
    }
}
