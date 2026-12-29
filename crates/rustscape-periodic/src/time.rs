//! What is left of the time once everything repeats.
//!
//! Sources write waves with the time itself: `sin(w * time)`, or for pulses the
//! time since the last one began. Between them stand conditions that change only
//! once, such as `time > delay`. In a periodic steady state all such changes are
//! long past. So each expression is brought into the form `slope * time + rest`
//! with a rest that does not grow. Conditions between something that grows and
//! something that does not then have the value that they keep in the end, and a sine
//! or a whole part of something that grows is a wave with a known frequency.
//! Whatever grows in any other place is refused: it never repeats.

use std::collections::HashMap;
use std::f64::consts::TAU;

use rustscape_compile::simplify;
use rustscape_ir::{BinaryOp, ExprId, Graph, Op, Shape, UnaryOp, VariableId};

/// Two slopes that differ by less than this share cancel each other.
const SAME_SLOPE: f64 = 1e-14;

/// The first number of the variables that stand for what was refused. No model has so
/// many symbols.
const REFUSED: u32 = 1 << 31;

/// `slope * time + rest`, where the rest does not grow.
#[derive(Debug, Clone, Copy)]
struct Growth {
    slope: f64,
    rest: ExprId,
}

/// Rewrites expressions for the time when everything repeats.
#[derive(Debug, Default)]
pub(crate) struct Clockwork {
    growing: HashMap<ExprId, Growth>,
    /// The waves that expressions are made of, with how often they repeat in hertz.
    /// Nothing else in a rewritten expression contains the time.
    pub waves: HashMap<ExprId, f64>,
    /// The expressions of symbols that follow the time or are known.
    pub given: HashMap<usize, ExprId>,
    /// Why expressions were refused. In their place stands a variable with a number
    /// from [`REFUSED`] on, so that nothing is lost if it turns out not to matter.
    refused: Vec<&'static str>,
    /// The last moment at which a condition changes that changes only once.
    pub settled: f64,
    known: HashMap<ExprId, ExprId>,
}

