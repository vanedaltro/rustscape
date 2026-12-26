//! Branches and connections.

use std::collections::HashMap;

use rustscape_ir::{BinaryOp, Expr, ExprKind, Origin, Severity};
use rustscape_units::Unit;

use super::access::Thing;
use super::elaborate::{Declaration, Elaborator, Placed};
use super::equations::Relations;
use super::lowering::Operand;
use super::objects::node_list;
use super::parts::zeros;
use super::plan::{End, Scalar};
use super::report::{Attention, Outcome, Reported};
use super::scope::{Binding, NodeValue, Nodes, Scope};
use super::session::Kind as Type;
use super::term::{Run, Term, Varies, quantity, sizes};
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
struct Signal<'p> {
    /// Whether it belongs to a part and not to this component.
    inner: bool,
    class: MemberClass,
    /// Whether it is declared without a value and so without a unit.
    open: bool,
    /// The values in one unit; nothing if they are joined from signals whose
    /// units do not fit together.
    whole: Option<(Array<Expr>, Unit)>,
    /// The numbers without the units of the signals they come from.
    bare: Bare,
    expr: &'p ast::Expr,
}

/// Numbers in the units that their signals are declared with.
struct Bare {
    items: Array<Expr>,
    /// These units, one for each signal.
    units: Vec<Unit>,
}

/// Whether a signal is declared as a pure number. Angles and percentages are
/// units of their own.
fn is_plain(unit: &Unit) -> bool {
    unit.dimension().is_none() && unit.to_string() == "1"
}

