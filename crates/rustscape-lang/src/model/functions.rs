//! Functions and enumerations that users define.
//!
//! A call is replaced by the content of the function, evaluated with the
//! values and expressions of the arguments. So a function works for any size
//! and unit that its content accepts, and gives a constant for constants.

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;
use std::sync::Arc;

use rustscape_ir::{Diagnostic, Expr, ExprKind, VariableId};

use super::elaborate::Elaborator;
use super::index::SourceFile;
use super::lowering::Operand;
use super::report::{Attention, Outcome, Reported};
use super::scope::{Frame, Slot};
use super::session::{Given, Session};
use super::term::{Run, Term, Varies};
use crate::spelling::closest;
use crate::syntax::Span;
use crate::syntax::ast::{self, Definition, Enumeration, Function};
use crate::value::{Array, Member, Value};

/// Calls of user functions in one component. Functions that call others twice
/// each would otherwise take for ever.
const CALL_LIMIT: usize = 100_000;

/// Places of calls that a message about a function shows.
const SHOWN_CALLS: usize = 4;

/// A function or enumeration: the main definition of a file, or one that only
/// its file can use.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(super) struct Item {
    pub file: usize,
    pub local: Option<usize>,
}

/// The members of an enumeration.
pub(super) type Members = Rc<Vec<Member>>;

impl<'p> Session<'p> {
    fn function(&mut self, item: Item) -> Outcome<(&'p SourceFile, &'p Function)> {
        let (source, definition) = self.definition(item.file)?;
        let found = match (item.local, definition) {
            (Some(local), _) => source.ast.functions.get(local),
            (None, Definition::Function(function)) => Some(function),
            _ => None,
        };
        found.map(|function| (source, function)).ok_or(Reported)
    }

    fn enumeration(&mut self, item: Item) -> Outcome<(&'p SourceFile, &'p Enumeration)> {
        let (source, definition) = self.definition(item.file)?;
        let found = match (item.local, definition) {
            (Some(local), _) => source.ast.enumerations.get(local),
            (None, Definition::Enumeration(enumeration)) => Some(enumeration),
            _ => None,
        };
        found.map(|enumeration| (source, enumeration)).ok_or(Reported)
    }

    /// The members of an enumeration with their numbers.
    pub fn members_of(&mut self, item: Item) -> Outcome<Members> {
        if let Some(known) = self.enumerations.get(&item) {
            let known = known.clone();
            return known.ok_or(Reported).and_then(|result| result);
        }
        self.enumerations.insert(item, None);
        let result = self.number_members(item);
        if result.is_err() && self.reports.attention() == Attention::Nothing {
            // It is reported when the members are needed in earnest.
            self.enumerations.remove(&item);
        } else {
            self.enumerations.insert(item, Some(result.clone()));
        }
        result
    }

    /// Members without a number continue from the one before, starting at
    /// zero. Of several with the same number, the first gives its name to all.
    fn number_members(&mut self, item: Item) -> Outcome<Members> {
        let (source, enumeration) = self.enumeration(item)?;
        let name: Arc<str> = match item.local {
            None => source.name.as_str().into(),
            Some(_) => format!("{}.{}", source.name, enumeration.name.text).into(),
        };
        if let Some(base) = enumeration.base.as_ref().filter(|base| base.text() != "int32") {
            let message = "an enumeration must have the base class `int32`";
            let error = source.error("type-mismatch", base.span, message, "is something else");
            return Err(self.report(error));
        }
        let mut members: Vec<Member> = Vec::with_capacity(enumeration.members.len());
        let mut names: HashMap<&str, Span> = HashMap::new();
        let mut failed = false;
        let mut next = Some(0_i32);
        for member in &enumeration.members {
            if let Some(first) = names.insert(&member.name.text, member.name.span) {
                let message = format!("`{}` is a member twice", member.name.text);
                let error = source
                    .error("duplicate-name", member.name.span, message, "again here")
                    .at(&source.parse.origin(first), "first here");
                self.report(error);
                failed = true;
            }
            let number = match &member.value {
                Some(value) => self.member_number(item.file, value),
                None => next.ok_or_else(|| {
                    let message = "there is no number left for this member";
                    self.report(source.error("out-of-range", member.span, message, "here"))
                }),
            };
            let Ok(number) = number else {
                failed = true;
                continue;
            };
            next = number.checked_add(1);
            members.push(Member {
                enumeration: Arc::clone(&name),
                name: member.name.text.as_str().into(),
                value: number,
            });
        }
        if failed { Err(Reported) } else { Ok(Rc::new(members)) }
    }