impl Clockwork {
    /// What an expression becomes, or why it never repeats.
    pub fn rewrite(&mut self, graph: &mut Graph, root: ExprId) -> Result<ExprId, &'static str> {
        let new = self.follow(graph, root);
        if self.growing.contains_key(&new) {
            return Err("it grows with the time");
        }
        let refused = graph.reachable(&[new]).into_iter().find_map(|id| match graph.op(id) {
            Op::Variable(id) => id.index().checked_sub(REFUSED as usize),
            _ => None,
        });
        refused.map_or(Ok(new), |reason| Err(self.refused[reason]))
    }

    /// Lets a symbol stand for an expression, which may grow, as the start of the
    /// present pulse does.
    pub fn give(&mut self, graph: &mut Graph, symbol: usize, value: ExprId) {
        let new = self.follow(graph, value);
        self.given.insert(symbol, new);
    }

    fn follow(&mut self, graph: &mut Graph, root: ExprId) -> ExprId {
        let mut known = std::mem::take(&mut self.known);
        let new = graph.rewrite_again(root, &mut known, |graph, op| self.rule(graph, op));
        self.known = known;
        new
    }

    #[expect(clippy::unnecessary_wraps, reason = "it ends functions that return an option")]
    fn refuse(&mut self, graph: &mut Graph, reason: &'static str) -> Option<ExprId> {
        let number = u32::try_from(self.refused.len()).expect("fewer than 2^31 expressions");
        self.refused.push(reason);
        Some(graph.variable(VariableId::from_index(REFUSED + number), Shape::SCALAR))
    }

    /// `slope * time + rest` as an expression that is known to grow.
    fn grow(&mut self, graph: &mut Graph, slope: f64, rest: ExprId) -> ExprId {
        if slope == 0.0 {
            return rest;
        }
        let id = line(graph, slope, rest);
        self.growing.insert(id, Growth { slope, rest });
        id
    }

    fn rule(&mut self, graph: &mut Graph, op: &Op) -> Option<ExprId> {
        match *op {
            Op::Time => {
                let zero = graph.constant(0.0);
                Some(self.grow(graph, 1.0, zero))
            }
            Op::Variable(id) => self.given.get(&id.index()).copied(),
            Op::Unary(op, a) => match self.growing.get(&a).copied() {
                Some(growth) => self.unary(graph, op, a, growth),
                None => simplify(graph, &Op::Unary(op, a)),
            },
            Op::Binary(op, a, b) => {
                let (left, right) = (self.growing.get(&a).copied(), self.growing.get(&b).copied());
                if left.is_none() && right.is_none() {
                    return simplify(graph, &Op::Binary(op, a, b));
                }
                self.binary(graph, op, (a, left), (b, right))
            }
            Op::Select(condition, yes, no) => {
                if self.growing.contains_key(&condition) {
                    return self.refuse(graph, "a condition is a number that grows with the time");
                }
                if let Some(value) = graph.as_constant(condition) {
                    return Some(if value == 0.0 { no } else { yes });
                }
                let (a, b) = (self.growing.get(&yes).copied(), self.growing.get(&no).copied());
                match (a, b) {
                    (None, None) => simplify(graph, op),
                    (Some(a), Some(b)) if is_same(a.slope, b.slope) => {
                        let rest = graph.select(condition, a.rest, b.rest);
                        Some(self.grow(graph, a.slope, rest))
                    }
                    _ => self.refuse(graph, "in some cases a value grows with the time"),
                }
            }
            _ => {
                let mut grows = false;
                op.each_operand(|operand| grows |= self.growing.contains_key(&operand));
                if grows {
                    return self.refuse(
                        graph,
                        "a table or a function follows a value that grows with the time",
                    );
                }
                simplify(graph, op)
            }
        }
    }

    fn unary(
        &mut self,
        graph: &mut Graph,
        op: UnaryOp,
        a: ExprId,
        Growth { slope, rest }: Growth,
    ) -> Option<ExprId> {
        match op {
            UnaryOp::Quiet => Some(a),
            UnaryOp::Negate => {
                let rest = unary(graph, UnaryOp::Negate, rest);
                Some(self.grow(graph, -slope, rest))
            }
            UnaryOp::Abs if slope > 0.0 => {
                self.settle(graph, slope, rest);
                Some(a)
            }
            UnaryOp::Abs => self.unary(graph, UnaryOp::Negate, a, Growth { slope, rest }),
            UnaryOp::Sign => {
                self.settle(graph, slope, rest);
                Some(graph.constant(slope.signum()))
            }
            UnaryOp::Sin | UnaryOp::Cos => Some(self.wave(graph, op, slope, rest)),
            UnaryOp::Floor | UnaryOp::Ceil => {
                if graph.as_constant(rest).is_none() {
                    return self.refuse(graph, "a whole part depends on more than the time");
                }
                let one = graph.constant(1.0);
                let line = line(graph, slope, rest);
                // `floor(x) = x - x mod 1` and `ceil(x) = x + (-x) mod 1`.
                let (line, sign) = if op == UnaryOp::Floor {
                    (line, BinaryOp::Subtract)
                } else {
                    (unary(graph, UnaryOp::Negate, line), BinaryOp::Add)
                };
                let part = graph.binary(BinaryOp::Modulo, line, one);
                self.waves.insert(part, slope.abs());
                let rest = binary(graph, sign, rest, part);
                Some(self.grow(graph, slope, rest))
            }
            _ => self.refuse(graph, "a function follows a value that grows with the time"),
        }
    }

    /// The sine or cosine of something that grows.
    fn wave(&mut self, graph: &mut Graph, op: UnaryOp, slope: f64, rest: ExprId) -> ExprId {
        let mut base = |graph: &mut Graph, op, rest| {
            let line = line(graph, slope, rest);
            let wave = graph.unary(op, line);
            self.waves.insert(wave, slope.abs() / TAU);
            wave
        };
        if graph.as_constant(rest).is_some() {
            return base(graph, op, rest);
        }
        // The phase depends on something else: take the wave out of it.
        let zero = graph.constant(0.0);
        let (sine, cosine) = (base(graph, UnaryOp::Sin, zero), base(graph, UnaryOp::Cos, zero));
        let (of_sine, of_cosine, sign) = match op {
            UnaryOp::Sin => (UnaryOp::Cos, UnaryOp::Sin, BinaryOp::Add),
            _ => (UnaryOp::Sin, UnaryOp::Cos, BinaryOp::Subtract),
        };
        let (first, second) = (unary(graph, of_sine, rest), unary(graph, of_cosine, rest));
        let first = binary(graph, BinaryOp::Multiply, sine, first);
        let second = binary(graph, BinaryOp::Multiply, cosine, second);
        match sign {
            BinaryOp::Add => binary(graph, sign, first, second),
            _ => binary(graph, sign, second, first),
        }
    }

    /// Notes when `slope * time + rest` passes through zero.
    fn settle(&mut self, graph: &Graph, slope: f64, rest: ExprId) {
        if let Some(rest) = graph.as_constant(rest) {
            self.settled = self.settled.max(-rest / slope);
        }
    }

    fn binary(
        &mut self,
        graph: &mut Graph,
        op: BinaryOp,
        (a, left): (ExprId, Option<Growth>),
        (b, right): (ExprId, Option<Growth>),
    ) -> Option<ExprId> {
        let still = |rest| Growth { slope: 0.0, rest };
        let (first, second) = (left.unwrap_or(still(a)), right.unwrap_or(still(b)));
        // The slope of the difference, without what rounding leaves of it.
        let same = is_same(first.slope, second.slope);
        let ahead = if same { 0.0 } else { first.slope - second.slope };
        let is_order = matches!(
            op,
            BinaryOp::Minimum
                | BinaryOp::Maximum
                | BinaryOp::Less
                | BinaryOp::LessEqual
                | BinaryOp::Greater
                | BinaryOp::GreaterEqual
                | BinaryOp::Equal
                | BinaryOp::NotEqual
        );
        if is_order && let Some(ahead) = endless(graph, first.rest, second.rest) {
            // Nothing that grows ever passes infinity.
            return self.ordered(graph, op, (a, b), ahead);
        }
        match op {
            BinaryOp::Add | BinaryOp::Subtract => {
                let slope = match op {
                    BinaryOp::Subtract => ahead,
                    _ if is_same(first.slope, -second.slope) => 0.0,
                    _ => first.slope + second.slope,
                };
                let rest = binary(graph, op, first.rest, second.rest);
                Some(self.grow(graph, slope, rest))
            }
            BinaryOp::Multiply | BinaryOp::Divide => {
                let (growth, factor) = match (left, right) {
                    (Some(growth), None) => (growth, graph.as_constant(b)),
                    (None, Some(growth)) if op == BinaryOp::Multiply => {
                        (growth, graph.as_constant(a))
                    }
                    _ => return self.refuse(graph, "a value is divided or multiplied by the time"),
                };
                let Some(factor) = factor else {
                    return self.refuse(graph, "a value that changes is multiplied by the time");
                };
                let slope = if op == BinaryOp::Multiply {
                    growth.slope * factor
                } else {
                    growth.slope / factor
                };
                if !slope.is_finite() {
                    return self.refuse(graph, "the time is divided by zero");
                }
                let factor = graph.constant(factor);
                let rest = binary(graph, op, growth.rest, factor);
                Some(self.grow(graph, slope, rest))
            }
            BinaryOp::Modulo => {
                let period = graph.as_constant(b).filter(|b| *b != 0.0 && right.is_none());
                let (Some(period), Some(_)) = (period, graph.as_constant(first.rest)) else {
                    return self.refuse(graph, "a remainder depends on more than the time");
                };
                let line = line(graph, first.slope, first.rest);
                let part = graph.binary(BinaryOp::Modulo, line, b);
                self.waves.insert(part, (first.slope / period).abs());
                Some(part)
            }
            BinaryOp::Minimum | BinaryOp::Maximum => {
                if ahead == 0.0 {
                    let rest = graph.binary(op, first.rest, second.rest);
                    return Some(self.grow(graph, first.slope, rest));
                }
                let rest = binary(graph, BinaryOp::Subtract, first.rest, second.rest);
                self.settle(graph, ahead, rest);
                self.ordered(graph, op, (a, b), ahead)
            }
            BinaryOp::Less
            | BinaryOp::LessEqual
            | BinaryOp::Greater
            | BinaryOp::GreaterEqual
            | BinaryOp::Equal
            | BinaryOp::NotEqual => {
                if ahead == 0.0 {
                    return Some(binary(graph, op, first.rest, second.rest));
                }
                let rest = binary(graph, BinaryOp::Subtract, first.rest, second.rest);
                self.settle(graph, ahead, rest);
                self.ordered(graph, op, (a, b), ahead)
            }
            _ => self.refuse(graph, "a function follows a value that grows with the time"),
        }
    }

    /// A comparison in which the first value stays above the second if `ahead` is
    /// positive, and below it if it is negative.
    fn ordered(
        &mut self,
        graph: &mut Graph,
        op: BinaryOp,
        (a, b): (ExprId, ExprId),
        ahead: f64,
    ) -> Option<ExprId> {
        let truth = match op {
            BinaryOp::Minimum | BinaryOp::Maximum => {
                return Some(if (ahead > 0.0) == (op == BinaryOp::Maximum) { a } else { b });
            }
            BinaryOp::Less | BinaryOp::LessEqual => ahead < 0.0,
            BinaryOp::Greater | BinaryOp::GreaterEqual => ahead > 0.0,
            BinaryOp::Equal => false,
            BinaryOp::NotEqual => true,
            _ => return self.refuse(graph, "a function follows a value that grows with the time"),
        };
        Some(graph.constant(f64::from(truth)))
    }
}

