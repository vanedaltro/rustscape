//! Functions and operators on values that are not known before a run.
//!
//! Each works on whole arrays and gives one expression for each element. Sizes
//! follow the constant evaluator: wherever elements only move, the evaluator
//! moves their positions, so both agree by construction.

use std::collections::BTreeSet;
use std::rc::Rc;

use rustscape_ir::{BinaryOp, Expr, ExprKind, Origin, UnaryOp};
use rustscape_units::{Dimension, Ratio, Temperature, Unit};

use super::reduction;
use super::term::{Run, Term, Varies, number, quantity, truth};
use crate::value::{Array, Evaluator, Lowering, Measure, Problem, Value, measure};

/// An argument or operand.
pub(super) struct Operand {
    pub term: Term,
    pub origin: Origin,
}

pub(super) type Lowered = Result<Run, Problem>;

/// One call.
pub(super) struct Call<'c> {
    pub evaluator: &'c mut Evaluator<'static>,
    pub name: &'c str,
    pub operands: &'c [Operand],
    /// Where the call is.
    pub origin: &'c Origin,
    /// Parameters whose current values the result depends on for good.
    pub consulted: BTreeSet<usize>,
}

/// Numbers with a unit.
pub(super) type Numbers = (Array<Expr>, Unit);

impl Call<'_> {
    pub fn node(&self, kind: ExprKind) -> Expr {
        Expr::new(kind, self.origin.clone())
    }

    pub fn unary(&self, op: UnaryOp, a: &Expr) -> Expr {
        self.node(ExprKind::Unary(op, a.clone()))
    }

    pub fn binary(&self, op: BinaryOp, a: &Expr, b: &Expr) -> Expr {
        self.node(ExprKind::Binary(op, a.clone(), b.clone()))
    }

    /// The expressions of an operand.
    pub fn run(&mut self, index: usize) -> Result<Rc<Run>, Problem> {
        let operand = &self.operands[index];
        if let Some(run) = &operand.term.run {
            return Ok(Rc::clone(run));
        }
        self.consulted.extend(operand.term.needs.iter());
        let constants =
            operand.term.known.as_ref().and_then(|value| Run::constants(value, &operand.origin));
        constants.map(Rc::new).ok_or_else(|| {
            Problem::new("expected a number")
                .code("type-mismatch")
                .on(index, format!("is {}", operand.term.describe()))
        })
    }

    pub fn numbers(&mut self, index: usize) -> Result<Numbers, Problem> {
        let run = self.run(index)?;
        Ok(Run::clone(&run).into_numbers(self.origin))
    }

    /// Numbers without a unit.
    pub fn pure(&mut self, index: usize) -> Result<Array<Expr>, Problem> {
        let (items, unit) = self.numbers(index)?;
        if unit.dimension().is_none() {
            return Ok(items);
        }
        Err(Problem::new(format!(
            "argument {} of `{}` must be dimensionless",
            index + 1,
            self.name
        ))
        .code("unit-mismatch")
        .on(index, format!("has unit {unit}"))
        .help("divide it by a quantity with the same unit, or use `value`"))
    }

    /// Truth values. A number counts as true unless it is zero.
    pub fn truths(&mut self, index: usize) -> Result<Array<Expr>, Problem> {
        let run = self.run(index)?;
        let Some(unit) = &run.unit else { return Ok(run.items.clone()) };
        if self.operands[index].term.varies == Varies::Always {
            // The moments at which it leaves zero can be found only with
            // comparisons that change there.
            let zero = quantity(0.0, unit, self.origin);
            return Ok(run.items.map(|item| {
                let above = self.binary(BinaryOp::Greater, item, &zero);
                self.binary(BinaryOp::Or, &above, &self.binary(BinaryOp::Less, item, &zero))
            }));
        }
        Ok(self.not_zero(&run.items, unit))
    }

    fn not_zero(&self, items: &Array<Expr>, unit: &Unit) -> Array<Expr> {
        let zero = quantity(0.0, unit, self.origin);
        items.map(|item| self.binary(BinaryOp::NotEqual, item, &zero))
    }

    /// The value of an operand that must be known before a run.
    pub fn value(&mut self, index: usize) -> Result<Value, Problem> {
        let term = &self.operands[index].term;
        self.consulted.extend(term.needs.iter());
        term.known.clone().ok_or_else(|| {
            Problem::new(format!(
                "argument {} of `{}` must be known before the run",
                index + 1,
                self.name
            ))
            .code("not-fixed")
            .on(index, "depends on something that varies")
        })
    }

    pub fn commensurate(
        &mut self,
        action: &str,
        operands: (usize, usize),
        left: &Unit,
        right: &Unit,
    ) -> Result<(), Problem> {
        let point = |unit: &Unit| Measure::new(unit.clone(), Temperature::Absolute);
        self.evaluator.commensurate(action, operands, &point(left), &point(right))
    }

    pub fn zip(
        &self,
        op: BinaryOp,
        a: &Array<Expr>,
        b: &Array<Expr>,
    ) -> Result<Array<Expr>, Problem> {
        self.evaluator.zip(a, b, |a, b| self.binary(op, a, b))
    }

    /// Computes the function.
    pub fn lower(&mut self, lowering: Lowering) -> Lowered {
        match lowering {
            Lowering::Identity => {
                let (items, unit) = self.numbers(0)?;
                Ok(Run { items, unit: Some(unit) })
            }
            Lowering::Unary(op) => self.elementwise(op),
            Lowering::Binary(op) => self.pairwise(op, (0, 1)),
            Lowering::Rearrange => self.rearrange(),
            Lowering::Fold(op) => reduction::fold(self, op),
            Lowering::MatrixProduct => self.matrix_product(),
            Lowering::Formula(_) => self.formula(),
            Lowering::Size | Lowering::Constant | Lowering::Missing => {
                Err(Problem::new(format!("`{}` needs values known before the run", self.name))
                    .code("not-fixed"))
            }
        }
    }

    fn elementwise(&mut self, op: UnaryOp) -> Lowered {
        if op == UnaryOp::Not {
            let items = self.truths(0)?;
            return Ok(Run { items: items.map(|item| self.unary(op, item)), unit: None });
        }
        let (items, unit) = match op {
            UnaryOp::Negate | UnaryOp::Abs => self.numbers(0)?,
            UnaryOp::Sign => (self.numbers(0)?.0, Unit::one()),
            UnaryOp::Sqrt => {
                let (items, unit) = self.numbers(0)?;
                let half = Ratio::new(1, 2).and_then(|half| unit.dimension().power(half));
                (items, Unit::si(half.ok_or_else(too_large)?))
            }
            _ => (self.pure(0)?, Unit::one()),
        };
        Ok(Run { items: items.map(|item| self.unary(op, item)), unit: Some(unit) })
    }

    /// An operation on pairs of elements.
    pub fn pairwise(&mut self, op: BinaryOp, sides: (usize, usize)) -> Lowered {
        use BinaryOp as Op;
        if matches!(op, Op::And | Op::Or) {
            let (a, b) = (self.truths(sides.0)?, self.truths(sides.1)?);
            return Ok(Run { items: self.zip(op, &a, &b)?, unit: None });
        }
        let ((a, left), (b, right)) = (self.numbers(sides.0)?, self.numbers(sides.1)?);
        let (action, unit) = match op {
            Op::Multiply => {
                let unit = combined(&left, &right, Ratio::ONE)?;
                return Ok(Run { items: self.zip(op, &a, &b)?, unit: Some(unit) });
            }
            Op::Divide => {
                let unit = combined(&left, &right, Ratio::MINUS_ONE)?;
                return Ok(Run { items: self.zip(op, &a, &b)?, unit: Some(unit) });
            }
            Op::Power => return self.power(&a, &left, sides),
            Op::Add => ("add", Some(left.clone())),
            Op::Subtract => ("subtract", Some(left.clone())),
            Op::Minimum | Op::Maximum | Op::Modulo => ("combine", Some(left.clone())),
            Op::Atan2 => ("combine", Some(Unit::one())),
            _ => ("compare", None),
        };
        self.commensurate(action, sides, &left, &right)?;
        if matches!(op, Op::Equal | Op::NotEqual) {
            self.reject_equality(sides)?;
        }
        Ok(Run { items: self.zip(op, &a, &b)?, unit })
    }

    /// Two values that change all the time are equal only at single moments.
    fn reject_equality(&self, sides: (usize, usize)) -> Result<(), Problem> {
        let problem = Problem::new("continuous values cannot be compared for equality")
            .code("continuous-equality")
            .help("use `<=` or `>=`, or compare the distance with a tolerance");
        let changing = |side: usize| self.operands[side].term.varies == Varies::Always;
        match (changing(sides.0), changing(sides.1)) {
            (false, false) => Ok(()),
            (true, _) => Err(problem.on(sides.0, "can change at any time")),
            (_, true) => Err(problem.on(sides.1, "can change at any time")),
        }
    }

    fn power(&mut self, base: &Array<Expr>, unit: &Unit, sides: (usize, usize)) -> Lowered {
        if unit.dimension().is_none() {
            let exponent = self.pure(sides.1)?;
            let items = self.zip(BinaryOp::Power, base, &exponent)?;
            return Ok(Run { items, unit: Some(Unit::one()) });
        }
        // The unit of the result depends on the exponent.
        let exponent = self.value(sides.1).map_err(|_| {
            Problem::new("a quantity with a unit can be raised only to a fixed power")
                .code("invalid-exponent")
                .on(sides.0, format!("has unit {unit}"))
                .on(sides.1, "depends on something that varies")
        })?;
        // The evaluator checks the exponents and finds the unit.
        let ones = Value::quantity(Array::scalar(1.0), Unit::si(unit.dimension()));
        let like =
            self.evaluator.binary(crate::value::BinaryOperator::ElementPower, &ones, &exponent)?;
        let unit = like.as_quantity().map_or_else(Unit::one, |q| q.measure.unit().clone());
        let exponent = exponent.to_quantity().map(|q| q.to_si()).ok_or_else(too_large)?;
        let items = self.evaluator.zip(base, &exponent, |a, b| {
            self.binary(BinaryOp::Power, a, &number(*b, self.origin))
        })?;
        Ok(Run { items, unit: Some(unit) })
    }

    fn matrix_product(&mut self) -> Lowered {
        if self.operands.iter().any(|operand| operand.term.dims() == [1, 1]) {
            return self.pairwise(BinaryOp::Multiply, (0, 1));
        }
        let ((a, left), (b, right)) = (self.numbers(0)?, self.numbers(1)?);
        let unit = combined(&left, &right, Ratio::ONE)?;
        let items = self.product(&a, &b)?;
        Ok(Run { items, unit: Some(unit) })
    }

    fn product(&mut self, a: &Array<Expr>, b: &Array<Expr>) -> Result<Array<Expr>, Problem> {
        // Zeros of the same sizes find every mistake in them.
        let zeros = |array: &Array<Expr>| Value::number(array.map(|_| 0.0));
        let like = self.evaluator.call("mtimes", &[zeros(a), zeros(b)])?;
        let (rows, inner, columns) = (a.size(0), a.size(1), b.size(1));
        self.evaluator.work(&[rows, inner, columns])?;
        let mut items = Vec::with_capacity(like.len());
        for (column, row) in (0..columns).flat_map(|c| (0..rows).map(move |r| (c, r))) {
            let term = |k: usize| {
                let (left, right) = (&a.items()[row + k * rows], &b.items()[k + column * inner]);
                self.binary(BinaryOp::Multiply, left, right)
            };
            let terms: Vec<Expr> = (0..inner).map(term).collect();
            items
                .push(self.join(BinaryOp::Add, &terms).unwrap_or_else(|| number(0.0, self.origin)));
        }
        Ok(Array::build(vec![rows, columns], items))
    }

    /// Joins expressions pairwise, so that the result is not deeply nested.
    pub fn join(&self, op: BinaryOp, terms: &[Expr]) -> Option<Expr> {
        match terms {
            [] => None,
            [one] => Some(one.clone()),
            _ => {
                let (left, right) = terms.split_at(terms.len() / 2);
                Some(self.binary(op, &self.join(op, left)?, &self.join(op, right)?))
            }
        }
    }

    /// Moves elements by letting the evaluator move their positions.
    fn rearrange(&mut self) -> Lowered {
        // Which arguments hold elements; the others give sizes.
        let first = usize::from(self.name == "cat");
        let last = if matches!(self.name, "reshape" | "repmat") { 1 } else { self.operands.len() };
        let mut positions = Vec::new();
        let mut elements: Vec<Rc<Run>> = Vec::new();
        let mut count = 0;
        for index in 0..self.operands.len() {
            if index < first || index >= last {
                positions.push(self.value(index)?);
                continue;
            }
            let run = self.run(index)?;
            let numbers = (count..count + run.items.len()).map(crate::value::from_size).collect();
            positions.push(Value::number(Array::build(run.items.dims().to_vec(), numbers)));
            count += run.items.len();
            elements.push(run);
        }
        let logical = elements.iter().all(|run| run.unit.is_none());
        let mut unit: Option<Unit> = None;
        let mut items = Vec::with_capacity(count);
        let mut leading = 0;
        for (index, run) in elements.iter().enumerate() {
            if logical {
                items.extend(run.items.items().iter().cloned());
                continue;
            }
            let (numbers, found) = Run::clone(run).into_numbers(self.origin);
            if !numbers.is_empty() {
                match &unit {
                    None => (unit, leading) = (Some(found), first + index),
                    Some(unit) => {
                        let unit = unit.clone();
                        let sides = (leading, first + index);
                        self.commensurate("put in one array", sides, &unit, &found)?;
                    }
                }
            }
            items.extend(numbers.into_items());
        }
        let moved = self.evaluator.call(self.name, &positions)?;
        let order = moved.to_quantity().map_or_else(|| Array::row(Vec::new()), |q| q.values);
        let index = |position: &f64| crate::value::to_size(*position).unwrap_or(0);
        let unit = if logical { None } else { Some(unit.unwrap_or_else(Unit::one)) };
        Ok(Run { items: order.map(|position| items[index(position)].clone()), unit })
    }

    fn formula(&mut self) -> Lowered {
        match self.name {
            "ldivide" => self.pairwise(BinaryOp::Divide, (1, 0)),
            "mldivide" if self.operands[0].term.dims() == [1, 1] => {
                self.pairwise(BinaryOp::Divide, (1, 0))
            }
            "mldivide" => Err(system(0)),
            "mpower" => self.matrix_power(),
            "round" => self.rounded(Some(0.5)),
            "fix" => self.rounded(None),
            "int32" => self.whole(f64::from(i32::MIN), f64::from(i32::MAX)),
            "uint32" => self.whole(0.0, f64::from(u32::MAX)),
            "isequal" => self.is_equal(),
            "isfinite" => self.compared_with_infinity(BinaryOp::Less),
            "isinf" => self.compared_with_infinity(BinaryOp::Equal),
            "isnan" => {
                let (items, _) = self.numbers(0)?;
                let items = items.map(|item| self.binary(BinaryOp::NotEqual, item, item));
                Ok(Run { items, unit: None })
            }
            "logical" => {
                let run = self.run(0)?;
                let items = match &run.unit {
                    None => run.items.clone(),
                    Some(unit) => self.not_zero(&run.items, unit),
                };
                Ok(Run { items, unit: None })
            }
            "value" => self.in_unit(),
            "cumsum" | "movsum" | "diff" => reduction::linear(self),
            "dot" => reduction::dot(self),
            _ => reduction::cross(self),
        }
    }

    /// `x / y` if `y` is a matrix asks for the solution of a system.
    pub fn check_divisor(&self) -> Result<(), Problem> {
        if self.name == "mrdivide" && self.operands[1].term.dims() != [1, 1] {
            return Err(system(1));
        }
        Ok(())
    }

    fn matrix_power(&mut self) -> Lowered {
        if self.operands.iter().all(|operand| operand.term.dims() == [1, 1]) {
            return self.pairwise(BinaryOp::Power, (0, 1));
        }
        let (base, unit) = self.numbers(0)?;
        let exponent = self.value(1)?;
        // The evaluator checks sizes and exponent and finds the unit.
        let like = |evaluator: &mut Evaluator<'_>| {
            let size = base.size(0);
            let one = |i: usize| if i.is_multiple_of(size + 1) { 1.0 } else { 0.0 };
            let items = (0..base.len()).map(one).collect();
            let identity = Array::build(base.dims().to_vec(), items);
            let identity = Value::quantity(identity, Unit::si(unit.dimension()));
            evaluator.call("mpower", &[identity, exponent.clone()])
        };
        let like = like(self.evaluator)?;
        let unit = like.as_quantity().map_or_else(Unit::one, |q| q.measure.unit().clone());
        let count = exponent.to_quantity().and_then(|q| q.to_si().single().copied());
        let count = count.and_then(crate::value::to_integer).unwrap_or(0);
        let Ok(mut remaining) = u32::try_from(count) else {
            return Err(Problem::new(
                "a matrix that is not known before the run has no inverse here",
            )
            .on(1, "is negative")
            .help("write the system as equations instead"));
        };
        let mut square = base.clone();
        let mut result: Option<Array<Expr>> = None;
        while remaining > 0 {
            if remaining & 1 == 1 {
                result = Some(match result {
                    Some(result) => self.product(&result, &square)?,
                    None => square.clone(),
                });
            }
            remaining >>= 1;
            if remaining > 0 {
                square = self.product(&square, &square)?;
            }
        }
        let items = result.unwrap_or_else(|| {
            let one = like.to_quantity().map(|q| q.to_si());
            one.map_or(base, |one| one.map(|value| number(*value, self.origin)))
        });
        Ok(Run { items, unit: Some(unit) })
    }

    /// `sign(x) .* floor(abs(x) + shift)`
    fn rounded(&mut self, shift: Option<f64>) -> Lowered {
        let items = self.pure(0)?;
        let items = items.map(|x| {
            let mut size = self.unary(UnaryOp::Abs, x);
            if let Some(shift) = shift {
                size = self.binary(BinaryOp::Add, &size, &number(shift, self.origin));
            }
            let size = self.unary(UnaryOp::Floor, &size);
            self.binary(BinaryOp::Multiply, &self.unary(UnaryOp::Sign, x), &size)
        });
        Ok(Run { items, unit: Some(Unit::one()) })
    }

    fn whole(&mut self, least: f64, most: f64) -> Lowered {
        let Run { items, unit } = self.rounded(Some(0.5))?;
        let items = items.map(|x| {
            let above = self.binary(BinaryOp::Maximum, x, &number(least, self.origin));
            self.binary(BinaryOp::Minimum, &above, &number(most, self.origin))
        });
        Ok(Run { items, unit })
    }

    fn compared_with_infinity(&mut self, op: BinaryOp) -> Lowered {
        let (items, unit) = self.numbers(0)?;
        let limit = quantity(f64::INFINITY, &Unit::si(unit.dimension()), self.origin);
        let items = items.map(|x| self.binary(op, &self.unary(UnaryOp::Abs, x), &limit));
        Ok(Run { items, unit: None })
    }

    fn is_equal(&mut self) -> Lowered {
        let (first, unit) = self.numbers(0)?;
        let mut conditions = Vec::new();
        for index in 1..self.operands.len() {
            let (other, other_unit) = self.numbers(index)?;
            if other.dims() != first.dims() || !unit.is_commensurate(&other_unit) {
                conditions.push(truth(false, self.origin));
                continue;
            }
            let pairs = first.items().iter().zip(other.items());
            conditions.extend(pairs.map(|(a, b)| self.binary(BinaryOp::Equal, a, b)));
        }
        let all = self.join(BinaryOp::And, &conditions);
        let all = all.unwrap_or_else(|| truth(true, self.origin));
        Ok(Run { items: Array::scalar(all), unit: None })
    }

    /// `value(a, 'unit')`: the number in a unit.
    fn in_unit(&mut self) -> Lowered {
        let (items, found) = self.numbers(0)?;
        // The evaluator checks the unit and the option.
        let mut arguments = vec![Value::quantity(Array::scalar(1.0), Unit::si(found.dimension()))];
        for index in 1..self.operands.len() {
            arguments.push(self.value(index)?);
        }
        self.evaluator.call("value", &arguments)?;
        let text = arguments[1].as_text().unwrap_or_default();
        let unit = super::units().parse(&text).map_err(|error| {
            Problem::new(error.to_string()).code("invalid-unit").on(1, "is not a valid unit")
        })?;
        let linear = arguments.get(2).and_then(Value::as_text).is_some_and(|kind| kind == "linear");
        let base = Unit::si(unit.dimension());
        let (one, zero) = (
            quantity(unit.scale(), &base, self.origin),
            quantity(unit.offset(), &base, self.origin),
        );
        let items = items.map(|x| {
            let shifted = if linear || unit.offset() == 0.0 {
                x.clone()
            } else {
                self.binary(BinaryOp::Subtract, x, &zero)
            };
            self.binary(BinaryOp::Divide, &shifted, &one)
        });
        Ok(Run { items, unit: Some(Unit::one()) })
    }
}

pub(super) fn too_large() -> Problem {
    measure::too_large()
}

fn system(operand: usize) -> Problem {
    Problem::new("a system with a matrix that is not known before the run cannot be solved here")
        .code("not-fixed")
        .on(operand, "is a matrix")
        .help("write it as an equation such as `A*x == b`, or put a dot before the operator")
}

/// The unit of a product, or of a quotient if `sign` is minus one.
pub(super) fn combined(left: &Unit, right: &Unit, sign: Ratio) -> Result<Unit, Problem> {
    let plain = |unit: &Unit| *unit == Unit::one();
    if plain(right) && left.dimension() == Dimension::NONE {
        return Ok(left.clone());
    }
    let right = right.dimension().power(sign);
    let dimension = right.and_then(|right| left.dimension().multiply(&right));
    dimension.map(Unit::si).ok_or_else(too_large)
}
