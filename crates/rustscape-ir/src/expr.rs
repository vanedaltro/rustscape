//! Expressions as written, before units and shapes are checked.

use std::collections::HashMap;
use std::ops;
use std::sync::Arc;

use rustscape_units::Unit;

use crate::diagnostic::Origin;
use crate::draw::Draw;
use crate::graph::{BinaryOp, ChildId, ExprId, HostId, NodeRef, ParameterId, UnaryOp, VariableId};
use crate::table::{Extrapolation, Interpolation, Table};

/// An expression with the place each part was written.
///
/// Front ends create these from source text; Rust programs combine them with
/// operators and methods. Cloning is cheap.
#[derive(Debug, Clone)]
pub struct Expr(Arc<(ExprKind, Origin)>);

/// What an [`Expr`] computes.
#[derive(Debug, Clone)]
pub enum ExprKind {
    /// A number, with a unit unless it is dimensionless.
    Number {
        /// The value in the given unit.
        value: f64,
        /// The unit expression.
        unit: Option<String>,
        /// Whether a temperature is an interval instead of a point.
        difference: bool,
    },
    /// A number in SI units that stands for a quantity with this unit.
    Quantity(f64, Unit),
    /// Simulation time.
    Time,
    /// A variable of the component.
    Variable(VariableId),
    /// A parameter of the component.
    Parameter(ParameterId),
    /// An across variable at a node.
    Across(NodeRef, u32),
    /// A parameter of the network at a node.
    DomainParameter(NodeRef, u32),
    /// An array of data shared by the network at a node. Only its elements
    /// have values; a [`NetworkLookup`](Self::NetworkLookup) takes the whole.
    DomainData(NodeRef, u32),
    /// A name that belongs to a child: one of the five kinds above, or a
    /// member of one of its children.
    Member(ChildId, Expr),
    /// A time derivative.
    Derivative(Expr),
    /// The value of a variable just before the current event.
    Previous(Expr),
    /// An operation on one value, applied to each element.
    Unary(UnaryOp, Expr),
    /// An operation on two values, applied to each pair of elements.
    Binary(BinaryOp, Expr, Expr),
    /// A product that is a matrix product if both sides are arrays.
    Product(Expr, Expr),
    /// The second if the first is true, otherwise the third.
    Select(Expr, Expr, Expr),
    /// Rows of scalars.
    Array(Vec<Vec<Expr>>),
    /// The element at a row and column, counted from zero.
    Element(Expr, u32, u32),
    /// A transposed matrix.
    Transpose(Expr),
    /// A host function call.
    Call(HostId, Vec<Expr>),
    /// The value of a table at a point, for each element of the coordinates.
    Lookup(Table, Vec<Expr>),
    /// A random number, from the seed and the arguments of its distribution.
    Draw(Draw, Vec<Expr>),
    /// How the first changes with the second, which is a variable, while
    /// everything else stays the same.
    Partial(Expr, Expr),
    /// Something that a component has already, with its unit and whether it is
    /// a condition; see [`ComponentBuilder::keep`](crate::ComponentBuilder::keep).
    Kept(ExprId, Unit, bool),
    /// The value at a point of a table whose data belong to a network.
    NetworkLookup(NetworkLookup),
}

/// A table that is made from [`DomainData`](ExprKind::DomainData) once it is
/// known which component supplies the data of the network.
#[derive(Debug, Clone)]
pub struct NetworkLookup {
    /// How values between the data points are found.
    pub interpolation: Interpolation,
    /// What happens outside the data.
    pub extrapolation: Extrapolation,
    /// The breakpoints of each coordinate.
    pub axes: Vec<Expr>,
    /// The values, with the first coordinate changing fastest.
    pub values: Expr,
    /// The point, with one expression for each coordinate.
    pub point: Vec<Expr>,
}

impl Expr {
    /// Creates an expression at a known place.
    #[must_use]
    pub fn new(kind: ExprKind, origin: Origin) -> Self {
        Self(Arc::new((kind, origin)))
    }

    #[track_caller]
    pub(crate) fn here(kind: ExprKind) -> Self {
        Self::new(kind, Origin::caller())
    }

    /// What it computes.
    #[must_use]
    pub fn kind(&self) -> &ExprKind {
        &self.0.0
    }

    /// Where it was written.
    #[must_use]
    pub fn origin(&self) -> &Origin {
        &self.0.1
    }

