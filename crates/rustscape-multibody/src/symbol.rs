//! Expressions of the equation model as numbers of the algorithms.

use std::ops::{Add, Div, Mul, Neg, Sub};

use rustscape_ir::{BinaryOp, Expr, Number as _, UnaryOp};

use crate::math::Scalar;

/// A number, or an expression in SI units without its unit.
#[derive(Debug, Clone)]
pub(crate) enum Symbol {
    Number(f64),
    /// A variable or its derivative.
    Atom(Expr),
    Term(Expr),
}

use Symbol::{Atom, Number, Term};

impl Symbol {
    pub fn expr(&self) -> Expr {
        match self {
            Number(value) => Expr::from(*value),
            Atom(expr) | Term(expr) => expr.clone(),
        }
    }

    fn unary(self, op: UnaryOp, number: impl Fn(f64) -> f64) -> Self {
        match self {
            Number(value) => Number(number(value)),
            Atom(expr) | Term(expr) => Term(expr.apply(op)),
        }
    }

    fn binary(self, op: BinaryOp, other: &Self, number: impl Fn(f64, f64) -> f64) -> Self {
        match (&self, other) {
            (Number(a), Number(b)) => Number(number(*a, *b)),
            _ => Term(self.expr().combine(op, other.expr())),
        }
    }

    fn is(&self, value: f64) -> bool {
        matches!(self, Number(own) if *own == value)
    }
}

impl From<f64> for Symbol {
    fn from(value: f64) -> Self {
        Number(value)
    }
}

impl Add for Symbol {
    type Output = Self;
    fn add(self, other: Self) -> Self {
        if self.is(0.0) {
            other
        } else if other.is(0.0) {
            self
        } else {
            self.binary(BinaryOp::Add, &other, |a, b| a + b)
        }
    }
}

impl Sub for Symbol {
    type Output = Self;
    fn sub(self, other: Self) -> Self {
        if self.is(0.0) {
            -other
        } else if other.is(0.0) {
            self
        } else {
            self.binary(BinaryOp::Subtract, &other, |a, b| a - b)
        }
    }
}

impl Mul for Symbol {
    type Output = Self;
    fn mul(self, other: Self) -> Self {
        if self.is(0.0) || other.is(0.0) {
            Number(0.0)
        } else if self.is(1.0) {
            other
        } else if other.is(1.0) {
            self
        } else if self.is(-1.0) {
            -other
        } else if other.is(-1.0) {
            -self
        } else {
            self.binary(BinaryOp::Multiply, &other, |a, b| a * b)
        }
    }
}

impl Div for Symbol {
    type Output = Self;
    fn div(self, other: Self) -> Self {
        if other.is(1.0) || self.is(0.0) {
            self
        } else {
            self.binary(BinaryOp::Divide, &other, |a, b| a / b)
        }
    }
}

impl Neg for Symbol {
    type Output = Self;
    fn neg(self) -> Self {
        self.unary(UnaryOp::Negate, |x| -x)
    }
}

impl Scalar for Symbol {
    fn floor(self) -> Self {
        match self {
            Number(value) => Number(value.floor()),
            Atom(expr) | Term(expr) => Term(expr.apply(UnaryOp::Floor).quiet()),
        }
    }
    fn known(&self) -> Option<f64> {
        if let Number(value) = self { Some(*value) } else { None }
    }
    fn if_positive_quietly(self, yes: Self, no: Self) -> Self {
        match self {
            Number(_) => self.if_positive(yes, no),
            Atom(expr) | Term(expr) => {
                let test = expr.combine(BinaryOp::Greater, 0.0).quiet();
                Term(test.select(yes.expr(), no.expr()))
            }
        }
    }
    fn sin(self) -> Self {
        self.unary(UnaryOp::Sin, |x| x.unary(UnaryOp::Sin))
    }
    fn cos(self) -> Self {
        self.unary(UnaryOp::Cos, |x| x.unary(UnaryOp::Cos))
    }
    fn exp(self) -> Self {
        self.unary(UnaryOp::Exp, |x| x.unary(UnaryOp::Exp))
    }
    fn sqrt(self) -> Self {
        self.unary(UnaryOp::Sqrt, f64::sqrt)
    }
    fn atan2(self, cosine: Self) -> Self {
        self.binary(BinaryOp::Atan2, &cosine, |s, c| s.binary(BinaryOp::Atan2, c))
    }
    fn max(self, other: Self) -> Self {
        self.binary(BinaryOp::Maximum, &other, f64::max)
    }
    fn min(self, other: Self) -> Self {
        self.binary(BinaryOp::Minimum, &other, f64::min)
    }
    fn if_positive(self, yes: Self, no: Self) -> Self {
        match self {
            Number(value) if value > 0.0 => yes,
            Number(_) => no,
            Atom(expr) | Term(expr) => {
                Term(expr.combine(BinaryOp::Greater, 0.0).select(yes.expr(), no.expr()))
            }
        }
    }
}
