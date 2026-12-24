//! Simplifies operations on known numbers.

use rustscape_ir::{BinaryOp, ExprId, Graph, Number, Op, UnaryOp};

/// A simpler expression equal to `op`, if there is one.
///
/// A product with an exact zero is zero: a term switched off by a parameter
/// must not count as a dependency.
#[must_use]
pub fn simplify(graph: &mut Graph, op: &Op) -> Option<ExprId> {
    match *op {
        Op::Unary(op, a) => {
            if let Some(value) = graph.as_constant(a) {
                return Some(graph.constant(value.unary(op)));
            }
            match graph.op(a) {
                Op::Unary(UnaryOp::Negate, inner) if op == UnaryOp::Negate => Some(*inner),
                _ => None,
            }
        }
        Op::Binary(op, a, b) => {
            let (left, right) = (graph.as_constant(a), graph.as_constant(b));
            if let (Some(left), Some(right)) = (left, right) {
                return Some(graph.constant(left.binary(op, right)));
            }
            let (zero, one) = (Some(0.0), Some(1.0));
            match op {
                BinaryOp::Add if left == zero => Some(b),
                BinaryOp::Add | BinaryOp::Subtract if right == zero => Some(a),
                BinaryOp::Subtract if left == zero => Some(negate(graph, b)),
                BinaryOp::Subtract if a == b => Some(graph.constant(0.0)),
                BinaryOp::Multiply | BinaryOp::And if left == zero || right == zero => {
                    Some(graph.constant(0.0))
                }
                BinaryOp::Divide if left == zero => Some(graph.constant(0.0)),
                BinaryOp::Multiply | BinaryOp::And if left == one => Some(b),
                BinaryOp::Multiply | BinaryOp::Divide | BinaryOp::Power | BinaryOp::And
                    if right == one =>
                {
                    Some(a)
                }
                BinaryOp::Multiply if left == Some(-1.0) => Some(negate(graph, b)),
                BinaryOp::Multiply | BinaryOp::Divide if right == Some(-1.0) => {
                    Some(negate(graph, a))
                }
                BinaryOp::Power if right == zero => Some(graph.constant(1.0)),
                // Conditions are zero or one.
                BinaryOp::Or if left == one || right == one => Some(graph.constant(1.0)),
                BinaryOp::Or if left == zero => Some(b),
                BinaryOp::Or if right == zero => Some(a),
                _ => None,
            }
        }
        Op::Select(condition, yes, no) => {
            if yes == no {
                return Some(yes);
            }
            graph.as_constant(condition).map(|value| if value == 0.0 { no } else { yes })
        }
        Op::Lookup(table, partial, ref point) => {
            let point =
                point.iter().map(|a| graph.as_constant(*a)).collect::<Option<Vec<f64>>>()?;
            let value = graph.table(table).evaluate(partial, &point);
            Some(graph.constant(value))
        }
        Op::Inside(table, ref point) => {
            let point =
                point.iter().map(|a| graph.as_constant(*a)).collect::<Option<Vec<f64>>>()?;
            let inside = graph.table(table).contains(&point);
            Some(graph.constant(f64::from(inside)))
        }
        Op::Draw(draw, ref operands) => {
            let operands =
                operands.iter().map(|a| graph.as_constant(*a)).collect::<Option<Vec<f64>>>()?;
            Some(graph.constant(draw.evaluate(&operands)))
        }
        _ => None,
    }
}

pub(crate) fn negate(graph: &mut Graph, a: ExprId) -> ExprId {
    let op = Op::Unary(UnaryOp::Negate, a);
    simplify(graph, &op).unwrap_or_else(|| graph.unary(UnaryOp::Negate, a))
}

pub(crate) fn binary(graph: &mut Graph, op: BinaryOp, a: ExprId, b: ExprId) -> ExprId {
    simplify(graph, &Op::Binary(op, a, b)).unwrap_or_else(|| graph.binary(op, a, b))
}

/// `factor * a`.
pub(crate) fn scale(graph: &mut Graph, factor: f64, a: ExprId) -> ExprId {
    let factor = graph.constant(factor);
    binary(graph, BinaryOp::Multiply, factor, a)
}