    fn member_number(&mut self, file: usize, value: &'p ast::Expr) -> Outcome<i32> {
        let given = Given::default();
        let mut elaborator = Elaborator::new(self, &given, false);
        elaborator.layers = vec![file];
        let term = elaborator.expr(value)?;
        let known = elaborator.known(&term, value.span)?;
        let number = known.to_quantity().filter(|q| q.measure.is_dimensionless());
        let number = number.and_then(|quantity| quantity.to_si().single().copied());
        let whole = number.and_then(crate::value::to_integer).and_then(|n| i32::try_from(n).ok());
        whole.ok_or_else(|| {
            let message = "a member of an enumeration needs a whole number of 32 bits";
            let label = format!("is {}", known.describe());
            elaborator.fail("type-mismatch", value.span, message, label)
        })
    }

    /// Looks for mistakes in functions and enumerations that nothing has used.
    pub fn check_items(&mut self, file: usize) {
        for item in self.functions_in(file) {
            if !self.called.contains(&item) {
                self.check_function(item);
            }
        }
        self.check_enumerations(file);
    }

    /// The functions that a file defines, those for itself first.
    pub fn functions_in(&mut self, file: usize) -> Vec<Item> {
        let Ok((source, definition)) = self.definition(file) else { return Vec::new() };
        let main = matches!(definition, Definition::Function(_)).then_some(None);
        let locals = (0..source.ast.functions.len()).map(Some);
        locals.chain(main).map(|local| Item { file, local }).collect()
    }

    /// Looks for mistakes in the enumerations of a file.
    pub fn check_enumerations(&mut self, file: usize) {
        let Ok((source, definition)) = self.definition(file) else { return };
        let main = matches!(definition, Definition::Enumeration(_)).then_some(None);
        let locals = (0..source.ast.enumerations.len()).map(Some);
        for local in locals.chain(main) {
            let _ = self.members_of(Item { file, local });
        }
    }

    /// Evaluates a function with arguments of an unknown kind. Only mistakes
    /// that do not depend on their size and unit are reported.
    pub fn check_function(&mut self, item: Item) {
        let Ok((source, function)) = self.function(item) else { return };
        let given = Given::default();
        let before = self.reports.attend(Attention::Names);
        let mut elaborator = Elaborator::new(self, &given, false);
        elaborator.layers = vec![item.file];
        let origin = source.parse.origin(function.name.span);
        let argument = |_| {
            let name = Expr::new(ExprKind::Variable(VariableId::from_index(0)), origin.clone());
            let items = Array::scalar(name);
            let unit = Some(rustscape_units::Unit::one());
            Operand {
                term: Term::running(Run { items, unit }, Varies::AtEvents),
                origin: origin.clone(),
            }
        };
        let operands = function.inputs.iter().map(argument).collect();
        let count = function.outputs.len();
        elaborator.idle = true;
        elaborator.unasked = true;
        let _ = elaborator.call_function(item, operands, count, function.name.span);
        self.reports.attend(before);
    }
}

