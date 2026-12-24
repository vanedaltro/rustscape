//! Computing with expressions, either to a number or to an expression of the
//! equation model.
//!
//! Both follow the same rules, because only what names stand for differs.

use std::cell::Cell;
use std::ops::RangeInclusive;

use rustscape_ir::{BinaryOp, Diagnostic, Expr, ExprKind, Origin, UnaryOp};

use crate::deck::{Function, Parsed};
use crate::expression::{Binary, Node, Tree};

/// How deeply functions, parameters and expressions can be nested when they are
/// computed.
const DEPTH: u32 = 320;

/// How many operations a netlist may need. Functions that call others twice
/// could otherwise keep a computer busy for years.
const OPERATIONS: u64 = 20_000_000;

/// What was spent on computing expressions of a netlist.
#[derive(Debug, Default)]
pub(crate) struct Effort {
    operations: Cell<u64>,
    depth: Cell<u32>,
}

impl Effort {
    /// Begins an operation inside those that have begun.
    fn enter(&self, at: &Origin) -> Parsed<()> {
        self.operations.set(self.operations.get() + 1);
        if self.operations.get() > OPERATIONS {
            let text = "computing the expressions of this netlist takes too many operations";
            return Err(Diagnostic::error("too-large", text)
                .at(at, "stopped here")
                .help("functions that call each other twice need twice as long at each level"));
        }
        if self.depth.get() >= DEPTH {
            let text = format!("this is nested more than {DEPTH} times");
            return Err(Diagnostic::error("too-deep", text)
                .at(at, "here")
                .help("a function may call itself, or parameters use later ones"));
        }
        self.depth.set(self.depth.get() + 1);
        Ok(())
    }
}

/// The result of an expression.
#[derive(Debug, Clone)]
pub(crate) enum Value {
    /// A number that is known now.
    Number(f64),
    /// A number that depends on parameters or on the circuit.
    Expr(Expr),
    /// The same for something that is true or false.
    Truth(Expr),
}

/// An operation of the equation model at a place in the netlist.
pub(crate) fn unary(op: UnaryOp, a: Expr, at: &Origin) -> Expr {
    Expr::new(ExprKind::Unary(op, a), at.clone())
}

pub(crate) fn binary(op: BinaryOp, a: Expr, b: Expr, at: &Origin) -> Expr {
    Expr::new(ExprKind::Binary(op, a, b), at.clone())
}

pub(crate) fn select(condition: Expr, yes: Expr, no: Expr, at: &Origin) -> Expr {
    Expr::new(ExprKind::Select(condition, yes, no), at.clone())
}

pub(crate) fn number(value: f64, at: &Origin) -> Expr {
    Expr::new(ExprKind::Number { value, unit: None, difference: false }, at.clone())
}

pub(crate) fn quantity(value: f64, unit: &str, at: &Origin) -> Expr {
    let unit = Some(unit.to_owned());
    Expr::new(ExprKind::Number { value, unit, difference: false }, at.clone())
}

impl Value {
    /// The value as a number of the equation model.
    pub fn expr(self, at: &Origin) -> Expr {
        match self {
            Self::Number(value) => number(value, at),
            Self::Expr(expr) => expr,
            Self::Truth(expr) => select(expr, number(1.0, at), number(0.0, at), at),
        }
    }

    /// The value as a condition. Every number except zero is true.
    fn truth(self, at: &Origin) -> Expr {
        match self {
            Self::Truth(expr) => expr,
            other => {
                let value = other.expr(at);
                let below = binary(BinaryOp::Less, value.clone(), number(0.0, at), at);
                let above = binary(BinaryOp::Greater, value, number(0.0, at), at);
                binary(BinaryOp::Or, below, above, at)
            }
        }
    }
}

