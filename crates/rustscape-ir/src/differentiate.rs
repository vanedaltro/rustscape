//! Exact partial derivatives.

use std::collections::HashMap;

use crate::diagnostic::{Diagnostic, Severity};
use crate::graph::{BinaryOp, ExprId, Graph, Op, UnaryOp, compact};
use crate::model::HostFunction;

/// Entries one derivative may add before it is refused.
pub const DEFAULT_SIZE_LIMIT: usize = 1_000_000;

/// A partial derivative.
#[derive(Debug, Clone, PartialEq)]
pub struct Derivative {
    /// The derivative, or `None` if it is zero everywhere.
    pub expression: Option<ExprId>,
    /// Notes about host functions that need numerical differencing.
    pub notes: Vec<Diagnostic>,
}

impl Graph {
    /// Differentiates a scalar expression with respect to a scalar atom or an
    /// element of one. Other atoms, including time derivatives, are constant.
    ///
    /// # Errors
    ///
    /// Fails if the derivative adds more than `size_limit` entries.
    ///
    /// # Panics
    ///
    /// Panics if the expression contains array operations; split it with
    /// [`Graph::elements`] first.
    pub fn differentiate(
        &mut self,
        root: ExprId,
        variable: ExprId,
        hosts: &[HostFunction],
        size_limit: usize,
    ) -> Result<Derivative, Diagnostic> {
        self.differentiate_again(root, variable, hosts, size_limit, &mut HashMap::new())
    }

    /// Like [`Graph::differentiate`], with a memory of the derivatives of other
    /// expressions with respect to the same variable, or `None` where they are zero.
    /// Parts that `known` holds are not visited again, so many expressions that share
    /// parts take no longer than one with all of them.
    ///
    /// # Errors
    ///
    /// Fails if the derivative adds more than `size_limit` entries.
    ///
    /// # Panics
    ///
    /// Panics if the expression contains array operations.
    pub fn differentiate_again(
        &mut self,
        root: ExprId,
        variable: ExprId,
        hosts: &[HostFunction],
        size_limit: usize,
        known: &mut HashMap<ExprId, Option<ExprId>>,
    ) -> Result<Derivative, Diagnostic> {
        let start = self.len();
        let mut notes: Vec<Diagnostic> = Vec::new();
        for id in self.reachable_without(&[root], |id| known.contains_key(&id)) {
            let op = self.op(id).clone();
            let derivative = if id == variable {
                Some(self.constant(1.0))
            } else {
                self.rule(id, &op, known, hosts, &mut notes)
            };
            known.insert(id, derivative);
            if self.len() - start > size_limit {
                return Err(Diagnostic::error(
                    "too-complex",
                    format!("a derivative needs more than {size_limit} operations"),
                )
                .help("split the equation by giving intermediate results their own variables"));
            }
        }
        Ok(Derivative { expression: known.get(&root).copied().flatten(), notes })
    }

    fn rule(
        &mut self,
        id: ExprId,
        op: &Op,
        done: &HashMap<ExprId, Option<ExprId>>,
        hosts: &[HostFunction],
        notes: &mut Vec<Diagnostic>,
    ) -> Option<ExprId> {
        let of = |a: &ExprId| done.get(a).copied().flatten();
        match op {
            Op::Unary(op, a) => {
                let inner = of(a)?;
                let outer = self.unary_rule(*op, id, *a)?;
                Some(self.product(outer, inner))
            }
            Op::Binary(op, a, b) => self.binary_rule(*op, id, (*a, of(a)), (*b, of(b))),
            Op::Select(condition, a, b) => {
                let (yes, no) = (of(a), of(b));
                if yes.is_none() && no.is_none() {
                    return None;
                }
                let zero = self.constant(0.0);
                Some(self.select(*condition, yes.unwrap_or(zero), no.unwrap_or(zero)))
            }
            Op::Call(host, arguments) => {
                let function = &hosts[host.index()];
                let mut terms = Vec::new();
                for (index, argument) in arguments.iter().enumerate() {
                    let Some(inner) = of(argument) else { continue };
                    let outer = if let Some(partial) = function.partials[index] {
                        self.call(partial, arguments.clone())
                    } else {
                        let note = Diagnostic::new(
                            Severity::Note,
                            format!(
                                "host function `{}` supplies no derivative for argument {}; \
                                 numerical differencing is used",
                                function.name,
                                index + 1
                            ),
                        );
                        // Whoever wrote such a name knows it already.
                        if !function.name.contains('#') && !notes.contains(&note) {
                            notes.push(note);
                        }
                        self.call_difference(*host, compact(index), arguments.clone())
                    };
                    terms.push(self.product(outer, inner));
                }
                if terms.is_empty() { None } else { Some(self.sum(&terms)) }
            }
            Op::Lookup(table, partial, point) => {
                let mut terms = Vec::new();
                for (axis, coordinate) in point.iter().enumerate() {
                    let Some(inner) = of(coordinate) else { continue };
                    let raised = self.table(*table).raise(*partial, axis);
                    let Some(raised) = raised else { continue };
                    let outer = self.lookup(*table, raised, point.clone());
                    terms.push(self.product(outer, inner));
                }
                if terms.is_empty() { None } else { Some(self.sum(&terms)) }
            }
            Op::Array(..) | Op::MatrixProduct(..) | Op::Transpose(_) => {
                panic!("array operation {op:?} in a scalar expression")
            }
            // Other atoms are constant. A difference quotient is only ever a
            // derivative already; its own slope is neglected.
            _ => None,
        }
    }

