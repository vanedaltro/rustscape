//! Faults that a component states, and what happens if one is chosen.
//!
//! A chosen fault becomes a mode chart with its name. While it is `faulty`, its
//! equations take the place of those with the same names, parameters have the
//! values that it gives them, and so do intermediates. A fault that is not
//! chosen adds nothing to the model, only a note for tools.

use std::cell::RefCell;
use std::collections::{BTreeMap, HashMap};
use std::rc::Rc;

use rustscape_ir::{
    BinaryOp, Diagnostic, Expr, ExprKind, FAULT_MODES, FaultEnd, FaultParameter, FaultStart,
    Origin, Priority, StatedFault, UnaryOp, fault_mode_count, fault_transitions,
};
use rustscape_units::Unit;

use super::attributes::Place;
use super::choice::{Choice, RESERVED, some_of};
use super::elaborate::{Elaborator, Placed};
use super::equations::{Check, Relations, guarded};
use super::events::Updates;
use super::inside::array_of;
use super::plan::{self, Parameter, Variable, VariableClass};
use super::report::{Outcome, Reported};
use super::scope::{Binding, Frame, Scope, Slot, element_names};
use super::term::{Run, Term, Varies, number, quantity};
use crate::spelling::closest;
use crate::syntax::ast::{self, Argument, Assignment, Fault, MemberClass, Name, Statement, Target};
use crate::syntax::{Span, SyntaxKind};
use crate::value::Array;

/// The size of a fault that grows, from zero to one.
const SEVERITY: &str = "severity";

/// The value just before the fault began.
const FROZEN: &str = "frozen";

/// Entries of `Plan::parameters` that belong to no member.
const NO_MEMBER: usize = usize::MAX;

/// An equation section's statement that has a name.
#[derive(Debug, Clone)]
pub(super) struct Label<'p> {
    pub name: &'p Name,
    pub layer: usize,
    /// Its position among the equations.
    pub position: usize,
    pub initial: bool,
}

/// A fault that was chosen.
#[derive(Debug)]
pub(super) struct Active<'p> {
    fault: &'p Fault,
    layer: usize,
    choice: Choice,
    /// The variable with the number of its mode.
    state: Expr,
    /// The names that its text can use, once they are needed.
    frame: Option<Scope<'p>>,
    /// What happens when it begins.
    entry: Updates,
}

/// New values that active faults give to a parameter.
#[derive(Debug, Clone)]
pub(super) struct Moved {
    items: Vec<Expr>,
    unit: Unit,
}

fn joined(op: BinaryOp, a: Expr, b: Expr) -> Expr {
    let origin = a.origin().clone();
    Expr::new(ExprKind::Binary(op, a, b), origin)
}

fn not(condition: Expr) -> Expr {
    let origin = condition.origin().clone();
    Expr::new(ExprKind::Unary(UnaryOp::Not, condition), origin)
}

fn select(condition: &Expr, yes: Expr, no: Expr) -> Expr {
    let origin = yes.origin().clone();
    Expr::new(ExprKind::Select(condition.clone(), yes, no), origin)
}

/// Whether a chart is in its second mode, which is `faulty`.
fn is_faulty(state: &Expr) -> Expr {
    joined(BinaryOp::Equal, state.clone(), number(1.0, state.origin()))
}

