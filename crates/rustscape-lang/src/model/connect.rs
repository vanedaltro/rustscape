//! Branches and connections.

use std::collections::HashMap;

use rustscape_ir::{Expr, ExprKind};
use rustscape_units::Unit;

use super::access::Thing;
use super::elaborate::{Declaration, Elaborator, Placed};
use super::equations::Relations;
use super::objects::node_list;
use super::parts::zeros;
use super::plan::{End, Scalar};
use super::report::{Attention, Outcome, Reported};
use super::scope::{Binding, NodeValue, Nodes, Scope};
use super::session::Kind as Type;
use super::term::{Run, Term, sizes};
use crate::syntax::Span;
use crate::syntax::ast::{self, Branch, Connect, ExprKind as Kind, MemberClass, Statement};
use crate::value::Array;

/// A signal by name: a member of this component, or of one of its parts with
/// the index of the part, counted from zero.
pub(super) type SignalName = (String, Vec<usize>, String);

/// A connection and a position in it.
type WireEnd<'p> = (Placed<'p, Connect>, usize);

/// Where signals appear in connections.
#[derive(Debug, Default)]
pub(super) struct Wires<'p> {
    ends: Option<HashMap<SignalName, Vec<WireEnd<'p>>>>,
    /// Signals that have a source already, with the place of that connection.
    driven: HashMap<String, (usize, Span)>,
}

/// One side of a connection of signals.
struct Signal {
    /// Whether it belongs to a part and not to this component.
    inner: bool,
    class: MemberClass,
    items: Array<Expr>,
    unit: Unit,
    span: Span,
}

