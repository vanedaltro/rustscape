//! What names, points and indices refer to.

use std::rc::Rc;

use rustscape_ir::{ChildId, Diagnostic, Expr, ExprKind};

use rustscape_units::Unit;

use super::attributes::Access;
use super::elaborate::Elaborator;
use super::functions::Item;
use super::index::{self, Target};
use super::lowering::Operand;
use super::objects::node_list;
use super::reduction;
use super::report::{NOT_CHOSEN, Outcome, Reported};
use super::scope::{Binding, DomainMember, Member, NodeValue, Nodes, Part, Parts, renamed};
use super::term::{Needs, Run, Term, Varies, quantity, union};
use crate::spelling::closest;
use crate::syntax::ast::{self, Argument, Definition, ExprKind as Kind, MemberClass};
use crate::syntax::{Profile, Span};
use crate::value::{self, Array, Index};

/// What a part of an expression refers to.
#[derive(Debug)]
pub(super) enum Thing {
    Value(Term),
    Node(NodeValue),
    Parts(Rc<Parts>),
    /// One value from each component of an array.
    List(Vec<Term>),
    Nodes(Rc<Nodes>),
    /// The nodes with one name in each component of an array.
    NodeList(Vec<Nodes>),
    /// The component or domain in a file.
    Definition(usize),
    /// A user function.
    Function(Item),
    Enumeration(Item),
}

