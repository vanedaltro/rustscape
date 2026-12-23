//! What names, points and indices refer to.

use std::rc::Rc;

use rustscape_ir::{ChildId, Diagnostic, Expr, ExprKind};

use super::attributes::Access;
use super::elaborate::Elaborator;
use super::index::{self, Target};
use super::lowering::Operand;
use super::reduction;
use super::report::{Outcome, Reported};
use super::scope::{Binding, DomainMember, Member, NodeValue, Part, Parts, renamed};
use super::term::{Needs, Run, Term, Varies, quantity, union};
use super::unsupported;
use crate::spelling::closest;
use crate::syntax::Span;
use crate::syntax::ast::{self, Argument, Definition, ExprKind as Kind, MemberClass};
use crate::value::{self, Array, Index};

/// What a part of an expression refers to.
#[derive(Debug)]
pub(super) enum Thing {
    Value(Term),
    Node(NodeValue),
    Parts(Rc<Parts>),
    /// One value from each component of an array.
    List(Vec<Term>),
    /// The main definition of a file.
    Definition(usize),
}

impl From<Binding> for Thing {
    fn from(binding: Binding) -> Self {
        match binding {
            Binding::Value(term) => Self::Value(term),
            Binding::Node(node) => Self::Node(node),
            Binding::Parts(parts) => Self::Parts(parts),
        }
    }
}

