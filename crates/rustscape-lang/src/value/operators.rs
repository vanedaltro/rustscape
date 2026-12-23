//! Operators.

use std::cmp::Ordering;

use super::array::{Array, Sizes};
use super::data::Value;
use super::evaluator::Evaluator;
use super::linear;
use super::measure::{Measure, Quantity, power, product, quotient, rescale};
use super::number::to_integer;
use super::problem::Problem;

/// An operator with one operand.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[allow(missing_docs)]
pub enum UnaryOperator {
    Plus,
    Minus,
    /// `~a`
    Not,
    /// `a'` or `a.'`; values are real, so they mean the same.
    Transpose,
}

/// An operator with two operands.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[allow(missing_docs)]
pub enum BinaryOperator {
    Add,
    Subtract,
    /// `a * b`, a matrix product if both are arrays.
    Multiply,
    /// `a / b`, solves `x * b = a` if `b` is an array.
    Divide,
    /// `a \ b`, solves `a * x = b` if `a` is an array.
    LeftDivide,
    /// `a ^ b`, a matrix power if `a` is an array.
    Power,
    /// `a .* b`
    ElementMultiply,
    /// `a ./ b`
    ElementDivide,
    /// `a .\ b`
    ElementLeftDivide,
    /// `a .^ b`
    ElementPower,
    Less,
    LessEqual,
    Greater,
    GreaterEqual,
    Equal,
    NotEqual,
    /// `a & b`
    And,
    /// `a | b`
    Or,
    /// `a && b`; see [`Evaluator::short_circuit`].
    ShortAnd,
    /// `a || b`; see [`Evaluator::short_circuit`].
    ShortOr,
}

impl BinaryOperator {
    /// How it is written.
    #[must_use]
    pub fn symbol(self) -> &'static str {
        match self {
            Self::Add => "+",
            Self::Subtract => "-",
            Self::Multiply => "*",
            Self::Divide => "/",
            Self::LeftDivide => "\\",
            Self::Power => "^",
            Self::ElementMultiply => ".*",
            Self::ElementDivide => "./",
            Self::ElementLeftDivide => ".\\",
            Self::ElementPower => ".^",
            Self::Less => "<",
            Self::LessEqual => "<=",
            Self::Greater => ">",
            Self::GreaterEqual => ">=",
            Self::Equal => "==",
            Self::NotEqual => "~=",
            Self::And => "&",
            Self::Or => "|",
            Self::ShortAnd => "&&",
            Self::ShortOr => "||",
        }
    }

    /// Whether a comparison with this outcome is true. Nothing is less than,
    /// equal to or greater than NaN.
    fn accepts(self, order: Option<Ordering>) -> bool {
        match self {
            Self::Less => order == Some(Ordering::Less),
            Self::LessEqual => matches!(order, Some(Ordering::Less | Ordering::Equal)),
            Self::Greater => order == Some(Ordering::Greater),
            Self::GreaterEqual => matches!(order, Some(Ordering::Greater | Ordering::Equal)),
            Self::NotEqual => order != Some(Ordering::Equal),
            _ => order == Some(Ordering::Equal),
        }
    }
}

type Computed = Result<Value, Problem>;

fn real(values: Array<f64>, measure: Measure) -> Value {
    Value::Real(Quantity { values, measure })
}

/// The numbers of an operand.
pub(crate) fn numeric(value: &Value, operand: usize) -> Result<Quantity, Problem> {
    value.to_quantity().ok_or_else(|| {
        Problem::new("expected a number")
            .code("type-mismatch")
            .on(operand, format!("is {}", value.describe()))
    })
}

/// Truth values: numbers are true unless zero.
pub(crate) fn truth(value: &Value, operand: usize) -> Result<Array<bool>, Problem> {
    if let Value::Logical(array) = value {
        return Ok(array.clone());
    }
    let quantity = numeric(value, operand)?;
    if quantity.measure.is_point() {
        return Err(Problem::new("a temperature is neither true nor false")
            .on(operand, format!("is {}", value.describe()))
            .help("compare it with another temperature"));
    }
    if quantity.values.items().iter().any(|value| value.is_nan()) {
        return Err(Problem::new("NaN is neither true nor false").on(operand, "contains NaN"));
    }
    Ok(quantity.values.map(|value| *value != 0.0))
}

