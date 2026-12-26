//! A reference evaluator, used by tests and for constant values.

use std::collections::HashMap;

use crate::graph::{BinaryOp, ExprId, Graph, HostId, Op, UnaryOp};
use crate::special::{erf, erfc, modulo};
use crate::table::{Partial, Table};

/// A number type expressions can be evaluated with.
///
/// Comparisons yield one for true and zero for false.
pub trait Number: Copy {
    /// Converts from a real number.
    fn from_f64(value: f64) -> Self;
    /// The real part, which decides comparisons and conditionals.
    fn real(self) -> f64;
    /// Applies an operation on one value.
    #[must_use]
    fn unary(self, op: UnaryOp) -> Self;
    /// Applies an operation on two values.
    #[must_use]
    fn binary(self, op: BinaryOp, other: Self) -> Self;
}

impl Number for f64 {
    fn from_f64(value: f64) -> Self {
        value
    }

    fn real(self) -> f64 {
        self
    }

    fn unary(self, op: UnaryOp) -> Self {
        match op {
            UnaryOp::Quiet => self,
            UnaryOp::Negate => -self,
            UnaryOp::Not => f64::from(self == 0.0),
            UnaryOp::Abs => self.abs(),
            // Zero at zero, unlike `f64::signum`.
            UnaryOp::Sign if self == 0.0 => 0.0,
            UnaryOp::Sign => self.signum(),
            UnaryOp::Floor => self.floor(),
            UnaryOp::Ceil => self.ceil(),
            UnaryOp::Sqrt => self.sqrt(),
            // Not those of the system, whose last digits differ between systems.
            // With them, a run would take other steps in a browser.
            UnaryOp::Exp => libm::exp(self),
            UnaryOp::Ln => libm::log(self),
            UnaryOp::Log10 => libm::log10(self),
            UnaryOp::Sin => libm::sin(self),
            UnaryOp::Cos => libm::cos(self),
            UnaryOp::Tan => libm::tan(self),
            UnaryOp::Asin => libm::asin(self),
            UnaryOp::Acos => libm::acos(self),
            UnaryOp::Atan => libm::atan(self),
            UnaryOp::Sinh => libm::sinh(self),
            UnaryOp::Cosh => libm::cosh(self),
            UnaryOp::Tanh => libm::tanh(self),
            UnaryOp::Asinh => libm::asinh(self),
            UnaryOp::Acosh => libm::acosh(self),
            UnaryOp::Atanh => libm::atanh(self),
            UnaryOp::Erf => erf(self),
            UnaryOp::Erfc => erfc(self),
        }
    }

    fn binary(self, op: BinaryOp, other: Self) -> Self {
        match op {
            BinaryOp::Add => self + other,
            BinaryOp::Subtract => self - other,
            BinaryOp::Multiply => self * other,
            BinaryOp::Divide => self / other,
            BinaryOp::Power => libm::pow(self, other),
            BinaryOp::Atan2 => libm::atan2(self, other),
            // Written out so that a NaN operand is not hidden.
            BinaryOp::Minimum => {
                if self <= other {
                    self
                } else {
                    other
                }
            }
            BinaryOp::Maximum => {
                if self >= other {
                    self
                } else {
                    other
                }
            }
            BinaryOp::Modulo => modulo(self, other),
            comparison => f64::from(compare(comparison, self, other)),
        }
    }
}

/// Evaluates a comparison or logical operation on real numbers.
#[must_use]
pub fn compare(op: BinaryOp, a: f64, b: f64) -> bool {
    match op {
        BinaryOp::Less => a < b,
        BinaryOp::LessEqual => a <= b,
        BinaryOp::Greater => a > b,
        BinaryOp::GreaterEqual => a >= b,
        BinaryOp::Equal => a == b,
        BinaryOp::NotEqual => a != b,
        BinaryOp::And => a != 0.0 && b != 0.0,
        BinaryOp::Or => a != 0.0 || b != 0.0,
        _ => false,
    }
}

/// Supplies the values an expression depends on.
pub trait Environment<T> {
    /// The value of one element of an atom, for which [`Op::is_atom`] holds.
    /// The graph resolves the operand of a derivative or previous value.
    fn atom(&self, graph: &Graph, atom: &Op, element: u32) -> T;

    /// Calls a host function.
    fn call(&self, host: HostId, arguments: &[T]) -> T;

    /// Evaluates a table. Only an analysis that is not interested in actual
    /// values needs its own way.
    fn lookup(&self, table: &Table, partial: Partial, point: &[T]) -> T
    where
        T: Number,
    {
        table.evaluate_with(partial, point)
    }
}

/// Values computed so far.
enum Memo<T> {
    Table(Vec<Option<T>>),
    Map(HashMap<ExprId, T>),
}

impl<T: Copy> Memo<T> {
    fn get(&self, id: ExprId) -> Option<T> {
        match self {
            Self::Table(table) => table[id.index()],
            Self::Map(map) => map.get(&id).copied(),
        }
    }