    /// Identifies this object, so shared parts are checked once.
    pub(crate) fn address(&self) -> usize {
        Arc::as_ptr(&self.0) as usize
    }

    pub(crate) fn operands(&self) -> Vec<&Self> {
        match self.kind() {
            ExprKind::Number { .. }
            | ExprKind::Quantity(..)
            | ExprKind::Time
            | ExprKind::Kept(..)
            | ExprKind::Member(..)
            | ExprKind::Variable(_)
            | ExprKind::Parameter(_)
            | ExprKind::Across(..)
            | ExprKind::DomainParameter(..)
            | ExprKind::DomainData(..) => Vec::new(),
            ExprKind::Derivative(a)
            | ExprKind::Previous(a)
            | ExprKind::Unary(_, a)
            | ExprKind::Element(a, ..)
            | ExprKind::Transpose(a) => vec![a],
            ExprKind::Binary(_, a, b) | ExprKind::Product(a, b) | ExprKind::Partial(a, b) => {
                vec![a, b]
            }
            ExprKind::Select(c, a, b) => vec![c, a, b],
            ExprKind::Array(rows) => rows.iter().flatten().collect(),
            ExprKind::Call(_, arguments)
            | ExprKind::Lookup(_, arguments)
            | ExprKind::Draw(_, arguments) => arguments.iter().collect(),
            ExprKind::NetworkLookup(NetworkLookup { axes, values, point, .. }) => {
                axes.iter().chain([values]).chain(point).collect()
            }
        }
    }

    /// The same expression, written in a child, as its parent sees it: every
    /// name refers to the child. Shared parts stay shared.
    #[must_use]
    pub fn within(roots: &[Self], child: ChildId) -> Vec<Self> {
        Self::rename(roots, |name| {
            Self::new(ExprKind::Member(child, name.clone()), name.origin().clone())
        })
    }

    /// Replaces every variable, parameter and other name in expressions.
    /// Shared parts stay shared.
    #[must_use]
    pub fn rename(roots: &[Self], replace: impl Fn(&Self) -> Self) -> Vec<Self> {
        Self::rebuild(roots, replace, false)
    }

    /// Expressions with present instead of previous values.
    pub(crate) fn at_present(roots: &[Self]) -> Vec<Self> {
        Self::rebuild(roots, Self::clone, true)
    }

    fn rebuild(roots: &[Self], replace: impl Fn(&Self) -> Self, present: bool) -> Vec<Self> {
        let mut done: HashMap<usize, Self> = HashMap::new();
        let mut pending: Vec<&Self> = roots.iter().rev().collect();
        while let Some(&expr) = pending.last() {
            if done.contains_key(&expr.address()) {
                pending.pop();
                continue;
            }
            let waiting = pending.len();
            let missing = |e: &&Self| !done.contains_key(&e.address());
            pending.extend(expr.operands().into_iter().filter(missing));
            if pending.len() == waiting {
                pending.pop();
                let part = |part: &Self| done[&part.address()].clone();
                let moved = match expr.kind() {
                    ExprKind::Previous(value) if present => part(value),
                    _ => expr.moved(&replace, &part),
                };
                done.insert(expr.address(), moved);
            }
        }
        roots.iter().map(|root| done[&root.address()].clone()).collect()
    }