/// What the names in an expression stand for.
pub(crate) trait Names {
    /// Whether the expression describes how the circuit behaves, and not a
    /// parameter. Powers of negative numbers differ.
    fn behaves(&self) -> bool;
    /// Changes that where it depends on the expression. Returns what was before.
    fn behave(&mut self, _: bool) -> bool {
        self.behaves()
    }
    /// Whether conditions cause no events, because nothing jumps with them.
    fn quiet(&self) -> bool {
        false
    }
    fn name(&mut self, name: &str, at: &Origin) -> Parsed<Value>;
    fn function(&self, name: &str) -> Option<Function>;
    /// The voltage between two nodes, or of one.
    fn voltage(&mut self, node: &str, other: Option<&str>, at: &Origin) -> Parsed<Value>;
    /// The current through an element.
    fn current(&mut self, element: &str, at: &Origin) -> Parsed<Value>;
    /// The rate of change for each second.
    fn derivative(&mut self, value: Value, at: &Origin) -> Parsed<Value>;
    /// The value of a curve through points. Outside them it stays constant, or
    /// goes on with the last slope if it is `open`.
    fn curve(&mut self, x: Value, points: &[f64], open: bool, at: &Origin) -> Parsed<Value>;
    /// A number that has to be known before the model is built.
    fn fixed(&mut self, tree: &Tree) -> Parsed<f64>;
    fn effort(&self) -> &Effort;
    /// Makes names stand for what they mean in a definition. Returns the one
    /// before.
    fn within(&mut self, scope: Option<usize>) -> Option<usize>;
}

/// Computes an expression.
pub(crate) fn evaluate(tree: &Tree, names: &mut dyn Names) -> Parsed<Value> {
    Evaluator { names, arguments: Vec::new() }.value(tree)
}

struct Evaluator<'a> {
    names: &'a mut dyn Names,
    /// Arguments of the function whose body is computed.
    arguments: Vec<(String, Value)>,
}

/// Functions that give random numbers. The same netlist must give the same
/// result.
const RANDOM: [&str; 9] =
    ["gauss", "agauss", "unif", "aunif", "rand", "random", "mc", "flat", "white"];

/// Known functions of one value.
const SIMPLE: [(&str, UnaryOp); 21] = [
    ("sin", UnaryOp::Sin),
    ("cos", UnaryOp::Cos),
    ("tan", UnaryOp::Tan),
    ("asin", UnaryOp::Asin),
    ("acos", UnaryOp::Acos),
    ("atan", UnaryOp::Atan),
    ("arctan", UnaryOp::Atan),
    ("sinh", UnaryOp::Sinh),
    ("cosh", UnaryOp::Cosh),
    ("tanh", UnaryOp::Tanh),
    ("asinh", UnaryOp::Asinh),
    ("acosh", UnaryOp::Acosh),
    ("atanh", UnaryOp::Atanh),
    ("exp", UnaryOp::Exp),
    ("ln", UnaryOp::Ln),
    ("log", UnaryOp::Ln),
    ("log10", UnaryOp::Log10),
    ("abs", UnaryOp::Abs),
    ("sqrt", UnaryOp::Sqrt),
    ("floor", UnaryOp::Floor),
    ("ceil", UnaryOp::Ceil),
];

fn apply(op: UnaryOp, x: f64) -> f64 {
    match op {
        UnaryOp::Sin => x.sin(),
        UnaryOp::Cos => x.cos(),
        UnaryOp::Tan => x.tan(),
        UnaryOp::Asin => x.asin(),
        UnaryOp::Acos => x.acos(),
        UnaryOp::Atan => x.atan(),
        UnaryOp::Sinh => x.sinh(),
        UnaryOp::Cosh => x.cosh(),
        UnaryOp::Tanh => x.tanh(),
        UnaryOp::Asinh => x.asinh(),
        UnaryOp::Acosh => x.acosh(),
        UnaryOp::Atanh => x.atanh(),
        UnaryOp::Exp => x.exp(),
        UnaryOp::Ln => x.ln(),
        UnaryOp::Log10 => x.log10(),
        UnaryOp::Abs => x.abs(),
        UnaryOp::Sqrt => x.sqrt(),
        UnaryOp::Floor => x.floor(),
        UnaryOp::Ceil => x.ceil(),
        UnaryOp::Sign if x == 0.0 => 0.0,
        UnaryOp::Sign => x.signum(),
        _ => f64::NAN,
    }
}

/// The value of a curve through points `x, y`; see [`Names::curve`].
pub(crate) fn along(points: &[f64], open: bool, x: f64) -> f64 {
    let pairs = points.as_chunks::<2>().0;
    let mut above = pairs.partition_point(|[own, _]| *own <= x);
    if open {
        above = above.clamp(1, pairs.len().max(2) - 1);
    }
    match (above.checked_sub(1).and_then(|k| pairs.get(k)), pairs.get(above)) {
        (Some([x0, y0]), Some([x1, y1])) => y0 + (y1 - y0) * (x - x0) / (x1 - x0),
        (Some([_, y]), None) | (None, Some([_, y])) => *y,
        (None, None) => 0.0,
    }
}