/// Whether one of two values is infinite, and then which is the larger one.
fn endless(graph: &Graph, a: ExprId, b: ExprId) -> Option<f64> {
    let infinite = |id| graph.as_constant(id).filter(|value| value.is_infinite());
    match (infinite(a), infinite(b)) {
        (Some(a), None) => Some(a.signum()),
        (None, Some(b)) => Some(-b.signum()),
        (Some(a), Some(b)) if a.to_bits() != b.to_bits() => Some(a.signum()),
        _ => None,
    }
}

fn is_same(a: f64, b: f64) -> bool {
    (a - b).abs() <= SAME_SLOPE * a.abs().max(b.abs())
}

fn line(graph: &mut Graph, slope: f64, rest: ExprId) -> ExprId {
    let (slope, time) = (graph.constant(slope), graph.time());
    let grown = binary(graph, BinaryOp::Multiply, slope, time);
    binary(graph, BinaryOp::Add, grown, rest)
}

fn unary(graph: &mut Graph, op: UnaryOp, a: ExprId) -> ExprId {
    simplify(graph, &Op::Unary(op, a)).unwrap_or_else(|| graph.unary(op, a))
}

pub(crate) fn binary(graph: &mut Graph, op: BinaryOp, a: ExprId, b: ExprId) -> ExprId {
    simplify(graph, &Op::Binary(op, a, b)).unwrap_or_else(|| graph.binary(op, a, b))
}

#[cfg(test)]
#[path = "time_tests.rs"]
mod tests;