impl<'p> Elaborator<'_, 'p> {
    /// The value of something that must have one.
    pub fn term_of(&mut self, thing: Thing, span: Span) -> Outcome<Term> {
        let (code, label, help) = match thing {
            Thing::Value(term) => return Ok(term),
            Thing::List(mut terms) if terms.len() == 1 => return Ok(terms.swap_remove(0)),
            Thing::List(terms) => (
                "type-mismatch",
                format!("gives {} values", terms.len()),
                Some("put it in brackets to get an array, as in `[parts.x]`"),
            ),
            Thing::Node(_) => (
                "type-mismatch",
                "is a node".to_owned(),
                Some("use one of its variables, as in `p.v`"),
            ),
            Thing::Parts(_) => (
                "type-mismatch",
                "is a component".to_owned(),
                Some("use one of its members, as in `part.x`"),
            ),
            Thing::Definition(file) => {
                let (_, definition) = self.session.definition(file)?;
                match definition {
                    Definition::Function(_) => {
                        self.not_yet(unsupported::FUNCTIONS, span);
                        return Err(Reported);
                    }
                    Definition::Enumeration(_) => {
                        self.not_yet(unsupported::ENUMERATIONS, span);
                        return Err(Reported);
                    }
                    other => ("type-mismatch", format!("is {}", index::kind(other)), None),
                }
            }
        };
        let error = self.error(code, span, "a value is needed here", label);
        Err(self.report(match help {
            Some(help) => error.help(help),
            None => error,
        }))
    }

    /// The values of an element in brackets.
    pub fn elements(&mut self, expr: &'p ast::Expr) -> Outcome<Vec<Term>> {
        if matches!(expr.kind, Kind::Field(..)) {
            let thing = self.nested(expr.span, |this| this.thing(expr))?;
            return match thing {
                Thing::List(terms) => Ok(terms),
                other => Ok(vec![self.term_of(other, expr.span)?]),
            };
        }
        Ok(vec![self.expr(expr)?])
    }

    /// The local meaning of a name: from `let`, a loop, or a member.
    fn local(&mut self, name: &'p str, span: Span) -> Option<Outcome<Thing>> {
        let mut scope = self.scope.clone();
        while let Some(frame) = scope.take() {
            if frame.names.borrow().contains_key(name) {
                return Some(self.slot(&frame, name, span).map(Thing::Value));
            }
            scope = frame.outer.clone();
        }
        let id = self.visible(name)?;
        Some(self.entry(id).map(Thing::from))
    }

    fn is_local(&self, name: &str) -> bool {
        let mut scope = self.scope.as_ref();
        while let Some(frame) = scope {
            if frame.names.borrow().contains_key(name) {
                return true;
            }
            scope = frame.outer.as_ref();
        }
        self.visible(name).is_some()
    }

    /// What an expression of names, points and indices refers to.
    pub fn thing(&mut self, expr: &'p ast::Expr) -> Outcome<Thing> {
        match &expr.kind {
            Kind::Name(name) => {
                if let Some(found) = self.local(name, expr.span) {
                    return found;
                }
                if name == "time" {
                    return self.time(expr.span).map(Thing::Value);
                }
                if value::function(name).is_some() || is_operator(name) {
                    return self.function(name, &[], expr.span).map(Thing::Value);
                }
                self.defined_elsewhere(expr)
            }
            Kind::Field(object, name) => {
                let head = expr.as_path().map(|path| path.names[0].text.clone());
                if head.is_some_and(|head| !self.is_local(&head)) {
                    return self.defined_elsewhere(expr);
                }
                let thing = self.nested(object.span, |this| this.thing(object))?;
                self.field(thing, object.span, name)
            }
            Kind::Call(callee, arguments) => self.called(callee, arguments, expr.span),
            _ => self.expr(expr).map(Thing::Value),
        }
    }

    /// A name that the file imports, or a full name.
    fn defined_elsewhere(&mut self, expr: &'p ast::Expr) -> Outcome<Thing> {
        let Some(path) = expr.as_path() else { return Err(Reported) };
        let text = path.text();
        if matches!(
            text.strip_prefix("simscape.").unwrap_or(&text).split('.').next(),
            Some("priority")
        ) {
            let message = "a priority can be used only with a variable, as in `x.priority`";
            return Err(self.fail("misplaced", expr.span, message, "used here"));
        }
        match self.session.index.resolve(self.layers[self.layer], &path) {
            Ok(found) => match found.target {
                Target::File(file) if found.used == path.names.len() => Ok(Thing::Definition(file)),
                Target::File(file) => {
                    let (_, definition) = self.session.definition(file)?;
                    if matches!(definition, Definition::Enumeration(_)) {
                        self.not_yet(unsupported::ENUMERATIONS, expr.span);
                        return Err(Reported);
                    }
                    let name = &path.names[found.used];
                    let message =
                        format!("`{}` has no `{}`", self.session.index.files[file].name, name.text);
                    let label = format!("belongs to {}", index::kind(definition));
                    Err(self.fail("unknown-name", name.span, message, label))
                }
                Target::Local => {
                    let file = self.file();
                    let name = &path.names[0].text;
                    let function = file.ast.functions.iter().any(|f| f.name.text == *name);
                    let what =
                        if function { unsupported::FUNCTIONS } else { unsupported::ENUMERATIONS };
                    self.not_yet(what, expr.span);
                    Err(Reported)
                }
                Target::Namespace => {
                    let message = "a namespace is not a value";
                    Err(self.fail("type-mismatch", expr.span, message, "is a namespace"))
                }
            },
            Err(error) => {
                let unknown = error.code.as_deref() == Some("unknown-name");
                let first = &path.names[0];
                let error = match (unknown, error.help.is_some()) {
                    (true, false) => match self.suggestion(&first.text) {
                        Some(near)
                            if path.names.len() == 1 || !self.session.index.exists(&first.text) =>
                        {
                            error.help(format!("did you mean `{near}`?"))
                        }
                        _ => error,
                    },
                    _ => error,
                };
                Err(self.report(error))
            }
        }
    }

    /// A known name that is spelled almost like this one.
    fn suggestion(&self, name: &str) -> Option<String> {
        let mut names: Vec<String> = Vec::new();
        let mut scope = self.scope.as_ref();
        while let Some(frame) = scope {
            let mut inner: Vec<String> =
                frame.names.borrow().keys().map(|n| (*n).to_owned()).collect();
            inner.sort_unstable();
            names.extend(inner);
            scope = frame.outer.as_ref();
        }
        names.extend(self.entries.iter().map(|entry| entry.name.to_owned()));
        let near = closest(name, names.iter().map(String::as_str)).or_else(|| value::suggest(name));
        near.map(ToOwned::to_owned)
    }

    /// `callee(arguments)`: a function call, or an index into an array.
    fn called(
        &mut self,
        callee: &'p ast::Expr,
        arguments: &'p [Argument],
        span: Span,
    ) -> Outcome<Thing> {
        if let Kind::Name(name) = &callee.kind
            && !self.is_local(name)
            && (value::function(name).is_some() || is_operator(name))
        {
            return self.function(name, arguments, span).map(Thing::Value);
        }
        match self.nested(callee.span, |this| this.thing(callee))? {
            Thing::Value(term) => {
                let origin = self.origin(callee.span);
                self.index(&Operand { term, origin }, arguments, span).map(Thing::Value)
            }
            Thing::Parts(parts) => {
                let order = self.chosen(&parts.dims, arguments, callee.span, span)?;
                let items = order.items().iter().map(|i| parts.items[*i].clone()).collect();
                Ok(Thing::Parts(Rc::new(Parts { dims: order.dims().to_vec(), items })))
            }
            Thing::Node(_) => {
                self.not_yet(unsupported::NODE_ARRAYS, span);
                Err(Reported)
            }
            other => self.term_of(other, callee.span).map(Thing::Value),
        }
    }

    /// The positions that subscripts choose from an array.
    fn chosen(
        &mut self,
        dims: &[usize],
        arguments: &'p [Argument],
        array: Span,
        span: Span,
    ) -> Outcome<Array<usize>> {
        let (subscripts, origins, needs) = self.subscripts(dims, arguments, array)?;
        self.settle(&needs);
        let chosen = self.evaluator.index(&reduction::positions(dims), &subscripts);
        let chosen = chosen.map_err(|problem| self.problem(problem, span, &origins))?;
        let numbers = chosen.to_quantity().map(|q| q.values).ok_or(Reported)?;
        Ok(numbers.map(|position| value::to_size(*position).unwrap_or(0)))
    }

    /// Evaluates subscripts, which must be known before the run.
    fn subscripts(
        &mut self,
        dims: &[usize],
        arguments: &'p [Argument],
        array: Span,
    ) -> Outcome<(Vec<Index>, Vec<rustscape_ir::Origin>, Needs)> {
        let mut subscripts = Vec::with_capacity(arguments.len());
        let mut origins = vec![self.origin(array)];
        let mut needs = Needs::default();
        for (position, argument) in arguments.iter().enumerate() {
            origins.push(self.origin(argument.span));
            if argument.name.is_some() {
                let message = "an index has no name";
                return Err(self.fail("invalid-name", argument.span, message, "here"));
            }
            if matches!(argument.value.kind, Kind::All) {
                subscripts.push(Index::All);
                continue;
            }
            self.ends.push((dims.to_vec(), position, arguments.len()));
            let term = self.expr(&argument.value);
            self.ends.pop();
            let term = term?;
            needs = union(&needs, &term.needs);
            let Some(known) = term.known else {
                let message = "an index must be known before the run";
                let label = format!("is {}", term.describe());
                return Err(self.fail("not-fixed", argument.span, message, label));
            };
            subscripts.push(Index::At(known));
        }
        Ok((subscripts, origins, needs))
    }

    fn index(&mut self, array: &Operand, arguments: &'p [Argument], span: Span) -> Outcome<Term> {
        let term = &array.term;
        let dims = term.dims().to_vec();
        let (subscripts, mut origins, needs) = self.subscripts(&dims, arguments, span)?;
        origins[0] = array.origin.clone();
        let known = match &term.known {
            None => None,
            Some(known) => {
                let chosen = self.evaluator.index(known, &subscripts);
                Some(chosen.map_err(|problem| self.problem(problem, span, &origins))?)
            }
        };
        let run = match term.run.as_ref().filter(|_| !term.is_constant()) {
            None => None,
            Some(run) => {
                self.settle(&needs);
                let chosen = self.evaluator.index(&reduction::positions(&dims), &subscripts);
                let chosen = chosen.map_err(|problem| self.problem(problem, span, &origins))?;
                let order = chosen.to_quantity().map(|q| q.values).ok_or(Reported)?;
                let item = |i: &f64| run.items.items()[value::to_size(*i).unwrap_or(0)].clone();
                Some(Rc::new(Run { items: order.map(item), unit: run.unit.clone() }))
            }
        };
        let needs = if known.is_some() { union(&term.needs, &needs) } else { Needs::default() };
        Ok(Term { known, needs, run, varies: term.varies })
    }

    /// `thing.name`
    pub fn field(&mut self, thing: Thing, span: Span, name: &'p ast::Name) -> Outcome<Thing> {
        match thing {
            Thing::Node(node) => self.node_field(&node, name),
            Thing::Parts(parts) if parts.items.len() == 1 => self.part_field(&parts.items[0], name),
            Thing::Parts(parts) => {
                let mut terms = Vec::with_capacity(parts.items.len());
                for part in &parts.items {
                    if let Thing::Value(term) = self.part_field(part, name)? {
                        terms.push(term);
                    } else {
                        self.not_yet(unsupported::NODE_ARRAYS, name.span);
                        return Err(Reported);
                    }
                }
                Ok(Thing::List(terms))
            }
            Thing::Value(_) | Thing::List(_) => {
                let message = format!("a value has no member `{}`", name.text);
                let label = "belongs to a value".to_owned();
                let error = self.error("unknown-name", name.span, message, label);
                let help = "the settings of a variable can only be given, not read";
                let settings = ["value", "priority", "nominal", "imin", "imax"];
                Err(self.report(if settings.contains(&name.text.as_str()) {
                    error.help(help)
                } else {
                    error
                }))
            }
            Thing::Definition(_) => self.term_of(thing, span).map(Thing::Value),
        }
    }

    /// A member of a component inside this one.
    fn part_field(&mut self, part: &Part, name: &'p ast::Name) -> Outcome<Thing> {
        let compiled = Rc::clone(&part.compiled);
        let member = self.accessible(&compiled.members, compiled.file, name)?;
        match &member.binding {
            Binding::Value(term) => {
                if let Some(term) = seen_from_outside(term, part.id) {
                    Ok(Thing::Value(term))
                } else {
                    let message = format!("`{}` has no value that others can use", name.text);
                    let label = "is known only inside its component";
                    Err(self.fail("not-fixed", name.span, message, label))
                }
            }
            Binding::Node(node) => {
                Ok(Thing::Node(NodeValue { child: Some(part.id), ..node.clone() }))
            }
            Binding::Parts(_) => {
                let message = "the parts of a part cannot be used here";
                let error = self.error("access", name.span, message, "is inside another component");
                let help = "give the component in between a member for it";
                Err(self.report(error.help(help)))
            }
        }
    }

    /// The member of a component with a name, if this file may use it.
    pub fn accessible<'m>(
        &mut self,
        members: &'m std::collections::HashMap<String, Member>,
        file: usize,
        name: &ast::Name,
    ) -> Outcome<&'m Member> {
        let owner = &self.session.index.files[file].name;
        let Some(member) = members.get(&name.text) else {
            let message = format!("component `{owner}` has no member `{}`", name.text);
            let error = self.error("unknown-name", name.span, message, "is not known");
            let mut names: Vec<&str> = members
                .iter()
                .filter(|(_, member)| member.access == Access::Public)
                .map(|(name, _)| name.as_str())
                .collect();
            names.sort_unstable();
            let help = match closest(&name.text, names.iter().copied()) {
                Some(near) => format!("did you mean `{near}`?"),
                None => format!("it has: {}", names.join(", ")),
            };
            return Err(self.report(error.help(help)));
        };
        if member.access != Access::Public {
            let access = if member.access == Access::Private { "private" } else { "protected" };
            let message = format!("`{}` of component `{owner}` is {access}", name.text);
            let error = self
                .error("access", name.span, message, "cannot be used here")
                .at(&member.origin, "declared here");
            return Err(self.report(error));
        }
        Ok(member)
    }

    /// `node.name`: a variable or parameter of its domain, or one of the nodes
    /// that it bundles.
    fn node_field(&mut self, node: &NodeValue, name: &'p ast::Name) -> Outcome<Thing> {
        if let Some(selected) = node.select(&name.text) {
            return Ok(Thing::Node(selected));
        }
        let Some((at, domain)) = node.single() else {
            let mut names: Vec<&str> =
                node.leaves().iter().filter_map(|(leaf, ..)| leaf.split('.').next()).collect();
            names.dedup();
            let message = format!("this node has no part `{}`", name.text);
            let label = format!("bundles {}", names.join(", "));
            return Err(self.fail("unknown-name", name.span, message, label));
        };
        let domain = Rc::clone(domain);
        match domain.members.get(&name.text) {
            Some(DomainMember::Value(class, term)) => {
                let here = |expr: &Expr| {
                    let kind = match expr.kind() {
                        ExprKind::Variable(id) => ExprKind::Across(at, id_of(id.index())),
                        ExprKind::Parameter(id) => ExprKind::DomainParameter(at, id_of(id.index())),
                        other => other.clone(),
                    };
                    let expr = Expr::new(kind, self.origin(name.span));
                    match node.child {
                        Some(child) => {
                            Expr::new(ExprKind::Member(child, expr), self.origin(name.span))
                        }
                        None => expr,
                    }
                };
                let varies =
                    if *class == MemberClass::Parameters { Varies::Never } else { term.varies };
                let run = term.run.as_ref().map(|run| Rc::new(renamed(run, here)));
                let known = term.known.clone().filter(|_| run.is_none());
                Ok(Thing::Value(Term { known, needs: Needs::default(), run, varies }))
            }
            Some(DomainMember::Through(..)) => {
                let message =
                    format!("the flow `{}` of a node can be used only in branches", name.text);
                let error = self.error("misplaced", name.span, message, "used here");
                let help =
                    format!("declare a variable and let it flow: `x : node.{} -> *`", name.text);
                Err(self.report(error.help(help)))
            }
            None => {
                let mut names: Vec<&str> = domain.members.keys().map(String::as_str).collect();
                names.sort_unstable();
                let message = format!("domain `{}` has no member `{}`", domain.name, name.text);
                let error = self.error("unknown-name", name.span, message, "is not known");
                let help = match closest(&name.text, names.iter().copied()) {
                    Some(near) => format!("did you mean `{near}`?"),
                    None => format!("it has: {}", names.join(", ")),
                };
                Err(self.report(error.help(help)))
            }
        }
    }

    fn time(&mut self, span: Span) -> Outcome<Term> {
        self.running_operator("time", span)?;
        let unit = super::units().parse("s").map_err(|_| Reported)?;
        let items = Array::scalar(Expr::new(ExprKind::Time, self.origin(span)));
        Ok(Term::running(Run { items, unit: Some(unit) }, Varies::Always))
    }

    /// Checks that an operator that depends on time stands in an equation or
    /// an intermediate.
    fn running_operator(&mut self, name: &str, span: Span) -> Outcome {
        let member = self.busy.last().map(|id| self.entries[*id].class);
        if member.is_none_or(|class| class == MemberClass::Intermediates) {
            return Ok(());
        }
        let message = format!("`{name}` cannot be used in a declaration");
        let error = self.error("time-dependent", span, message, "depends on time");
        Err(self.report(error.help("use it in an equation")))
    }

    /// Calls a built-in function or an operator that depends on time.
    fn function(&mut self, name: &str, arguments: &'p [Argument], span: Span) -> Outcome<Term> {
        if let Some((_, what)) = unsupported::OPERATORS.iter().find(|(other, _)| *other == name) {
            self.not_yet(what, span);
            return Err(Reported);
        }
        if let Some(named) = arguments.iter().find(|argument| argument.name.is_some()) {
            let message = format!("`{name}` has no named arguments");
            return Err(self.fail("argument-count", named.span, message, "here"));
        }
        let operands = self.operands(arguments.iter().map(|argument| &argument.value))?;
        match name {
            "time" => Err(self.fail("argument-count", span, "`time` has no arguments", "here")),
            "der" => self.derivative(&operands, span),
            "nozc" => self.quiet(&operands, span),
            _ => self.call(name, &operands, span),
        }
    }

    pub fn call_for_several(
        &mut self,
        callee: &'p ast::Expr,
        arguments: &'p [Argument],
        span: Span,
        count: usize,
    ) -> Outcome<Vec<Term>> {
        let name = match &callee.kind {
            Kind::Name(name) if !self.is_local(name) => name.as_str(),
            _ => return Ok(vec![self.term_of_call(callee, arguments, span)?]),
        };
        if value::function(name).is_none() {
            return Ok(vec![self.term_of_call(callee, arguments, span)?]);
        }
        let operands = self.operands(arguments.iter().map(|argument| &argument.value))?;
        let mut needs = Needs::default();
        let mut values = Vec::new();
        for (operand, argument) in operands.iter().zip(arguments) {
            needs = union(&needs, &operand.term.needs);
            values.push(match &operand.term.known {
                Some(known) => known.clone(),
                // Sizes do not need the value.
                None if name == "size" => reduction::positions(operand.term.dims()),
                None => {
                    let message =
                        format!("several results of `{name}` need values known before the run");
                    let label = format!("is {}", operand.term.describe());
                    return Err(self.fail("not-fixed", argument.span, message, label));
                }
            });
        }
        let origins: Vec<_> = operands.iter().map(|operand| operand.origin.clone()).collect();
        let results = self.evaluator.call_multiple(name, &values, count);
        let results = results.map_err(|problem| self.problem(problem, span, &origins))?;
        self.warnings(span, &origins);
        let term = |value| Term { needs: Rc::clone(&needs), ..Term::constant(value) };
        Ok(results.into_iter().map(term).collect())
    }

    fn term_of_call(
        &mut self,
        callee: &'p ast::Expr,
        arguments: &'p [Argument],
        span: Span,
    ) -> Outcome<Term> {
        let thing = self.called(callee, arguments, span)?;
        self.term_of(thing, span)
    }

    /// `der(x)`
    fn derivative(&mut self, operands: &[Operand], span: Span) -> Outcome<Term> {
        self.running_operator("der", span)?;
        let [operand] = operands else {
            let message = format!("`der` takes 1 argument, not {}", operands.len());
            return Err(self.fail("argument-count", span, message, "here"));
        };
        let run = self.run(&operand.term, span)?;
        let origin = self.origin(span);
        let per_second = super::units().parse("1/s").map_err(|_| Reported)?;
        let unit = match &run.unit {
            Some(unit) if operand.term.varies != Varies::AtEvents => unit.clone(),
            _ => {
                let error = Diagnostic::error("no-derivative", "this has no time derivative")
                    .at(&operand.origin, "jumps instead of changing gradually");
                return Err(self.report(error));
            }
        };
        let unit = super::lowering::combined(&unit, &per_second, rustscape_units::Ratio::ONE)
            .map_err(|problem| {
                self.problem(problem, span, std::slice::from_ref(&operand.origin))
            })?;
        if operand.term.varies == Varies::Never {
            let zero = quantity(0.0, &unit, &origin);
            let items = run.items.map(|_| zero.clone());
            return Ok(Term::running(Run { items, unit: Some(unit) }, Varies::Never));
        }
        let items =
            run.items.map(|item| Expr::new(ExprKind::Derivative(item.clone()), origin.clone()));
        Ok(Term::running(Run { items, unit: Some(unit) }, Varies::Always))
    }

    /// `nozc(x)` or `nozc(x, flag)`: jumps of `x` do not stop the solver.
    fn quiet(&mut self, operands: &[Operand], span: Span) -> Outcome<Term> {
        let (operand, flag) = match operands {
            [operand] => (operand, None),
            [operand, flag] => (operand, Some(flag)),
            _ => {
                let message = format!("`nozc` takes 1 or 2 arguments, not {}", operands.len());
                return Err(self.fail("argument-count", span, message, "here"));
            }
        };
        if let Some(flag) = flag {
            let value = self.known(&flag.term, span)?;
            let wanted = self.evaluator.condition(&value);
            let origins = std::slice::from_ref(&flag.origin);
            if !wanted.map_err(|problem| self.problem(problem, span, origins))? {
                return Ok(operand.term.clone());
            }
        }
        if operand.term.varies == Varies::Never {
            return Ok(operand.term.clone());
        }
        let origin = self.origin(span);
        let mut call = super::lowering::Call {
            evaluator: &mut self.evaluator,
            name: "nozc",
            operands: std::slice::from_ref(operand),
            origin: &origin,
            consulted: std::collections::BTreeSet::new(),
        };
        let run = reduction::quiet(&mut call);
        let origins = std::slice::from_ref(&operand.origin);
        let run = run.map_err(|problem| self.problem(problem, span, origins))?;
        Ok(Term::running(run, operand.term.varies))
    }
}

/// The value of a member of a child in terms of the parent.
fn seen_from_outside(term: &Term, child: ChildId) -> Option<Term> {
    if term.is_constant() {
        return Some(term.clone());
    }
    let run = term.run.as_ref()?;
    let inside =
        |name: &Expr| Expr::new(ExprKind::Member(child, name.clone()), name.origin().clone());
    Some(Term { run: Some(Rc::new(renamed(run, inside))), ..term.clone() })
}

/// Names with a meaning only in equations.
fn is_operator(name: &str) -> bool {
    matches!(name, "der" | "time" | "nozc")
        || unsupported::OPERATORS.iter().any(|(other, _)| *other == name)
}

/// Positions in lists of the equation model.
fn id_of(index: usize) -> u32 {
    u32::try_from(index).unwrap_or(u32::MAX)
}
