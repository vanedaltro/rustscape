//! Values in expressions, known and unknown.

use std::collections::BTreeSet;
use std::rc::Rc;

use rustscape_ir::{BinaryOp, Expr, ExprKind, Origin};
use rustscape_units::Unit;

use crate::value::{Array, Value};

/// How a value may change during a run.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum Varies {
    /// It depends only on parameters.
    Never,
    /// It jumps at events and is constant in between.
    AtEvents,
    /// It can change at any time.
    Always,
}

/// Parameters of a component, by position among its members.
pub(super) type Needs = Rc<BTreeSet<usize>>;

/// The value of an expression.
///
/// What depends only on parameters has two forms: the value for the current
/// parameter values, and expressions that keep the parameters adjustable.
/// Whoever uses the first form fixes the parameters it depends on.
#[derive(Debug, Clone)]
pub(super) struct Term {
    /// The value, if it is known before a run.
    pub known: Option<Value>,
    /// The parameters that `known` depends on.
    pub needs: Needs,
    /// The expressions. Without them, `known` is all there is.
    pub run: Option<Rc<Run>>,
    pub varies: Varies,
}

/// Expressions for the elements of an array.
#[derive(Debug, Clone)]
pub(super) struct Run {
    pub items: Array<Expr>,
    /// The unit, or `None` for truth values.
    pub unit: Option<Unit>,
}

impl Term {
    /// A value that depends on nothing.
    pub fn constant(value: impl Into<Value>) -> Self {
        let needs = Needs::default();
        Self { known: Some(value.into()), needs, run: None, varies: Varies::Never }
    }

    /// Expressions without a value known before a run.
    pub fn running(run: Run, varies: Varies) -> Self {
        Self { known: None, needs: Needs::default(), run: Some(Rc::new(run)), varies }
    }

    /// The size of each dimension.
    pub fn dims(&self) -> &[usize] {
        match (&self.run, &self.known) {
            (Some(run), _) => run.items.dims(),
            (None, Some(known)) => known.dims(),
            (None, None) => &[],
        }
    }

    /// Whether nothing can change it, not even another parameter value.
    pub fn is_constant(&self) -> bool {
        self.known.is_some() && self.needs.is_empty()
    }

    /// What it is, for messages.
    pub fn describe(&self) -> String {
        if let Some(known) = &self.known {
            return known.describe();
        }
        let run = self.run.as_ref();
        let kind = match run.and_then(|run| run.unit.as_ref()) {
            None => "a truth value".to_owned(),
            Some(unit) if unit.dimension().is_none() => "a number".to_owned(),
            Some(unit) => format!("a quantity with unit {unit}"),
        };
        match self.dims() {
            [1, 1] => kind,
            dims => format!("{kind}, in an array of size {}", sizes(dims)),
        }
    }
}

/// The parameters that either depends on.
pub(super) fn union(a: &Needs, b: &Needs) -> Needs {
    if a.is_empty() || Rc::ptr_eq(a, b) {
        return Rc::clone(b);
    }
    if b.is_subset(a) {
        return Rc::clone(a);
    }
    Rc::new(a.union(b).copied().collect())
}

/// Writes sizes as `2x3`.
pub(super) fn sizes(dims: &[usize]) -> String {
    dims.iter().map(ToString::to_string).collect::<Vec<_>>().join("x")
}

/// A number in SI units.
pub(super) fn quantity(value: f64, unit: &Unit, origin: &Origin) -> Expr {
    Expr::new(ExprKind::Quantity(value, unit.clone()), origin.clone())
}

/// A pure number.
pub(super) fn number(value: f64, origin: &Origin) -> Expr {
    quantity(value, &Unit::one(), origin)
}

/// A condition that is always or never true.
pub(super) fn truth(value: bool, origin: &Origin) -> Expr {
    let (zero, one) = (number(0.0, origin), number(1.0, origin));
    let operator = if value { BinaryOp::Less } else { BinaryOp::Greater };
    Expr::new(ExprKind::Binary(operator, zero, one), origin.clone())
}

impl Run {
    /// The constants for a known value; `None` for text.
    pub fn constants(value: &Value, origin: &Origin) -> Option<Self> {
        if let Value::Logical(items) = value {
            return Some(Self { items: items.map(|item| truth(*item, origin)), unit: None });
        }
        let numbers = value.to_quantity()?;
        let unit = numbers.measure.unit().clone();
        let items = numbers.to_si().map(|item| quantity(*item, &unit, origin));
        Some(Self { items, unit: Some(unit) })
    }

    /// Truth values as zero and one.
    pub fn into_numbers(self, origin: &Origin) -> (Array<Expr>, Unit) {
        match self.unit {
            Some(unit) => (self.items, unit),
            None => (self.items.map(|item| as_number(item, origin)), Unit::one()),
        }
    }
}

/// A condition as zero or one.
pub(super) fn as_number(condition: &Expr, origin: &Origin) -> Expr {
    let kind = ExprKind::Select(condition.clone(), number(1.0, origin), number(0.0, origin));
    Expr::new(kind, origin.clone())
}
