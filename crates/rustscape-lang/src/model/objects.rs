//! Arrays of nodes and components as wholes: `[a, cells.p]`,
//! `repmat(n, 1, 3)`, `size(cells)`.

use std::rc::Rc;

use super::access::Thing;
use super::elaborate::{Declaration, Elaborator};
use super::report::{Outcome, Reported};
use super::scope::{Binding, NodeValue, Nodes, Part, Parts};
use super::term::Term;
use crate::syntax::Span;
use crate::syntax::ast::{self, Argument, ExprKind as Kind, MemberClass};
use crate::value::{self, Array, Value};

/// Functions that arrange elements without looking at them.
const ARRANGE: [&str; 6] = ["cat", "horzcat", "repmat", "reshape", "transpose", "vertcat"];
/// Functions of the size of an array.
const MEASURE: [&str; 3] = ["ndims", "numel", "size"];

/// Nodes or components that are being arranged.
#[derive(Default)]
struct Pool {
    nodes: Vec<NodeValue>,
    parts: Vec<Part>,
}

impl Pool {
    /// Adds elements and returns their numbers in the shape they had.
    fn number(&mut self, dims: &[usize], count: usize) -> Value {
        let end = self.nodes.len() + self.parts.len();
        #[allow(clippy::cast_precision_loss)] // There are never that many.
        let numbers = (end - count..end).map(|number| number as f64).collect();
        Value::number(Array::build(dims.to_vec(), numbers))
    }

    /// Adds what a thing stands for; several values for a list.
    fn add(&mut self, thing: Thing, values: &mut Vec<Value>) -> Option<()> {
        match thing {
            Thing::Parts(parts) => {
                self.parts.extend(parts.items.iter().cloned());
                values.push(self.number(&parts.dims, parts.items.len()));
            }
            // An empty choice of components does not tell what it would list.
            Thing::List(terms) if terms.is_empty() => {}
            other => {
                for nodes in node_list(other)? {
                    self.nodes.extend(nodes.items.iter().cloned());
                    values.push(self.number(&nodes.dims, nodes.items.len()));
                }
            }
        }
        Some(())
    }

    fn arranged(self, order: &Array<f64>) -> Thing {
        let positions = order.items().iter().map(|n| value::to_size(*n).unwrap_or(0));
        let dims = order.dims().to_vec();
        if self.parts.is_empty() {
            let mut items: Vec<NodeValue> = positions.map(|n| self.nodes[n].clone()).collect();
            return match items.len() {
                1 => Thing::Node(items.swap_remove(0)),
                _ => Thing::Nodes(Rc::new(Nodes { dims, items })),
            };
        }
        Thing::Parts(Rc::new(Parts {
            dims,
            items: positions.map(|n| self.parts[n].clone()).collect(),
        }))
    }
}

