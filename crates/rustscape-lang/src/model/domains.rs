//! Domains.

use std::collections::{BTreeMap, HashMap};
use std::rc::Rc;

use rustscape_ir::{
    Domain, DomainBuilder, Expr, ExprKind, NodeId, NodeRef, NumberArray, Origin, Shape,
};

use super::attributes::Place;
use super::elaborate::{Declaration, Elaborator, State};
use super::equations::{Check, Relations};
use super::foundation;
use super::plan::{Variable, VariableClass};
use super::report::{Outcome, Reported};
use super::scope::{Binding, CompiledDomain, DomainMember, NodeValue, element_names};
use super::tables::elements_of;
use super::term::{Run, Term, Varies};
use crate::syntax::Span;
use crate::syntax::ast::{Definition, MemberClass, Section};
use crate::value::Array;

impl<'p> Elaborator<'_, 'p> {
    /// Compiles the domain in a file.
    pub fn domain(mut self, file: usize) -> Outcome<Rc<CompiledDomain>> {
        self.layers = vec![file];
        let (_, definition) = self.session.definition(file)?;
        let Definition::Domain(domain) = definition else { return Err(Reported) };
        self.read_attributes(&domain.attributes, Place::Domain);
        for section in &domain.sections {
            self.domain_section(section);
        }
        let mut consulted = BTreeMap::new();
        for id in 0..self.entries.len() {
            let result = self.entry(id);
            self.note(result);
            self.note_consulted(&mut consulted, self.entries[id].declarations[0].span);
        }
        for (placed, initial) in std::mem::take(&mut self.equations) {
            let mut found = Relations::default();
            let result =
                self.within(0, placed.scope, |this| this.statement(placed.item, &mut found));
            self.note(result);
            let span = super::definitions::statement_span(placed.item);
            self.note_consulted(&mut consulted, span);
            if initial {
                self.failed = true;
                self.fail("misplaced", span, "a domain has no initial equations", "used here");
            }
            self.plan.equations.extend(found.equations);
            self.plan.checks.extend(found.checks.into_iter().map(|check| (check, false)));
        }
        if self.failed {
            return Err(Reported);
        }
        // Whoever reads a value without expressions gets that of the defaults.
        for entry in &self.entries {
            let State::Ready(Binding::Value(Term { needs, run: None, .. })) = &entry.state else {
                continue;
            };
            let place = self.origin(entry.declarations[0].span);
            for need in needs.iter() {
                let name = self.entries[*need].name.to_owned();
                consulted.entry(name).or_insert_with(|| place.clone());
            }
        }
        let name = self.file().name.clone();
        let bundle = self.bundle();
        let built = self.build_domain(&name, domain.name.span, &bundle);
        let mut built = built.map_err(|error| self.report(error))?;
        for (built, planned) in built.parameters.iter_mut().zip(&self.plan.parameters) {
            built.structural = consulted.contains_key(self.entries[planned.member].name);
        }
        let id = self.session.library.add_domain(built);
        let mut members = HashMap::new();
        for entry in &self.entries {
            let State::Ready(Binding::Value(term)) = &entry.state else { continue };
            let member = match &term.run {
                Some(run) if entry.attributes.balancing => {
                    let names = element_names(entry.name, run.items.dims());
                    DomainMember::Through(names, Run::clone(run))
                }
                _ => DomainMember::Value(entry.class, term.clone()),
            };
            members.insert(entry.name.to_owned(), member);
        }
        let mut sized = BTreeMap::new();
        for array in &self.plan.sized {
            if let ExprKind::DomainData(_, index) = array.kind()
                && let Some((name, ..)) = self.plan.shared.get(*index as usize)
            {
                sized.entry(name.clone()).or_insert_with(|| array.origin().clone());
            }
        }
        Ok(Rc::new(CompiledDomain { id, name, members, bundle, consulted, sized }))
    }

    /// Notes the parameters whose default something at `span` has just fixed.
    fn note_consulted(&self, consulted: &mut BTreeMap<String, Origin>, span: Span) {
        for id in &self.settled {
            let name = self.entries[*id].name.to_owned();
            consulted.entry(name).or_insert_with(|| self.origin(span));
        }
    }

    fn domain_section(&mut self, section: &'p Section) {
        let possible = matches!(section, Section::Equations(_))
            || matches!(section, Section::Members(block) if matches!(
                block.class,
                MemberClass::Parameters
                    | MemberClass::Variables
                    | MemberClass::Nodes
                    | MemberClass::Intermediates
            ));
        if possible {
            self.section(section);
            return;
        }
        let span = match section {
            Section::Members(block) => block.span,
            Section::Mechanism(block) => block.span,
            Section::Branches(block) => block.span,
            Section::Connections(block) => block.span,
            Section::Events(block) => block.span,
            Section::ModeCharts(block) => block.span,
            Section::Faults(block) => block.span,
            Section::Annotations(block) => block.span,
            Section::If(conditional) => conditional.span,
            Section::For(block) => block.span,
            Section::Function(function) => function.span,
            Section::Equations(block) => block.span,
        };
        self.failed = true;
        let message =
            "a domain contains only parameters, variables, intermediates, equations or nodes";
        self.fail("misplaced", span, message, "cannot stand in a domain");
    }

    /// Evaluates a member of a domain.
    pub fn domain_member(&mut self, id: usize) -> Outcome<Binding> {
        let (class, attributes) = (self.entries[id].class, self.entries[id].attributes);
        let declaration = self.entries[id].declarations[0].clone();
        if declaration.index.is_some() {
            let message = "members of a domain are declared as a whole";
            return Err(self.fail("invalid-name", declaration.span, message, "has an index"));
        }
        match class {
            MemberClass::Nodes => self.nodes(id),
            MemberClass::Intermediates => Ok(Binding::Value(self.declared_value(&declaration)?.0)),
            MemberClass::Parameters => {
                let (term, span) = self.declared_value(&declaration)?;
                if !term.is_constant() {
                    let message = "a domain parameter needs a constant value";
                    let label = "depends on something else";
                    return Err(self.fail("not-fixed", span, message, label));
                }
                if let Some(shared) = self.shared_array(id, &declaration, &term, span) {
                    return Ok(Binding::Value(shared));
                }
                self.parameter(id, &declaration).map(Binding::Value)
            }
            _ => self.domain_variable(id, &declaration, attributes.balancing).map(Binding::Value),
        }
    }

    /// An array of numbers among the parameters of a domain. It is no list of
    /// single parameters, so that tables can be made from it.
    fn shared_array(
        &mut self,
        id: usize,
        declaration: &Declaration<'p>,
        term: &Term,
        span: Span,
    ) -> Option<Term> {
        let quantity = term.known.as_ref().filter(|value| value.len() != 1)?.as_quantity()?;
        let unit = quantity.measure.unit().clone();
        let value = NumberArray {
            dims: quantity.values.dims().to_vec(),
            data: quantity.to_si().into_items(),
        };
        let name = self.entries[id].name.to_owned();
        let index = u32::try_from(self.plan.shared.len()).unwrap_or(u32::MAX);
        let whole =
            ExprKind::DomainData(NodeRef { node: NodeId::from_index(0), member: None }, index);
        let whole = Expr::new(whole, self.origin(span));
        let items = elements_of(&whole, &value.dims);
        let run = Run { items, unit: Some(unit.clone()) };
        self.plan.shared.push((name, unit, value, self.origin(declaration.span)));
        Some(Term::running(run, Varies::Never))
    }

    fn domain_variable(
        &mut self,
        id: usize,
        declaration: &Declaration<'p>,
        through: bool,
    ) -> Outcome<Term> {
        let name = self.entries[id].name;
        let wanted = self.wanted(MemberClass::Variables, name, declaration)?;
        let (term, span) = wanted.value.ok_or(Reported)?;
        if !term.is_constant() {
            let message = "a domain variable needs a constant value";
            return Err(self.fail("not-fixed", span, message, "depends on something else"));
        }
        if through {
            // Only its size and unit matter; the nodes give it a value. Faults of
            // connections use the typical size, if it is one.
            let run = self.run(&term, span)?;
            let (items, unit) = Run::clone(&run).into_numbers(&self.origin(span));
            let size = wanted.nominal.filter(|(_, own)| own.is_commensurate(&unit));
            if let Some((size, _)) = size.filter(|(size, _)| size.is_finite() && *size > 0.0) {
                self.plan.flow_sizes.insert(name.to_owned(), size);
            }
            return Ok(Term::running(Run { items, unit: Some(unit) }, Varies::Always));
        }
        let run = self.run(&term, span)?;
        let (values, unit) = Run::clone(&run).into_numbers(&self.origin(span));
        let limits = [&wanted.nominal, &wanted.lower, &wanted.upper];
        if let Some((_, found)) =
            limits.into_iter().flatten().find(|(_, u)| !u.is_commensurate(&unit))
        {
            let message = format!("the limits and typical size of `{name}` must have its unit");
            let label = format!("has unit {unit}, but one of them has {found}");
            return Err(self.fail("unit-mismatch", declaration.span, message, label));
        }
        let bounds = (wanted.lower.is_some() || wanted.upper.is_some()).then(|| {
            (
                wanted.lower.map_or(f64::NEG_INFINITY, |(value, _)| value),
                wanted.upper.map_or(f64::INFINITY, |(value, _)| value),
            )
        });
        let origin = self.origin(declaration.span);
        let mut items = Vec::with_capacity(values.len());
        for (name, value) in element_names(name, values.dims()).into_iter().zip(values.items()) {
            items.push(self.plan.variable(Variable {
                name,
                unit: unit.clone(),
                class: VariableClass::Continuous,
                initial: Some((value.clone(), rustscape_ir::Priority::None)),
                nominal: wanted.nominal.as_ref().map(|(value, _)| *value),
                bounds,
                origin: origin.clone(),
            }));
        }
        let run = Run { items: Array::build(values.dims().to_vec(), items), unit: Some(unit) };
        Ok(Term::running(run, Varies::Always))
    }

    /// The domains that a composite domain consists of, with nested ones taken
    /// apart.
    fn bundle(&self) -> Vec<(String, Rc<CompiledDomain>)> {
        let mut bundle = Vec::new();
        for entry in &self.entries {
            if let State::Ready(Binding::Node(NodeValue { domain, .. })) = &entry.state {
                if domain.bundle.is_empty() {
                    bundle.push((entry.name.to_owned(), Rc::clone(domain)));
                }
                let nested = domain.bundle.iter();
                bundle.extend(
                    nested.map(|(name, part)| (format!("{}.{name}", entry.name), Rc::clone(part))),
                );
            }
        }
        bundle
    }

    fn build_domain(
        &self,
        name: &str,
        span: Span,
        bundle: &[(String, Rc<CompiledDomain>)],
    ) -> Result<Domain, rustscape_ir::Diagnostic> {
        let mut builder = DomainBuilder::new(&self.session.library, name);
        builder.locate(&self.origin(span));
        if let Some(advice) = foundation::reference_advice(name) {
            builder.require_reference(advice);
        }
        for parameter in &self.plan.parameters {
            builder.locate(&parameter.origin);
            let value = parameter.unit.from_si(si(&parameter.default), absolute());
            builder.parameter(&parameter.name, value, &parameter.unit.to_string())?;
        }
        for (name, unit, value, origin) in &self.plan.shared {
            builder.locate(origin);
            builder.data(name, value.clone(), &unit.to_string())?;
        }
        for variable in &self.plan.variables {
            builder.locate(&variable.origin);
            let unit = &variable.unit;
            let across = builder.across(&variable.name, &unit.to_string(), Shape::SCALAR)?;
            let start = variable.initial.as_ref().map_or(0.0, |(value, _)| si(value));
            let nominal = variable.nominal.map(|nominal| nominal / unit.scale());
            let shown = |value| unit.from_si(value, absolute());
            let bounds = variable.bounds.map(|(low, high)| (shown(low), shown(high)));
            builder.typical(&across, shown(start), nominal, bounds)?;
        }
        for entry in self.entries.iter().filter(|entry| entry.attributes.balancing) {
            let State::Ready(Binding::Value(Term { run: Some(run), .. })) = &entry.state else {
                continue;
            };
            builder.locate(&self.origin(entry.declarations[0].span));
            let unit = run.unit.as_ref().map_or_else(|| "1".to_owned(), ToString::to_string);
            for name in element_names(entry.name, run.items.dims()) {
                builder.through(&name, &unit, Shape::SCALAR)?;
                if let Some(size) = self.plan.flow_sizes.get(entry.name) {
                    let scale = run.unit.as_ref().map_or(1.0, rustscape_units::Unit::scale);
                    builder.typical_flow(&name, size / scale)?;
                }
                if let Some(energy) = entry.attributes.carries {
                    builder.carries(&name, energy)?;
                }
            }
        }
        if let Some((through, advice)) = foundation::storage_advice(name) {
            builder.require_storage(through, advice)?;
        }
        for equation in &self.plan.equations {
            builder.equation(&equation.left, &equation.right)?;
        }
        for (Check { condition, message, action }, _) in &self.plan.checks {
            builder.assert(condition, message, *action)?;
        }
        for (name, part) in bundle {
            builder.member(name, part.id)?;
        }
        builder.finish()
    }
}

fn absolute() -> rustscape_units::Temperature {
    rustscape_units::Temperature::Absolute
}

/// The number in a constant expression.
fn si(expr: &Expr) -> f64 {
    match expr.kind() {
        rustscape_ir::ExprKind::Quantity(value, _) => *value,
        _ => 0.0,
    }
}