impl Evaluator<'_> {
    fn value(&mut self, tree: &Tree) -> Parsed<Value> {
        let at = tree.origin();
        self.names.effort().enter(at)?;
        let result = self.inner(tree, at);
        let depth = &self.names.effort().depth;
        depth.set(depth.get() - 1);
        result
    }

    fn inner(&mut self, tree: &Tree, at: &Origin) -> Parsed<Value> {
        match tree.node() {
            Node::Number(value) => Ok(Value::Number(*value)),
            Node::Name(name) => {
                let own = self.arguments.iter().find(|(own, _)| own == name);
                match own {
                    Some((_, value)) => Ok(value.clone()),
                    None => self.names.name(name, at),
                }
            }
            Node::Voltage(node, other) => self.names.voltage(node, other.as_deref(), at),
            Node::Current(element) => self.names.current(element, at),
            Node::Negate(a) => {
                let a = self.value(a)?;
                Ok(match a {
                    Value::Number(a) => Value::Number(-a),
                    a => Value::Expr(unary(UnaryOp::Negate, a.expr(at), at)),
                })
            }
            Node::Not(a) => Ok(match self.value(a)? {
                Value::Number(a) => Value::Number(f64::from(a == 0.0)),
                a => Value::Truth(unary(UnaryOp::Not, a.truth(at), at)),
            }),
            Node::Binary(op, a, b) => {
                let (a, b) = (self.value(a)?, self.value(b)?);
                self.binary(*op, a, b, at)
            }
            Node::Choose(condition, yes, no) => {
                let condition = self.value(condition)?;
                self.choose(condition, yes, no, at)
            }
            Node::Call(name, arguments) => self.call(name, arguments, at),
            Node::In(scope, inner) => {
                let arguments = std::mem::take(&mut self.arguments);
                let before = self.names.within(Some(*scope));
                let result = self.value(inner);
                self.names.within(before);
                self.arguments = arguments;
                result
            }
            Node::Fixed(inner) => {
                let before = self.names.behave(false);
                let result = self.value(inner);
                self.names.behave(before);
                result
            }
        }
    }

    fn choose(&mut self, condition: Value, yes: &Tree, no: &Tree, at: &Origin) -> Parsed<Value> {
        // The other side may have no value, as in `x > 0 ? 1/x : 0`.
        if let Value::Number(condition) = condition {
            return self.value(if condition == 0.0 { no } else { yes });
        }
        let (yes, no) = (self.value(yes)?.expr(at), self.value(no)?.expr(at));
        let mut condition = condition.truth(at);
        if self.names.quiet() {
            condition = unary(UnaryOp::Quiet, condition, at);
        }
        Ok(Value::Expr(select(condition, yes, no, at)))
    }

    fn binary(&mut self, op: Binary, a: Value, b: Value, at: &Origin) -> Parsed<Value> {
        let behaves = self.names.behaves();
        if let (Value::Number(a), Value::Number(b)) = (&a, &b) {
            return checked(numeric(op, *a, *b, behaves), at);
        }
        let own = |op, a: Value, b: Value| binary(op, a.expr(at), b.expr(at), at);
        Ok(match op {
            Binary::Add => Value::Expr(own(BinaryOp::Add, a, b)),
            Binary::Subtract => Value::Expr(own(BinaryOp::Subtract, a, b)),
            Binary::Multiply => Value::Expr(own(BinaryOp::Multiply, a, b)),
            Binary::Divide => Value::Expr(own(BinaryOp::Divide, a, b)),
            Binary::Whole => truncated(own(BinaryOp::Divide, a, b), at),
            Binary::Remainder => {
                let (a, b) = (a.expr(at), b.expr(at));
                let quotient = binary(BinaryOp::Divide, a.clone(), b.clone(), at);
                let whole = truncated(quotient, at).expr(at);
                let taken = binary(BinaryOp::Multiply, whole, b, at);
                Value::Expr(binary(BinaryOp::Subtract, a, taken, at))
            }
            Binary::Power => power(a, b, behaves, at),
            Binary::Less => Value::Truth(own(BinaryOp::Less, a, b)),
            Binary::LessEqual => Value::Truth(own(BinaryOp::LessEqual, a, b)),
            Binary::Greater => Value::Truth(own(BinaryOp::Greater, a, b)),
            Binary::GreaterEqual => Value::Truth(own(BinaryOp::GreaterEqual, a, b)),
            Binary::Equal => Value::Truth(own(BinaryOp::Equal, a, b)),
            Binary::NotEqual => Value::Truth(own(BinaryOp::NotEqual, a, b)),
            Binary::And => Value::Truth(binary(BinaryOp::And, a.truth(at), b.truth(at), at)),
            Binary::Or => Value::Truth(binary(BinaryOp::Or, a.truth(at), b.truth(at), at)),
            Binary::Either => {
                let (a, b) = (a.truth(at), b.truth(at));
                let not = unary(UnaryOp::Not, b.clone(), at);
                Value::Truth(select(a, not, b, at))
            }
        })
    }

    fn call(&mut self, name: &str, arguments: &[Tree], at: &Origin) -> Parsed<Value> {
        if let Some(function) = self.names.function(name) {
            return self.own_function(name, &function, arguments, at);
        }
        if RANDOM.contains(&name) {
            let text = format!("the random function `{name}` is not supported");
            return Err(Diagnostic::error("unsupported", text)
                .at(at, "used here")
                .help("the same netlist always gives the same result; sweep a parameter instead"));
        }
        match name {
            "if" | "ternary_fcn" => {
                counted(name, arguments, 3..=3, at)?;
                let condition = self.value(&arguments[0])?;
                return self.choose(condition, &arguments[1], &arguments[2], at);
            }
            "table" | "tbl" | "pwl" => {
                counted(name, arguments, 5..=usize::MAX, at)?;
                return self.table(arguments, name == "pwl", at);
            }
            _ => {}
        }
        let mut values = Vec::with_capacity(arguments.len());
        for argument in arguments {
            values.push(self.value(argument)?);
        }
        if let Some((_, op)) = SIMPLE.iter().find(|(own, _)| *own == name) {
            counted(name, arguments, 1..=1, at)?;
            return simple(*op, values.swap_remove(0), at);
        }
        let count = arguments.len();
        match name {
            "limit" if count == 2 => {
                let text =
                    "`limit` with two arguments is a random function, which is not supported";
                Err(Diagnostic::error("unsupported", text).at(at, "used here"))
            }
            "min" | "max" => {
                counted(name, arguments, 1..=100, at)?;
                let op = if name == "min" { BinaryOp::Minimum } else { BinaryOp::Maximum };
                let all = values.into_iter().reduce(|a, b| extreme(op, a, b, at));
                Ok(all.unwrap_or(Value::Number(0.0)))
            }
            "limit" => {
                counted(name, arguments, 3..=3, at)?;
                let (b, a, x) = (values.pop(), values.pop(), values.pop());
                let none = Value::Number(0.0);
                let or = |own: Option<Value>| own.unwrap_or_else(|| none.clone());
                let (x, a, b) = (or(x), or(a), or(b));
                let low = extreme(BinaryOp::Minimum, a.clone(), b.clone(), at);
                let high = extreme(BinaryOp::Maximum, a, b, at);
                let capped = extreme(BinaryOp::Minimum, x, high, at);
                Ok(extreme(BinaryOp::Maximum, capped, low, at))
            }
            "pow" | "pwr" | "atan2" | "hypot" => {
                counted(name, arguments, 2..=2, at)?;
                let (b, a) = (values.swap_remove(1), values.swap_remove(0));
                self.of_two(name, a, b, at)
            }
            "sgn" | "int" | "nint" | "round" | "u" | "stp" | "uramp" | "u2" | "ddt" => {
                counted(name, arguments, 1..=1, at)?;
                self.of_one(name, values.swap_remove(0), at)
            }
            _ => {
                let text = format!("there is no function `{name}`");
                Err(Diagnostic::error("unknown-function", text).at(at, "called here"))
            }
        }
    }

    /// A function of two values that is not an operation of the model.
    fn of_two(&mut self, name: &str, a: Value, b: Value, at: &Origin) -> Parsed<Value> {
        let behaves = self.names.behaves();
        match name {
            "pow" => match (&a, &b) {
                (Value::Number(a), Value::Number(b)) if !behaves => checked(a.powf(*b), at),
                (Value::Number(_), Value::Number(_)) => self.binary(Binary::Power, a, b, at),
                _ => Ok(power(a, b, true, at)),
            },
            "pwr" => {
                let size = magnitude(a.clone(), b, at)?;
                if !behaves {
                    return Ok(size);
                }
                let sign = simple(UnaryOp::Sign, a, at)?;
                self.binary(Binary::Multiply, sign, size, at)
            }
            "atan2" => Ok(match (a, b) {
                (Value::Number(y), Value::Number(x)) => Value::Number(y.atan2(x)),
                (y, x) => Value::Expr(binary(BinaryOp::Atan2, y.expr(at), x.expr(at), at)),
            }),
            _ => {
                let a = self.binary(Binary::Multiply, a.clone(), a, at)?;
                let b = self.binary(Binary::Multiply, b.clone(), b, at)?;
                let sum = self.binary(Binary::Add, a, b, at)?;
                simple(UnaryOp::Sqrt, sum, at)
            }
        }
    }

    /// The same for one value.
    fn of_one(&mut self, name: &str, x: Value, at: &Origin) -> Parsed<Value> {
        match (name, x) {
            ("sgn", x) => simple(UnaryOp::Sign, x, at),
            ("ddt", x) => self.names.derivative(x, at),
            ("int", Value::Number(x)) => Ok(Value::Number(x.trunc())),
            ("int", x) => Ok(truncated(x.expr(at), at)),
            ("nint" | "round", Value::Number(x)) => Ok(Value::Number(x.round_ties_even())),
            ("nint" | "round", x) => Ok(nearest(x.expr(at), at)),
            ("u" | "stp", Value::Number(x)) => Ok(Value::Number(f64::from(x > 0.0))),
            ("u" | "stp", x) => {
                Ok(Value::Truth(binary(BinaryOp::Greater, x.expr(at), number(0.0, at), at)))
            }
            (_, x) => {
                let x = extreme(BinaryOp::Maximum, x, Value::Number(0.0), at);
                let whole = Value::Number(1.0);
                Ok(if name == "u2" { extreme(BinaryOp::Minimum, x, whole, at) } else { x })
            }
        }
    }

    fn own_function(
        &mut self,
        name: &str,
        function: &Function,
        arguments: &[Tree],
        at: &Origin,
    ) -> Parsed<Value> {
        let (own, given) = (&function.arguments, arguments.len());
        if own.len() != given {
            let text = format!("`{name}` needs {} arguments, not {given}", own.len());
            return Err(Diagnostic::error("argument-count", text)
                .at(at, "called here")
                .at(function.body.origin(), "defined here"));
        }
        let mut values = Vec::with_capacity(given);
        for (name, argument) in own.iter().zip(arguments) {
            values.push((name.clone(), self.value(argument)?));
        }
        let outer = std::mem::replace(&mut self.arguments, values);
        let result = self.value(&function.body);
        self.arguments = outer;
        result
    }

    /// `table(x, x1, y1, x2, y2, ...)`.
    fn table(&mut self, arguments: &[Tree], open: bool, at: &Origin) -> Parsed<Value> {
        if arguments.len().is_multiple_of(2) {
            let error = Diagnostic::error("argument-count", "a point of this table has no value");
            return Err(error.at(at, "called here"));
        }
        let x = self.value(&arguments[0])?;
        let mut points = Vec::with_capacity(arguments.len() - 1);
        for argument in &arguments[1..] {
            points.push(self.names.fixed(argument)?);
        }
        if let Some(k) = (2..points.len()).step_by(2).find(|k| points[*k] <= points[k - 2]) {
            return Err(Diagnostic::error("invalid-table", "the points of a table must rise")
                .at(arguments[k + 1].origin(), format!("is {}", points[k]))
                .at(arguments[k - 1].origin(), format!("is {}", points[k - 2])));
        }
        self.names.curve(x, &points, open, at)
    }
}

