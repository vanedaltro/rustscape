//! Ranges such as `1:10` and `0:0.1:1`.

use super::array::Array;
use super::data::Value;
use super::evaluator::Evaluator;
use super::measure::{Measure, Quantity};
use super::number::{from_size, to_size};
use super::operators::numeric;
use super::problem::Problem;

impl Evaluator<'_> {
    /// The row `first:last` or `first:step:last`.
    ///
    /// The number of elements allows for rounding, so `0:0.1:0.3` has four
    /// elements and ends exactly at the last value. The step is one unless
    /// given; units such as `m` and `deg` need one. Problems count the operands in source order.
    ///
    /// # Errors
    ///
    /// Fails unless all are single finite numbers with units that fit, or if
    /// the result is too large.
    pub fn range(
        &mut self,
        first: &Value,
        step: Option<&Value>,
        last: &Value,
    ) -> Result<Value, Problem> {
        let end = if step.is_some() { 2 } else { 1 };
        let (from, to) = (bound(first, 0)?, bound(last, end)?);
        self.comparable("make a range between", (0, end), &from.measure, &to.measure)?;
        let by = match step {
            Some(step) => bound(step, 1)?,
            None if from.measure.is_dimensionless() && from.measure.unit().scale() == 1.0 => {
                numeric(&1.0.into(), 1)?
            }
            None => {
                return Err(Problem::new("a range of quantities needs a step with a unit")
                    .on(0, format!("has unit {}", from.measure))
                    .help(format!("write `a:{{1, '{}'}}:b`", from.measure.unit())));
            }
        };
        let interval = Measure::linear(from.measure.unit().clone());
        self.commensurate("step from", (0, 1), &from.measure, &by.measure)?;
        if by.measure.is_point() {
            self.warn_kelvin(&by.measure, 1);
        }
        let number = |array: Array<f64>| array.single().copied().unwrap_or(f64::NAN);
        let (a, b) = (number(from.values.clone()), number(to.converted(&from.measure)));
        let step = number(by.converted(&interval));
        let Some(count) = count(a, step, b) else {
            return Err(Problem::new("this range has more elements than can be counted"));
        };
        self.reserve(&[1, count])?;
        let mut items: Vec<f64> = (0..count).map(|i| a + from_size(i) * step).collect();
        if let Some(end) = items.last_mut()
            && ((*end - b).abs() <= tolerance(a, step, b) * step.abs())
        {
            *end = b;
        }
        Ok(Value::Real(Quantity { values: Array::row(items), measure: from.measure }))
    }
}

fn bound(value: &Value, operand: usize) -> Result<Quantity, Problem> {
    let quantity = numeric(value, operand)?;
    match quantity.values.single() {
        Some(number) if number.is_finite() => Ok(quantity),
        Some(number) => {
            Err(Problem::new("a range needs finite numbers").on(operand, format!("is {number}")))
        }
        None => Err(Problem::new("a range needs single numbers")
            .on(operand, format!("is {}", value.describe()))),
    }
}

/// Rounding error to expect in the number of steps.
fn tolerance(first: f64, step: f64, last: f64) -> f64 {
    let largest = first.abs().max(last.abs());
    // More than half a step would invent elements.
    (4.0 * f64::EPSILON * largest / step.abs()).min(0.25)
}

fn count(first: f64, step: f64, last: f64) -> Option<usize> {
    if step == 0.0 || (last - first) * step.signum() < 0.0 {
        return Some(0);
    }
    let steps = (last - first) / step;
    let whole = if (steps - steps.round()).abs() <= tolerance(first, step, last) {
        steps.round()
    } else {
        steps.floor()
    };
    to_size(whole)?.checked_add(1)
}
