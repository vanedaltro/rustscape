//! What all operations share: units, limits and warnings.

use rustscape_units::{Registry, Temperature, UnitError};

use super::array::{Array, Sizes};
use super::data::Value;
use super::measure::{Measure, Quantity};
use super::problem::Problem;

/// Largest number of elements a result may have, unless set otherwise.
pub const DEFAULT_ELEMENT_LIMIT: usize = 10_000_000;

/// Dimensions a value may have.
const DIMENSION_LIMIT: usize = 32;

/// Elementary steps allowed in one operation, for each element allowed.
const STEPS_PER_ELEMENT: u128 = 100;

/// Computes with values.
///
/// Results never depend on earlier calls. Warnings are collected until
/// [`Evaluator::take_warnings`] is called.
#[derive(Debug)]
pub struct Evaluator<'a> {
    units: &'a Registry,
    limit: usize,
    warnings: Vec<Problem>,
}

impl<'a> Evaluator<'a> {
    /// Creates an evaluator that looks up units in a registry.
    #[must_use]
    pub fn new(units: &'a Registry) -> Self {
        Self { units, limit: DEFAULT_ELEMENT_LIMIT, warnings: Vec::new() }
    }

    /// Sets the largest number of elements a result may have. Work that grows
    /// faster than the result, such as a matrix product, is limited to 100
    /// steps for each of them.
    #[must_use]
    pub fn with_element_limit(mut self, limit: usize) -> Self {
        self.limit = limit;
        self
    }

    /// Returns the warnings since the last call.
    ///
    /// Call this after each operation, while it is known where its operands
    /// were written.
    #[must_use]
    pub fn take_warnings(&mut self) -> Vec<Problem> {
        std::mem::take(&mut self.warnings)
    }

    pub(crate) fn warn(&mut self, problem: Problem) {
        self.warnings.push(problem);
    }

    /// Checks sizes before memory is used, and returns the number of elements.
    ///
    /// Sizes of zero count as one: a loop over the other sizes is work too.
    pub(crate) fn reserve(&self, dims: &[usize]) -> Result<usize, Problem> {
        if dims.len() > DIMENSION_LIMIT {
            return Err(Problem::new(format!(
                "an array has at most {DIMENSION_LIMIT} dimensions, not {}",
                dims.len()
            )));
        }
        let total = dims.iter().try_fold(1_usize, |total, size| total.checked_mul((*size).max(1)));
        if total.is_none_or(|total| total > self.limit) {
            return Err(Problem::new(format!(
                "an array of size {} is above the limit of {} elements",
                Sizes(dims),
                self.limit
            )));
        }
        Ok(dims.iter().product())
    }

    /// Like [`Evaluator::reserve`], for copies of elements of `value`. Strings
    /// need memory for each character.
    pub(crate) fn reserve_copies(&self, value: &Value, dims: &[usize]) -> Result<usize, Problem> {
        let count = self.reserve(dims)?;
        if let Value::Strings(strings) = value {
            let longest = strings.items().iter().map(String::len).max().unwrap_or(0);
            if count.saturating_mul(longest) > self.limit {
                return Err(Problem::new(format!(
                    "an array of size {} of text with up to {longest} characters is above the \
                     limit of {} characters",
                    Sizes(dims),
                    self.limit
                )));
            }
        }
        Ok(count)
    }

    /// Checks that a dimension, counted from zero, can exist.
    pub(crate) fn check_dimension(dimension: usize) -> Result<(), Problem> {
        if dimension < DIMENSION_LIMIT {
            return Ok(());
        }
        Err(Problem::new(format!("an array has at most {DIMENSION_LIMIT} dimensions")))
    }

    /// Checks the effort of an operation given as factors of a product.
    pub(crate) fn work(&self, factors: &[usize]) -> Result<(), Problem> {
        let steps = factors.iter().fold(1_u128, |steps, f| steps.saturating_mul(*f as u128));
        let allowed = STEPS_PER_ELEMENT.saturating_mul(self.limit as u128);
        if steps > allowed {
            return Err(Problem::new(format!(
                "this takes about {steps} steps, above the limit of {allowed}"
            )));
        }
        Ok(())
    }