impl<'p> Elaborator<'_, 'p> {
    /// Translates everything that relates members to each other.
    pub fn relations(&mut self) {
        for Placed { item, layer, scope } in std::mem::take(&mut self.branches) {
            let result = self.within(layer, scope, |this| this.branch(item));
            self.note(result);
        }
        let replaced = self.prepare_faults();
        for (position, (placed, initial)) in self.equations.clone().into_iter().enumerate() {
            if replaced.covers(position) {
                continue;
            }
            let Placed { item, layer, scope } = placed;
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
        self.add_faults(&replaced);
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
        let mut signals: Vec<Signal<'p>> = Vec::new();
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
                .at(&self.origin(signals[0].expr.span), "is a signal");
            return Err(self.report(error));
        }
        if references > 0 {
            let message = "a signal has no reference";
            return Err(self.fail("domain-mismatch", signals[0].expr.span, message, "is a signal"));
        }
        self.connect_signals(&signals)
    }

    /// What an end of a connection refers to. The members of an array of
    /// components are ends of their own, unless brackets join them.
    fn port(&mut self, expr: &'p ast::Expr) -> Outcome<Port<'p>> {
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
    ) -> Outcome<Port<'p>> {
        let open = self.is_open(expr);
        let joined = match &expr.kind {
            Kind::Matrix(rows) => self.bare_matrix(rows, expr.span)?,
            _ => None,
        };
        if let Some(bare) = joined {
            let whole = self.quietly(|this| {
                let term = this.expr(expr)?;
                let run = this.run(&term, expr.span)?;
                Ok(Run::clone(&run).into_numbers(&this.origin(expr.span)))
            });
            return Ok(Port::Signals(vec![Signal { inner, class, open, whole, bare, expr }]));
        }
        let terms = match self.thing(expr)? {
            Thing::List(terms) => terms,
            thing => vec![self.term_of(thing, expr.span)?],
        };
        let mut signals = Vec::with_capacity(terms.len());
        for term in terms {
            let run = self.run(&term, expr.span)?;
            let (items, unit) = Run::clone(&run).into_numbers(&self.origin(expr.span));
            let bare =
                Bare { items: self.stripped(&items, &unit, expr.span), units: vec![unit.clone()] };
            signals.push(Signal { inner, class, open, whole: Some((items, unit)), bare, expr });
        }
        Ok(Port::Signals(signals))
    }

    /// Numbers of a signal in its own unit, without the unit.
    fn stripped(&self, items: &Array<Expr>, unit: &Unit, span: Span) -> Array<Expr> {
        if unit.dimension().is_none() {
            return items.clone();
        }
        let origin = self.origin(span);
        let one = quantity(unit.scale(), unit, &origin);
        let zero = quantity(unit.offset(), unit, &origin);
        items.map(|item| {
            let node = |op, a: &Expr, b: &Expr| {
                Expr::new(ExprKind::Binary(op, a.clone(), b.clone()), origin.clone())
            };
            if unit.offset() == 0.0 {
                return node(BinaryOp::Divide, item, &one);
            }
            node(BinaryOp::Divide, &node(BinaryOp::Subtract, item, &zero), &one)
        })
    }

    /// The numbers of `[a, b; c, d]`, if the signals have different units.
    fn bare_matrix(&mut self, rows: &'p [Vec<ast::Expr>], span: Span) -> Outcome<Option<Bare>> {
        let mut units: Vec<Unit> = Vec::new();
        let mut joined = Vec::with_capacity(rows.len());
        let operand = |items, origin| {
            let run = Run { items, unit: Some(Unit::one()) };
            Operand { term: Term::running(run, Varies::Always), origin }
        };
        for row in rows {
            let mut operands = Vec::with_capacity(row.len());
            for item in row {
                let origin = self.origin(item.span);
                for term in self.elements(item)? {
                    let run = self.run(&term, item.span)?;
                    let (items, unit) = Run::clone(&run).into_numbers(&origin);
                    operands.push(operand(self.stripped(&items, &unit, item.span), origin.clone()));
                    units.push(unit);
                }
            }
            joined.push(operands);
        }
        let same = |a: &Unit, b: &Unit| {
            a.is_commensurate(b) && a.scale() == b.scale() && a.offset() == b.offset()
        };
        if units.iter().all(|unit| same(unit, &units[0])) {
            return Ok(None);
        }
        let mut columns = Vec::with_capacity(joined.len());
        for operands in joined {
            let origin = operands.first().map_or_else(|| self.origin(span), |o| o.origin.clone());
            columns.push(Operand { term: self.call("horzcat", &operands, span)?, origin });
        }
        let term = self.call("vertcat", &columns, span)?;
        let items = Run::clone(&*self.run(&term, span)?).items;
        Ok(Some(Bare { items, units }))
    }

    /// Whether a signal is declared without a value.
    fn is_open(&mut self, expr: &'p ast::Expr) -> bool {
        let Some((part, _, member)) = self.signal_name(expr) else { return false };
        let Some(id) = self.visible(&part) else { return false };
        if member.is_empty() {
            return self.entries[id].declarations[0].member.value.is_none();
        }
        let Ok(Binding::Parts(parts)) = self.entry(id) else { return false };
        let Some(first) = parts.items.first() else { return false };
        self.session.outline(first.compiled.file).get(member.as_str()).is_some_and(|m| m.open)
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
                let names = [first.domain.name.as_str(), &other.domain.name];
                return Err(self.report(match super::foreign::converter(names) {
                    Some(help) => error.help(help),
                    None => error,
                }));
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
    fn connect_signals(&mut self, signals: &[Signal<'p>]) -> Outcome {
        let (source, targets) = signals.split_first().ok_or(Reported)?;
        let supplies = |signal: &Signal| {
            matches!(
                (signal.inner, signal.class),
                (false, MemberClass::Inputs) | (true, MemberClass::Outputs)
            )
        };
        if !supplies(source) {
            let message = "the first end of a signal connection must supply a value";
            let label = if source.inner {
                "is an input of a part"
            } else {
                "is an output of this component"
            };
            let error = self.error("invalid-connection", source.expr.span, message, label);
            return Err(self.report(
                error.help("start with an input of this component or an output of a part"),
            ));
        }
        if let Some(second) = targets.iter().find(|target| supplies(target))
            && let Some(target) = targets.iter().find(|target| !supplies(target))
        {
            let parse = &self.file().parse;
            let texts = [target, source, second].map(|s| parse.text(s.expr.span).to_owned());
            let first = self.origin(source.expr.span);
            return Err(self.two_sources(&texts, second.expr.span, &first));
        }
        for target in targets {
            self.connect_target(source, target)?;
        }
        Ok(())
    }

    /// Reports that a signal is connected to two others that supply values.
    /// `texts` are its name and theirs.
    fn two_sources(
        &mut self,
        [target, first, second]: &[String; 3],
        span: Span,
        at: &Origin,
    ) -> Reported {
        let message = format!("`{target}` has two sources: `{first}` and `{second}`");
        let error = self
            .error("conflicting-sources", span, message, format!("`{second}` is connected here"))
            .at(at, format!("`{first}` is connected here"));
        self.report(error.help("combine them with a block such as `add`, or remove one"))
    }

    /// The values of a source in terms of the unit of its target.
    fn supplied(&mut self, source: &Signal<'p>, target: &Signal<'p>) -> Outcome<Array<Expr>> {
        let (span, place) = (target.expr.span, source.expr.span);
        let Some((_, wanted)) = &target.whole else { return Err(Reported) };
        let mixed = source.whole.is_none();
        let quantity = |unit: &Unit| !unit.dimension().is_none();
        if is_plain(wanted) && !target.open && source.bare.units.iter().any(quantity) {
            let scaled = source.bare.units.iter().enumerate().any(|(k, a)| {
                let others = &source.bare.units[k + 1..];
                others.iter().any(|b| a.is_commensurate(b) && a.scale() != b.scale())
            });
            if scaled {
                let units: Vec<String> =
                    source.bare.units.iter().map(|unit| format!("`{unit}`")).collect();
                let message = "units are not converted for a signal without a unit";
                let label = format!("has the units {}", units.join(", "));
                let mut warning = self
                    .error("unit-ignored", place, message, label)
                    .at(&self.origin(span), "receives the plain numbers");
                warning.severity = Severity::Warning;
                self.report(warning.help("give the signals one unit, or give the target a unit"));
            }
            return Ok(source.bare.items.clone());
        }
        if mixed {
            // Joining them again reports why they do not fit together.
            self.expr(source.expr)?;
            return Err(Reported);
        }
        let Some((items, unit)) = &source.whole else { return Err(Reported) };
        if is_plain(unit) && !target.open && quantity(wanted) {
            let origin = self.origin(span);
            let scale = super::term::quantity(wanted.scale(), wanted, &origin);
            let offset = super::term::quantity(wanted.offset(), wanted, &origin);
            return Ok(items.map(|item| {
                let node = |op, a: Expr, b: &Expr| {
                    Expr::new(ExprKind::Binary(op, a, b.clone()), origin.clone())
                };
                let product = node(BinaryOp::Multiply, item.clone(), &scale);
                if wanted.offset() == 0.0 { product } else { node(BinaryOp::Add, product, &offset) }
            }));
        }
        if !unit.is_commensurate(wanted) {
            let message = format!("cannot connect a signal in `{unit}` to one in `{wanted}`");
            let error = self
                .error("unit-mismatch", span, message, format!("has unit {wanted}"))
                .at(&self.origin(place), format!("has unit {unit}"));
            return Err(self.report(error));
        }
        Ok(items.clone())
    }

    fn connect_target(&mut self, source: &Signal<'p>, target: &Signal<'p>) -> Outcome {
        let span = target.expr.span;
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
            return Err(self.fail("invalid-connection", span, message, label));
        }
        if target.open && source.whole.is_none() {
            // It could take on no size or unit from this.
            self.expr(source.expr)?;
        }
        if source.bare.items.dims() != target.bare.items.dims() {
            let (a, b) = (sizes(source.bare.items.dims()), sizes(target.bare.items.dims()));
            let message = format!("sizes {a} and {b} do not match");
            let error = self
                .error("size-mismatch", span, message, format!("is {b}"))
                .at(&self.origin(source.expr.span), format!("is {a}"));
            return Err(self.report(error));
        }
        let Some((receivers, unit)) = &target.whole else { return Err(Reported) };
        for to in receivers.items() {
            let key = format!("{:?}", to.kind());
            let place = (self.layer, source.expr.span);
            if let Some((layer, first)) = self.wires.driven.insert(key, place) {
                let parse = &self.session.index.files[self.layers[layer]].parse;
                let (at, first) = (parse.origin(first), parse.text(first).to_owned());
                let own = &self.file().parse;
                let texts = [span, source.expr.span].map(|span| own.text(span).to_owned());
                let [name, second] = texts;
                return Err(self.two_sources(&[name, first, second], source.expr.span, &at));
            }
        }
        let supplied = self.supplied(source, target)?;
        let origin = self.origin(span);
        for (from, to) in supplied.items().iter().zip(receivers.items()) {
            if target.inner {
                self.plan.supplies.push((to.clone(), from.clone(), origin.clone()));
            } else {
                let left = Expr::new(to.kind().clone(), origin.clone());
                let (right, unit) = (from.clone(), unit.clone());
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
        if self.given.unknown.contains(name) {
            return Err(Reported);
        }
        let own = (name.to_owned(), Vec::new(), String::new());
        let found = match self.given.inputs.get(name) {
            Some(found) => Some(found.clone()),
            None if class == MemberClass::Inputs => self.outgoing(&own),
            None => self.incoming(&own).or_else(|| self.type_from_equation(name)),
        };
        if found.is_none() && self.session.probing {
            return Err(Reported);
        }
        let (dims, unit) = found.unwrap_or_else(|| (vec![1, 1], Unit::one()));
        // A product of units is written in base units, so it is one.
        let base = Unit::si(unit.dimension());
        let unit = if unit.to_string() == base.to_string() { base } else { unit };
        Ok(zeros(dims, &unit))
    }

    /// Finds out something without reporting why it may be impossible.
    pub fn quietly<T>(&mut self, step: impl FnOnce(&mut Self) -> Outcome<T>) -> Option<T> {
        let before = self.session.reports.attend(Attention::Nothing);
        let idle = std::mem::replace(&mut self.idle, true);
        let result = step(self);
        self.idle = idle;
        self.session.reports.attend(before);
        result.ok()
    }

    /// What is connected to a signal as its source.
    pub fn source_of(&mut self, signal: &SignalName) -> Option<Placed<'p, ast::Expr>> {
        let ends = self.ends_of(signal);
        let (placed, _) = ends.into_iter().find(|(_, position)| *position > 0)?;
        let item = &placed.item.ports.first()?.value;
        Some(Placed { item, layer: placed.layer, scope: placed.scope })
    }

    /// The size and unit of what is connected to a signal as its source.
    pub fn incoming(&mut self, signal: &SignalName) -> Option<Type> {
        let source = self.source_of(signal)?;
        self.type_at(source.item, source.layer, source.scope)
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
            let (layer, scope) = (placed.layer, placed.scope);
            let reading = self.reading.replace(self.busy.len());
            let found = self.type_at(other, layer, scope.clone());
            self.reading = reading;
            let partial = found.is_none() && self.session.probing;
            let found = if partial { self.partial_kind(other, layer, &scope) } else { found };
            if found.is_some() {
                return found;
            }
        }
        None
    }

    pub fn type_at(&mut self, expr: &'p ast::Expr, layer: usize, scope: Scope<'p>) -> Option<Type> {
        let name = self.within(layer, scope.clone(), |this| this.signal_name(expr));
        if self.session.probing
            && let Some(name) = name.as_ref().filter(|(_, _, member)| !member.is_empty())
            && let Some(found) = self.probed(name)
        {
            return Some(found);
        }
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
    pub fn signal_name(&mut self, expr: &'p ast::Expr) -> Option<SignalName> {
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
enum Port<'p> {
    Reference,
    /// Several arrays of nodes that are connected to each other.
    Nodes(Vec<Nodes>),
    Signals(Vec<Signal<'p>>),
}

/// The domain of a node, or the part of a bundle that was selected.
fn describe(node: &NodeValue) -> String {
    match node.single() {
        Some((_, domain)) => domain.name.clone(),
        None if node.prefix.is_empty() => node.domain.name.clone(),
        None => format!("{} in {}", node.prefix.trim_end_matches('.'), node.domain.name),
    }
}
