//! Instances of modules and primitives, and nets that are not declared.

use std::collections::HashSet;

use rustscape_digital::{Declared, NetKind, ScopeKind};

use super::select::plain;
use super::{Elaborator, Joint, Limits, Shape, Work, elements};
use crate::preprocess::ImplicitNets;
use crate::report::{Outcome, Reported, closest};
use crate::syntax::{Kind, Leaf, Node};

/// Instances that one statement can make.
const MOST_ELEMENTS: u64 = 1 << 20;

impl<'t> Elaborator<'_, 't> {
    /// Declares the simple names in an expression for a net that have no
    /// declaration.
    pub(super) fn implicit_nets(&mut self, scope: usize, node: Node<'t>) -> Outcome {
        let node = plain(node);
        if node.kind() == Kind::Concat {
            return node.expressions().try_for_each(|part| self.implicit_nets(scope, part));
        }
        if node.kind() != Kind::Name || node.children().count() != 1 {
            return Ok(());
        }
        let Some(name) = node.name() else { return Ok(()) };
        if self.look_up(scope, name.text()).is_some() {
            return Ok(());
        }
        let settings = self.session.settings(name.place());
        if settings.implicit_nets == ImplicitNets::Forbidden {
            let message = format!("`{}` is not declared", name.text());
            let help = "`default_nettype none` does not permit nets without a declaration";
            return Err(self.error_help(name.place(), "unknown-name", message, help));
        }
        let kind = self.implicit_kind(name.place());
        self.implicit_net(scope, name, kind)
    }

    fn implicit_net(&mut self, scope: usize, name: Leaf<'t>, kind: NetKind) -> Outcome {
        let declared = Declared::Net(kind);
        let shape = Shape { declared, signed: false, range: None, width: 1 };
        self.net(scope, name, shape, kind, Vec::new(), None, None).map(|_| ())
    }

    /// The nets in the connections of an instance.
    fn connected_nets(&mut self, scope: usize, node: Node<'t>) -> Outcome {
        for connection in node.all(Kind::Connection) {
            if let Some(value) = connection.expressions().next() {
                self.implicit_nets(scope, value)?;
            }
        }
        Ok(())
    }

    /// The range of an array of instances.
    pub(super) fn instance_range(
        &mut self,
        scope: usize,
        node: Node<'t>,
    ) -> Outcome<Option<Limits>> {
        let mut dimensions = node.all(Kind::Dimension);
        let Some(dimension) = dimensions.next() else { return Ok(None) };
        if let Some(second) = dimensions.next() {
            let message = "an array of instances has one range";
            return Err(self.error(second.place(), "unexpected", message));
        }
        let limits = self.limits(scope, dimension)?;
        if elements(&[limits]).is_none_or(|count| count > MOST_ELEMENTS) {
            let message = format!("there can be up to {MOST_ELEMENTS} instances in an array");
            return Err(self.error(dimension.place(), "too-large", message));
        }
        Ok(Some(limits))
    }

    pub(super) fn gates(&mut self, scope: usize, node: Node<'t>) -> Outcome {
        for instance in node.all(Kind::Instance) {
            self.connected_nets(scope, instance)?;
            self.work.push(Work::Gate(scope, node, instance));
        }
        Ok(())
    }

    pub(super) fn instantiation(&mut self, scope: usize, node: Node<'t>) -> Outcome {
        let name = node.name().ok_or(Reported)?;
        let library = &self.session.library;
        if let Some(primitive) = library.primitives.get(name.text()).copied() {
            for instance in node.all(Kind::Instance) {
                self.connected_nets(scope, instance)?;
                self.work.push(Work::Primitive(scope, node, instance, primitive));
            }
            return Ok(());
        }
        let module = match library.by_name.get(name.text()).copied() {
            None if self.mixed.is_some() => self.session.part(name)?,
            other => other,
        };
        let Some(module) = module else {
            let message = format!("there is no module or primitive `{}`", name.text());
            let known = library.by_name.keys().chain(library.primitives.keys()).copied();
            return Err(match closest(name.text(), known) {
                Some(near) => {
                    let help = format!("did you mean `{near}`?");
                    self.error_help(name.place(), "unknown-module", message, help)
                }
                None => self.error(name.place(), "unknown-module", message),
            });
        };
        if module.has("connectmodule") && self.mixed.is_some() {
            let what = "converters that a program places itself; `connectrules` insert them";
            return Err(self.refuse_mixed(name.place(), what, "7.5"));
        }
        for part in [Kind::Strength, Kind::Delay] {
            if let Some(part) = node.child(part) {
                let message = "an instance of a module has neither strengths nor delays";
                return Err(self.error(part.place(), "misplaced", message));
            }
        }
        for instance in node.all(Kind::Instance) {
            let _ = self.instance(scope, node, instance, module);
        }
        Ok(())
    }

    fn instance(
        &mut self,
        scope: usize,
        node: Node<'t>,
        instance: Node<'t>,
        module: Node<'t>,
    ) -> Outcome {
        self.connected_nets(scope, instance)?;
        let Some(name) = instance.name() else {
            let message = "an instance of a module needs a name";
            return Err(self.error(instance.place(), "missing-name", message));
        };
        let range = self.instance_range(scope, instance)?;
        self.declare(scope, name, super::Symbol::Scope)?;
        let Some((first, last)) = range else {
            return self.one_instance(scope, name.text().to_owned(), node, instance, module, None);
        };
        let count = u32::try_from(first.abs_diff(last) + 1).unwrap_or(u32::MAX);
        for position in 0..count {
            let step = i64::from(position);
            let index = if first >= last { last + step } else { last - step };
            let name = format!("{}[{index}]", name.text());
            let element = Some((position, count));
            self.one_instance(scope, name, node, instance, module, element)?;
            if self.session.aborted.get() {
                return Err(Reported);
            }
        }
        Ok(())
    }

    fn one_instance(
        &mut self,
        scope: usize,
        name: String,
        node: Node<'t>,
        instance: Node<'t>,
        module: Node<'t>,
        element: Option<(u32, u32)>,
    ) -> Outcome {
        // Messages name the instance and not the module.
        let inner = self.scope(scope, name, ScopeKind::Module, instance)?;
        self.scopes[inner].node = module;
        if self.session.is_part(module) {
            // The analog side reads its parameters.
        } else if let Some(values) = node.child(Kind::ParameterValues) {
            self.pass_parameters(scope, inner, values, module)?;
        } else if let Some(delay) = node.child(Kind::Delay) {
            // `#5` without parentheses is the first parameter.
            let names = Self::parameter_names(module);
            let value = delay.expressions().next().ok_or(Reported)?;
            self.pass(scope, inner, names.first().copied(), value)?;
        }
        self.module(inner, module);
        self.work.push(Work::Instance(Box::new(Joint {
            outer: scope,
            inner,
            node: instance,
            element,
        })));
        Ok(())
    }

    fn pass(
        &mut self,
        scope: usize,
        inner: usize,
        name: Option<&'t str>,
        value: Node<'t>,
    ) -> Outcome {
        let Some(name) = name else {
            let message = "there are more values than parameters";
            return Err(self.error(value.place(), "unknown-parameter", message));
        };
        if self.mixed.is_some() && super::cross::foreign_parameter(self.scopes[inner].node, name) {
            // The analog side takes it.
            return Ok(());
        }
        let value = self.constant(scope, value)?;
        self.passed.insert(format!("{}.{name}", self.scopes[inner].path), value);
        Ok(())
    }

    /// The values in `#(...)`.
    pub(super) fn pass_parameters(
        &mut self,
        scope: usize,
        inner: usize,
        node: Node<'t>,
        module: Node<'t>,
    ) -> Outcome {
        let names = Self::parameter_names(module);
        let mut seen = HashSet::new();
        for (index, connection) in node.all(Kind::Connection).enumerate() {
            let value = connection.expressions().next();
            if !connection.has(".") {
                if let Some(value) = value {
                    self.pass(scope, inner, names.get(index).copied(), value)?;
                }
                continue;
            }
            if self.mixed.is_some() && connection.leaves().any(|leaf| leaf.raw().starts_with('$')) {
                // `$mfactor` and the like belong to the analog part.
                continue;
            }
            let Some(name) = connection.name() else { return Err(Reported) };
            let alias = self.mixed.is_some().then(|| super::cross::alias_of(module, name.text()));
            let wanted = alias.flatten().unwrap_or(name.text());
            let Some(known) = names.iter().find(|known| **known == wanted) else {
                let message = format!(
                    "`{}` has no parameter `{}` that can be set",
                    self.scopes[inner].name,
                    name.text()
                );
                return Err(match closest(name.text(), names.iter().copied()) {
                    Some(near) => {
                        let help = format!("did you mean `{near}`?");
                        self.error_help(name.place(), "unknown-parameter", message, help)
                    }
                    None => self.error(name.place(), "unknown-parameter", message),
                });
            };
            if !seen.insert(*known) {
                let message = format!("the parameter `{known}` is given twice");
                return Err(self.error(name.place(), "duplicate-value", message));
            }
            if let Some(value) = value {
                self.pass(scope, inner, Some(*known), value)?;
            }
        }
        Ok(())
    }
}