impl<'p> Elaborator<'_, 'p> {
    /// What tools show of the faults of this component.
    pub fn stated_faults(&self) -> Vec<StatedFault> {
        let text = |comments: &[ast::Comment]| {
            let lines: Vec<&str> = comments.iter().map(|comment| comment.text.as_str()).collect();
            lines.join(" ").trim().to_owned()
        };
        let stated = self.faults.iter().map(|Placed { item: fault, layer, .. }| {
            let source = &self.session.index.files[self.layers[*layer]];
            let parameter = |member: &ast::Member| {
                let Target::Name(name) = &member.target else { return None };
                let default = member.value.as_ref();
                Some(FaultParameter {
                    name: name.text.clone(),
                    default: default.map_or("", |own| source.parse.text(own.span)).to_owned(),
                    description: member.comment.as_ref().map_or("", |own| &own.text).to_owned(),
                })
            };
            StatedFault {
                name: fault.name.text.clone(),
                description: text(&fault.description),
                parameters: fault.parameters.iter().filter_map(parameter).collect(),
                grows: grows(source, fault),
                origin: source.parse.origin(fault.name.span),
            }
        });
        stated.collect()
    }

    /// Checks the names of all faults and declares a variable for each one that
    /// is chosen, with the number of its mode.
    pub fn declare_faults(&mut self) {
        let faults = self.faults.clone();
        self.plan.faults = self.stated_faults();
        let mut names: HashMap<&str, Origin> = HashMap::new();
        for Placed { item: fault, layer, scope } in &faults {
            let result = self.within(*layer, scope.clone(), |this| {
                let place = this.origin(fault.name.span);
                let member = this.visible(&fault.name.text).map(|id| this.declared_at(id));
                let chart = this.modes.get(fault.name.text.as_str()).map(|(_, at)| at.clone());
                let first = names.insert(&fault.name.text, place).or(member).or(chart);
                let Some(first) = first else { return this.check_fault(fault) };
                let message = format!("`{}` is declared twice", fault.name.text);
                let error =
                    this.error("duplicate-name", fault.name.span, message, "declared again here");
                Err(this.report(error.at(&first, "first declared here")))
            });
            self.note(result);
        }
        for choice in &self.given.faults {
            if choice.path.len() == 1 {
                let result = self.declare_choice(choice, &faults);
                self.note(result);
            }
        }
    }

    /// Checks what does not depend on whether the fault is chosen.
    fn check_fault(&mut self, fault: &'p Fault) -> Outcome {
        for member in &fault.parameters {
            let Target::Name(name) = &member.target else {
                let message = "a parameter of a fault has a single name";
                return Err(self.fail("invalid-name", member.span, message, "is something else"));
            };
            if RESERVED.contains(&name.text.as_str()) || [SEVERITY, FROZEN].contains(&&*name.text) {
                let message = format!("`{}` has a meaning in every fault", name.text);
                let label = "cannot be the name of a parameter";
                return Err(self.fail("invalid-name", name.span, message, label));
            }
        }
        if fault.changes.is_empty() && fault.equations.iter().all(|own| own.items.is_empty()) {
            let message = format!("the fault `{}` changes nothing", fault.name.text);
            let error = self.error("empty-fault", fault.name.span, message, "has no effect");
            let help = "give it `equations` with named statements, or `changes`";
            return Err(self.report(error.help(help)));
        }
        Ok(())
    }

    fn declare_choice(&mut self, choice: &Choice, faults: &[Placed<'p, Fault>]) -> Outcome {
        self.reached.insert(choice.name.clone());
        let wanted = &choice.path[0];
        let found = faults.iter().find(|placed| placed.item.name.text == *wanted);
        let Some(Placed { item: fault, layer, .. }) = found else {
            let names: Vec<&str> = faults.iter().map(|own| own.item.name.text.as_str()).collect();
            let owner =
                match choice.name.strip_suffix(wanted.as_str()).map(|o| o.trim_end_matches('.')) {
                    Some("") | None => {
                        self.session.index.files[self.layers[self.layers.len() - 1]].name.clone()
                    }
                    Some(path) => path.to_owned(),
                };
            let message = format!("`{owner}` has no fault `{wanted}`");
            let error = Diagnostic::error("unknown-fault", message);
            let error = error.at(&choice.origin(), "is chosen here");
            let near = closest(wanted, names.iter().copied());
            return Err(self.report(match near {
                Some(near) => error.help(format!("did you mean `{near}`? {}", some_of(&names))),
                None if names.is_empty() => error.help(format!("`{owner}` states no faults")),
                None => error.help(format!("faults of `{owner}`, {}", some_of(&names))),
            }));
        };
        let at = choice.origin();
        let state = self.plan.variable(Variable {
            name: wanted.clone(),
            unit: Unit::one(),
            class: VariableClass::Discrete,
            initial: Some((number(0.0, &at), Priority::High)),
            nominal: None,
            bounds: None,
            origin: at,
        });
        self.active.push(Active {
            fault,
            layer: *layer,
            choice: choice.clone(),
            state,
            frame: None,
            entry: Updates::new(),
        });
        Ok(())
    }

    /// The faults that are chosen in a part.
    pub fn faults_of_part(&mut self, part: &str) -> Vec<Choice> {
        let mut found = Vec::new();
        for choice in &self.given.faults {
            if choice.path.len() > 1 && choice.path[0] == part {
                self.reached.insert(choice.name.clone());
                found.push(Choice { path: choice.path[1..].to_vec(), ..choice.clone() });
            }
        }
        found
    }

    /// Reports chosen faults of parts that do not exist.
    pub fn check_fault_parts(&mut self) {
        if self.failed {
            return;
        }
        for choice in &self.given.faults {
            if self.reached.contains(&choice.name) {
                continue;
            }
            let part = &choice.path[0];
            let array = self.arrays.contains_key(part.as_str())
                || self.plan.children.iter().any(|child| array_of(&child.name) == part);
            let error = Diagnostic::error("unknown-name", format!("there is no part `{part}`"));
            let error = error.at(&choice.origin(), "is not known");
            let children = self.plan.children.iter().map(|child| child.name.as_str());
            let error = match closest(part, children) {
                _ if array => {
                    error.help(format!("`{part}` is an array; name one part, as in `{part}(1)`"))
                }
                Some(near) => error.help(format!("did you mean `{near}`?")),
                None => error,
            };
            self.failed = true;
            self.report(error);
        }
    }

    /// Runs `step` where the text of a chosen fault is.
    fn in_fault<T>(
        &mut self,
        fault: usize,
        step: impl FnOnce(&mut Self) -> Outcome<T>,
    ) -> Outcome<T> {
        let layer = self.active[fault].layer;
        let scope = match &self.active[fault].frame {
            Some(scope) => scope.clone(),
            None => self.fault_frame(fault)?,
        };
        let outer = self.fault.replace(fault);
        let result = self.within(layer, scope, step);
        self.fault = outer;
        result
    }

    /// The names of a fault: its parameters and `severity`.
    fn fault_frame(&mut self, position: usize) -> Outcome<Scope<'p>> {
        let Active { fault, layer, choice, .. } = &self.active[position];
        let (fault, layer, choice) = (*fault, *layer, choice.clone());
        let mut names: HashMap<&'p str, Slot<'p>> = HashMap::new();
        let mut failed = false;
        for (name, _) in &choice.parameters {
            let known = |member: &ast::Member| matches!(&member.target, Target::Name(own) if own.text == *name);
            if fault.parameters.iter().any(known) {
                continue;
            }
            let own = fault.parameters.iter().filter_map(|member| match &member.target {
                Target::Name(name) => Some(name.text.as_str()),
                _ => None,
            });
            let names: Vec<&str> = own.collect();
            let message = format!("the fault `{}` has no parameter `{name}`", choice.name);
            let error = Diagnostic::error("unknown-name", message);
            let error = error.at(&choice.origin(), "is given here");
            failed = true;
            self.report(match closest(name, names.iter().copied()) {
                Some(near) => error.help(format!("did you mean `{near}`?")),
                None => error.help(some_of(&names)),
            });
        }
        for member in &fault.parameters {
            let term = self.within(layer, None, |this| this.fault_parameter(member, &choice));
            match (term, &member.target) {
                (Ok(term), Target::Name(name)) => {
                    names.insert(&name.text, Slot::Ready(term));
                }
                _ => failed = true,
            }
        }
        let severity = self.severity(position, &choice);
        match severity {
            Ok(severity) => {
                names.insert(SEVERITY, Slot::Ready(severity));
            }
            Err(Reported) => failed = true,
        }
        if failed {
            return Err(Reported);
        }
        let frame = Frame { names: RefCell::new(names), outer: None, idle: false };
        let scope = Some(Rc::new(frame));
        self.active[position].frame = Some(scope.clone());
        Ok(scope)
    }

    /// A parameter of a fault becomes one of the component with the name of the
    /// fault in front.
    fn fault_parameter(&mut self, member: &'p ast::Member, choice: &Choice) -> Outcome<Term> {
        let Target::Name(name) = &member.target else { return Err(Reported) };
        let Some(value) = &member.value else {
            let message = "a parameter of a fault needs a value";
            return Err(self.fail("no-value", member.span, message, "is declared without one"));
        };
        let default = self.expr(value)?;
        if default.varies != Varies::Never {
            let message = "a parameter may depend only on other parameters";
            return Err(self.fail("not-fixed", value.span, message, "varies during the run"));
        }
        let at = self.origin(name.span);
        let run = self.run(&default, value.span)?;
        let (mut items, unit) = Run::clone(&run).into_numbers(&at);
        if let Some((_, text)) = choice.parameters.iter().find(|(own, _)| *own == name.text) {
            let of = format!("{}.{}", choice.name, name.text);
            let file = self.file_index();
            let (given, place) = self.session.constant(file, &of, text)?;
            let found = Run::constants(&given, &place).map(|run| run.into_numbers(&place));
            match found {
                Some((given, found))
                    if given.dims() == items.dims() && found.is_commensurate(&unit) =>
                {
                    items = given;
                }
                _ => {
                    let message = format!("`{of}` cannot have this value");
                    let error = Diagnostic::error("unit-mismatch", message)
                        .at(&place, format!("is {}", given.describe()))
                        .at(&at, format!("is declared as {}", default.describe()));
                    return Err(self.report(error));
                }
            }
        }
        let dims = items.dims().to_vec();
        let built = format!("{}.{}", choice.path[0], name.text);
        let mut parameters = Vec::with_capacity(items.len());
        for (name, default) in element_names(&built, &dims).into_iter().zip(items.items()) {
            let (default, unit, origin) = (default.clone(), unit.clone(), at.clone());
            let own = Parameter { member: NO_MEMBER, name, unit, default, origin };
            parameters.push(self.plan.parameter(own));
        }
        let run = Run { items: Array::build(dims, parameters), unit: Some(unit) };
        Ok(Term::running(run, Varies::Never))
    }

    /// A number of seconds that can be changed between runs.
    fn instant(&mut self, choice: &Choice, name: &str, value: f64) -> Expr {
        let at = choice.origin();
        let second = second();
        self.plan.parameter(Parameter {
            member: NO_MEMBER,
            name: format!("{}.{name}", choice.path[0]),
            unit: second.clone(),
            default: quantity(value, &second, &at),
            origin: at,
        })
    }

    /// How large the fault is: one, or what has grown since it began.
    fn severity(&mut self, position: usize, choice: &Choice) -> Outcome<Term> {
        let at = choice.origin();
        let one = number(1.0, &at);
        let scalar = |item: Expr, varies| {
            Ok(Term::running(Run { items: Array::scalar(item), unit: Some(Unit::one()) }, varies))
        };
        let Some(growth) = choice.growth else { return scalar(one, Varies::Never) };
        let source = &self.session.index.files[self.layers[self.active[position].layer]];
        if !grows(source, self.active[position].fault) {
            let message = format!("the fault `{}` has no size that could grow", choice.name);
            let error = Diagnostic::error("invalid-fault", message).at(&at, "has `growth`");
            return Err(self.report(error.help("a fault can grow if its text uses `severity`")));
        }
        let duration = self.instant(choice, "growth", growth);
        let zero = quantity(0.0, &second(), &at);
        let check = Check {
            condition: joined(BinaryOp::Greater, duration.clone(), zero.clone()),
            message: format!("the growth of the fault `{}` must be positive", choice.name),
            action: rustscape_ir::Action::Error,
        };
        self.plan.checks.push((check, true));
        let began = self.hidden(position, "began", &second(), &at);
        let time = Expr::new(ExprKind::Time, at.clone());
        self.active[position].entry.push((began.clone(), time.clone()));
        let passed = joined(BinaryOp::Subtract, time, began);
        let grown = joined(BinaryOp::Divide, passed.clone(), duration.clone());
        let growing = joined(BinaryOp::Less, passed, duration);
        scalar(select(&growing, grown, one), Varies::Always)
    }

    /// A variable that holds a value from the moment at which a fault begins.
    fn hidden(&mut self, position: usize, what: &str, unit: &Unit, at: &Origin) -> Expr {
        let count = self.active[position].entry.len();
        let name = format!("{}.{what}{count}#", self.active[position].choice.path[0]);
        self.plan.variable(Variable {
            name,
            unit: unit.clone(),
            class: VariableClass::Discrete,
            initial: Some((quantity(0.0, unit, at), Priority::High)),
            nominal: None,
            bounds: None,
            origin: at.clone(),
        })
    }

    /// `frozen(x)`, unless something else has this name.
    pub fn frozen(
        &mut self,
        name: &str,
        arguments: &'p [Argument],
        span: Span,
    ) -> Option<Outcome<Term>> {
        let position = self.fault.filter(|_| name == FROZEN && self.calls.is_empty())?;
        if self.is_local(name) {
            return None;
        }
        Some(self.frozen_value(position, arguments, span))
    }

    fn frozen_value(
        &mut self,
        position: usize,
        arguments: &'p [Argument],
        span: Span,
    ) -> Outcome<Term> {
        let [argument] = arguments else {
            let message = format!("`{FROZEN}` takes 1 argument, not {}", arguments.len());
            return Err(self.fail("argument-count", span, message, "here"));
        };
        let term = self.expr(&argument.value)?;
        let run = self.run(&term, argument.value.span)?;
        let at = self.origin(span);
        let (items, unit) = Run::clone(&run).into_numbers(&at);
        let mut held = Vec::with_capacity(items.len());
        for item in items.items() {
            let own = self.hidden(position, FROZEN, &unit, &at);
            self.active[position].entry.push((own.clone(), item.clone()));
            held.push(own);
        }
        let run = Run { items: Array::build(items.dims().to_vec(), held), unit: Some(unit) };
        Ok(Term::running(run, Varies::AtEvents))
    }

    /// The value of an intermediate with what active faults make of it.
    pub fn faulty_intermediate(&mut self, id: usize, healthy: Term) -> Outcome<Term> {
        let mut now = healthy;
        for position in 0..self.active.len() {
            for change in &self.active[position].fault.changes {
                if self.changed_member(position, change)? != id {
                    continue;
                }
                let (name, span) = (self.entries[id].name, change.value.span);
                let new = self.in_fault(position, |this| {
                    this.with_value(name, now.clone(), |this| this.expr(&change.value))
                })?;
                let old = self.run(&now, span)?;
                let new = self.run(&new, span)?;
                let at = self.origin(span);
                let old = Run::clone(&old).into_numbers(&at);
                let moved = self.moved(position, change, old, &new)?;
                let items = Array::build(now.dims().to_vec(), moved.items);
                let run = Run { items, unit: Some(moved.unit) };
                now = Term::running(run, Varies::Always);
            }
        }
        Ok(now)
    }

    /// The member that a change is about.
    fn changed_member(&mut self, position: usize, change: &'p Assignment) -> Outcome<usize> {
        let layer = self.active[position].layer;
        self.within(layer, None, |this| {
            let Target::Name(name) = &change.target else {
                let message = "a fault changes whole parameters and intermediates";
                return Err(this.fail("invalid-name", change.span, message, "is something else"));
            };
            let Some(id) = this.visible(&name.text) else {
                let error = this.unknown_member(name);
                return Err(this.report(error));
            };
            let class = this.entries[id].class;
            if matches!(class, MemberClass::Parameters | MemberClass::Intermediates) {
                return Ok(id);
            }
            let message = format!("a fault cannot change `{}`", name.text);
            let declared = this.declared_at(id);
            let error = this.error("not-a-parameter", name.span, message, "is no parameter");
            let help = "`changes` is for parameters and intermediates; replace a named equation to \
                        change a variable";
            Err(this.report(error.at(&declared, "declared here").help(help)))
        })
    }

    /// Runs `step` where a name has another value.
    fn with_value<T>(
        &mut self,
        name: &'p str,
        value: Term,
        step: impl FnOnce(&mut Self) -> Outcome<T>,
    ) -> Outcome<T> {
        let names = RefCell::new(HashMap::from([(name, Slot::Ready(value))]));
        // The parameters of the fault are nearer than those of the component.
        let inner = self.scope.clone();
        let hidden = inner.as_ref().is_some_and(|own| own.names.borrow().contains_key(name));
        if hidden {
            return step(self);
        }
        self.scope = Some(Rc::new(Frame { names, outer: inner.clone(), idle: self.idle }));
        let result = step(self);
        self.scope = inner;
        result
    }

    /// Joins the value that a fault gives with the one before it.
    fn moved(
        &mut self,
        position: usize,
        change: &Assignment,
        (old, unit): (Array<Expr>, Unit),
        new: &Run,
    ) -> Outcome<Moved> {
        let at = self.origin(change.value.span);
        let (new, found) = new.clone().into_numbers(&at);
        let fits = new.dims() == old.dims() || new.single().is_some();
        if !fits || !found.is_commensurate(&unit) {
            let message = "a fault gives this another size or unit";
            let label =
                format!("has unit {found} and {} values, not {unit} and {}", new.len(), old.len());
            return Err(self.fail("unit-mismatch", change.value.span, message, label));
        }
        let faulty = is_faulty(&self.active[position].state);
        let all = new.items().iter().cycle().zip(old.items());
        let items = all.map(|(new, old)| select(&faulty, new.clone(), old.clone())).collect();
        Ok(Moved { items, unit })
    }

    /// Collects the values that faults give to parameters. The last of several
    /// sees what those before it made of the parameter.
    fn move_parameters(&mut self) {
        let mut now: BTreeMap<usize, Moved> = BTreeMap::new();
        for position in 0..self.active.len() {
            for change in &self.active[position].fault.changes {
                let result = self.move_parameter(position, change, &mut now);
                self.note(result);
            }
        }
        for (id, moved) in now {
            let Ok(Binding::Value(term)) = self.entry(id) else { continue };
            let Some(run) = &term.run else { continue };
            let pairs = run.items.items().iter().cloned().zip(moved.items);
            self.plan.changes.extend(pairs);
            if self.settled.contains(&id) {
                let (name, declared) = (self.entries[id].name, self.declared_at(id));
                let message = format!("no fault can change `{name}`, which decides the structure");
                let error = Diagnostic::error("fixed-parameter", message)
                    .at(&declared, "its value was used to build the model")
                    .help("sizes, conditions around sections and values of parts depend on it");
                self.failed = true;
                self.report(error);
            }
        }
    }

    fn move_parameter(
        &mut self,
        position: usize,
        change: &'p Assignment,
        now: &mut BTreeMap<usize, Moved>,
    ) -> Outcome {
        let id = self.changed_member(position, change)?;
        if self.entries[id].class != MemberClass::Parameters {
            return Ok(());
        }
        let Binding::Value(term) = self.entry(id)? else { return Err(Reported) };
        let Some(run) = &term.run else {
            let name = self.entries[id].name;
            let message = format!("no fault can change `{name}`, which is no adjustable number");
            let label = format!("is {}", term.describe());
            return Err(self.fail("fixed-parameter", change.span, message, label));
        };
        let dims = run.items.dims().to_vec();
        let old = match now.get(&id) {
            Some(moved) => (Array::build(dims, moved.items.clone()), moved.unit.clone()),
            None => (run.items.clone(), run.unit.clone().unwrap_or_else(Unit::one)),
        };
        let name = self.entries[id].name;
        let current = Run { items: old.0.clone(), unit: Some(old.1.clone()) };
        let value = Term::running(current, Varies::Always);
        let new = self.in_fault(position, |this| {
            this.with_value(name, value, |this| {
                let term = this.expr(&change.value)?;
                this.run(&term, change.value.span)
            })
        })?;
        let layer = self.active[position].layer;
        let moved = self.within(layer, None, |this| this.moved(position, change, old, &new))?;
        now.insert(id, moved);
        Ok(())
    }

    /// The statements that take the place of named ones, by position among the
    /// equations, and assertions that hold only during a fault.
    #[allow(clippy::type_complexity)] // It is used once.
    fn replacements(
        &mut self,
    ) -> (BTreeMap<usize, Vec<(usize, &'p Statement)>>, Vec<(usize, &'p Statement)>) {
        let mut found: BTreeMap<usize, Vec<(usize, &'p Statement)>> = BTreeMap::new();
        let mut others = Vec::new();
        for position in 0..self.active.len() {
            let (fault, layer) = (self.active[position].fault, self.active[position].layer);
            for block in &fault.equations {
                let result = self.within(layer, None, |this| {
                    if this.read_attributes(&block.attributes, Place::Equations).initial {
                        let message = "a fault has no initial equations";
                        return Err(this.fail("misplaced", block.span, message, "are initial"));
                    }
                    Ok(())
                });
                self.note(result);
                for statement in &block.items {
                    let named = match statement {
                        Statement::Named(named) => named,
                        Statement::Assert(_) => {
                            others.push((position, statement));
                            continue;
                        }
                        other => {
                            let span = super::definitions::statement_span(other);
                            self.failed = true;
                            self.within(layer, None, |this| {
                                let message = "a fault does not say which equation this replaces";
                                let error = this.error("unnamed-equation", span, message, "here");
                                this.report(
                                    error.help("give both the same name, as in `law : v == i*R`"),
                                )
                            });
                            continue;
                        }
                    };
                    let result = self.within(layer, None, |this| this.replaced(&named.name));
                    let Some(place) = self.note(result) else { continue };
                    let list = found.entry(place).or_default();
                    if list.iter().any(|(other, _)| *other == position) {
                        self.failed = true;
                        self.within(layer, None, |this| {
                            let message = format!("`{}` is replaced twice", named.name.text);
                            this.fail("duplicate-name", named.name.span, message, "again here")
                        });
                        continue;
                    }
                    list.push((position, &named.statement));
                }
            }
        }
        (found, others)
    }

    /// The position of the statement with a name.
    fn replaced(&mut self, name: &'p Name) -> Outcome<usize> {
        let layer = self.layer;
        let visible = |label: &&Label<'_>| label.layer <= layer;
        let found = self.labels.iter().filter(visible).find(|label| label.name.text == name.text);
        if let Some(label) = found {
            if !label.initial {
                return Ok(label.position);
            }
            let message = "a fault cannot replace an initial equation";
            return Err(self.fail("misplaced", name.span, message, "names one"));
        }
        let names: Vec<&str> =
            self.labels.iter().filter(visible).map(|label| label.name.text.as_str()).collect();
        let message = format!("there is no statement with the name `{}`", name.text);
        let error = self.error("unknown-name", name.span, message, "is not known");
        Err(self.report(match closest(&name.text, names.iter().copied()) {
            Some(near) => error.help(format!("did you mean `{near}`?")),
            None if names.is_empty() => error
                .help("write a name before an equation of the component, as in `law : v == i*R`"),
            None => error.help(some_of(&names)),
        }))
    }

    /// Whether faults replace the statement at a position. These are left to
    /// [`Elaborator::add_faults`].
    pub fn prepare_faults(&mut self) -> Replacements<'p> {
        if self.active.is_empty() {
            return Replacements::default();
        }
        let (statements, assertions) = self.replacements();
        Replacements { statements, assertions }
    }

    /// Adds the charts of all chosen faults, with the statements that they
    /// replace and what takes their place.
    pub fn add_faults(&mut self, replacements: &Replacements<'p>) {
        if self.active.is_empty() {
            return;
        }
        self.move_parameters();
        let count = self.active.len();
        let mut own: Vec<[Relations; 2]> = (0..count).map(|_| Default::default()).collect();
        for (position, statement) in &replacements.assertions {
            let mut found = Relations::default();
            let result = self.in_fault(*position, |this| {
                this.statement(statement, &mut found)?;
                this.is_about_parameters(statement)
            });
            // A parameter with a wrong value is a mistake before the fault begins, too.
            if self.note(result) == Some(true) {
                self.plan.checks.extend(found.checks.into_iter().map(|check| (check, false)));
            } else {
                own[*position][1].checks.extend(found.checks);
            }
        }
        for (place, list) in &replacements.statements {
            let (Placed { item, layer, scope }, _) = self.equations[*place].clone();
            let mut healthy = Relations::default();
            let result = self.within(layer, scope, |this| this.statement(item, &mut healthy));
            let mut result = result.map(|()| healthy.equations.len());
            let mut others = Vec::new();
            for (position, statement) in list {
                let mut found = Relations::default();
                let one = self.in_fault(*position, |this| this.statement(statement, &mut found));
                let one = one.and_then(|()| {
                    let same = result.is_err() || found.equations.len() == healthy.equations.len();
                    if same {
                        Ok(())
                    } else {
                        Err(self.other_count(*position, statement, &healthy, &found))
                    }
                });
                if one.is_err() {
                    result = Err(Reported);
                }
                others.push((*position, found));
            }
            if self.note(result).is_none() {
                continue;
            }
            if others.len() > 1 {
                self.choose_fault(*place, healthy, others);
                continue;
            }
            for (position, found) in others {
                let [before, after] = &mut own[position];
                before.equations.append(&mut healthy.equations);
                before.checks.append(&mut healthy.checks);
                after.equations.extend(found.equations);
                after.checks.extend(found.checks);
            }
        }
        for (position, [healthy, faulty]) in own.into_iter().enumerate() {
            let result = self.fault_chart(position, healthy, faulty);
            self.note(result);
        }
    }

    /// Whether an assertion depends only on parameters.
    fn is_about_parameters(&mut self, statement: &'p Statement) -> Outcome<bool> {
        let Statement::Assert(assert) = statement else { return Ok(false) };
        let Some(condition) = assert.arguments.first() else { return Ok(false) };
        Ok(self.expr(&condition.value)?.varies == Varies::Never)
    }

    fn other_count(
        &mut self,
        position: usize,
        statement: &Statement,
        healthy: &Relations,
        found: &Relations,
    ) -> Reported {
        let layer = self.active[position].layer;
        self.within(layer, None, |this| {
            let span = super::definitions::statement_span(statement);
            let message = "a fault must replace a statement by one with as many equations";
            let label = format!("has {}, not {}", found.equations.len(), healthy.equations.len());
            let error = this.error("equation-count", span, message, label);
            this.report(error.help("each element of an array counts"))
        })
    }

    /// A statement that several chosen faults replace: a chart of its own
    /// follows the first of them that is active.
    fn choose_fault(&mut self, place: usize, healthy: Relations, list: Vec<(usize, Relations)>) {
        let label = self.labels.iter().find(|label| label.position == place);
        let name = label.map_or_else(String::new, |label| label.name.text.clone());
        let at = self.active[list[0].0].choice.origin();
        let active = self.plan.variable(Variable {
            name: format!("{name}_fault#"),
            unit: Unit::one(),
            class: VariableClass::Discrete,
            initial: Some((number(0.0, &at), Priority::High)),
            nominal: None,
            bounds: None,
            origin: at.clone(),
        });
        let mut conditions = Vec::new();
        let mut none: Option<Expr> = None;
        for (position, _) in &list {
            let faulty = is_faulty(&self.active[*position].state);
            let first = match &none {
                Some(none) => joined(BinaryOp::And, faulty.clone(), none.clone()),
                None => faulty.clone(),
            };
            conditions.push(first);
            let rest = not(faulty);
            none = Some(match none {
                Some(none) => joined(BinaryOp::And, none, rest),
                None => rest,
            });
        }
        if let Some(none) = none {
            conditions.insert(0, none);
        }
        let mut chart = plan::Chart::new(active, at.clone());
        let mut modes = vec![(FAULT_MODES[0].to_owned(), healthy)];
        for (position, found) in list {
            modes.push((self.active[position].choice.path[0].clone(), found));
        }
        for ((name, relations), condition) in modes.into_iter().zip(&conditions) {
            self.add_checks(condition, relations.checks);
            let (equations, entry) = (relations.equations, Updates::new());
            chart.modes.push(plan::Mode { name, equations, entry, origin: at.clone() });
        }
        for from in 0..chart.modes.len() {
            for (to, condition) in conditions.iter().enumerate().filter(|(to, _)| *to != from) {
                let (condition, origin) = (condition.clone(), at.clone());
                chart.transitions.push(plan::Step { from, through: None, to, condition, origin });
            }
        }
        self.plan.charts.push(chart);
    }

    /// Assertions that count only while a condition holds.
    fn add_checks(&mut self, condition: &Expr, checks: Vec<Check>) {
        for mut check in checks {
            check.condition = guarded(condition, &check.condition, false);
            self.plan.checks.push((check, false));
        }
    }

    /// The chart of a fault, with the equations that only it replaces.
    fn fault_chart(&mut self, position: usize, healthy: Relations, faulty: Relations) -> Outcome {
        // The names may not have been needed so far, but they can be wrong.
        self.in_fault(position, |_| Ok(()))?;
        let choice = self.active[position].choice.clone();
        let state = self.active[position].state.clone();
        let at = choice.origin();
        let steps = self.fault_steps(&choice);
        let holds = is_faulty(&state);
        self.add_checks(&not(holds.clone()), healthy.checks);
        self.add_checks(&holds, faulty.checks);
        let mut chart = plan::Chart::new(state, at.clone());
        let mut mode = |name: &str, equations, entry| {
            let (name, origin) = (name.to_owned(), at.clone());
            chart.modes.push(plan::Mode { name, equations, entry, origin });
        };
        let entry = std::mem::take(&mut self.active[position].entry);
        mode(FAULT_MODES[0], healthy.equations.clone(), Updates::new());
        mode(FAULT_MODES[1], faulty.equations, entry);
        for name in &FAULT_MODES[2..fault_mode_count(&steps)] {
            mode(name, healthy.equations.clone(), Updates::new());
        }
        for (from, to, condition) in steps {
            let origin = at.clone();
            chart.transitions.push(plan::Step { from, through: None, to, condition, origin });
        }
        self.plan.charts.push(chart);
        Ok(())
    }

    /// When a fault begins and ends, as changes of its mode.
    fn fault_steps(&mut self, choice: &Choice) -> Vec<(usize, usize, Expr)> {
        let at = choice.origin();
        let name = &choice.path[0];
        let time = Expr::new(ExprKind::Time, at.clone());
        let half = number(0.5, &at);
        let mut withdrawn = None;
        let begins = match choice.timing.0 {
            FaultStart::Run => super::term::truth(true, &at),
            FaultStart::Time(from) => {
                joined(BinaryOp::GreaterEqual, time.clone(), self.instant(choice, "from", from))
            }
            FaultStart::Condition => self.stand_in(format!("{name}.from#"), &at),
            FaultStart::Call => {
                let call = self.plan.variable(Variable {
                    name: format!("{name}.call"),
                    unit: Unit::one(),
                    class: VariableClass::Input,
                    initial: Some((number(0.0, &at), Priority::None)),
                    nominal: None,
                    bounds: None,
                    origin: at.clone(),
                });
                withdrawn = Some(joined(BinaryOp::LessEqual, call.clone(), half.clone()));
                joined(BinaryOp::Greater, call, half)
            }
        };
        let until = match choice.timing.1 {
            FaultEnd::Never => None,
            FaultEnd::Time(until) => {
                Some(joined(BinaryOp::GreaterEqual, time, self.instant(choice, "until", until)))
            }
            FaultEnd::Condition => Some(self.stand_in(format!("{name}.until#"), &at)),
        };
        fault_transitions(&begins, withdrawn.as_ref(), until.as_ref())
    }

    /// Stands for a condition over the whole model, which is not known here.
    fn stand_in(&mut self, name: String, at: &Origin) -> Expr {
        let place = self.plan.parameter(Parameter {
            member: NO_MEMBER,
            name,
            unit: Unit::one(),
            default: number(0.0, at),
            origin: at.clone(),
        });
        joined(BinaryOp::Greater, place, number(0.0, at))
    }

    /// Remembers the name of a statement.
    pub fn label(&mut self, name: &'p Name, initial: bool) {
        let (layer, position) = (self.layer, self.equations.len());
        if let Some(first) = self.labels.iter().find(|label| label.name.text == name.text) {
            let first =
                self.session.index.files[self.layers[first.layer]].parse.origin(first.name.span);
            let message = format!("two statements have the name `{}`", name.text);
            let error = self.error("duplicate-name", name.span, message, "named again here");
            self.failed = true;
            self.report(error.at(&first, "first named here"));
            return;
        }
        self.labels.push(Label { name, layer, position, initial });
    }
}

/// What chosen faults say in place of the equations of a component.
#[derive(Debug, Default)]
pub(super) struct Replacements<'p> {
    /// For the position of a statement, the faults that replace it.
    statements: BTreeMap<usize, Vec<(usize, &'p Statement)>>,
    /// Assertions of faults.
    assertions: Vec<(usize, &'p Statement)>,
}

impl Replacements<'_> {
    pub fn covers(&self, position: usize) -> bool {
        self.statements.contains_key(&position)
    }
}

fn second() -> Unit {
    super::units().parse("s").unwrap_or_else(|_| Unit::one())
}

/// Whether the text of a fault uses `severity`.
fn grows(source: &super::index::SourceFile, fault: &Fault) -> bool {
    let inside = |span: Span| fault.span.start <= span.start && span.end <= fault.span.end;
    source.parse.tree().root().tokens().any(|token| {
        token.kind() == SyntaxKind::Ident && token.text() == SEVERITY && inside(token.span())
    })
}