impl Evaluator<'_> {
    /// Applies an operator to one operand.
    ///
    /// # Errors
    ///
    /// Fails if the operand has the wrong kind or size.
    pub fn unary(&mut self, operator: UnaryOperator, operand: &Value) -> Computed {
        match operator {
            UnaryOperator::Plus => Ok(Value::Real(numeric(operand, 0)?)),
            UnaryOperator::Minus => {
                let quantity = numeric(operand, 0)?;
                if quantity.measure.is_point() {
                    self.warn_kelvin(&quantity.measure, 0);
                }
                let (values, unit) = quantity.linear();
                Ok(real(values.map(|value| -value), Measure::linear(unit)))
            }
            UnaryOperator::Not => Ok(Value::Logical(truth(operand, 0)?.map(|value| !value))),
            UnaryOperator::Transpose => transpose(operand),
        }
    }

    /// Applies an operator to two operands.
    ///
    /// `&&` and `||` get both operands here; ask [`Evaluator::short_circuit`]
    /// first whether the second one is needed.
    ///
    /// # Errors
    ///
    /// Fails if units, sizes or kinds do not fit, if a matrix is singular, or
    /// if the result would be complex or too large.
    pub fn binary(&mut self, operator: BinaryOperator, left: &Value, right: &Value) -> Computed {
        use BinaryOperator as Op;
        match operator {
            Op::Add => self.sum(operator, 1.0, left, right),
            Op::Subtract => self.sum(operator, -1.0, left, right),
            Op::Multiply if !left.is_scalar() && !right.is_scalar() => {
                self.matrix_product(left, right)
            }
            Op::Multiply | Op::ElementMultiply => self.multiply(left, right),
            Op::Divide if !right.is_scalar() => self.matrix_divide(left, right),
            Op::Divide | Op::ElementDivide => self.divide(left, right),
            Op::LeftDivide if !left.is_scalar() => self.solve(left, right),
            Op::LeftDivide | Op::ElementLeftDivide => self.left_divide(left, right),
            Op::Power if !left.is_scalar() || !right.is_scalar() => self.matrix_power(left, right),
            Op::Power | Op::ElementPower => self.element_power(left, right),
            Op::Less
            | Op::LessEqual
            | Op::Greater
            | Op::GreaterEqual
            | Op::Equal
            | Op::NotEqual => self.compare(operator, left, right),
            Op::And | Op::Or => {
                let (a, b) = (truth(left, 0)?, truth(right, 1)?);
                let and = operator == Op::And;
                Ok(Value::Logical(self.zip(
                    &a,
                    &b,
                    |a, b| if and { *a && *b } else { *a || *b },
                )?))
            }
            Op::ShortAnd | Op::ShortOr => {
                if let Some(result) = self.short_circuit(operator, left)? {
                    return Ok(result);
                }
                Ok(single_truth(operator, right, 1)?.into())
            }
        }
    }

    /// The result of `&&` or `||` if the left operand decides it. `None` means
    /// that the right operand has to be computed, as for any other operator.
    ///
    /// # Errors
    ///
    /// Fails if the operand is not a single truth value or number.
    pub fn short_circuit(
        &mut self,
        operator: BinaryOperator,
        left: &Value,
    ) -> Result<Option<Value>, Problem> {
        let decisive = match operator {
            BinaryOperator::ShortAnd => false,
            BinaryOperator::ShortOr => true,
            _ => return Ok(None),
        };
        Ok((single_truth(operator, left, 0)? == decisive).then(|| decisive.into()))
    }

    /// Whether the condition of an `if` holds: there are elements, and all of
    /// them are true.
    ///
    /// # Errors
    ///
    /// Fails if the value has no truth value.
    pub fn condition(&mut self, value: &Value) -> Result<bool, Problem> {
        let truth = truth(value, 0)?;
        Ok(!truth.is_empty() && truth.items().iter().all(|item| *item))
    }

    fn sum(
        &mut self,
        operator: BinaryOperator,
        sign: f64,
        left: &Value,
        right: &Value,
    ) -> Computed {
        let action = if operator == BinaryOperator::Add { "add" } else { "subtract" };
        let (left, right) = (numeric(left, 0)?, numeric(right, 1)?);
        Ok(Value::Real(self.additive(action, sign, left, right)?))
    }

    /// The operands of a product, with temperatures in kelvin.
    fn factors(
        &mut self,
        left: &Value,
        right: &Value,
    ) -> Result<[(Array<f64>, rustscape_units::Unit); 2], Problem> {
        let (left, right) = (numeric(left, 0)?, numeric(right, 1)?);
        for (operand, point, other) in [(0, &left, &right), (1, &right, &left)] {
            // Twice 20 degC is hardly ever meant to be 586.3 K.
            if point.measure.is_point() && other.measure.is_dimensionless() {
                self.warn_kelvin(&point.measure, operand);
            }
        }
        Ok([left.linear(), right.linear()])
    }

    fn multiply(&mut self, left: &Value, right: &Value) -> Computed {
        let [(a, left), (b, right)] = self.factors(left, right)?;
        let (unit, factor) = product(&left, &right)?;
        Ok(real(rescale(self.zip(&a, &b, |a, b| a * b)?, factor), Measure::linear(unit)))
    }

    fn divide(&mut self, left: &Value, right: &Value) -> Computed {
        let [(a, left), (b, right)] = self.factors(left, right)?;
        let (unit, factor) = quotient(&left, &right)?;
        Ok(real(rescale(self.zip(&a, &b, |a, b| a / b)?, factor), Measure::linear(unit)))
    }

    fn left_divide(&mut self, left: &Value, right: &Value) -> Computed {
        let [(a, left), (b, right)] = self.factors(left, right)?;
        let (unit, factor) = quotient(&right, &left)?;
        Ok(real(rescale(self.zip(&a, &b, |a, b| b / a)?, factor), Measure::linear(unit)))
    }

    fn matrix_product(&mut self, left: &Value, right: &Value) -> Computed {
        let [(a, left), (b, right)] = self.factors(left, right)?;
        matrices(&a, &b)?;
        if a.size(1) != b.size(0) {
            return Err(Problem::new(format!(
                "cannot multiply matrices of sizes {} and {}",
                Sizes(a.dims()),
                Sizes(b.dims())
            ))
            .code("size-mismatch")
            .on(0, format!("has {} columns", a.size(1)))
            .on(1, format!("has {} rows", b.size(0)))
            .help("use `.*` to multiply element by element"));
        }
        self.reserve(&[a.size(0), b.size(1)])?;
        self.work(&[a.size(0), a.size(1), b.size(1)])?;
        let (unit, factor) = product(&left, &right)?;
        Ok(real(rescale(linear::multiply(&a, &b), factor), Measure::linear(unit)))
    }

    /// Solves `left * x = right`.
    fn solve(&mut self, left: &Value, right: &Value) -> Computed {
        let [(a, left), (b, right)] = self.factors(left, right)?;
        let (unit, factor) = quotient(&right, &left)?;
        let solution = self.solve_numbers(&a, &b, "rows", (0, 1))?;
        Ok(real(rescale(solution, factor), Measure::linear(unit)))
    }

    /// Solves `x * right = left` through the transposed system.
    fn matrix_divide(&mut self, left: &Value, right: &Value) -> Computed {
        let [(a, left), (b, right)] = self.factors(left, right)?;
        matrices(&a, &b)?;
        let (unit, factor) = quotient(&left, &right)?;
        let (a, b) = (linear::transpose(&a), linear::transpose(&b));
        let solution = linear::transpose(&self.solve_numbers(&b, &a, "columns", (1, 0))?);
        Ok(real(rescale(solution, factor), Measure::linear(unit)))
    }

    /// Solves `a * x = b`. `sides` are the operands that `a` and `b` come from.
    fn solve_numbers(
        &mut self,
        a: &Array<f64>,
        b: &Array<f64>,
        lines: &str,
        sides: (usize, usize),
    ) -> Result<Array<f64>, Problem> {
        matrices(a, b)?;
        if a.size(0) != b.size(0) {
            return Err(Problem::new(format!("matrix division needs equal numbers of {lines}"))
                .code("size-mismatch")
                .on(sides.0, format!("has {} {lines}", a.size(0)))
                .on(sides.1, format!("has {} {lines}", b.size(0)))
                .help("use `./` or `.\\` to divide element by element"));
        }
        self.reserve(&[a.size(1), b.size(1)])?;
        let (rows, columns) = (a.size(0), a.size(1));
        self.work(&[rows, columns, rows.min(columns).saturating_add(b.size(1))])?;
        if rows == columns {
            return self.solve_square(a, b, sides.0);
        }
        Ok(self.least_squares(a, b, sides.0))
    }

    /// Solves a system that is not square, and warns if that leaves a choice
    /// that its size does not explain.
    pub(crate) fn least_squares(
        &mut self,
        a: &Array<f64>,
        b: &Array<f64>,
        operand: usize,
    ) -> Array<f64> {
        let (solution, rank) = linear::least_squares(a, b);
        if rank < a.size(0).min(a.size(1)) {
            self.warn(
                Problem::warning(
                    "the equations of this system depend on each other; one of many solutions is \
                     used",
                )
                .on(operand, format!("has rank {rank}")),
            );
        }
        solution
    }

    /// Solves a square system and warns if it is nearly singular.
    pub(crate) fn solve_square(
        &mut self,
        a: &Array<f64>,
        b: &Array<f64>,
        operand: usize,
    ) -> Result<Array<f64>, Problem> {
        let singular = || Problem::new("this matrix is singular").on(operand, "has no inverse");
        let factors = linear::Factors::new(a);
        let reciprocal = factors.reciprocal_condition(a).ok_or_else(singular)?;
        if a.items().iter().any(|value| !value.is_finite()) {
            self.warn(
                Problem::warning("this matrix contains numbers that are not finite")
                    .on(operand, "contains infinity or NaN"),
            );
        } else if reciprocal.is_nan() || reciprocal < f64::EPSILON {
            self.warn(
                Problem::warning("this matrix is nearly singular; the result may be inaccurate")
                    .on(operand, format!("has a reciprocal condition number of {reciprocal:.1e}")),
            );
        }
        factors.solve(b).ok_or_else(singular)
    }

    fn element_power(&mut self, left: &Value, right: &Value) -> Computed {
        let (base, unit) = numeric(left, 0)?.linear();
        let exponent = exponent(right)?;
        let plain = unit.dimension().is_none();
        let first = exponent.items().first().copied();
        let same = exponent.items().iter().all(|item| Some(*item) == first);
        let (unit, factor, base) = if plain {
            // Exponents may differ, so the unit has to go first.
            (rustscape_units::Unit::one(), 1.0, rescale(base, unit.scale()))
        } else if same {
            let on = |problem: Problem| {
                problem.on(0, format!("has unit {unit}")).on(1, "is the exponent")
            };
            let (result, factor) = power(&unit, first.unwrap_or(1.0)).map_err(on)?;
            (result, factor, base)
        } else {
            return Err(Problem::new(
                "elements with different exponents would have different units",
            )
            .on(0, format!("has unit {unit}"))
            .on(1, "has different elements"));
        };
        let complex = std::cell::Cell::new(false);
        let values = self.zip(&base, &exponent, |base, exponent| {
            let result = base.powf(*exponent);
            if *base < 0.0 && exponent.is_finite() && exponent.fract() != 0.0 {
                complex.set(true);
            }
            result
        })?;
        if complex.get() {
            return Err(Problem::new(
                "a negative number to a fractional power is complex, which is not supported",
            )
            .on(0, "is negative")
            .on(1, "is not a whole number"));
        }
        Ok(real(rescale(values, factor), Measure::linear(unit)))
    }

    fn matrix_power(&mut self, left: &Value, right: &Value) -> Computed {
        let (base, unit) = numeric(left, 0)?.linear();
        let exponent = exponent(right)?;
        let whole = exponent.single().and_then(|exponent| to_integer(*exponent));
        let Some(whole) = whole else {
            return Err(Problem::new("a matrix power needs a single whole number as exponent")
                .on(1, format!("is {}", right.describe()))
                .help("use `.^` for the power of each element"));
        };
        let size = base.size(0);
        if !base.is_matrix() || base.size(1) != size {
            return Err(Problem::new("only a square matrix can be raised to a power")
                .on(0, format!("is {}", Sizes(base.dims())))
                .help("use `.^` for the power of each element"));
        }
        let mut remaining = whole.unsigned_abs();
        self.work(&[size, size, size, 2 * (64 - remaining.leading_zeros() as usize) + 1])?;
        #[allow(clippy::cast_precision_loss)]
        let (unit, factor) = power(&unit, whole as f64)?;
        let mut square = if whole < 0 {
            self.solve_square(&base, &linear::identity(size, size), 0)?
        } else {
            base
        };
        let mut result = None;
        while remaining > 0 {
            if remaining & 1 == 1 {
                // Not starting from the identity keeps infinity times 0 away.
                result = Some(match result {
                    Some(result) => linear::multiply(&result, &square),
                    None => square.clone(),
                });
            }
            remaining >>= 1;
            if remaining > 0 {
                square = linear::multiply(&square, &square);
            }
        }
        let result = result.unwrap_or_else(|| linear::identity(size, size));
        Ok(real(rescale(result, factor), Measure::linear(unit)))
    }

    fn compare(&mut self, operator: BinaryOperator, left: &Value, right: &Value) -> Computed {
        let equality = matches!(operator, BinaryOperator::Equal | BinaryOperator::NotEqual);
        let action = format!("compare with `{}`", operator.symbol());
        let result = match (left, right) {
            (Value::Characters(a), Value::Characters(b)) if equality => {
                self.zip(a, b, |a, b| operator.accepts(Some(a.cmp(b))))?
            }
            (
                Value::Strings(_) | Value::Characters(_),
                Value::Strings(_) | Value::Characters(_),
            ) if equality => {
                let (a, b) = (strings(left, 0)?, strings(right, 1)?);
                self.zip(&a, &b, |a, b| operator.accepts(Some(a.cmp(b))))?
            }
            (Value::Members(a), Value::Members(b)) => {
                let (one, other) = (a.items().first(), b.items().first());
                if let (Some(one), Some(other)) = (one, other)
                    && one.enumeration != other.enumeration
                {
                    return Err(Problem::new("cannot compare members of different enumerations")
                        .on(0, format!("is {}", left.describe()))
                        .on(1, format!("is {}", right.describe())));
                }
                self.zip(a, b, |a, b| operator.accepts(Some(a.value.cmp(&b.value))))?
            }
            _ => {
                let (Some(a), Some(b)) = (left.to_quantity(), right.to_quantity()) else {
                    return Err(Problem::new(format!("cannot {action}"))
                        .on(0, format!("is {}", left.describe()))
                        .on(1, format!("is {}", right.describe())));
                };
                let (a, b, _) = self.unify("compare", (0, 1), &a, &b)?;
                self.zip(&a, &b, |a, b| operator.accepts(a.partial_cmp(b)))?
            }
        };
        Ok(Value::Logical(result))
    }
}

