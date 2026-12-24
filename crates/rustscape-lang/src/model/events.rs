//! Events: when they happen and what they change.
//!
//! An event is a moment, a condition holds for some time. `edge` turns a
//! condition into the event that it becomes true. Both can be combined with
//! `&&`, `||` and `~`, within the limits of what still is an event.

use std::collections::HashMap;

use rustscape_ir::{BinaryOp, Diagnostic, Expr, ExprKind, Origin, Trigger, UnaryOp};

use super::elaborate::Elaborator;
use super::lowering::{Call, Operand};
use super::plan;
use super::report::{Outcome, Reported};
use super::scope::Binding;
use super::term::{Term, sizes};
use crate::syntax::Span;
use crate::syntax::ast::{
    self, Assignment, BinaryOperator, ExprKind as Kind, MemberClass, Target, UnaryOperator, When,
};

/// New values of event variables.
pub(super) type Updates = Vec<(Expr, Expr)>;

/// Who assigns event variables: a clause or a chart, by number, and where.
pub(super) type Writers = HashMap<usize, (usize, Origin)>;

/// A part of the condition of `when`.
#[derive(Debug)]
enum Moment {
    /// It happens at some moments.
    At(Trigger<Expr>),
    /// It is true except at some moments.
    Except(Trigger<Expr>),
    /// It holds for some time.
    While(Expr),
    /// It holds for some time, except at some moments.
    WhileExcept(Expr, Trigger<Expr>),
}

fn any(a: Trigger<Expr>, b: Trigger<Expr>) -> Trigger<Expr> {
    Trigger::Any(vec![a, b])
}

fn all(a: Trigger<Expr>, b: Trigger<Expr>) -> Trigger<Expr> {
    Trigger::All(vec![a, b])
}

impl Moment {
    /// Both at once.
    fn and(self, other: Self, origin: &Origin) -> Self {
        use Moment::{At, Except, While, WhileExcept};
        let joined = |a, b| Expr::new(ExprKind::Binary(BinaryOp::And, a, b), origin.clone());
        let given = |event, condition| Trigger::While(Box::new(event), condition);
        let unless = |event, other| Trigger::Unless(Box::new(event), Box::new(other));
        match (self, other) {
            (At(a), At(b)) => At(all(a, b)),
            (At(a), Except(b)) | (Except(b), At(a)) => At(unless(a, b)),
            (At(a), While(c)) | (While(c), At(a)) => At(given(a, c)),
            (At(a), WhileExcept(c, b)) | (WhileExcept(c, b), At(a)) => At(unless(given(a, c), b)),
            (Except(a), Except(b)) => Except(any(a, b)),
            (Except(a), While(c)) | (While(c), Except(a)) => WhileExcept(c, a),
            (Except(a), WhileExcept(c, b)) | (WhileExcept(c, b), Except(a)) => {
                WhileExcept(c, any(a, b))
            }
            (While(a), While(b)) => While(joined(a, b)),
            (While(a), WhileExcept(b, e)) | (WhileExcept(b, e), While(a)) => {
                WhileExcept(joined(a, b), e)
            }
            (WhileExcept(a, e), WhileExcept(b, f)) => WhileExcept(joined(a, b), any(e, f)),
        }
    }

    /// One of them, if that is an event or a condition.
    fn or(self, other: Self, origin: &Origin) -> Option<Self> {
        match (self, other) {
            (Self::At(a), Self::At(b)) => Some(Self::At(any(a, b))),
            (Self::Except(a), Self::Except(b)) => Some(Self::Except(all(a, b))),
            (Self::While(a), Self::While(b)) => {
                let either = ExprKind::Binary(BinaryOp::Or, a, b);
                Some(Self::While(Expr::new(either, origin.clone())))
            }
            _ => None,
        }
    }

    fn not(self, origin: &Origin) -> Option<Self> {
        match self {
            Self::At(event) => Some(Self::Except(event)),
            Self::While(condition) => {
                let not = ExprKind::Unary(UnaryOp::Not, condition);
                Some(Self::While(Expr::new(not, origin.clone())))
            }
            Self::Except(_) | Self::WhileExcept(..) => None,
        }
    }
}

