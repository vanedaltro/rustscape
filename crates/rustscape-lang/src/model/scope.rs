//! What names stand for, and where they can be seen.

use std::cell::RefCell;
use std::collections::{BTreeMap, HashMap};
use std::rc::Rc;
use std::sync::Arc;

use rustscape_ir::{ChildId, ComponentId, DomainId, Expr, NodeId, NodeRef, Origin, Port};

use super::attributes::{Access, External};
use super::term::{Run, Term};
use crate::syntax::ast::{MemberClass, Statement};

/// What a name stands for.
#[derive(Debug, Clone)]
pub(super) enum Binding {
    Value(Term),
    Node(NodeValue),
    Nodes(Rc<Nodes>),
    Parts(Rc<Parts>),
}

/// A node, or some of the nodes that it bundles.
#[derive(Debug, Clone)]
pub(super) struct NodeValue {
    /// The component it belongs to, unless it is the one being compiled.
    pub child: Option<ChildId>,
    pub node: NodeId,
    pub domain: Rc<CompiledDomain>,
    /// The members of bundles that were selected so far, each followed by a
    /// point; empty for the whole node.
    pub prefix: String,
}

impl NodeValue {
    /// The connection points it consists of, by their names within it.
    pub fn leaves(&self) -> Vec<(&str, Port, &Rc<CompiledDomain>)> {
        let port = |member| Port { child: self.child, node: NodeRef { node: self.node, member } };
        if self.domain.bundle.is_empty() {
            return vec![("", port(None), &self.domain)];
        }
        let mut leaves = Vec::new();
        for (position, (name, domain)) in (0..).zip(&self.domain.bundle) {
            // The point after the prefix is absent if it names a single leaf.
            let inner = name.strip_prefix(self.prefix.as_str());
            let whole = (self.prefix.strip_suffix('.') == Some(name)).then_some("");
            if let Some(inner) = whole.or(inner) {
                leaves.push((inner, port(Some(position)), domain));
            }
        }
        leaves
    }

    /// The only connection point, if it is not a bundle.
    pub fn single(&self) -> Option<(NodeRef, &Rc<CompiledDomain>)> {
        match self.leaves().as_slice() {
            [("", port, domain)] => Some((port.node, domain)),
            _ => None,
        }
    }

    /// One member of a bundle.
    pub fn select(&self, name: &str) -> Option<Self> {
        let selected = Self { prefix: format!("{}{name}.", self.prefix), ..self.clone() };
        (!self.domain.bundle.is_empty() && !selected.leaves().is_empty()).then_some(selected)
    }
}

/// Nodes with one name, column by column.
#[derive(Debug)]
pub(super) struct Nodes {
    pub dims: Vec<usize>,
    pub items: Vec<NodeValue>,
}

/// Components with one name.
#[derive(Debug)]
pub(super) struct Parts {
    pub dims: Vec<usize>,
    /// The parts, column by column.
    pub items: Vec<Part>,
}

#[derive(Debug, Clone)]
pub(super) struct Part {
    pub id: ChildId,
    pub compiled: Rc<Compiled>,
}

/// A component that is ready for use in others.
#[derive(Debug)]
pub(super) struct Compiled {
    pub id: ComponentId,
    pub file: usize,
    pub members: HashMap<String, Member>,
    /// Parameters whose values decided what was compiled.
    pub consulted: Vec<String>,
}

/// A member of a component as others see it.
#[derive(Debug)]
pub(super) struct Member {
    pub class: MemberClass,
    pub access: Access,
    /// What users of a finished model may do.
    pub external: External,
    /// Whether it reads temperatures as differences.
    pub relative: bool,
    /// Where it is declared.
    pub origin: Origin,
    /// Its value in terms of its own component.
    pub binding: Binding,
    /// The enumeration that its value is from.
    pub choice: Option<Arc<str>>,
}

/// A domain that is ready for use.
#[derive(Debug)]
pub(super) struct CompiledDomain {
    pub id: DomainId,
    pub name: String,
    pub members: HashMap<String, DomainMember>,
    /// The parts of a bundle; nested ones have names with points.
    pub bundle: Vec<(String, Rc<CompiledDomain>)>,
    /// Parameters whose default decided what was compiled, with the place that
    /// used it. A network cannot give them another value.
    pub consulted: BTreeMap<String, Origin>,
    /// Arrays of which something in the domain used the size, with the place.
    pub sized: BTreeMap<String, Origin>,
}

/// A member of a domain.
#[derive(Debug)]
pub(super) enum DomainMember {
    /// An across variable, a parameter or an intermediate in terms of them.
    Value(MemberClass, Term),
    /// A through variable, by the names of its elements.
    Through(Vec<String>, Run),
}

/// Names defined by `let` or a loop, inside those of `outer`.
#[derive(Debug)]
pub(super) struct Frame<'p> {
    pub names: RefCell<HashMap<&'p str, Slot<'p>>>,
    pub outer: Scope<'p>,
    /// Whether nothing of the model may depend on them; see
    /// [`Elaborator::idle`](super::elaborate::Elaborator::idle).
    pub idle: bool,
}

pub(super) type Scope<'p> = Option<Rc<Frame<'p>>>;

/// A name whose value is found when it is first needed.
#[derive(Debug, Clone)]
pub(super) enum Slot<'p> {
    Waiting(&'p Statement),
    Busy,
    Ready(Term),
    Failed,
}

/// The names of the elements of an array: `x` alone, `x(1)`, or `x(1,2)`.
pub(super) fn element_names(name: &str, dims: &[usize]) -> Vec<String> {
    let count: usize = dims.iter().product();
    if count == 1 {
        return vec![name.to_owned()];
    }
    if dims.len() == 2 && dims.contains(&1) {
        return (1..=count).map(|index| format!("{name}({index})")).collect();
    }
    let element = |mut position: usize| {
        let mut index = Vec::with_capacity(dims.len());
        for size in dims {
            index.push((position % size + 1).to_string());
            position /= size;
        }
        format!("{name}({})", index.join(","))
    };
    (0..count).map(element).collect()
}

/// Rewrites the names in expressions.
pub(super) fn renamed(run: &Run, replace: impl Fn(&Expr) -> Expr) -> Run {
    let items = Expr::rename(run.items.items(), replace);
    let dims = run.items.dims().to_vec();
    Run { items: crate::value::Array::build(dims, items), unit: run.unit.clone() }
}
