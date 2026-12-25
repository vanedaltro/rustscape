//! Finding what names mean.

use std::fmt::Write as _;

use rustscape_digital::ScopeKind;

use super::{Elaborator, Symbol};
use crate::report::{Outcome, closest};
use crate::syntax::{Element, Kind, Leaf, Node};

/// One name of a path with the indices behind it.
struct Step<'t> {
    name: Leaf<'t>,
    indices: Vec<Node<'t>>,
}

/// What a name stands for, and the indices behind it.
pub(super) struct Found<'t> {
    pub symbol: Symbol<'t>,
    /// Where it is declared.
    pub scope: usize,
    pub indices: Vec<Node<'t>>,
}

fn steps(node: Node<'_>) -> Vec<Step<'_>> {
    let mut result: Vec<Step<'_>> = Vec::new();
    for child in node.children() {
        match child {
            Element::Leaf(leaf) if leaf.is(".") => {}
            Element::Leaf(name) => result.push(Step { name, indices: Vec::new() }),
            Element::Node(index) => {
                if let Some(last) = result.last_mut()
                    && index.kind() == Kind::Index
                {
                    last.indices.push(index);
                }
            }
        }
    }
    result
}

impl<'t> Elaborator<'_, 't> {
    /// What a name means in a scope: something in it, or in one around it
    /// within the same module. Tasks, functions and blocks are also found
    /// further up.
    pub(super) fn look_up(&self, scope: usize, name: &str) -> Option<(Symbol<'t>, usize)> {
        let mut present = Some(scope);
        let mut outside = false;
        while let Some(number) = present {
            let own = &self.scopes[number];
            if let Some((symbol, _)) = own.names.get(name)
                && (!outside || matches!(symbol, Symbol::Routine(_)))
            {
                return Some((symbol.clone(), number));
            }
            outside |= own.module == number;
            present = own.parent;
        }
        None
    }

    /// The scope with a name in or above another one.
    fn scope_above(&mut self, scope: usize, step: &Step<'t>) -> Outcome<Option<usize>> {
        let name = self.indexed(scope, step)?;
        let mut present = Some(scope);
        while let Some(number) = present {
            let own = &self.scopes[number];
            if let Some(child) = own.children.get(&name) {
                return Ok(Some(*child));
            }
            // The name of an instance, and also that of its module.
            if own.module == number && (own.name == name || own.definition == name) {
                return Ok(Some(number));
            }
            present = own.parent;
        }
        // Another uppermost module.
        Ok(self.scopes.iter().position(|own| own.parent.is_none() && own.name == name))
    }

    /// The name of a scope with its index.
    fn indexed(&mut self, scope: usize, step: &Step<'t>) -> Outcome<String> {
        let mut name = step.name.text().to_owned();
        for index in &step.indices {
            let mut parts = index.expressions();
            match (parts.next(), parts.next()) {
                (Some(value), None) => {
                    let value = self.whole(scope, value)?;
                    name = format!("{name}[{value}]");
                }
                _ => return Err(self.error(index.place(), "unexpected", "expected one index")),
            }
        }
        Ok(name)
    }

    /// The scope that all but the last name of a path lead to.
    fn walk(&mut self, scope: usize, path: &[Step<'t>]) -> Outcome<usize> {
        let Some((first, rest)) = path.split_first() else { return Ok(scope) };
        let (first, rest) = match rest.split_first() {
            Some((second, rest)) if first.name.is("$root") => (second, rest),
            _ => (first, rest),
        };
        let unknown = |own: &Self, step: &Step<'t>| {
            let message = format!("there is no instance or block `{}`", step.name.text());
            own.error(step.name.place(), "unknown-name", message)
        };
        let mut present = self.scope_above(scope, first)?.ok_or_else(|| unknown(self, first))?;
        for step in rest {
            let name = self.indexed(scope, step)?;
            let child = self.scopes[present].children.get(&name).copied();
            present = child.ok_or_else(|| unknown(self, step))?;
        }
        Ok(present)
    }

    /// The scope and the last name of a path, as for `defparam`.
    pub(super) fn path_of(&mut self, scope: usize, node: Node<'t>) -> Outcome<(usize, &'t str)> {
        let mut path = steps(node);
        let Some(last) = path.pop() else { return Err(crate::report::Reported) };
        Ok((self.walk(scope, &path)?, last.name.text()))
    }

    /// The path of something in a scope that does not exist yet, and its name:
    /// the scope before both must exist.
    pub(super) fn path_below(
        &mut self,
        scope: usize,
        node: Node<'t>,
    ) -> Outcome<(String, &'t str)> {
        let mut path = steps(node);
        let (Some(last), Some(new)) = (path.pop(), path.pop()) else {
            return Err(crate::report::Reported);
        };
        let owner =
            if path.is_empty() { self.scopes[scope].module } else { self.walk(scope, &path)? };
        let mut name = format!("{}.{}", self.scopes[owner].path, new.name.text());
        for index in new.indices {
            let index = index.expressions().next().ok_or(crate::report::Reported)?;
            let index = self.whole(scope, index)?;
            let _ = write!(name, "[{index}]");
        }
        Ok((name, last.name.text()))
    }

    /// The scope that a name stands for, as after `disable`.
    pub(super) fn scope_of(&mut self, scope: usize, node: Node<'t>) -> Outcome<usize> {
        // A task can have no scope yet.
        self.walk(scope, &steps(node))
    }

    /// What a name means, with an error if it means nothing.
    pub(super) fn find(&mut self, scope: usize, node: Node<'t>) -> Outcome<Found<'t>> {
        let mut path = steps(node);
        let Some(last) = path.pop() else { return Err(crate::report::Reported) };
        let name = last.name.text();
        let found = if path.is_empty() {
            self.look_up(scope, name)
        } else {
            let owner = self.walk(scope, &path)?;
            let symbol = self.scopes[owner].names.get(name).map(|(symbol, _)| symbol.clone());
            symbol.map(|symbol| (symbol, owner))
        };
        if let Some((symbol, scope)) = found {
            return Ok(Found { symbol, scope, indices: last.indices });
        }
        let message = format!("`{name}` is not declared");
        let known = self.names_near(scope);
        Err(match closest(name, known.iter().copied()) {
            Some(near) if path.is_empty() => {
                let help = format!("did you mean `{near}`?");
                self.error_help(last.name.place(), "unknown-name", message, help)
            }
            _ => self.error(last.name.place(), "unknown-name", message),
        })
    }

    fn names_near(&self, scope: usize) -> Vec<&'t str> {
        let mut present = Some(scope);
        let mut names = Vec::new();
        while let Some(number) = present {
            names.extend(self.scopes[number].names.keys());
            present = self.scopes[number].parent.filter(|_| self.scopes[number].module != number);
        }
        names.sort_unstable();
        names
    }

    /// The scope of the task or function that a name stands for.
    pub(super) fn called(
        &mut self,
        scope: usize,
        node: Node<'t>,
        wanted: ScopeKind,
    ) -> Outcome<usize> {
        // Within a function, its name stands for its result, but a call means
        // the function itself.
        let own = node.name().filter(|_| node.children().count() == 1);
        let mut from = scope;
        if let Some(name) = own
            && let Some((Symbol::Variable(_), place)) = self.look_up(scope, name.text())
            && self.scopes[place].name == name.text()
            && self.scopes[place].kind == ScopeKind::Function
        {
            from = self.scopes[place].parent.unwrap_or(scope);
        }
        let found = self.find(from, node)?;
        let what = if wanted == ScopeKind::Task { "task" } else { "function" };
        let kind = if wanted == ScopeKind::Task { Kind::Task } else { Kind::Function };
        match found.symbol {
            Symbol::Routine(own) if own.kind() == kind && found.indices.is_empty() => {
                self.routine_scope(found.scope, own)
            }
            _ => {
                let message = format!("`{}` is no {what}", node.text());
                Err(self.error(node.place(), "type-mismatch", message))
            }
        }
    }
}