/// Checks the number of arguments of a known function.
fn counted(
    name: &str,
    arguments: &[Tree],
    wanted: RangeInclusive<usize>,
    at: &Origin,
) -> Parsed<()> {
    if wanted.contains(&arguments.len()) {
        return Ok(());
    }
    let least = wanted.start();
    let more = if least == wanted.end() { "" } else { " or more" };
    let text = format!("`{name}` needs {least}{more} arguments, not {}", arguments.len());
    Err(Diagnostic::error("argument-count", text).at(at, "called here"))
}

fn checked(value: f64, at: &Origin) -> Parsed<Value> {
    if value.is_finite() {
        return Ok(Value::Number(value));
    }
    Err(Diagnostic::error("invalid-value", "this has no finite value").at(at, "computed here"))
}

fn numeric(op: Binary, a: f64, b: f64, behaves: bool) -> f64 {
    let (left, right) = (a != 0.0, b != 0.0);
    match op {
        Binary::Add => a + b,
        Binary::Subtract => a - b,
        Binary::Multiply => a * b,
        Binary::Divide => a / b,
        Binary::Whole => (a / b).trunc(),
        Binary::Remainder => a % b,
        Binary::Power if behaves && a < 0.0 && b.fract() != 0.0 => 0.0,
        Binary::Power if behaves => a.powf(b),
        Binary::Power => a.abs().powf(b),
        Binary::Less => f64::from(a < b),
        Binary::LessEqual => f64::from(a <= b),
        Binary::Greater => f64::from(a > b),
        Binary::GreaterEqual => f64::from(a >= b),
        Binary::Equal => f64::from(a == b),
        Binary::NotEqual => f64::from(a != b),
        Binary::And => f64::from(left && right),
        Binary::Or => f64::from(left || right),
        Binary::Either => f64::from(left != right),
    }
}