/// Text as strings; a row of characters is one string.
pub(crate) fn strings(value: &Value, operand: usize) -> Result<Array<String>, Problem> {
    if let Value::Strings(strings) = value {
        return Ok(strings.clone());
    }
    value.as_text().map(Array::scalar).ok_or_else(|| {
        Problem::new("expected text").on(operand, format!("is {}", value.describe()))
    })
}

fn exponent(value: &Value) -> Result<Array<f64>, Problem> {
    let quantity = numeric(value, 1)?;
    if quantity.measure.is_dimensionless() {
        return Ok(quantity.to_si());
    }
    Err(Problem::new("an exponent must be dimensionless")
        .code("unit-mismatch")
        .on(1, format!("has unit {}", quantity.measure)))
}

fn single_truth(operator: BinaryOperator, value: &Value, operand: usize) -> Result<bool, Problem> {
    truth(value, operand)?.single().copied().ok_or_else(|| {
        Problem::new(format!("`{}` needs single conditions", operator.symbol()))
            .on(operand, format!("is {}", value.describe()))
            .help("use `all` or `any` to combine the elements")
    })
}

fn matrices(a: &Array<f64>, b: &Array<f64>) -> Result<(), Problem> {
    for (operand, array) in [a, b].into_iter().enumerate() {
        if !array.is_matrix() {
            return Err(Problem::new("this operation needs matrices")
                .on(operand, format!("has {} dimensions", array.dims().len()))
                .help("put a dot before the operator to work element by element"));
        }
    }
    Ok(())
}

/// Swaps rows and columns.
pub(crate) fn transpose(value: &Value) -> Computed {
    let &[rows, columns] = value.dims() else {
        return Err(Problem::new("only a matrix can be transposed")
            .on(0, format!("has {} dimensions", value.dims().len())));
    };
    let order: Vec<usize> =
        (0..rows).flat_map(|row| (0..columns).map(move |column| row + column * rows)).collect();
    Ok(value.gather(vec![columns, rows], &order))
}