    /// One step of [`Expr::rename`], given what has become of the operands.
    fn moved(&self, replace: &impl Fn(&Self) -> Self, part: &impl Fn(&Self) -> Self) -> Self {
        let parts = |list: &[Self]| list.iter().map(part).collect::<Vec<_>>();
        let kind = match self.kind() {
            ExprKind::Number { .. }
            | ExprKind::Quantity(..)
            | ExprKind::Time
            | ExprKind::Kept(..) => {
                return self.clone();
            }
            ExprKind::Variable(_)
            | ExprKind::Parameter(_)
            | ExprKind::Across(..)
            | ExprKind::DomainParameter(..)
            | ExprKind::DomainData(..)
            | ExprKind::Member(..) => return replace(self),
            ExprKind::Derivative(a) => ExprKind::Derivative(part(a)),
            ExprKind::Previous(a) => ExprKind::Previous(part(a)),
            ExprKind::Unary(op, a) => ExprKind::Unary(*op, part(a)),
            ExprKind::Binary(op, a, b) => ExprKind::Binary(*op, part(a), part(b)),
            ExprKind::Product(a, b) => ExprKind::Product(part(a), part(b)),
            ExprKind::Select(c, a, b) => ExprKind::Select(part(c), part(a), part(b)),
            ExprKind::Array(rows) => ExprKind::Array(rows.iter().map(|row| parts(row)).collect()),
            ExprKind::Element(a, row, column) => ExprKind::Element(part(a), *row, *column),
            ExprKind::Transpose(a) => ExprKind::Transpose(part(a)),
            ExprKind::Call(host, arguments) => ExprKind::Call(*host, parts(arguments)),
            ExprKind::Lookup(table, point) => ExprKind::Lookup(table.clone(), parts(point)),
            ExprKind::Draw(draw, operands) => ExprKind::Draw(*draw, parts(operands)),
            ExprKind::Partial(a, b) => ExprKind::Partial(part(a), part(b)),
            ExprKind::NetworkLookup(lookup) => ExprKind::NetworkLookup(NetworkLookup {
                axes: parts(&lookup.axes),
                values: part(&lookup.values),
                point: parts(&lookup.point),
                ..*lookup
            }),
        };
        Self::new(kind, self.origin().clone())
    }

    /// A number with a unit. Temperatures are points on the scale.
    #[must_use]
    #[track_caller]
    pub fn quantity(value: f64, unit: &str) -> Self {
        Self::here(ExprKind::Number { value, unit: Some(unit.to_owned()), difference: false })
    }

    /// A number with a unit, where temperatures are intervals.
    #[must_use]
    #[track_caller]
    pub fn difference(value: f64, unit: &str) -> Self {
        Self::here(ExprKind::Number { value, unit: Some(unit.to_owned()), difference: true })
    }

    /// Simulation time.
    #[must_use]
    #[track_caller]
    pub fn time() -> Self {
        Self::here(ExprKind::Time)
    }

    /// The time derivative.
    #[must_use]
    #[track_caller]
    pub fn der(&self) -> Self {
        Self::here(ExprKind::Derivative(self.clone()))
    }

    /// The value just before the current event; allowed only in event updates.
    #[must_use]
    #[track_caller]
    pub fn previous(&self) -> Self {
        Self::here(ExprKind::Previous(self.clone()))
    }

    /// Applies an operation to each element.
    #[must_use]
    #[track_caller]
    pub fn apply(&self, op: UnaryOp) -> Self {
        Self::here(ExprKind::Unary(op, self.clone()))
    }

    /// Applies an operation to each pair of elements.
    #[must_use]
    #[track_caller]
    pub fn combine(&self, op: BinaryOp, other: impl Into<Self>) -> Self {
        Self::here(ExprKind::Binary(op, self.clone(), other.into()))
    }

    /// Raises to a power.
    #[must_use]
    #[track_caller]
    pub fn pow(&self, exponent: impl Into<Self>) -> Self {
        self.combine(BinaryOp::Power, exponent)
    }

    /// Uses this as a condition: `yes` if it is true, otherwise `no`. Only the
    /// chosen side is evaluated.
    #[must_use]
    #[track_caller]
    pub fn select(&self, yes: impl Into<Self>, no: impl Into<Self>) -> Self {
        Self::here(ExprKind::Select(self.clone(), yes.into(), no.into()))
    }

    /// The same value, but conditions inside do not make a simulation stop to
    /// find the moment at which they change.
    #[must_use]
    #[track_caller]
    pub fn quiet(&self) -> Self {
        Self::here(ExprKind::Unary(UnaryOp::Quiet, self.clone()))
    }

    /// The element at a row and column, counted from zero.
    #[must_use]
    #[track_caller]
    pub fn at(&self, row: u32, column: u32) -> Self {
        Self::here(ExprKind::Element(self.clone(), row, column))
    }

    /// The transposed matrix.
    #[must_use]
    #[track_caller]
    pub fn transpose(&self) -> Self {
        Self::here(ExprKind::Transpose(self.clone()))
    }

    /// An array from rows of scalars.
    #[must_use]
    #[track_caller]
    pub fn array(rows: Vec<Vec<Self>>) -> Self {
        Self::here(ExprKind::Array(rows))
    }