fn simple(op: UnaryOp, a: Value, at: &Origin) -> Parsed<Value> {
    match a {
        Value::Number(a) => checked(apply(op, a), at),
        a => Ok(Value::Expr(unary(op, a.expr(at), at))),
    }
}

fn extreme(op: BinaryOp, a: Value, b: Value, at: &Origin) -> Value {
    match (a, b) {
        (Value::Number(a), Value::Number(b)) => {
            Value::Number(if op == BinaryOp::Minimum { a.min(b) } else { a.max(b) })
        }
        (a, b) => Value::Expr(binary(op, a.expr(at), b.expr(at), at)),
    }
}

/// The whole number next to a value on the side of zero.
fn truncated(a: Expr, at: &Origin) -> Value {
    let down = unary(UnaryOp::Floor, a.clone(), at);
    let up = unary(UnaryOp::Ceil, a.clone(), at);
    let positive = binary(BinaryOp::GreaterEqual, a, number(0.0, at), at);
    Value::Expr(select(positive, down, up, at))
}

/// The nearest whole number. Halves go to the even one of both neighbours.
fn nearest(a: Expr, at: &Origin) -> Value {
    let shifted = binary(BinaryOp::Add, a, number(0.5, at), at);
    let up = unary(UnaryOp::Floor, shifted.clone(), at);
    let half = binary(BinaryOp::Divide, up.clone(), number(2.0, at), at);
    let even = unary(UnaryOp::Floor, half.clone(), at);
    let odd = binary(BinaryOp::Greater, half, even, at);
    let tie = binary(BinaryOp::GreaterEqual, up.clone(), shifted, at);
    let down = binary(BinaryOp::Subtract, up.clone(), number(1.0, at), at);
    Value::Expr(select(binary(BinaryOp::And, tie, odd, at), down, up, at))
}