impl<'p> Elaborator<'_, 'p> {
    /// The function with a name that only the current file can use.
    pub fn local_function(&self, name: &str) -> Option<Item> {
        let local = self.file().ast.functions.iter().position(|f| f.name.text == name)?;
        Some(Item { file: self.file_index(), local: Some(local) })
    }

    pub fn local_enumeration(&self, name: &str) -> Option<Item> {
        let local = self.file().ast.enumerations.iter().position(|e| e.name.text == name)?;
        Some(Item { file: self.file_index(), local: Some(local) })
    }

    /// Calls a user function for `count` results.
    pub fn call_function(
        &mut self,
        item: Item,
        operands: Vec<Operand>,
        count: usize,
        span: Span,
    ) -> Outcome<Vec<Term>> {
        let (source, function) = self.session.function(item)?;
        self.session.called.insert(item);
        let name = &function.name.text;
        if let Some(first) = self.calls.iter().position(|(other, _)| *other == item) {
            let circle: Vec<Item> =
                self.calls[first..].iter().map(|(item, _)| *item).chain([item]).collect();
            let mut names = Vec::new();
            for item in circle {
                names.push(self.session.function(item)?.1.name.text.clone());
            }
            let message = format!("a function calls itself: `{}`", names.join("` -> `"));
            let error = self.error("recursion", span, message, "leads back to the start");
            return Err(self.report(error.help("functions here cannot be recursive")));
        }
        self.inlined += 1;
        if self.inlined > CALL_LIMIT {
            if std::mem::replace(&mut self.session.exhausted, true) {
                return Err(Reported);
            }
            let message = format!("this component calls functions more than {CALL_LIMIT} times");
            return Err(self.fail("too-complex", span, message, "is one call too many"));
        }
        let declared = source.parse.origin(function.name.span);
        if operands.len() != function.inputs.len() {
            let (wanted, given) = (function.inputs.len(), operands.len());
            let plural = if wanted == 1 { "" } else { "s" };
            let message = format!("`{name}` takes {wanted} argument{plural}, not {given}");
            let error = self.error("argument-count", span, message, "is called here");
            return Err(self.report(error.at(&declared, "is defined here")));
        }
        if count > function.outputs.len() {
            let message = format!(
                "`{name}` has {} result{}, not {count}",
                function.outputs.len(),
                if function.outputs.len() == 1 { "" } else { "s" }
            );
            let error = self.error("argument-count", span, message, "is called here");
            return Err(self.report(error.at(&declared, "is defined here")));
        }
        let call = self.origin(span);
        let names = function.inputs.iter().zip(operands);
        let names = names.map(|(name, operand)| (name.text.as_str(), Slot::Ready(operand.term)));
        let frame = Frame { names: RefCell::new(names.collect()), outer: None, idle: self.idle };
        self.calls.push((item, call));
        let ends = std::mem::take(&mut self.ends);
        let results = self.nested(function.name.span, |this| {
            this.within(this.layer, Some(Rc::new(frame)), |this| this.body(function, count))
        });
        self.ends = ends;
        self.calls.pop();
        results
    }

    fn body(&mut self, function: &'p Function, count: usize) -> Outcome<Vec<Term>> {
        self.with_definitions(&function.body, |this| {
            let frame = this.scope.clone().ok_or(Reported)?;
            let mut results = Vec::with_capacity(count);
            let mut failed = false;
            for (position, output) in function.outputs.iter().enumerate() {
                if !frame.names.borrow().contains_key(output.text.as_str()) {
                    let message = format!("the result `{}` gets no value", output.text);
                    this.fail("undefined-result", output.span, message, "is never defined");
                    failed = true;
                    continue;
                }
                match this.slot(&frame, &output.text, output.span) {
                    Ok(term) if position < count => results.push(term),
                    Ok(_) => {}
                    Err(Reported) => failed = true,
                }
            }
            if failed { Err(Reported) } else { Ok(results) }
        })
    }

    /// Adds to a message about a function where it was called.
    pub fn with_calls(&self, mut error: Diagnostic) -> Diagnostic {
        // The first is none if a function is checked on its own.
        let skipped = usize::from(self.unasked);
        for (_, origin) in self.calls.iter().skip(skipped).rev().take(SHOWN_CALLS) {
            error = error.at(origin, "called here");
        }
        error
    }

    /// `kind.name`
    pub fn enumeration_member(&mut self, item: Item, name: &ast::Name) -> Outcome<Term> {
        let members = self.session.members_of(item)?;
        if let Some(found) = members.iter().find(|member| *member.name == *name.text) {
            return Ok(Term::constant(canonical(&members, found)));
        }
        let owner = &self.session.enumeration(item)?.1.name.text;
        let message = format!("enumeration `{owner}` has no member `{}`", name.text);
        let error = self.error("unknown-name", name.span, message, "is not known");
        let names = || members.iter().map(|member| &*member.name);
        let help = match closest(&name.text, names()) {
            Some(near) => format!("did you mean `{near}`?"),
            None => format!("it has: {}", names().collect::<Vec<_>>().join(", ")),
        };
        Err(self.report(error.help(help)))
    }

    /// The enumeration whose members a term holds, as far as that is known:
    /// expressions contain only their numbers.
    pub fn enumeration_of(&self, term: &Term) -> Option<Arc<str>> {
        if let Some(known) = &term.known {
            let Value::Members(members) = known else { return None };
            return members.items().first().map(|member| Arc::clone(&member.enumeration));
        }
        let of = |item: &Expr| match item.kind() {
            ExprKind::Variable(id) => self.enumerated.get(&id.index()),
            _ => None,
        };
        let items = term.run.as_ref()?.items.items();
        let first = of(items.first()?)?;
        items.iter().all(|item| of(item) == Some(first)).then(|| Arc::clone(first))
    }

    /// Refuses to compare members of different enumerations if one of them is
    /// in an event variable. The evaluator does so for known values.
    pub fn check_members(&mut self, operands: &[Operand]) -> Outcome {
        let [left, right] = operands else { return Ok(()) };
        if left.term.known.is_some() && right.term.known.is_some() {
            return Ok(());
        }
        let kinds = (self.enumeration_of(&left.term), self.enumeration_of(&right.term));
        let (Some(a), Some(b)) = kinds else { return Ok(()) };
        if a == b {
            return Ok(());
        }
        let message = "cannot compare members of different enumerations";
        let error = Diagnostic::error("invalid-value", message)
            .at(&left.origin, format!("is a member of `{a}`"))
            .at(&right.origin, format!("is a member of `{b}`"));
        Err(self.report(error))
    }

    /// `kind(number)`
    pub fn enumeration_value(
        &mut self,
        item: Item,
        operands: &[Operand],
        span: Span,
    ) -> Outcome<Term> {
        let members = self.session.members_of(item)?;
        let owner = self.session.enumeration(item)?.1.name.text.clone();
        let [operand] = operands else {
            let message = format!("`{owner}` takes one number, not {}", operands.len());
            return Err(self.fail("argument-count", span, message, "here"));
        };
        let known = self.known(&operand.term, span)?;
        let number = known.to_quantity().and_then(|quantity| quantity.to_si().single().copied());
        let found = number.and_then(|number| members.iter().find(|m| f64::from(m.value) == number));
        let Some(found) = found else {
            let message = format!("enumeration `{owner}` has no member with this number");
            let error = Diagnostic::error("unknown-name", message)
                .at(&operand.origin, format!("is {}", known.describe()));
            let list = members.iter().map(|member| format!("{} = {}", member.name, member.value));
            let help = format!("it has: {}", list.collect::<Vec<_>>().join(", "));
            return Err(self.report(error.help(help)));
        };
        let value = canonical(&members, found);
        Ok(Term { needs: Rc::clone(&operand.term.needs), ..Term::constant(value) })
    }
}

/// The first member with the number of this one.
pub(super) fn canonical(members: &[Member], member: &Member) -> Value {
    let first = members.iter().find(|other| other.value == member.value);
    Value::from(first.unwrap_or(member).clone())
}