impl From<Binding> for Thing {
    fn from(binding: Binding) -> Self {
        match binding {
            Binding::Value(term) => Self::Value(term),
            Binding::Node(node) => Self::Node(node),
            Binding::Nodes(nodes) => Self::Nodes(nodes),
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
            Thing::Nodes(_) | Thing::NodeList(_) => (
                "type-mismatch",
                "is an array of nodes".to_owned(),
                Some("use a variable of one node, as in `p(1).v`"),
            ),
            Thing::Function(item) => {
                return self.call_function(item, Vec::new(), 1, span)?.pop().ok_or(Reported);
            }
            Thing::Enumeration(_) => (
                "type-mismatch",
                "is an enumeration".to_owned(),
                Some("use one of its members, as in `kind.first`"),
            ),
            Thing::Definition(file) => {
                let (_, definition) = self.session.definition(file)?;
                ("type-mismatch", format!("is {}", index::kind(definition)), None)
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
        if let Some(id) = self.visible(name) {
            return Some(self.entry(id).map(Thing::from));
        }
        self.active_mode(name).filter(|_| self.calls.is_empty()).map(|term| Ok(Thing::Value(term)))
    }

    pub fn is_local(&self, name: &str) -> bool {
        self.is_defined_inside(name)
            || self.visible(name).is_some()
            || self.calls.is_empty() && self.modes.contains_key(name)
    }

    /// Whether `let`, a loop or a function gives a name a meaning here.
    pub fn is_defined_inside(&self, name: &str) -> bool {
        let mut scope = self.scope.as_ref();
        while let Some(frame) = scope {
            if frame.names.borrow().contains_key(name) {
                return true;
            }
            scope = frame.outer.as_ref();
        }
        false
    }

    /// What an expression of names, points and indices refers to.
    pub fn thing(&mut self, expr: &'p ast::Expr) -> Outcome<Thing> {
        match &expr.kind {
            Kind::Name(name) => {
                if let Some(found) = self.local(name, expr.span) {
                    return found;
                }
                if let Some(item) = self.local_function(name) {
                    return Ok(Thing::Function(item));
                }
                if name == "time" {
                    return self.time(expr.span).map(Thing::Value);
                }
                if value::function(name).is_some() || is_operator(name) {
                    return self.function(name, &[], expr.span).map(Thing::Value);
                }
                if self.is_of_program(name) {
                    return self.call_program(name, &[], expr.span).map(Thing::Value);
                }
                self.defined_elsewhere(expr)
            }
            Kind::Field(object, name) => {
                if let Some(result) = self.mechanism_result(object, name)? {
                    return Ok(Thing::Value(result));
                }
                let head = expr.as_path().map(|path| path.names[0].text.clone());
                if head.is_some_and(|head| !self.is_local(&head)) {
                    return self.defined_elsewhere(expr);
                }
                let thing = self.nested(object.span, |this| this.thing(object))?;
                self.field(thing, object.span, name)
            }
            Kind::Call(callee, arguments) => self.called(callee, arguments, expr.span),
            Kind::Paren(inner) if self.is_object(inner) => self.thing(inner),
            Kind::Matrix(rows) if self.is_object(expr) => self.object_matrix(rows, expr.span),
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
        match self.session.index.resolve(self.file_index(), &path) {
            Ok(found) => match found.target {
                Target::File(file) if found.used == path.names.len() => {
                    let (_, definition) = self.session.definition(file)?;
                    let item = Item { file, local: None };
                    Ok(match definition {
                        Definition::Function(_) => Thing::Function(item),
                        Definition::Enumeration(_) => Thing::Enumeration(item),
                        _ => Thing::Definition(file),
                    })
                }
                Target::File(file) => {
                    let (_, definition) = self.session.definition(file)?;
                    let name = &path.names[found.used];
                    if matches!(definition, Definition::Enumeration(_))
                        && found.used + 1 == path.names.len()
                    {
                        let item = Item { file, local: None };
                        return self.enumeration_member(item, name).map(Thing::Value);
                    }
                    let message =
                        format!("`{}` has no `{}`", self.session.index.files[file].name, name.text);
                    let label = format!("belongs to {}", index::kind(definition));
                    Err(self.fail("unknown-name", name.span, message, label))
                }
                Target::Local => {
                    let first = &path.names[0].text;
                    match (self.local_enumeration(first), path.names.as_slice()) {
                        (Some(item), [_]) => Ok(Thing::Enumeration(item)),
                        (Some(item), [_, name]) => {
                            self.enumeration_member(item, name).map(Thing::Value)
                        }
                        _ => {
                            let message = format!("`{}` has no meaning here", path.text());
                            Err(self.fail("unknown-name", expr.span, message, "is not known"))
                        }
                    }
                }
                Target::Namespace => {
                    let message = "a namespace is not a value";
                    Err(self.fail("type-mismatch", expr.span, message, "is a namespace"))
                }
            },
            Err(error) => {
                let unknown = error.code.as_deref() == Some("unknown-name");
                let first = &path.names[0];
                if unknown && self.calls.is_empty() && self.exists_sometimes(&first.text) {
                    if self.incomplete {
                        return Err(Reported);
                    }
                    return Err(self.report(error.help(NOT_CHOSEN)));
                }
                let error = match (unknown, error.help.is_some()) {
                    (true, false) => match self.suggestion(&first.text) {
                        Some(near)
                            if path.names.len() == 1 || !self.session.index.exists(&first.text) =>
                        {
                            error.help(format!("did you mean `{near}`?"))
                        }
                        None if path.names.len() == 1 => error.help(
                            "`docs/language/functions.md` lists the functions, and \
                             `docs/compatibility.md` the parts of the language",
                        ),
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
            && let Some(held) = self.frozen(name, arguments, span)
        {
            return held.map(Thing::Value);
        }
        if let Kind::Name(name) = &callee.kind
            && let Some(position) = self.external(name)
        {
            return self.call_external(position, arguments, span).map(Thing::Value);
        }
        if let Kind::Name(name) = &callee.kind
            && !self.is_local(name)
            && self.local_function(name).is_none()
            && (value::function(name).is_some() || is_operator(name))
        {
            if let Some(found) = self.object_call(name, arguments, span) {
                return found;
            }
            return self.function(name, arguments, span).map(Thing::Value);
        }
        if let Kind::Name(name) = &callee.kind
            && !self.is_local(name)
            && self.local_function(name).is_none()
            && self.is_of_program(name)
        {
            return self.call_program(name, arguments, span).map(Thing::Value);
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
            thing @ (Thing::Node(_) | Thing::Nodes(_)) => {
                let nodes = node_list(thing).and_then(|mut list| list.pop());
                let nodes = nodes.ok_or(Reported)?;
                let order = self.chosen(&nodes.dims, arguments, callee.span, span)?;
                let mut items: Vec<_> =
                    order.items().iter().map(|i| nodes.items[*i].clone()).collect();
                if items.len() == 1 {
                    return Ok(Thing::Node(items.swap_remove(0)));
                }
                Ok(Thing::Nodes(Rc::new(Nodes { dims: order.dims().to_vec(), items })))
            }
            Thing::Function(item) => {
                let operands = self.plain_operands(arguments)?;
                let mut results = self.call_function(item, operands, 1, span)?;
                results.pop().map(Thing::Value).ok_or(Reported)
            }
            Thing::Enumeration(item) => {
                let operands = self.plain_operands(arguments)?;
                self.enumeration_value(item, &operands, span).map(Thing::Value)
            }
            other => self.term_of(other, callee.span).map(Thing::Value),
        }
    }

    /// Arguments of a function, which have no names.
    pub fn plain_operands(&mut self, arguments: &'p [Argument]) -> Outcome<Vec<Operand>> {
        if let Some(named) = arguments.iter().find(|argument| argument.name.is_some()) {
            let message = "the arguments of a function have no names";
            return Err(self.fail("argument-count", named.span, message, "here"));
        }
        self.operands(arguments.iter().map(|argument| &argument.value))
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

    pub fn index(
        &mut self,
        array: &Operand,
        arguments: &'p [Argument],
        span: Span,
    ) -> Outcome<Term> {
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
                let found: Vec<Thing> = parts
                    .items
                    .iter()
                    .map(|part| self.part_field(part, name))
                    .collect::<Outcome<_>>()?;
                Ok(gathered(found))
            }
            Thing::Nodes(nodes) => {
                let found: Vec<Thing> = nodes
                    .items
                    .iter()
                    .map(|node| self.node_field(node, name))
                    .collect::<Outcome<_>>()?;
                Ok(gathered(found))
            }
            Thing::NodeList(_) => {
                let message = "choose one component before the point";
                let error = self.error("misplaced", name.span, message, "belongs to several nodes");
                Err(self.report(error.help("write the index first, as in `cell(1).p`")))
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
            Thing::Definition(_) | Thing::Function(_) | Thing::Enumeration(_) => {
                self.term_of(thing, span).map(Thing::Value)
            }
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
            Binding::Nodes(nodes) => {
                let own = |node: &NodeValue| NodeValue { child: Some(part.id), ..node.clone() };
                let items = nodes.items.iter().map(own).collect();
                Ok(Thing::Nodes(Rc::new(Nodes { dims: nodes.dims.clone(), items })))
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
                        ExprKind::DomainData(_, index) => ExprKind::DomainData(at, *index),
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
    pub fn running_operator(&mut self, name: &str, span: Span) -> Outcome {
        if !self.calls.is_empty() {
            let message = format!("`{name}` cannot be used in a function");
            let error = self.error("time-dependent", span, message, "depends on time");
            return Err(self.report(error.help(
                "a function computes its result only from its arguments; pass this as one",
            )));
        }
        let member = self.busy.last().map(|id| self.entries[*id].class);
        let reading = self.reading == Some(self.busy.len());
        if reading || member.is_none_or(|class| class == MemberClass::Intermediates) {
            return Ok(());
        }
        let message = format!("`{name}` cannot be used in a declaration");
        let error = self.error("time-dependent", span, message, "depends on time");
        Err(self.report(error.help("use it in an equation")))
    }

    /// Calls a built-in function or an operator that depends on time.
    fn function(&mut self, name: &str, arguments: &'p [Argument], span: Span) -> Outcome<Term> {
        match name {
            "delay" => return self.delay(arguments, span),
            "integ" => return self.integral(arguments, span),
            "tablelookup" => return self.table_lookup(arguments, span),
            "scatteredlookup" => return self.scattered_lookup(arguments, span),
            "edge" | "initialevent" => {
                self.running_operator(name, span)?;
                let message = format!("`{name}` is an event and has no value");
                let error = self.error("misplaced", span, message, "is no condition");
                return Err(self.report(error.help("use it after `when` in an `events` section")));
            }
            _ => {}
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
            "unit" if operands.len() == 1 => self.unit_of(&operands[0], span),
            "checked" => {
                self.only_in_scape("checked", span)?;
                self.call(name, &operands, span)
            }
            _ => self.call(name, &operands, span),
        }
    }

    /// Refuses a function that the Simscape language does not have in its files.
    fn only_in_scape(&mut self, name: &str, span: Span) -> Outcome {
        if self.file().parse.profile() != Profile::Compatible {
            return Ok(());
        }
        let message = format!("`{name}` cannot be used in `.ssc` files");
        let error = self.error("scape-only", span, message, "is a feature of Scape");
        Err(self.report(error.help("rename the file to `.scape`")))
    }

    /// `unit(x)`: known before the run even if `x` is not.
    fn unit_of(&mut self, operand: &Operand, span: Span) -> Outcome<Term> {
        self.only_in_scape("unit", span)?;
        let unit = match (&operand.term.run, &operand.term.known) {
            (Some(run), _) => run.unit.clone(),
            (None, Some(known)) => known.to_quantity().map(|q| q.measure.unit().clone()),
            (None, None) => None,
        };
        Ok(Term::constant(value::one_in(&unit.unwrap_or_else(Unit::one))))
    }

    pub fn call_for_several(
        &mut self,
        callee: &'p ast::Expr,
        arguments: &'p [Argument],
        span: Span,
        count: usize,
    ) -> Outcome<Vec<Term>> {
        if let Some(item) = self.function_named(callee)? {
            let operands = self.plain_operands(arguments)?;
            return self.call_function(item, operands, count, span);
        }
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
                None if name == "size" => {
                    self.rely_on_size(operand);
                    reduction::positions(operand.term.dims())
                }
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

    /// The user function that is called, unless it is something else.
    fn function_named(&mut self, callee: &'p ast::Expr) -> Outcome<Option<Item>> {
        let Some(path) = callee.as_path() else { return Ok(None) };
        let first = &path.names[0].text;
        if self.is_local(first) {
            return Ok(None);
        }
        if path.names.len() == 1 {
            if let Some(item) = self.local_function(first) {
                return Ok(Some(item));
            }
            if value::function(first).is_some() || is_operator(first) {
                return Ok(None);
            }
        }
        Ok(match self.thing(callee)? {
            Thing::Function(item) => Some(item),
            _ => None,
        })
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
        if let Some(delay) = self.delayed(run.items.items()) {
            return Err(self.no_delayed_derivative(&delay, span));
        }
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

/// The same member of several things, as a list.
fn gathered(found: Vec<Thing>) -> Thing {
    let (mut terms, mut nodes) = (Vec::new(), Vec::new());
    for thing in found {
        match thing {
            Thing::Value(term) => terms.push(term),
            other => nodes.extend(node_list(other).unwrap_or_default()),
        }
    }
    if nodes.is_empty() { Thing::List(terms) } else { Thing::NodeList(nodes) }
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
pub(super) fn is_operator(name: &str) -> bool {
    matches!(
        name,
        "der"
            | "time"
            | "nozc"
            | "delay"
            | "integ"
            | "edge"
            | "initialevent"
            | "tablelookup"
            | "scatteredlookup"
    )
}

/// Positions in lists of the equation model.
fn id_of(index: usize) -> u32 {
    u32::try_from(index).unwrap_or(u32::MAX)
}