impl<'p> Elaborator<'_, 'p> {
    /// Whether an expression stands for nodes or components, not for values.
    pub fn is_object(&mut self, expr: &'p ast::Expr) -> bool {
        match &expr.kind {
            Kind::Paren(inner) | Kind::Transpose(inner) => self.is_object(inner),
            Kind::Matrix(rows) => rows.iter().flatten().any(|item| self.is_object(item)),
            Kind::Call(callee, arguments) => match &callee.kind {
                Kind::Name(name) if ARRANGE.contains(&name.as_str()) && !self.is_local(name) => {
                    arguments.iter().any(|argument| self.is_object(&argument.value))
                }
                _ => self.is_object(callee),
            },
            Kind::Name(name) => self.object_class(name).is_some(),
            Kind::Field(..) => self.is_object_member(expr),
            _ => false,
        }
    }

    fn object_class(&self, name: &str) -> Option<usize> {
        let id = self.visible(name).filter(|_| !self.is_defined_inside(name))?;
        let class = self.entries[id].class;
        matches!(class, MemberClass::Nodes | MemberClass::Components).then_some(id)
    }

    /// Whether `a.b` is a node of a component or a part of a bundle.
    fn is_object_member(&mut self, expr: &'p ast::Expr) -> bool {
        let mut names = Vec::new();
        let mut current = expr;
        let root = loop {
            match &current.kind {
                Kind::Field(object, name) => {
                    names.push(name.text.as_str());
                    current = object;
                }
                Kind::Call(callee, _) => current = callee,
                Kind::Name(name) => break name,
                _ => return false,
            }
        };
        let Some(id) = self.object_class(root) else { return false };
        let Ok(binding) = self.entry(id) else { return false };
        let of = |binding: &Binding| match binding {
            Binding::Node(node) => Some(node.clone()),
            Binding::Nodes(nodes) => nodes.items.first().cloned(),
            _ => None,
        };
        let mut node = match &binding {
            Binding::Parts(parts) => {
                let Some(member) = names.pop() else { return true };
                let part = parts.items.first();
                let member = part.and_then(|part| part.compiled.members.get(member));
                member.and_then(|member| of(&member.binding))
            }
            other => of(other),
        };
        while let (Some(name), Some(found)) = (names.pop(), &node) {
            node = found.select(name);
        }
        node.is_some()
    }

    /// `[a, b; c, d]` of nodes or components.
    pub fn object_matrix(&mut self, rows: &'p [Vec<ast::Expr>], span: Span) -> Outcome<Thing> {
        let mut pool = Pool::default();
        let mut joined = Vec::with_capacity(rows.len());
        for row in rows {
            let mut values = Vec::with_capacity(row.len());
            for item in row {
                self.object(item, &mut pool, &mut values)?;
            }
            joined.push(self.arrange("horzcat", &values, span)?);
        }
        let order = self.arrange("vertcat", &joined, span)?;
        self.pooled(pool, &order, span)
    }

    /// The result of a function if it works on nodes or components.
    pub fn object_call(
        &mut self,
        name: &str,
        arguments: &'p [Argument],
        span: Span,
    ) -> Option<Outcome<Thing>> {
        let known = ARRANGE.contains(&name) || MEASURE.contains(&name);
        if !known || !arguments.iter().any(|argument| self.is_object(&argument.value)) {
            return None;
        }
        Some(self.apply_to_objects(name, arguments, span))
    }

    fn apply_to_objects(
        &mut self,
        name: &str,
        arguments: &'p [Argument],
        span: Span,
    ) -> Outcome<Thing> {
        let mut pool = Pool::default();
        let mut values = Vec::with_capacity(arguments.len());
        for argument in arguments {
            if self.is_object(&argument.value) {
                self.object(&argument.value, &mut pool, &mut values)?;
            } else {
                let term = self.expr(&argument.value)?;
                values.push(self.known(&term, argument.span)?);
            }
        }
        let result = self.arrange(name, &values, span)?;
        if MEASURE.contains(&name) {
            return Ok(Thing::Value(Term::constant(result)));
        }
        self.pooled(pool, &result, span)
    }

    fn object(&mut self, expr: &'p ast::Expr, pool: &mut Pool, values: &mut Vec<Value>) -> Outcome {
        let thing = self.nested(expr.span, |this| this.thing(expr))?;
        pool.add(thing, values).ok_or_else(|| {
            let message = "values cannot be arranged together with nodes or components";
            self.fail("type-mismatch", expr.span, message, "is a value")
        })
    }

    /// Applies a function to the numbers of elements, so that sizes follow the
    /// rules for numbers.
    fn arrange(&mut self, name: &str, values: &[Value], span: Span) -> Outcome<Value> {
        let result = self.evaluator.call(name, values);
        result.map_err(|problem| self.problem(problem, span, &[]))
    }

    fn pooled(&mut self, pool: Pool, order: &Value, span: Span) -> Outcome<Thing> {
        let mixed = !pool.nodes.is_empty() && !pool.parts.is_empty()
            || pool.nodes.windows(2).any(|two| two[0].domain.id != two[1].domain.id);
        if mixed {
            let message = "an array can contain only nodes of one domain, or only components";
            return Err(self.fail("domain-mismatch", span, message, "contains different ones"));
        }
        let order = order.to_quantity().ok_or(Reported)?.values;
        Ok(pool.arranged(&order))
    }

    /// The size and the repeated definition in a declaration such as
    /// `c = repmat(resistor, 1, 3)`.
    pub fn repeated(
        &mut self,
        declaration: &Declaration<'p>,
    ) -> Outcome<Option<(Vec<usize>, &'p ast::Expr)>> {
        let Some(value) = &declaration.member.value else { return Ok(None) };
        let Kind::Call(callee, arguments) = &value.kind else { return Ok(None) };
        if !matches!(&callee.kind, Kind::Name(name) if name == "repmat") {
            return Ok(None);
        }
        let Some((first, sizes)) = arguments.split_first() else { return Ok(None) };
        let mut values = vec![Value::from(0.0)];
        for argument in sizes {
            let term = self.expr(&argument.value)?;
            values.push(self.known(&term, argument.span)?);
        }
        let dims = self.arrange("repmat", &values, value.span)?.dims().to_vec();
        Ok(Some((dims, &first.value)))
    }
}

/// The nodes that something stands for: one array, or a list of them.
pub(super) fn node_list(thing: Thing) -> Option<Vec<Nodes>> {
    match thing {
        Thing::Node(node) => Some(vec![Nodes { dims: vec![1, 1], items: vec![node] }]),
        Thing::Nodes(nodes) => {
            Some(vec![Nodes { dims: nodes.dims.clone(), items: nodes.items.clone() }])
        }
        Thing::NodeList(list) => Some(list),
        _ => None,
    }
}