    /// The derivative of `op(a)` with respect to `a`; `id` is `op(a)` itself.
    fn unary_rule(&mut self, op: UnaryOp, id: ExprId, a: ExprId) -> Option<ExprId> {
        use BinaryOp::{Add, Divide, Multiply, Subtract};
        let one = self.constant(1.0);
        let square = |graph: &mut Self, x| graph.binary(Multiply, x, x);
        Some(match op {
            UnaryOp::Quiet => self.constant(1.0),
            UnaryOp::Negate => self.constant(-1.0),
            UnaryOp::Not | UnaryOp::Sign | UnaryOp::Floor | UnaryOp::Ceil => return None,
            UnaryOp::Abs => self.unary(UnaryOp::Sign, a),
            UnaryOp::Sqrt => {
                let half = self.constant(0.5);
                self.binary(Divide, half, id)
            }
            UnaryOp::Exp => id,
            UnaryOp::Ln => self.binary(Divide, one, a),
            UnaryOp::Log10 => {
                let factor = self.constant(std::f64::consts::LOG10_E);
                self.binary(Divide, factor, a)
            }
            UnaryOp::Sin => self.unary(UnaryOp::Cos, a),
            UnaryOp::Cos => {
                let sine = self.unary(UnaryOp::Sin, a);
                self.unary(UnaryOp::Negate, sine)
            }
            UnaryOp::Tan => {
                let squared = square(self, id);
                self.binary(Add, one, squared)
            }
            UnaryOp::Tanh => {
                let squared = square(self, id);
                self.binary(Subtract, one, squared)
            }
            UnaryOp::Erf | UnaryOp::Erfc => {
                let squared = square(self, a);
                let exponent = self.unary(UnaryOp::Negate, squared);
                let bell = self.unary(UnaryOp::Exp, exponent);
                let sign = if op == UnaryOp::Erf { 1.0 } else { -1.0 };
                let factor = self.constant(sign * std::f64::consts::FRAC_2_SQRT_PI);
                self.binary(Multiply, factor, bell)
            }
            UnaryOp::Sinh => self.unary(UnaryOp::Cosh, a),
            UnaryOp::Cosh => self.unary(UnaryOp::Sinh, a),
            UnaryOp::Atan | UnaryOp::Atanh => {
                let squared = square(self, a);
                let sign = if op == UnaryOp::Atan { Add } else { Subtract };
                let denominator = self.binary(sign, one, squared);
                self.binary(Divide, one, denominator)
            }
            UnaryOp::Asin | UnaryOp::Acos | UnaryOp::Asinh | UnaryOp::Acosh => {
                let squared = square(self, a);
                let radicand = match op {
                    UnaryOp::Asinh => self.binary(Add, squared, one),
                    UnaryOp::Acosh => self.binary(Subtract, squared, one),
                    _ => self.binary(Subtract, one, squared),
                };
                let root = self.unary(UnaryOp::Sqrt, radicand);
                let numerator = self.constant(if op == UnaryOp::Acos { -1.0 } else { 1.0 });
                self.binary(Divide, numerator, root)
            }
        })
    }

