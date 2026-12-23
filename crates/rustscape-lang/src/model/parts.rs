//! Components inside a component, and nodes.

use std::collections::{BTreeMap, HashMap};
use std::rc::Rc;

use rustscape_ir::Priority;
use rustscape_units::Unit;

use super::attributes::External;
use super::elaborate::{Declaration, Elaborator};
use super::index;
use super::plan;
use super::report::{Outcome, Reported};
use super::scope::{Binding, Compiled, DomainMember, NodeValue, Part, Parts, element_names};
use super::session::{Given, GivenValue};
use super::term::{Run, Term, Varies, sizes};
use crate::spelling::closest;
use crate::syntax::Span;
use crate::syntax::ast::{self, Argument, Definition, ExprKind, MemberClass};
use crate::value::{self, Array};

/// Largest number of components with one name.
const PART_LIMIT: usize = 1_000_000;

/// What a parent says about a member of a child.
#[derive(Debug, Default)]
struct Setting {
    value: Option<(Term, Span)>,
    priority: Option<Priority>,
    /// Where the member is named.
    name: Option<ast::Name>,
}

/// An array of components during its evaluation.
#[derive(Debug)]
pub(super) struct PartArray<'p> {
    layer: usize,
    /// The elements by their indices, counted from zero.
    slots: HashMap<Vec<usize>, PartSlot<'p>>,
}

#[derive(Debug)]
enum PartSlot<'p> {
    /// Its declaration and the name it will have.
    Waiting(Box<Declaration<'p>>, String),
    Busy,
    Done(Outcome<Part>),
}