impl<'p> Elaborator<'_, 'p> {
    /// Translates everything that relates members to each other.
    pub fn relations(&mut self) {
        for Placed { item, layer, scope } in std::mem::take(&mut self.branches) {
            let result = self.within(layer, scope, |this| this.branch(item));
            self.note(result);
        }
        for (Placed { item, layer, scope }, initial) in self.equations.clone() {
            let mut found = Relations::default();
            let result = self.within(layer, scope, |this| this.statement(item, &mut found));
            self.note(result);
            let list =
                if initial { &mut self.plan.initial_equations } else { &mut self.plan.equations };
            list.extend(found.equations);
            self.plan.checks.extend(found.checks.into_iter().map(|check| (check, initial)));
        }
        for Placed { item, layer, scope } in std::mem::take(&mut self.clauses) {
            let result = self.within(layer, scope, |this| this.when(item));
            self.note(result);
        }
        for Placed { item, layer, scope } in std::mem::take(&mut self.charts) {
            let result = self.within(layer, scope, |this| this.chart(item));
            self.note(result);
        }
        self.start_values();
        for Placed { item, layer, scope } in self.connections.clone() {
            let result = self.within(layer, scope, |this| this.connect(item));
            self.note(result);
        }
    }

    /// `variable : from -> to`
    fn branch(&mut self, branch: &'p Branch) -> Outcome {
        let thing = self.thing(&branch.variable)?;
        let term = self.term_of(thing, branch.variable.span)?;
        let own = |item: &Expr| matches!(item.kind(), ExprKind::Variable(_));
        let run = term.run.filter(|run| run.items.items().iter().all(own));
        let Some(run) = run else {
            let message = "only a variable of this component can flow through a branch";
            return Err(self.fail(
                "not-a-variable",
                branch.variable.span,
                message,
                "is something else",
            ));
        };
        let (from, to) = (self.flow_end(&branch.from), self.flow_end(&branch.to));
        let (from, to) = (from?, to?);
        if from.is_none() && to.is_none() {
            let message = "a branch needs a node on at least one side";
            return Err(self.fail("misplaced", branch.span, message, "leads nowhere"));
        }
        for (end, expr) in [(&from, &branch.from), (&to, &branch.to)] {
            let Some((_, dims)) = end else { continue };
            if dims != run.items.dims() {
                let message =
                    format!("sizes {} and {} do not match", sizes(run.items.dims()), sizes(dims));
                let error = self
                    .error(
                        "size-mismatch",
                        branch.variable.span,
                        message,
                        format!("is {}", sizes(run.items.dims())),
                    )
                    .at(&self.origin(expr.span), format!("is {}", sizes(dims)));
                return Err(self.report(error));
            }
        }
        let element = |end: &Option<(Vec<End>, Vec<usize>)>, position: usize| {
            end.as_ref().and_then(|(ends, _)| ends[position].clone())
        };
        let origin = self.origin(branch.span);
        for (position, item) in run.items.items().iter().enumerate() {
            let ends = (element(&from, position), element(&to, position));
            self.plan.flows.push((item.clone(), ends.0, ends.1, origin.clone()));
        }
        Ok(())
    }

    /// One end of a branch: `node.flow` for each element, or nothing for the
    /// reference.
    fn flow_end(&mut self, expr: &'p ast::Expr) -> Outcome<Option<(Vec<End>, Vec<usize>)>> {
        let Kind::Field(object, name) = &expr.kind else {
            if matches!(expr.kind, Kind::Reference) {
                return Ok(None);
            }
            let message = "a branch ends at a flow of a node or at `*`";
            let error = self.error("misplaced", expr.span, message, "is something else");
            return Err(self.report(error.help("write `node.flow`, for example `p.i`")));
        };
        let thing = self.thing(object)?;
        if let [nodes] = node_list(thing).unwrap_or_default().as_slice() {
            return self.flows_of(nodes, object.span, name).map(Some);
        }
        let message = "a branch ends at a flow of a node";
        Err(self.fail("misplaced", object.span, message, "is no node"))
    }

    /// `connect(a, b, ...)`
    fn connect(&mut self, connect: &'p Connect) -> Outcome {
        let mut nodes: Vec<(Nodes, Span)> = Vec::new();
        let mut signals: Vec<Signal> = Vec::new();
        let (mut references, mut failed) = (0, false);
        for port in &connect.ports {
            match self.port(&port.value) {
                Err(Reported) => failed = true,
                Ok(Port::Reference) => references += 1,
                Ok(Port::Nodes(list)) => {
                    nodes.extend(list.into_iter().map(|found| (found, port.value.span)));
                }
                Ok(Port::Signals(list)) => signals.extend(list),
            }
        }
        if failed {
            return Err(Reported);
        }
        if connect.ports.len() < 2 || (nodes.is_empty() && signals.is_empty()) {
            let message = "a connection needs at least two ends";
            return Err(self.fail("argument-count", connect.span, message, "here"));
        }
        if signals.is_empty() {
            return self.connect_arrays(&nodes, references > 0, connect.span);
        }
        if let Some((_, span)) = nodes.first() {
            let error = self
                .error("domain-mismatch", *span, "cannot connect a node to a signal", "is a node")
                .at(&self.origin(signals[0].span), "is a signal");
            return Err(self.report(error));
        }
        if references > 0 {
            let message = "a signal has no reference";
            return Err(self.fail("domain-mismatch", signals[0].span, message, "is a signal"));
        }
        self.connect_signals(&signals)
    }

    /// What an end of a connection refers to. The members of an array of
    /// components are ends of their own, unless brackets join them.
    fn port(&mut self, expr: &'p ast::Expr) -> Outcome<Port> {
        if matches!(expr.kind, Kind::Reference) {
            return Ok(Port::Reference);
        }
        // Signals need the declaration behind them, not only their value.
        if !self.is_object(expr)
            && let Some((inner, class)) = self.signal_class(expr)
        {
            return self.signal_port(expr, inner, class);
        }
        let thing = self.nested(expr.span, |this| this.thing(expr))?;
        let whole = matches!(thing, Thing::Parts(_));
        if let Some(nodes) = node_list(thing) {
            return Ok(Port::Nodes(nodes));
        }
        let label = if whole { "is a whole component" } else { "is neither a node nor a signal" };
        let message = "only nodes, inputs and outputs can be connected";
        Err(self.fail("domain-mismatch", expr.span, message, label))
    }

    fn signal_port(
        &mut self,
        expr: &'p ast::Expr,
        inner: bool,
        class: MemberClass,
    ) -> Outcome<Port> {
        let terms = match self.thing(expr)? {
            Thing::List(terms) => terms,
            thing => vec![self.term_of(thing, expr.span)?],
        };
        let mut signals = Vec::with_capacity(terms.len());
        for term in terms {
            let run = self.run(&term, expr.span)?;
            let (items, unit) = Run::clone(&run).into_numbers(&self.origin(expr.span));
            signals.push(Signal { inner, class, items, unit, span: expr.span });
        }
        Ok(Port::Signals(signals))
    }

    /// Whether an expression consists of inputs or outputs, and which: of
    /// parts (then the first is true) or of this component.
    fn signal_class(&mut self, expr: &'p ast::Expr) -> Option<(bool, MemberClass)> {
        let found = match &expr.kind {
            Kind::Paren(inner) | Kind::Call(inner, _) => return self.signal_class(inner),
            Kind::Matrix(rows) => {
                let mut items = rows.iter().flatten();
                let first = self.signal_class(items.next()?)?;
                return items.all(|item| self.signal_class(item) == Some(first)).then_some(first);
            }
            Kind::Name(name) => (false, self.entries[self.visible(name)?].class),
            Kind::Field(object, name) => {
                let mut root = &**object;
                while let Kind::Call(callee, _) = &root.kind {
                    root = callee;
                }
                let Kind::Name(part) = &root.kind else { return None };
                let id = self.visible(part)?;
                let Binding::Parts(parts) = self.entry(id).ok()? else { return None };
                (true, parts.items.first()?.compiled.members.get(&name.text)?.class)
            }
            _ => return None,
        };
        matches!(found.1, MemberClass::Inputs | MemberClass::Outputs).then_some(found)
    }

    /// Connects arrays of nodes element by element.
    fn connect_arrays(&mut self, arrays: &[(Nodes, Span)], grounded: bool, span: Span) -> Outcome {
        let Some(((first, first_span), others)) = arrays.split_first() else { return Ok(()) };
        let count = first.items.len();
        let line = |dims: &[usize]| dims.iter().filter(|size| **size != 1).count() <= 1;
        for (other, other_span) in others {
            let fits = other.dims == first.dims
                || (other.items.len() == count && line(&first.dims) && line(&other.dims));
            if !fits {
                let (a, b) = (sizes(&first.dims), sizes(&other.dims));
                let message = format!("sizes {a} and {b} do not match");
                let error = self
                    .error("size-mismatch", *other_span, message, format!("is {b}"))
                    .at(&self.origin(*first_span), format!("is {a}"));
                let help = "nodes are connected element by element; `repmat` or a loop can connect one \
                            node to many";
                return Err(self.report(error.help(help)));
            }
        }
        if grounded && count != 1 {
            let message = "the reference can be connected only to a single node";
            let label = format!("has {count} nodes");
            let error = self.error("size-mismatch", *first_span, message, label);
            return Err(self.report(error.help("connect the elements in a loop")));
        }
        for position in 0..count {
            let nodes: Vec<(&NodeValue, Span)> =
                arrays.iter().map(|(nodes, span)| (&nodes.items[position], *span)).collect();
            self.connect_nodes(&nodes, grounded, span)?;
        }
        Ok(())
    }

    fn connect_nodes(
        &mut self,
        nodes: &[(&NodeValue, Span)],
        grounded: bool,
        span: Span,
    ) -> Outcome {
        let Some(((first, first_span), others)) = nodes.split_first() else { return Ok(()) };
        let origin = self.origin(span);
        let leaves = first.leaves();
        for (other, other_span) in others {
            let matching = other.leaves();
            let fits = leaves.len() == matching.len()
                && leaves
                    .iter()
                    .zip(&matching)
                    .all(|((a, _, left), (b, _, right))| a == b && left.id == right.id);
            if !fits {
                let message =
                    format!("cannot connect `{}` to `{}`", describe(first), describe(other));
                let error = self
                    .error(
                        "domain-mismatch",
                        *other_span,
                        message,
                        format!("has domain `{}`", describe(other)),
                    )
                    .at(&self.origin(*first_span), format!("has domain `{}`", describe(first)));
                return Err(self.report(error));
            }
            for ((_, left, _), (_, right, _)) in leaves.iter().zip(&matching) {
                self.plan.connections.push((*left, *right, origin.clone()));
            }
        }
        if grounded {
            let grounds = leaves.iter().map(|(_, port, _)| (*port, origin.clone()));
            self.plan.grounds.extend(grounds);
        }
        Ok(())
    }

    /// The first signal is the source of all others.
    fn connect_signals(&mut self, signals: &[Signal]) -> Outcome {
        let (source, targets) = signals.split_first().ok_or(Reported)?;
        let is_source = matches!(
            (source.inner, source.class),
            (false, MemberClass::Inputs) | (true, MemberClass::Outputs)
        );
        if !is_source {
            let message = "the first end of a signal connection must supply a value";
            let label = if source.inner {
                "is an input of a part"
            } else {
                "is an output of this component"
            };
            let error = self.error("invalid-connection", source.span, message, label);
            return Err(self.report(
                error.help("start with an input of this component or an output of a part"),
            ));
        }
        for target in targets {
            self.connect_target(source, target)?;
        }
        Ok(())
    }

    fn connect_target(&mut self, source: &Signal, target: &Signal) -> Outcome {
        let at_source = self.origin(source.span);
        let is_target = matches!(
            (target.inner, target.class),
            (true, MemberClass::Inputs) | (false, MemberClass::Outputs)
        );
        if !is_target {
            let message = "this end of a signal connection cannot receive a value";
            let label = if target.inner {
                "is an output of a part"
            } else {
                "is an input of this component"
            };
            return Err(self.fail("invalid-connection", target.span, message, label));
        }
        if source.items.dims() != target.items.dims() {
            let (a, b) = (sizes(source.items.dims()), sizes(target.items.dims()));
            let error = self
                .error(
                    "size-mismatch",
                    target.span,
                    format!("sizes {a} and {b} do not match"),
                    format!("is {b}"),
                )
                .at(&at_source, format!("is {a}"));
            return Err(self.report(error));
        }
        if !source.unit.is_commensurate(&target.unit) {
            let message =
                format!("cannot connect a signal in `{}` to one in `{}`", source.unit, target.unit);
            let error = self
                .error("unit-mismatch", target.span, message, format!("has unit {}", target.unit))
                .at(&at_source, format!("has unit {}", source.unit));
            return Err(self.report(error));
        }
        let origin = self.origin(target.span);
        for (from, to) in source.items.items().iter().zip(target.items.items()) {
            let key = format!("{:?}", to.kind());
            if let Some((layer, first)) = self.wires.driven.insert(key, (self.layer, target.span)) {
                let first = self.session.index.files[self.layers[layer]].parse.origin(first);
                let message = "this signal has two sources";
                let error = self
                    .error("conflicting-sources", target.span, message, "connected again here")
                    .at(&first, "has a source here");
                return Err(self.report(error));
            }
            if target.inner {
                self.plan.supplies.push((to.clone(), from.clone(), origin.clone()));
            } else {
                let left = Expr::new(to.kind().clone(), origin.clone());
                let (right, unit) = (from.clone(), target.unit.clone());
                self.plan.equations.push(Scalar { left, right, unit, origin: origin.clone() });
            }
        }
        Ok(())
    }

    /// The size and unit of a member that is declared without a value.
    pub fn inferred(&mut self, id: usize, declaration: &Declaration<'p>) -> Outcome<Term> {
        let (name, class) = (self.entries[id].name, self.entries[id].class);
        if class == MemberClass::Variables {
            let message = "a variable needs a value";
            return Err(self.fail(
                "no-value",
                declaration.span,
                message,
                "is declared without one",
            ));
        }
        let own = (name.to_owned(), Vec::new(), String::new());
        let found = match self.given.inputs.get(name) {
            Some(found) => Some(found.clone()),
            None if class == MemberClass::Inputs => self.outgoing(&own),
            None => self.incoming(&own).or_else(|| self.type_from_equation(name)),
        };
        let (dims, unit) = found.unwrap_or_else(|| (vec![1, 1], Unit::one()));
        Ok(zeros(dims, &unit))
    }

    /// Finds out something without reporting why it may be impossible.
    fn quietly<T>(&mut self, step: impl FnOnce(&mut Self) -> Outcome<T>) -> Option<T> {
        let before = self.session.reports.attend(Attention::Nothing);
        let idle = std::mem::replace(&mut self.idle, true);
        let result = step(self);
        self.idle = idle;
        self.session.reports.attend(before);
        result.ok()
    }

    /// The size and unit of what is connected to a signal as its source.
    pub fn incoming(&mut self, signal: &SignalName) -> Option<Type> {
        let ends = self.ends_of(signal);
        let (placed, _) = ends.into_iter().find(|(_, position)| *position > 0)?;
        let source = &placed.item.ports.first()?.value;
        self.type_at(source, placed.layer, placed.scope)
    }

    /// The size and unit of what a signal supplies.
    fn outgoing(&mut self, signal: &SignalName) -> Option<Type> {
        for (placed, position) in self.ends_of(signal) {
            for port in placed.item.ports.iter().skip(1).filter(|_| position == 0) {
                let found = self.type_at(&port.value, placed.layer, placed.scope.clone());
                if found.is_some() {
                    return found;
                }
            }
        }
        None
    }

    /// The size and unit that an equation such as `y == 2*x` gives an output.
    fn type_from_equation(&mut self, name: &str) -> Option<Type> {
        let is_name = |expr: &ast::Expr| matches!(&expr.kind, Kind::Name(other) if other == name);
        for (placed, _) in self.equations.clone() {
            let Statement::Equation(equation) = placed.item else { continue };
            let other = match (is_name(&equation.left), is_name(&equation.right)) {
                (true, false) => &equation.right,
                (false, true) => &equation.left,
                _ => continue,
            };
            if let Some(found) = self.type_at(other, placed.layer, placed.scope) {
                return Some(found);
            }
        }
        None
    }

    fn type_at(&mut self, expr: &'p ast::Expr, layer: usize, scope: Scope<'p>) -> Option<Type> {
        let name = self.within(layer, scope.clone(), |this| this.signal_name(expr));
        let array = name.as_ref().and_then(|(part, ..)| self.arrays.get_key_value(part.as_str()));
        let term = match (array.map(|(array, _)| *array), &name) {
            // The array is not complete, but the part may be ready.
            (Some(array), Some((_, index, member))) => {
                let part = self.quietly(|this| this.part_at(array, index))?;
                match &part.compiled.members.get(member)?.binding {
                    Binding::Value(term) => term.clone(),
                    _ => return None,
                }
            }
            _ => self.quietly(|this| this.within(layer, scope, |this| this.expr(expr)))?,
        };
        let unit = match (&term.run, &term.known) {
            (Some(run), _) => run.unit.clone(),
            (None, known) => known.as_ref()?.as_quantity().map(|q| q.measure.unit().clone()),
        };
        Some((term.dims().to_vec(), unit.unwrap_or_else(Unit::one)))
    }

    /// The connections in which a signal occurs.
    fn ends_of(&mut self, signal: &SignalName) -> Vec<WireEnd<'p>> {
        if self.wires.ends.is_none() {
            // Set first: finding an index may ask for signals again.
            self.wires.ends = Some(HashMap::new());
            let mut ends: HashMap<SignalName, Vec<WireEnd<'p>>> = HashMap::new();
            for placed in self.connections.clone() {
                for (position, port) in placed.item.ports.iter().enumerate() {
                    let scope = placed.scope.clone();
                    let name =
                        self.within(placed.layer, scope, |this| this.signal_name(&port.value));
                    if let Some(name) = name {
                        ends.entry(name).or_default().push((placed.clone(), position));
                    }
                }
            }
            self.wires.ends = Some(ends);
        }
        self.wires.ends.as_ref().and_then(|ends| ends.get(signal)).cloned().unwrap_or_default()
    }

    /// The name of a signal as it is written, with the index of its part.
    fn signal_name(&mut self, expr: &'p ast::Expr) -> Option<SignalName> {
        let (object, member) = match &expr.kind {
            Kind::Name(name) => return Some((name.clone(), Vec::new(), String::new())),
            Kind::Field(object, member) => (object, member.text.clone()),
            _ => return None,
        };
        match &object.kind {
            Kind::Name(part) => Some((part.clone(), Vec::new(), member)),
            Kind::Call(part, arguments) => {
                let Kind::Name(part) = &part.kind else { return None };
                let index = |this: &mut Self| {
                    let mut index = Vec::new();
                    for argument in arguments {
                        let term = this.expr(&argument.value)?;
                        let known = this.known(&term, argument.span)?;
                        let number = known.to_quantity().and_then(|q| q.to_si().single().copied());
                        let whole = number.and_then(crate::value::to_size).ok_or(Reported)?;
                        index.push(whole.checked_sub(1).ok_or(Reported)?);
                    }
                    Ok(index)
                };
                Some((part.clone(), self.quietly(index)?, member))
            }
            _ => None,
        }
    }
}

/// What stands at one place of a connection.
enum Port {
    Reference,
    /// Several arrays of nodes that are connected to each other.
    Nodes(Vec<Nodes>),
    Signals(Vec<Signal>),
}

/// The domain of a node, or the part of a bundle that was selected.
fn describe(node: &NodeValue) -> String {
    match node.single() {
        Some((_, domain)) => domain.name.clone(),
        None if node.prefix.is_empty() => node.domain.name.clone(),
        None => format!("{} in {}", node.prefix.trim_end_matches('.'), node.domain.name),
    }
}