/// Whether an expression uses `edge` or `initialevent`.
fn mentions_event(expr: &ast::Expr) -> bool {
    match &expr.kind {
        Kind::Name(name) => matches!(name.as_str(), "edge" | "initialevent"),
        Kind::Call(callee, _) => mentions_event(callee),
        Kind::Paren(inner) | Kind::Unary(_, inner) => mentions_event(inner),
        Kind::Binary(_, left, right) => mentions_event(left) || mentions_event(right),
        _ => false,
    }
}

impl<'p> Elaborator<'_, 'p> {
    /// The clause of a `when`.
    pub fn when(&mut self, when: &'p When) -> Outcome {
        let writer = self.next_writer();
        let mut cases = Vec::with_capacity(when.clauses.len());
        let mut failed = false;
        for clause in &when.clauses {
            let trigger = self.trigger(&clause.event);
            let updates = self.updates(&clause.updates, writer);
            match (trigger, updates) {
                (Ok(trigger), Ok(updates)) => cases.push((trigger, updates)),
                _ => failed = true,
            }
        }
        if failed {
            return Err(Reported);
        }
        let origin = self.origin(when.clauses.first().map_or(when.span, |c| c.event.span));
        self.plan.events.push(plan::Clause { cases, origin, led: false });
        Ok(())
    }

    /// Turns initial equations such as `n == value` into updates at the start
    /// event, because event variables are no unknowns of the equations.
    pub fn start_values(&mut self) {
        let plan = &mut self.plan;
        let held = |expr: &Expr| match expr.kind() {
            ExprKind::Variable(id) => {
                let id = id.index();
                (plan.variables[id].class == plan::VariableClass::Discrete).then_some(id)
            }
            _ => None,
        };
        let mut starts: Vec<(usize, (Expr, Expr), Origin)> = Vec::new();
        let mut others = Vec::with_capacity(plan.initial_equations.len());
        for equation in std::mem::take(&mut plan.initial_equations) {
            let plan::Scalar { left, right, origin, .. } = &equation;
            // `x == n` gives a value to `x` and not to the event variable `n`.
            if let Some(id) = held(left) {
                starts.push((id, (left.clone(), right.clone()), origin.clone()));
            } else if let Some(id) = held(right).filter(|_| !has_variables(left)) {
                starts.push((id, (right.clone(), left.clone()), origin.clone()));
            } else {
                others.push(equation);
            }
        }
        plan.initial_equations = others;
        // The clause that changes each event variable; there is only one.
        let mut changing: HashMap<usize, usize> = HashMap::new();
        for (position, clause) in plan.events.iter().enumerate() {
            for (target, _) in clause.cases.iter().flat_map(|(_, updates)| updates) {
                changing.extend(held_by(target).map(|id| (id, position)));
            }
        }
        let mut free = Updates::new();
        let mut place = None;
        let mut first: HashMap<usize, Origin> = HashMap::new();
        for (id, update, origin) in starts {
            let position = changing.get(&id);
            let clause = position.and_then(|position| self.plan.events.get_mut(*position));
            let other = match &clause {
                Some(clause) if clause.cases.iter().any(|(trigger, _)| at_start(trigger)) => {
                    let own = matches!(&clause.cases[0], (Trigger::Start, _)) && clause.led;
                    (!own).then(|| clause.origin.clone())
                }
                _ => None,
            };
            if let Some(other) = first.insert(id, origin.clone()).or(other) {
                let name = &self.plan.variables[id].name;
                let message = format!("`{name}` has several values at the start");
                let error = rustscape_ir::Diagnostic::error("conflicting-events", message)
                    .at(&origin, "is set here")
                    .at(&other, "and here");
                self.report(error);
                self.failed = true;
                continue;
            }
            match clause {
                Some(clause) if clause.led => clause.cases[0].1.push(update),
                Some(clause) => {
                    clause.cases.insert(0, (Trigger::Start, vec![update]));
                    clause.led = true;
                }
                None => {
                    place.get_or_insert(origin);
                    free.push(update);
                }
            }
        }
        if let Some(origin) = place {
            let cases = vec![(Trigger::Start, free)];
            self.plan.events.push(plan::Clause { cases, origin, led: true });
        }
    }

    /// The number of the next clause or chart.
    pub fn next_writer(&mut self) -> usize {
        self.plan.events.len() + self.plan.charts.len()
    }

    /// The event after `when`.
    fn trigger(&mut self, expr: &'p ast::Expr) -> Outcome<Trigger<Expr>> {
        match self.moment(expr)? {
            Moment::At(trigger) => Ok(trigger),
            moment => {
                let message = "`when` needs an event, not a condition";
                let label = match moment {
                    Moment::While(_) => "holds for some time",
                    _ => "is true whenever the event does not happen",
                };
                let error = self.error("not-an-event", expr.span, message, label);
                Err(self.report(error.help(
                    "write `edge(condition)` for the moment at which a condition becomes true",
                )))
            }
        }
    }

    fn moment(&mut self, expr: &'p ast::Expr) -> Outcome<Moment> {
        if !mentions_event(expr) {
            return self.condition(expr).map(Moment::While);
        }
        let origin = self.origin(expr.span);
        let combined = match &expr.kind {
            Kind::Paren(inner) => return self.moment(inner),
            Kind::Unary(UnaryOperator::Not, inner) => self.moment(inner)?.not(&origin),
            Kind::Binary(BinaryOperator::And | BinaryOperator::AndElements, left, right) => {
                let (left, right) = (self.moment(left), self.moment(right));
                Some(left?.and(right?, &origin))
            }
            Kind::Binary(BinaryOperator::Or | BinaryOperator::OrElements, left, right) => {
                let (left, right) = (self.moment(left), self.moment(right));
                left?.or(right?, &origin)
            }
            Kind::Name(name) if name == "initialevent" => return Ok(Moment::At(Trigger::Start)),
            Kind::Call(callee, arguments) => {
                if matches!(&callee.kind, Kind::Name(name) if name == "edge") {
                    return self.edge(arguments, expr.span);
                }
                if !arguments.is_empty() {
                    let message = "`initialevent` has no arguments";
                    return Err(self.fail("argument-count", expr.span, message, "here"));
                }
                return self.moment(callee);
            }
            _ => None,
        };
        combined.ok_or_else(|| {
            let message = "an event cannot be combined with a condition like this";
            let error = self.error("not-an-event", expr.span, message, "is no event");
            self.report(error.help(
                "events can be joined by `||`; `event && condition` and `event && ~other` are \
                 events too",
            ))
        })
    }

    /// `edge(condition)`
    fn edge(&mut self, arguments: &'p [ast::Argument], span: Span) -> Outcome<Moment> {
        let [argument] = arguments else {
            let message = format!("`edge` takes 1 argument, not {}", arguments.len());
            return Err(self.fail("argument-count", span, message, "here"));
        };
        if argument.name.is_some() {
            let message = "the argument of `edge` has no name";
            return Err(self.fail("argument-count", argument.span, message, "here"));
        }
        if mentions_event(&argument.value) {
            let message = "`edge` needs a condition, not an event";
            let label = "happens only for a moment";
            return Err(self.fail("type-mismatch", argument.span, message, label));
        }
        let condition = self.condition(&argument.value)?;
        Ok(Moment::At(Trigger::BecomesTrue(condition)))
    }

    /// A single condition as an expression.
    pub fn condition(&mut self, expr: &'p ast::Expr) -> Outcome<Expr> {
        let term = self.expr(expr)?;
        self.condition_of(term, expr.span)
    }

    pub fn condition_of(&mut self, term: Term, span: Span) -> Outcome<Expr> {
        if term.dims() != [1, 1] {
            let message = "a single condition is needed here";
            let error = self.error("size-mismatch", span, message, term.describe());
            return Err(self.report(error.help("use `all` or `any` to combine the elements")));
        }
        self.truths(term, span)?.into_items().pop().ok_or(Reported)
    }

    /// The elements of a term as conditions.
    pub fn truths(&mut self, term: Term, span: Span) -> Outcome<crate::value::Array<Expr>> {
        let origin = self.origin(span);
        let mut call = Call {
            evaluator: &mut self.evaluator,
            name: "logical",
            operands: &[Operand { term, origin: origin.clone() }],
            origin: &origin,
            consulted: std::collections::BTreeSet::new(),
        };
        let truths = call.truths(0);
        let consulted = call.consulted;
        self.settle(&consulted);
        truths.map_err(|problem| self.problem(problem, span, std::slice::from_ref(&origin)))
    }

    /// Assignments that take effect together. `writer` tells which clause or
    /// chart makes them.
    pub fn updates(&mut self, list: &'p [Assignment], writer: usize) -> Outcome<Updates> {
        let mut updates = Updates::new();
        let mut assigned: HashMap<usize, Origin> = HashMap::new();
        let mut failed = false;
        for assignment in list {
            failed |= self.update(assignment, writer, &mut assigned, &mut updates).is_err();
        }
        if failed { Err(Reported) } else { Ok(updates) }
    }

    fn update(
        &mut self,
        assignment: &'p Assignment,
        writer: usize,
        assigned: &mut HashMap<usize, Origin>,
        updates: &mut Updates,
    ) -> Outcome {
        let span = assignment.value.span;
        let several: Vec<Option<(Term, Span)>> = match &assignment.target {
            Target::Name(name) => vec![Some((self.event_variable(name)?, name.span))],
            Target::Element(name, index) => {
                let term = self.event_variable(name)?;
                let origin = self.origin(name.span);
                let term = self.index(&Operand { term, origin }, index, name.span)?;
                vec![Some((term, name.span))]
            }
            Target::List(names) => names
                .iter()
                .map(|name| match name {
                    None => Ok(None),
                    Some(name) => Ok(Some((self.event_variable(name)?, name.span))),
                })
                .collect::<Outcome<_>>()?,
            Target::Other(expr) => {
                let message = "an event assigns variables of its own component";
                return Err(self.fail("not-discrete", expr.span, message, "is something else"));
            }
        };
        let values = match several.as_slice() {
            [_] => vec![self.expr(&assignment.value)?],
            _ => self.results(&assignment.value, several.len())?,
        };
        for (target, value) in several.into_iter().zip(values) {
            let Some((target, at)) = target else { continue };
            self.assign(&target, at, &value, span, updates)?;
            self.claim(&target, at, writer, assigned)?;
        }
        Ok(())
    }

    /// A variable that events may assign.
    fn event_variable(&mut self, name: &'p ast::Name) -> Outcome<Term> {
        let Some(id) = self.visible(&name.text) else {
            let error = self.unknown_member(name);
            return Err(self.report(error));
        };
        let entry = &self.entries[id];
        if entry.class != MemberClass::Variables || !entry.attributes.event {
            let declared = self.declared_at(id);
            let message =
                format!("`{}` cannot be assigned because it is no event variable", name.text);
            let error = self
                .error("not-discrete", name.span, message, "is assigned here")
                .at(&declared, "declared here");
            return Err(self.report(error.help("declare it in `variables (Event = true)`")));
        }
        match self.entry(id)? {
            Binding::Value(term) => Ok(term),
            _ => Err(Reported),
        }
    }

    /// Checks a new value and adds it for each element.
    fn assign(
        &mut self,
        target: &Term,
        at: Span,
        value: &Term,
        span: Span,
        updates: &mut Updates,
    ) -> Outcome {
        let places = [self.origin(at), self.origin(span)];
        self.check_kept_members(target, value, &places)?;
        let variables = self.run(target, at)?;
        let run = self.run(value, span)?;
        let (values, unit) = super::term::Run::clone(&run).into_numbers(&places[1]);
        let (variables, wanted) = super::term::Run::clone(&variables).into_numbers(&places[0]);
        let (dims, found) = (variables.dims(), values.dims());
        if dims != found && values.single().is_none() {
            let message = format!("sizes {} and {} do not match", sizes(dims), sizes(found));
            let error = self
                .error("size-mismatch", at, message, format!("is {}", sizes(dims)))
                .at(&places[1], format!("is {}", sizes(found)));
            return Err(self.report(error));
        }
        let point = |unit: &rustscape_units::Unit| {
            crate::value::Measure::new(unit.clone(), rustscape_units::Temperature::Absolute)
        };
        let fits =
            self.evaluator.commensurate("assign between", (0, 1), &point(&wanted), &point(&unit));
        fits.map_err(|problem| self.problem(problem, span, &places))?;
        self.warnings(span, &places);
        for (position, variable) in variables.items().iter().enumerate() {
            let value = values.single().unwrap_or_else(|| &values.items()[position]);
            updates.push((variable.clone(), value.clone()));
        }
        Ok(())
    }

    /// Checks that a variable for members of an enumeration gets one of them,
    /// as far as that is known.
    fn check_kept_members(&mut self, target: &Term, value: &Term, places: &[Origin; 2]) -> Outcome {
        let Some(wanted) = self.enumeration_of(target) else { return Ok(()) };
        let found = self.enumeration_of(value);
        if found.as_ref() == Some(&wanted) || found.is_none() && value.known.is_none() {
            return Ok(());
        }
        let label = match found {
            Some(found) => format!("is a member of `{found}`"),
            None => format!("is {}", value.describe()),
        };
        let error = Diagnostic::error("type-mismatch", "an event variable keeps its enumeration")
            .at(&places[1], label)
            .at(&places[0], format!("holds a member of `{wanted}`"));
        Err(self.report(error))
    }

    /// Notes who assigns a variable. Two assignments at one moment, or two
    /// independent clauses, would make its value depend on their order.
    fn claim(
        &mut self,
        target: &Term,
        at: Span,
        writer: usize,
        assigned: &mut HashMap<usize, Origin>,
    ) -> Outcome {
        let origin = self.origin(at);
        let run = self.run(target, at)?;
        for item in run.items.items() {
            let ExprKind::Variable(id) = item.kind() else { continue };
            let id = id.index();
            let name = self.plan.variables[id].name.clone();
            if let Some(first) = assigned.insert(id, origin.clone()) {
                let message = format!("`{name}` is assigned twice at one event");
                let error = self.error("assigned-twice", at, message, "assigned again here");
                return Err(self.report(error.at(&first, "assigned here")));
            }
            let (first, place) =
                self.writers.entry(id).or_insert_with(|| (writer, origin.clone())).clone();
            if first != writer {
                let message = format!("`{name}` is updated by independent events");
                let error = self
                    .error("conflicting-events", at, message, "updated again here")
                    .at(&place, "updated here");
                let help = "make them branches of one `when`, so that their priority is defined";
                return Err(self.report(error.help(help)));
            }
        }
        Ok(())
    }
}

fn held_by(target: &Expr) -> Option<usize> {
    match target.kind() {
        ExprKind::Variable(id) => Some(id.index()),
        _ => None,
    }
}

/// Whether an event can happen at the start.
fn at_start(trigger: &Trigger<Expr>) -> bool {
    match trigger {
        Trigger::Start | Trigger::Timer(..) | Trigger::End | Trigger::Point => true,
        Trigger::BecomesTrue(_) => false,
        Trigger::Crosses(crossing) => !crossing.from_zero,
        Trigger::Any(list) | Trigger::All(list) => list.iter().any(at_start),
        Trigger::While(event, _) | Trigger::Unless(event, _) => at_start(event),
    }
}

fn has_variables(expr: &Expr) -> bool {
    let found = std::cell::Cell::new(false);
    let _ = Expr::rename(std::slice::from_ref(expr), |name| {
        let fixed = matches!(name.kind(), ExprKind::Parameter(_) | ExprKind::DomainParameter(..));
        found.set(found.get() || !fixed);
        name.clone()
    });
    found.get()
}