    /// How this changes with a variable while all other variables, time
    /// derivatives included, stay the same.
    #[must_use]
    #[track_caller]
    pub fn partial(&self, variable: &Self) -> Self {
        Self::here(ExprKind::Partial(self.clone(), variable.clone()))
    }

    /// Calls a host function.
    #[must_use]
    #[track_caller]
    pub fn call(host: HostId, arguments: Vec<Self>) -> Self {
        Self::here(ExprKind::Call(host, arguments))
    }

    /// Looks up a point in a table, with one expression for each coordinate.
    #[must_use]
    #[track_caller]
    pub fn lookup(table: &Table, point: Vec<Self>) -> Self {
        Self::here(ExprKind::Lookup(table.clone(), point))
    }
}

/// A dimensionless number.
impl From<f64> for Expr {
    #[track_caller]
    fn from(value: f64) -> Self {
        Self::here(ExprKind::Number { value, unit: None, difference: false })
    }
}

impl From<&Self> for Expr {
    fn from(expr: &Self) -> Self {
        expr.clone()
    }
}

macro_rules! operators {
    ($($trait:ident $method:ident $build:expr;)*) => {$(
        impl<T: Into<Expr>> ops::$trait<T> for &Expr {
            type Output = Expr;

            #[track_caller]
            fn $method(self, other: T) -> Expr {
                Expr::here($build(self.clone(), other.into()))
            }
        }

        impl<T: Into<Expr>> ops::$trait<T> for Expr {
            type Output = Expr;

            #[track_caller]
            fn $method(self, other: T) -> Expr {
                Expr::here($build(self, other.into()))
            }
        }

        impl ops::$trait<Expr> for f64 {
            type Output = Expr;

            #[track_caller]
            fn $method(self, other: Expr) -> Expr {
                Expr::here($build(Expr::from(self), other))
            }
        }

        impl ops::$trait<&Expr> for f64 {
            type Output = Expr;

            #[track_caller]
            fn $method(self, other: &Expr) -> Expr {
                Expr::here($build(Expr::from(self), other.clone()))
            }
        }
    )*};
}

operators! {
    Add add |a, b| ExprKind::Binary(BinaryOp::Add, a, b);
    Sub sub |a, b| ExprKind::Binary(BinaryOp::Subtract, a, b);
    Mul mul ExprKind::Product;
    Div div |a, b| ExprKind::Binary(BinaryOp::Divide, a, b);
}

impl ops::Neg for Expr {
    type Output = Self;

    #[track_caller]
    fn neg(self) -> Self {
        Self::here(ExprKind::Unary(UnaryOp::Negate, self))
    }
}

impl ops::Neg for &Expr {
    type Output = Expr;

    #[track_caller]
    fn neg(self) -> Expr {
        Expr::here(ExprKind::Unary(UnaryOp::Negate, self.clone()))
    }
}

/// Frees nested parts one by one, so that a very deep expression cannot
/// exhaust the stack.
impl Drop for Expr {
    fn drop(&mut self) {
        let mut pending = vec![];
        let release = |expr: &mut Self, pending: &mut Vec<Self>| {
            // Parts still used elsewhere are left alone.
            if let Some((kind, _)) = Arc::get_mut(&mut expr.0) {
                match std::mem::replace(kind, ExprKind::Time) {
                    ExprKind::Derivative(a)
                    | ExprKind::Member(_, a)
                    | ExprKind::Previous(a)
                    | ExprKind::Unary(_, a)
                    | ExprKind::Element(a, ..)
                    | ExprKind::Transpose(a) => pending.push(a),
                    ExprKind::Binary(_, a, b)
                    | ExprKind::Product(a, b)
                    | ExprKind::Partial(a, b) => pending.extend([a, b]),
                    ExprKind::Select(c, a, b) => pending.extend([c, a, b]),
                    ExprKind::Array(rows) => pending.extend(rows.into_iter().flatten()),
                    ExprKind::Call(_, arguments)
                    | ExprKind::Lookup(_, arguments)
                    | ExprKind::Draw(_, arguments) => {
                        pending.extend(arguments);
                    }
                    ExprKind::NetworkLookup(NetworkLookup { axes, values, point, .. }) => {
                        pending.extend(axes.into_iter().chain([values]).chain(point));
                    }
                    _ => {}
                }
            }
        };
        release(self, &mut pending);
        while let Some(mut expr) = pending.pop() {
            release(&mut expr, &mut pending);
        }
    }
}