    /// The derivative of `op(a, b)`, given each operand with its derivative.
    fn binary_rule(
        &mut self,
        op: BinaryOp,
        id: ExprId,
        (a, da): (ExprId, Option<ExprId>),
        (b, db): (ExprId, Option<ExprId>),
    ) -> Option<ExprId> {
        use BinaryOp::{
            Add, Divide, Less, LessEqual, Maximum, Minimum, Modulo, Multiply, Power, Subtract,
        };
        if da.is_none() && db.is_none() {
            return None;
        }
        match op {
            Add => self.combine(Add, da, db),
            Subtract => self.combine(Subtract, da, db),
            Multiply => {
                let left = da.map(|da| self.product(da, b));
                let right = db.map(|db| self.product(a, db));
                self.combine(Add, left, right)
            }
            Divide => {
                // (a' - (a/b) b') / b
                let scaled = db.map(|db| self.product(id, db));
                let numerator = self.combine(Subtract, da, scaled)?;
                Some(self.binary(Divide, numerator, b))
            }
            Power => {
                // The slope of `a^0` is zero even at `a = 0`.
                let from_base = da.filter(|_| self.as_constant(b) != Some(0.0)).map(|da| {
                    let exponent = if let Some(n) = self.as_constant(b) {
                        self.constant(n - 1.0)
                    } else {
                        let one = self.constant(1.0);
                        self.binary(Subtract, b, one)
                    };
                    let power = match self.as_constant(exponent) {
                        Some(0.0) => self.constant(1.0),
                        Some(1.0) => a,
                        _ => self.binary(Power, a, exponent),
                    };
                    let outer = self.product(b, power);
                    self.product(outer, da)
                });
                let from_exponent = db.map(|db| {
                    let log = self.unary(UnaryOp::Ln, a);
                    let outer = self.product(id, log);
                    self.product(outer, db)
                });
                self.combine(Add, from_base, from_exponent)
            }
            BinaryOp::Atan2 => {
                let left = da.map(|da| self.product(b, da));
                let right = db.map(|db| self.product(a, db));
                let numerator = self.combine(Subtract, left, right)?;
                let (aa, bb) = (self.binary(Multiply, a, a), self.binary(Multiply, b, b));
                let denominator = self.binary(Add, aa, bb);
                Some(self.binary(Divide, numerator, denominator))
            }
            Minimum | Maximum => {
                let (test, first, second) = if op == Minimum {
                    (self.binary(LessEqual, a, b), da, db)
                } else {
                    (self.binary(Less, a, b), db, da)
                };
                let zero = self.constant(0.0);
                Some(self.select(test, first.unwrap_or(zero), second.unwrap_or(zero)))
            }
            Modulo => {
                let scaled = db.map(|db| {
                    let quotient = self.binary(Divide, a, b);
                    let whole = self.unary(UnaryOp::Floor, quotient);
                    // The remainder by zero is the number itself.
                    let zero = self.constant(0.0);
                    let test = self.binary(BinaryOp::Equal, b, zero);
                    let whole = self.select(test, zero, whole);
                    self.product(whole, db)
                });
                self.combine(Subtract, da, scaled)
            }
            // Comparisons and logic are piecewise constant.
            _ => None,
        }
    }

    /// `a + b` or `a - b`, where `None` is zero.
    fn combine(&mut self, op: BinaryOp, a: Option<ExprId>, b: Option<ExprId>) -> Option<ExprId> {
        match (a, b) {
            (Some(a), Some(b)) => Some(self.binary(op, a, b)),
            (None, Some(b)) if op == BinaryOp::Subtract => Some(self.unary(UnaryOp::Negate, b)),
            (a, b) => a.or(b),
        }
    }

    /// `a * b`, without multiplying by one.
    fn product(&mut self, a: ExprId, b: ExprId) -> ExprId {
        match (self.as_constant(a), self.as_constant(b)) {
            (Some(1.0), _) => b,
            (_, Some(1.0)) => a,
            (Some(-1.0), _) => self.unary(UnaryOp::Negate, b),
            (_, Some(-1.0)) => self.unary(UnaryOp::Negate, a),
            _ => self.binary(BinaryOp::Multiply, a, b),
        }
    }
}
