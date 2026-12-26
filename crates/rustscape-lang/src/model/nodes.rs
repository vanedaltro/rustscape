//! Connection points, alone and in arrays.

use std::rc::Rc;

use rustscape_ir::NumberArray;
use rustscape_units::Unit;

use super::elaborate::{Declaration, Elaborator};
use super::parts::Arrangement;
use super::plan::End;
use super::report::{Outcome, Reported};
use super::scope::{Binding, CompiledDomain, DomainMember, NodeValue, Nodes, element_names};
use super::term::{Term, sizes};
use crate::spelling::closest;
use crate::syntax::Span;
use crate::syntax::ast::{self, Argument, MemberClass};

impl<'p> Elaborator<'_, 'p> {
    /// The node or nodes with one name.
    pub fn nodes(&mut self, id: usize) -> Outcome<Binding> {
        let mut declarations = self.entries[id].declarations.clone();
        let layer = self.layer;
        let Arrangement { dims, order, names } = self.arrangement(id, &mut declarations)?;
        if declarations[0].index.is_none() && declarations[0].element.is_none() {
            let (name, scope) = (self.built_name(id), declarations[0].scope.clone());
            let node = self.within(layer, scope, |this| this.node_named(name, &declarations[0]));
            return Ok(Binding::Node(node?));
        }
        let mut items = Vec::with_capacity(names.len());
        for ((_, position), name) in order.into_iter().zip(names) {
            let declaration = &declarations[position];
            let scope = declaration.scope.clone();
            items.push(self.within(layer, scope, |this| this.node_named(name, declaration))?);
        }
        Ok(Binding::Nodes(Rc::new(Nodes { dims, items })))
    }

    /// A connection point with the name it will have in the component.
    fn node_named(&mut self, name: String, declaration: &Declaration<'p>) -> Outcome<NodeValue> {
        let (file, _, arguments, span) = self.named(declaration, "a domain")?;
        let domain = self.nested(span, |this| this.session.domain(file))?;
        let origin = self.origin(declaration.span);
        let node = self.plan.node(name, domain.id, origin);
        let value = NodeValue { child: None, node, domain, prefix: String::new() };
        let mut failed = false;
        for argument in arguments {
            failed |= self.network_value(&value, argument).is_err();
        }
        if failed { Err(Reported) } else { Ok(value) }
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
        if super::tables::is_shared(&parameter) {
            let value = self.shared_value(&value, argument.value.span, &parameter)?;
            if self.in_domain {
                let library = &self.session.library;
                let mut data = library.domain(domain.id).data.iter();
                let same = data.any(|own| own.name == name.text && own.default == value);
                let label = "is not the default";
                return if same { Ok(()) } else { Err(self.part_of_bundle(domain, name, label)) };
            }
            if let Some(place) = domain.sized.get(&name.text)
                && value.dims != parameter.dims()
            {
                let message = format!(
                    "a network cannot change the size of the array `{}` of domain `{}`",
                    name.text, domain.name
                );
                let (found, usual) = (sizes(&value.dims), sizes(parameter.dims()));
                let label = format!("has size {found} instead of {usual}");
                let error = self.error("size-mismatch", argument.value.span, message, label);
                return Err(self.report(error.at(place, "the domain uses the size here")));
            }
            let origin = self.origin(argument.span);
            self.plan.network_data.push((at, name.text.clone(), value, origin));
            return Ok(());
        }
        if parameter.run.is_none() {
            // Text and truth values are always fixed.
            return self.same_as_default(domain, name, &value, argument.value.span);
        }
        let (items, dims) = self.initial_values(&value, argument.value.span, &parameter)?;
        if self.in_domain || domain.consulted.contains_key(&name.text) {
            self.same_as_default(domain, name, &value, argument.value.span)?;
        }
        for (name, item) in element_names(&name.text, &dims).into_iter().zip(items) {
            let origin = self.origin(argument.span);
            self.plan.network_values.push((at, name, item, origin));
        }
        Ok(())
    }

    /// Refuses another value than the default for a parameter whose default
    /// decided how the domain was built.
    fn same_as_default(
        &mut self,
        domain: &CompiledDomain,
        name: &ast::Name,
        value: &Term,
        span: Span,
    ) -> Outcome {
        let known = self.known(value, span)?;
        let default = match domain.members.get(&name.text) {
            Some(DomainMember::Value(_, term)) => term.known.as_ref(),
            _ => None,
        };
        let same =
            default.is_some_and(|default| match (default.as_quantity(), known.to_quantity()) {
                (Some(default), Some(known)) => default.to_si() == known.to_si(),
                _ => *default == known,
            });
        if same {
            return Ok(());
        }
        if self.in_domain {
            let label = format!("is {}, not the default", known.describe());
            return Err(self.part_of_bundle(domain, name, &label));
        }
        let message = format!(
            "a network cannot change the parameter `{}` of domain `{}`",
            name.text, domain.name
        );
        let label = format!("is {}, not the default", known.describe());
        let mut error = self.error("fixed-parameter", span, message, label);
        if let Some(place) = domain.consulted.get(&name.text) {
            error = error.at(place, "the domain was built with the default here");
        }
        Err(self.report(error.help(
            "change the default in the domain, or use the parameter there only where it can \
             stay open, as in equations, and not for sizes, indices, ranges, text or truth values",
        )))
    }

    /// Refuses a value that a bundle of domains gives to one of them. Only the
    /// nodes of components belong to a network.
    fn part_of_bundle(
        &mut self,
        domain: &CompiledDomain,
        name: &ast::Name,
        label: &str,
    ) -> Reported {
        let message = format!(
            "a bundle cannot change the parameter `{}` of its part `{}`",
            name.text, domain.name
        );
        let error = self.error("fixed-parameter", name.span, message, label);
        self.report(error.help(
            "change the default in the domain of the part, or set the parameter at a node of a \
             component that has this domain",
        ))
    }

    /// The numbers for an array of a domain. They may have another size.
    fn shared_value(&mut self, value: &Term, span: Span, declared: &Term) -> Outcome<NumberArray> {
        let known = self.known(value, span)?;
        let Some(quantity) = known.to_quantity() else {
            let label = format!("is {}", known.describe());
            return Err(self.fail("type-mismatch", span, "expected numbers", label));
        };
        let unit = quantity.measure.unit();
        let wanted = declared.run.as_ref().and_then(|run| run.unit.clone());
        let wanted = wanted.unwrap_or_else(Unit::one);
        if !unit.is_commensurate(&wanted) {
            let message = format!("cannot give data in `{unit}` to an array in `{wanted}`");
            return Err(self.fail("unit-mismatch", span, message, format!("has unit {unit}")));
        }
        let dims = quantity.values.dims().to_vec();
        Ok(NumberArray { dims, data: quantity.to_si().into_items() })
    }

    /// `node.flow` for each element of an array of nodes.
    pub fn flows_of(
        &mut self,
        nodes: &Nodes,
        object: Span,
        name: &ast::Name,
    ) -> Outcome<(Vec<End>, Vec<usize>)> {
        let mut found = Vec::with_capacity(nodes.items.len());
        let mut dims = nodes.dims.clone();
        for node in &nodes.items {
            let (mut ends, size) = self.flow_of(node, object, name)?;
            if nodes.items.len() == 1 {
                dims = size;
            } else if ends.len() != 1 {
                let message = "an array of nodes needs flows with a single value";
                let label = format!("has {} values at each node", ends.len());
                return Err(self.fail("size-mismatch", name.span, message, label));
            }
            found.append(&mut ends);
        }
        Ok((found, dims))
    }

    fn flow_of(
        &mut self,
        node: &NodeValue,
        object: Span,
        name: &ast::Name,
    ) -> Outcome<(Vec<End>, Vec<usize>)> {
        let Some((at, domain)) = node.single().filter(|_| node.child.is_none()) else {
            let message = "a branch ends at a single node of this component";
            return Err(self.fail("misplaced", object, message, "is something else"));
        };
        let Some(DomainMember::Through(names, run)) = domain.members.get(&name.text) else {
            let message = format!("domain `{}` has no flow `{}`", domain.name, name.text);
            let mut flows: Vec<&str> = domain
                .members
                .iter()
                .filter(|(_, member)| matches!(member, DomainMember::Through(..)))
                .map(|(name, _)| name.as_str())
                .collect();
            flows.sort_unstable();
            let error = self.error("unknown-name", name.span, message, "is no flow");
            return Err(self.report(error.help(format!("it has: {}", flows.join(", ")))));
        };
        let ends = names.iter().map(|name| Some((at, name.clone()))).collect();
        Ok((ends, run.items.dims().to_vec()))
    }
}