    fn set(&mut self, id: ExprId, value: T) {
        match self {
            Self::Table(table) => table[id.index()] = Some(value),
            Self::Map(map) => {
                map.insert(id, value);
            }
        }
    }
}

impl Graph {
    /// Evaluates a scalar expression.
    ///
    /// Only the chosen side of a conditional is evaluated.
    ///
    /// # Panics
    ///
    /// Panics if the expression contains array operations; split it with
    /// [`Graph::elements`] first.
    pub fn evaluate<T: Number>(&self, root: ExprId, environment: &impl Environment<T>) -> T {
        self.evaluate_all(&[root], environment)[0]
    }

    /// Evaluates several scalar expressions, computing shared parts once.
    ///
    /// # Panics
    ///
    /// Panics if an expression contains array operations; split it with
    /// [`Graph::elements`] first.
    pub fn evaluate_all<T: Number>(
        &self,
        roots: &[ExprId],
        environment: &impl Environment<T>,
    ) -> Vec<T> {
        let size = roots.iter().map(|root| root.index() + 1).max().unwrap_or(0);
        // A table is faster, but would dominate for a few roots of a large graph.
        let mut values = if size <= 1024 || roots.len() * 64 >= size {
            Memo::Table(vec![None; size])
        } else {
            Memo::Map(HashMap::new())
        };
        let mut pending = Vec::new();
        for &root in roots {
            pending.push(root);
            while let Some(&id) = pending.last() {
                if values.get(id).is_none() {
                    match self.step(id, &values, environment) {
                        Ok(value) => values.set(id, value),
                        Err(needed) => {
                            pending.push(needed);
                            continue;
                        }
                    }
                }
                pending.pop();
            }
        }
        roots.iter().map(|root| values.get(*root).expect("every root was evaluated")).collect()
    }

    /// Computes one entry, or returns an operand that is needed first.
    fn step<T: Number>(
        &self,
        id: ExprId,
        values: &Memo<T>,
        environment: &impl Environment<T>,
    ) -> Result<T, ExprId> {
        let get = |id: ExprId| values.get(id).ok_or(id);
        match self.op(id) {
            Op::Constant(bits) => Ok(T::from_f64(f64::from_bits(*bits))),
            Op::Unary(op, a) => Ok(get(*a)?.unary(*op)),
            Op::Binary(op @ (BinaryOp::And | BinaryOp::Or), a, b) => {
                let left = get(*a)?.real() != 0.0;
                let decided = left == (*op == BinaryOp::Or);
                let result = if decided { left } else { get(*b)?.real() != 0.0 };
                Ok(T::from_f64(f64::from(result)))
            }
            Op::Binary(op, a, b) => {
                let left = get(*a)?;
                Ok(left.binary(*op, get(*b)?))
            }
            Op::Select(condition, yes, no) => {
                let chosen = if get(*condition)?.real() == 0.0 { no } else { yes };
                get(*chosen)
            }
            Op::Call(host, arguments) => {
                let arguments: Vec<T> =
                    arguments.iter().map(|a| get(*a)).collect::<Result<_, _>>()?;
                Ok(environment.call(*host, &arguments))
            }
            Op::CallDifference(host, index, arguments) => {
                let mut arguments: Vec<T> =
                    arguments.iter().map(|a| get(*a)).collect::<Result<_, _>>()?;
                let index = *index as usize;
                let center = arguments[index];
                let step = T::from_f64(f64::EPSILON.cbrt() * center.real().abs().max(1.0));
                let (above, below) =
                    (center.binary(BinaryOp::Add, step), center.binary(BinaryOp::Subtract, step));
                arguments[index] = above;
                let high = environment.call(*host, &arguments);
                arguments[index] = below;
                let low = environment.call(*host, &arguments);
                Ok(high
                    .binary(BinaryOp::Subtract, low)
                    .binary(BinaryOp::Divide, above.binary(BinaryOp::Subtract, below)))
            }
            Op::Lookup(table, partial, point) => {
                let point: Vec<T> = point.iter().map(|a| get(*a)).collect::<Result<_, _>>()?;
                Ok(environment.lookup(self.table(*table), *partial, &point))
            }
            Op::Inside(table, point) => {
                let point = point.iter().map(|a| get(*a).map(Number::real));
                let point: Vec<f64> = point.collect::<Result<_, _>>()?;
                Ok(T::from_f64(f64::from(self.table(*table).contains(&point))))
            }
            Op::Draw(draw, operands) => {
                let operands = operands.iter().map(|a| get(*a).map(Number::real));
                let operands: Vec<f64> = operands.collect::<Result<_, _>>()?;
                Ok(T::from_f64(draw.evaluate(&operands)))
            }
            Op::Element(a, index) if self.op(*a).is_atom() => {
                Ok(environment.atom(self, self.op(*a), *index))
            }
            op if op.is_atom() => Ok(environment.atom(self, op, 0)),
            op => panic!("array operation {op:?} in a scalar expression"),
        }
    }
}