/// The size of a number to a power.
fn magnitude(a: Value, b: Value, at: &Origin) -> Parsed<Value> {
    if let (Value::Number(a), Value::Number(b)) = (&a, &b) {
        return checked(a.abs().powf(*b), at);
    }
    let size = unary(UnaryOp::Abs, a.expr(at), at);
    Ok(Value::Expr(binary(BinaryOp::Power, size, b.expr(at), at)))
}

fn power(a: Value, b: Value, behaves: bool, at: &Origin) -> Value {
    if !behaves {
        let size = unary(UnaryOp::Abs, a.expr(at), at);
        return Value::Expr(binary(BinaryOp::Power, size, b.expr(at), at));
    }
    let fractional = match &b {
        Value::Number(b) => Some(b.fract() != 0.0),
        _ => None,
    };
    let (base, exponent) = (a.expr(at), b.expr(at));
    let plain = binary(BinaryOp::Power, base.clone(), exponent.clone(), at);
    if fractional == Some(false) {
        return Value::Expr(plain);
    }
    // A negative number has only whole powers; others count as zero.
    let zero = number(0.0, at);
    let below = if fractional == Some(true) {
        zero.clone()
    } else {
        let whole = unary(UnaryOp::Floor, exponent.clone(), at);
        let is_whole = binary(BinaryOp::GreaterEqual, whole, exponent, at);
        select(is_whole, plain.clone(), zero.clone(), at)
    };
    let positive = binary(BinaryOp::GreaterEqual, base, zero, at);
    Value::Expr(select(positive, plain, below, at))
}

/// A number that is known to be small, whole and positive.
#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
pub(crate) fn whole(value: f64) -> usize {
    value as usize
}