impl<'p> Elaborator<'_, 'p> {
    /// All components with one name.
    pub fn parts(&mut self, id: usize) -> Outcome<Binding> {
        let (layer, name) = (self.layer, self.entries[id].name);
        let declarations = self.entries[id].declarations.clone();
        let mut places: BTreeMap<Vec<usize>, usize> = BTreeMap::new();
        for (position, declaration) in declarations.iter().enumerate() {
            let scope = declaration.scope.clone();
            let index = self.within(layer, scope, |this| this.part_index(declaration))?;
            if let Some(other) = places.insert(index, position) {
                let first = self.origin(declarations[other].span);
                let message = format!("this element of `{name}` is declared twice");
                let error = self.error("duplicate-name", declaration.span, message, "again here");
                return Err(self.report(error.at(&first, "first declared here")));
            }
        }
        let rank = places.keys().map(Vec::len).max().unwrap_or(0).max(2);
        let mut dims = vec![1; rank];
        for index in places.keys() {
            index.iter().enumerate().for_each(|(d, i)| dims[d] = dims[d].max(i + 1));
        }
        let count = dims.iter().try_fold(1_usize, |count, size| count.checked_mul(*size));
        if places.keys().any(|index| index.len() != places.keys().next().map_or(0, Vec::len))
            || count.is_none_or(|count| count != places.len() || count > PART_LIMIT)
        {
            let message = format!("some elements of `{name}` are missing");
            let label = format!("{} elements of a {} array", places.len(), sizes(&dims));
            let error = self.error("missing-element", declarations[0].span, message, label);
            return Err(self.report(error.help("a loop must declare every element, from 1 on")));
        }
        // The first index varies fastest.
        let mut order: Vec<(Vec<usize>, usize)> = places.into_iter().collect();
        order.sort_by(|(a, _), (b, _)| a.iter().rev().cmp(b.iter().rev()));
        let names = element_names(&self.built_name(id), &dims);
        let mut array = PartArray { layer, slots: HashMap::new() };
        for ((index, position), name) in order.iter().zip(names) {
            let declaration = declarations[*position].clone();
            array.slots.insert(index.clone(), PartSlot::Waiting(Box::new(declaration), name));
        }
        self.arrays.insert(name, array);
        // All are tried, so that each reports its own mistakes.
        let items: Vec<Outcome<Part>> =
            order.iter().map(|(index, _)| self.part_at(name, index)).collect();
        self.arrays.remove(name);
        let items = items.into_iter().collect::<Outcome<Vec<Part>>>()?;
        Ok(Binding::Parts(Rc::new(Parts { dims, items })))
    }

    /// One element of an array that is being evaluated. The type of a signal
    /// may depend on other elements, in any order.
    pub fn part_at(&mut self, name: &'p str, index: &[usize]) -> Outcome<Part> {
        let array = self.arrays.get_mut(name).ok_or(Reported)?;
        let layer = array.layer;
        let slot = array.slots.get_mut(index).ok_or(Reported)?;
        let (declaration, part_name) = match std::mem::replace(slot, PartSlot::Busy) {
            PartSlot::Waiting(declaration, part_name) => (declaration, part_name),
            // It is needed for its own type, which therefore stays open.
            PartSlot::Busy => return Err(Reported),
            PartSlot::Done(part) => {
                *slot = PartSlot::Done(part.clone());
                return part;
            }
        };
        let attention = self.session.reports.attend_base();
        let scope = declaration.scope.clone();
        let part = self.within(layer, scope, |this| {
            let span = declaration.span;
            this.nested(span, |this| this.part(&declaration, index, part_name))
        });
        self.session.reports.attend(attention);
        self.failed |= part.is_err();
        if let Some(array) = self.arrays.get_mut(name) {
            array.slots.insert(index.to_vec(), PartSlot::Done(part.clone()));
        }
        part
    }

    /// The index in a declaration such as `cell(i, j) = ...`, from zero.
    fn part_index(&mut self, declaration: &Declaration<'p>) -> Outcome<Vec<usize>> {
        let mut index = Vec::new();
        for argument in declaration.index.unwrap_or_default() {
            let term = self.expr(&argument.value)?;
            let known = self.known(&term, argument.span)?;
            let number = known.to_quantity().filter(|q| q.measure.is_dimensionless());
            let number = number.and_then(|q| q.to_si().single().copied());
            let whole = number.and_then(value::to_integer).and_then(|i| usize::try_from(i).ok());
            let Some(whole) = whole.filter(|whole| (1..=PART_LIMIT).contains(whole)) else {
                let message = "an index is a whole number, and the first element has index 1";
                let label = format!("is {}", known.describe());
                return Err(self.fail("index-out-of-range", argument.span, message, label));
            };
            index.push(whole - 1);
        }
        Ok(index)
    }

    /// Finds a definition that a declaration names.
    fn named(
        &mut self,
        declaration: &Declaration<'p>,
        wanted: &'static str,
    ) -> Outcome<(usize, &'p Definition, &'p [Argument], Span)> {
        let Some(value) = &declaration.member.value else {
            let message = format!("this member needs {wanted}");
            return Err(self.fail(
                "no-value",
                declaration.span,
                message,
                "is declared without one",
            ));
        };
        let (target, arguments) = match &value.kind {
            ExprKind::Call(target, arguments) => (&**target, arguments.as_slice()),
            _ => (value, [].as_slice()),
        };
        let found = self.thing(target)?;
        let super::access::Thing::Definition(file) = found else {
            let message = format!("expected {wanted}");
            return Err(self.fail("type-mismatch", target.span, message, "is something else"));
        };
        let (_, definition) = self.session.definition(file)?;
        let fits = match definition {
            Definition::Component(_) => wanted == "a component",
            Definition::Domain(_) => wanted == "a domain",
            _ => false,
        };
        if !fits {
            let label = format!("is {}", index::kind(definition));
            return Err(self.fail(
                "type-mismatch",
                target.span,
                format!("expected {wanted}"),
                label,
            ));
        }
        if let Some(circle) = self.session.circle(file) {
            let message = format!("a definition contains itself: `{circle}`");
            let label = "leads back to the start";
            return Err(self.fail("cyclic-composition", target.span, message, label));
        }
        Ok((file, definition, arguments, target.span))
    }

    /// One component.
    fn part(
        &mut self,
        declaration: &Declaration<'p>,
        index: &[usize],
        name: String,
    ) -> Outcome<Part> {
        let (file, _, arguments, span) = self.named(declaration, "a component")?;
        let settings = self.settings(arguments)?;
        let outline = self.session.outline(file);
        let mut given = Given::default();
        for (name, setting) in &settings {
            let parameter =
                outline.get(name.as_str()).is_none_or(|o| o.class == MemberClass::Parameters);
            if let (Some((term, span)), true) = (&setting.value, parameter) {
                let unit = term.run.as_ref().map(|run| run.unit.clone().unwrap_or_else(Unit::one));
                let known = term.known.as_ref();
                let unit = unit.or_else(|| Some(known?.as_quantity()?.measure.unit().clone()));
                given.parameters.insert(
                    name.clone(),
                    GivenValue {
                        known: term.known.clone(),
                        dims: term.dims().to_vec(),
                        unit,
                        origin: self.origin(*span),
                    },
                );
            }
        }
        for (input, member) in outline.iter() {
            if member.open && member.class == MemberClass::Inputs {
                let owner = declaration.member.target.clone();
                let owner = match &owner {
                    ast::Target::Name(name) | ast::Target::Element(name, _) => name.text.clone(),
                    _ => continue,
                };
                if let Some(found) = self.incoming(&(owner, index.to_vec(), (*input).to_owned())) {
                    given.inputs.insert((*input).to_owned(), found);
                }
            }
        }
        let compiled = self.nested(span, |this| this.session.component(file, &given))?;
        for name in &compiled.consulted {
            if let Some((term, _)) = settings.get(name).and_then(|setting| setting.value.as_ref()) {
                self.settle(&term.needs.clone());
            }
        }
        let mut child = plan::Child {
            name,
            component: compiled.id,
            values: Vec::new(),
            targets: Vec::new(),
            origin: self.origin(declaration.span),
        };
        let mut failed = false;
        for (name, setting) in &settings {
            failed |= self.set_member(&mut child, &compiled, name, setting).is_err();
        }
        if failed {
            return Err(Reported);
        }
        Ok(Part { id: self.plan.child(child), compiled })
    }

    /// Reads the arguments of a component: `R = 1`, `x.value = 2`,
    /// `x = {value = 2, priority = priority.high}`.
    fn settings(&mut self, arguments: &'p [Argument]) -> Outcome<BTreeMap<String, Setting>> {
        let mut settings: BTreeMap<String, Setting> = BTreeMap::new();
        let mut failed = false;
        for argument in arguments {
            failed |= self.setting(&mut settings, argument).is_err();
        }
        if failed { Err(Reported) } else { Ok(settings) }
    }

    fn setting(
        &mut self,
        settings: &mut BTreeMap<String, Setting>,
        argument: &'p Argument,
    ) -> Outcome {
        let Some(path) = &argument.name else {
            let message = "the arguments of a component need names";
            let error = self.error("argument-count", argument.span, message, "has no name");
            return Err(self.report(error.help("write `name = value`")));
        };
        let first = &path.names[0];
        let setting = settings.entry(first.text.clone()).or_default();
        let mut parts: Vec<(&str, &'p ast::Expr, Span)> = Vec::new();
        match (path.names.as_slice(), &argument.value.kind) {
            ([_], ExprKind::Fields(fields)) => {
                for field in fields {
                    let name = field.name.as_ref().and_then(|path| path.names.first());
                    parts.push((name.map_or("", |name| &name.text), &field.value, field.span));
                }
            }
            ([_], _) => parts.push(("value", &argument.value, first.span)),
            ([_, part], _) => parts.push((&part.text, &argument.value, part.span)),
            _ => {
                let message = "only direct members of a component can be set";
                return Err(self.fail("access", path.span, message, "is inside one of its parts"));
            }
        }
        setting.name = Some(first.clone());
        for (part, value, span) in parts {
            let twice = match part {
                "value" => setting.value.replace((self.expr(value)?, value.span)).is_some(),
                "priority" => setting.priority.replace(self.priority(value)?).is_some(),
                "nominal" | "imin" | "imax" => {
                    self.not_yet("setting the scale or limits of a variable from outside is", span);
                    return Err(Reported);
                }
                other => {
                    let message = format!("a member has no setting `{other}`");
                    let error = self.error("unknown-name", span, message, "is not known");
                    let near = closest(other, ["value", "priority"]).unwrap_or("value");
                    return Err(self.report(error.help(format!("did you mean `{near}`?"))));
                }
            };
            if twice {
                let message = format!("`{}` is set twice", path.text());
                return Err(self.fail("duplicate-name", path.span, message, "set again here"));
            }
        }
        Ok(())
    }

    /// Checks one setting and adds it to the child.
    fn set_member(
        &mut self,
        child: &mut plan::Child,
        compiled: &Rc<Compiled>,
        name: &str,
        setting: &Setting,
    ) -> Outcome {
        let Some(written) = &setting.name else { return Err(Reported) };
        let member = self.accessible(&compiled.members, compiled.file, written)?;
        let Binding::Value(term) = &member.binding else {
            let message = format!("`{name}` is no parameter or variable");
            return Err(self.fail("access", written.span, message, "cannot be set"));
        };
        match member.class {
            MemberClass::Parameters => {
                if setting.priority.is_some() {
                    let message = format!("`{name}` is a parameter and has no priority");
                    return Err(self.fail("access", written.span, message, "is a parameter"));
                }
                let (Some((value, span)), true) = (&setting.value, term.run.is_some()) else {
                    // What is not adjustable became part of the component.
                    return Ok(());
                };
                if value.varies != Varies::Never {
                    let message = "a parameter value cannot depend on something that varies";
                    let label = format!("is {}", value.describe());
                    return Err(self.fail("not-fixed", *span, message, label));
                }
                let run = self.run(value, *span)?;
                let (items, _) = Run::clone(&run).into_numbers(&self.origin(*span));
                let names = element_names(name, items.dims());
                child.values.extend(names.into_iter().zip(items.into_items()));
                Ok(())
            }
            MemberClass::Variables => {
                let dims = term.dims().to_vec();
                let mut values = vec![None; dims.iter().product()];
                if let Some((value, span)) = &setting.value {
                    let (items, dims) = self.initial_values(value, *span, term)?;
                    debug_assert_eq!(dims, term.dims());
                    values = items.into_iter().map(Some).collect();
                }
                for (name, value) in element_names(name, &dims).into_iter().zip(values) {
                    child.targets.push((name, value, setting.priority));
                }
                Ok(())
            }
            _ => {
                let message = format!("`{name}` cannot be set here");
                let error = self
                    .error("access", written.span, message, "is no parameter or variable")
                    .at(&member.origin, "declared here");
                Err(self.report(error.help("supply inputs with `connect`")))
            }
        }
    }

    /// Checks an initial value for a variable of a child.
    fn initial_values(
        &mut self,
        value: &Term,
        span: Span,
        declared: &Term,
    ) -> Outcome<(Vec<rustscape_ir::Expr>, Vec<usize>)> {
        if value.varies != Varies::Never {
            let message = "an initial value may depend only on parameters";
            return Err(self.fail("not-fixed", span, message, format!("is {}", value.describe())));
        }
        let run = self.run(value, span)?;
        let (items, unit) = Run::clone(&run).into_numbers(&self.origin(span));
        let wanted =
            declared.run.as_ref().and_then(|run| run.unit.clone()).unwrap_or_else(Unit::one);
        if !unit.is_commensurate(&wanted) {
            let message = format!("cannot start a variable in `{wanted}` with a value in `{unit}`");
            return Err(self.fail("unit-mismatch", span, message, format!("has unit {unit}")));
        }
        if items.dims() != declared.dims() {
            let message = format!(
                "sizes {} and {} do not match",
                sizes(items.dims()),
                sizes(declared.dims())
            );
            let label = format!("is {}", sizes(items.dims()));
            return Err(self.fail("size-mismatch", span, message, label));
        }
        let dims = items.dims().to_vec();
        Ok((items.into_items(), dims))
    }

    /// A connection point.
    pub fn node(&mut self, id: usize, declaration: &Declaration<'p>) -> Outcome<Binding> {
        let (file, _, arguments, span) = self.named(declaration, "a domain")?;
        let domain = self.nested(span, |this| this.session.domain(file))?;
        let name = self.built_name(id);
        let origin = self.origin(declaration.span);
        let node = self.plan.node(name, domain.id, origin);
        let value = NodeValue { child: None, node, domain, prefix: String::new() };
        let mut failed = false;
        for argument in arguments {
            failed |= self.network_value(&value, argument).is_err();
        }
        if failed { Err(Reported) } else { Ok(Binding::Node(value)) }
    }

    /// `name = value` after the domain of a node: the node sets a parameter
    /// for its whole network.
    fn network_value(&mut self, node: &NodeValue, argument: &'p Argument) -> Outcome {
        let name = argument.name.as_ref().and_then(|path| match path.names.as_slice() {
            [name] => Some(name),
            _ => None,
        });
        let Some(name) = name else {
            let message = "the arguments of a domain are `parameter = value`";
            return Err(self.fail("argument-count", argument.span, message, "is something else"));
        };
        let Some((at, domain)) = node.single() else {
            let message = "a bundle has no parameters; set those of its parts";
            return Err(self.fail("bundle", argument.span, message, "here"));
        };
        let parameter = if let Some(DomainMember::Value(MemberClass::Parameters, term)) =
            domain.members.get(&name.text)
        {
            term.clone()
        } else {
            let message = format!("domain `{}` has no parameter `{}`", domain.name, name.text);
            let mut names: Vec<&str> = domain
                .members
                .iter()
                .filter(|(_, m)| matches!(m, DomainMember::Value(MemberClass::Parameters, _)))
                .map(|(name, _)| name.as_str())
                .collect();
            names.sort_unstable();
            let error = self.error("unknown-name", name.span, message, "is not known");
            return Err(self.report(match closest(&name.text, names.iter().copied()) {
                Some(near) => error.help(format!("did you mean `{near}`?")),
                None if names.is_empty() => error,
                None => error.help(format!("it has: {}", names.join(", "))),
            }));
        };
        let value = self.expr(&argument.value)?;
        let (items, dims) = self.initial_values(&value, argument.value.span, &parameter)?;
        for (name, item) in element_names(&name.text, &dims).into_iter().zip(items) {
            let origin = self.origin(argument.span);
            self.plan.network_values.push((at, name, item, origin));
        }
        Ok(())
    }

    /// Checks what the user or parent sets that does not exist here, or that
    /// may not be set.
    pub fn check_given(&mut self) {
        if !self.given.outermost {
            return;
        }
        let parameters =
            self.given.parameters.iter().map(|(name, given)| (name, &given.origin, true));
        let targets = self.given.targets.iter().map(|(name, given)| (name, &given.origin, false));
        let all: Vec<_> = parameters.chain(targets).collect();
        for (name, origin, parameter) in all {
            let wanted = if parameter { MemberClass::Parameters } else { MemberClass::Variables };
            let found = self.outward(name).map(|id| &self.entries[id]);
            let entry = match found {
                Some(entry) if entry.class == wanted => entry,
                Some(_) => {
                    let message = format!("`{name}` is no parameter or variable");
                    let error = rustscape_ir::Diagnostic::error("access", message);
                    self.failed = true;
                    self.report(error.at(origin, "cannot be set"));
                    continue;
                }
                None => {
                    let message = format!("there is no parameter or variable `{name}`");
                    let error = rustscape_ir::Diagnostic::error("unknown-name", message)
                        .at(origin, "is not known");
                    let names = self.entries.iter().map(|entry| entry.name);
                    let error = match closest(name, names) {
                        Some(near) => error.help(format!("did you mean `{near}`?")),
                        None => error,
                    };
                    self.failed = true;
                    self.report(error);
                    continue;
                }
            };
            let external = entry.external.unwrap_or_else(|| entry.attributes.external());
            if external != External::Modify {
                let source = &self.session.index.files[self.layers[entry.layer]];
                let declared = source.parse.origin(entry.declarations[0].span);
                let error = rustscape_ir::Diagnostic::error(
                    "access",
                    format!("`{name}` cannot be modified from outside"),
                );
                self.failed = true;
                self.report(error.at(origin, "is set here").at(&declared, "declared here"));
            }
        }
    }
}

/// A constant of zeros with a size and unit.
pub(super) fn zeros(dims: Vec<usize>, unit: &Unit) -> Term {
    let count = dims.iter().product();
    let zero = unit.from_si(0.0, rustscape_units::Temperature::Absolute);
    let items = Array::build(dims, vec![zero; count]);
    Term::constant(value::Value::quantity(items, unit.clone()))
}