    /// Applies a function to pairs of items, repeating dimensions of size one.
    pub(crate) fn zip<A, B, R>(
        &self,
        left: &Array<A>,
        right: &Array<B>,
        mut function: impl FnMut(&A, &B) -> R,
    ) -> Result<Array<R>, Problem> {
        if left.dims() == right.dims() {
            let pairs = left.items().iter().zip(right.items());
            let items = pairs.map(|(a, b)| function(a, b)).collect();
            return Ok(Array::build(left.dims().to_vec(), items));
        }
        if let Some(b) = right.single() {
            return Ok(left.map(|a| function(a, b)));
        }
        if let Some(a) = left.single() {
            return Ok(right.map(|b| function(a, b)));
        }
        let mut dims = Vec::new();
        for dimension in 0..left.dims().len().max(right.dims().len()) {
            dims.push(match (left.size(dimension), right.size(dimension)) {
                (a, b) if a == b => a,
                (a, 1) => a,
                (1, b) => b,
                _ => return Err(mismatch(left.dims(), right.dims())),
            });
        }
        let count = self.reserve(&dims)?;
        let step = |array_size: usize, stride: usize| if array_size == 1 { 0 } else { stride };
        let steps: Vec<(usize, usize)> = (0..dims.len())
            .map(|d| (step(left.size(d), left.stride(d)), step(right.size(d), right.stride(d))))
            .collect();
        let mut position = vec![0; dims.len()];
        let (mut a, mut b) = (0, 0);
        let mut items = Vec::with_capacity(count);
        for _ in 0..count {
            items.push(function(&left.items()[a], &right.items()[b]));
            for (dimension, (step_a, step_b)) in steps.iter().enumerate() {
                position[dimension] += 1;
                a += step_a;
                b += step_b;
                if position[dimension] < dims[dimension] {
                    break;
                }
                a -= step_a * dims[dimension];
                b -= step_b * dims[dimension];
                position[dimension] = 0;
            }
        }
        Ok(Array::build(dims, items))
    }

    /// Replaces each line along a dimension; see [`Array::along`].
    pub(crate) fn along<T: Clone, R: Clone>(
        &self,
        array: &Array<T>,
        dimension: usize,
        length: usize,
        function: impl FnMut(&[T], &mut Vec<R>),
    ) -> Result<Array<R>, Problem> {
        let mut dims = array.dims().to_vec();
        dims.resize(dims.len().max(dimension + 1), 1);
        dims[dimension] = length;
        self.reserve(&dims)?;
        Ok(array.along(dimension, length, function))
    }

    /// Gives pure numbers a unit, as `{value, 'unit'}` does.
    ///
    /// # Errors
    ///
    /// Fails if the value is not numeric or already has a unit, or if the unit
    /// is not valid.
    pub fn with_unit(
        &mut self,
        value: &Value,
        unit: &str,
        temperature: Temperature,
    ) -> Result<Value, Problem> {
        let quantity = value.to_quantity().filter(|quantity| quantity.measure.is_dimensionless());
        let quantity = quantity.ok_or_else(|| {
            Problem::new("only a pure number can be given a unit")
                .on(0, format!("is {}", value.describe()))
                .help("use `value` to convert a quantity to a pure number first")
        })?;
        let unit = self.units.parse(unit).map_err(|error| unit_problem(&error))?;
        let measure = Measure::new(unit, temperature);
        Ok(Value::Real(Quantity { values: quantity.to_si(), measure }))
    }

    /// Converts to pure numbers in a unit, as `value(a, 'unit')` does.
    ///
    /// With [`Temperature::Difference`], offsets are left out: 10 `degC` is
    /// 10 `K`.
    ///
    /// # Errors
    ///
    /// Fails if the value is not numeric, or the units differ in dimension.
    pub fn value_in(
        &mut self,
        value: &Value,
        unit: &str,
        temperature: Temperature,
    ) -> Result<Value, Problem> {
        let mut quantity = value.to_quantity().ok_or_else(|| {
            Problem::new("expected a number")
                .code("type-mismatch")
                .on(0, format!("is {}", value.describe()))
        })?;
        let unit = self.units.parse(unit).map_err(|error| unit_problem(&error))?;
        // An interval stays one, whatever is asked for.
        let interval = temperature == Temperature::Difference
            || (quantity.measure.unit().offset() != 0.0 && !quantity.measure.is_point());
        let target = if interval {
            quantity.measure = Measure::linear(quantity.measure.unit().clone());
            Measure::linear(unit)
        } else {
            Measure::new(unit, temperature)
        };
        self.commensurate("convert between", (0, 1), &quantity.measure, &target)?;
        Ok(Value::number(quantity.converted(&target)))
    }
}

/// Two sizes that cannot be combined element by element.
pub(crate) fn mismatch(left: &[usize], right: &[usize]) -> Problem {
    Problem::new(format!("sizes {} and {} do not match", Sizes(left), Sizes(right)))
        .code("size-mismatch")
        .on(0, format!("is {}", Sizes(left)))
        .on(1, format!("is {}", Sizes(right)))
}

fn unit_problem(error: &UnitError) -> Problem {
    Problem::new(error.to_string()).code("invalid-unit").on(1, "is not a valid unit")
}
