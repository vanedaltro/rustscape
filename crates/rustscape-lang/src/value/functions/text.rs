//! Comparisons of whole values, and conversions.

use rustscape_units::{Temperature, Unit};

use super::arguments::Call;
use crate::value::array::Array;
use crate::value::data::Value;
use crate::value::evaluator::Evaluator;
use crate::value::operators::{strings, truth};
use crate::value::problem::Problem;

type Computed = Result<Value, Problem>;

pub(super) fn isequal(arguments: &[Value]) -> Value {
    arguments.windows(2).all(|pair| same(&pair[0], &pair[1])).into()
}

/// Whether two values have the same size and equal elements. Quantities are
/// equal if they are after conversion to one unit.
fn same(a: &Value, b: &Value) -> bool {
    match (a, b) {
        (Value::Members(a), Value::Members(b)) => {
            a.dims() == b.dims()
                && a.items()
                    .iter()
                    .zip(b.items())
                    .all(|(a, b)| a.enumeration == b.enumeration && a.value == b.value)
        }
        (Value::Characters(a), Value::Characters(b)) => a == b,
        _ => {
            if let (Some(a), Some(b)) = (a.to_quantity(), b.to_quantity()) {
                a.measure.unit().is_commensurate(b.measure.unit())
                    && if a.measure.unit().scale() >= b.measure.unit().scale() {
                        a.values == b.converted(&a.measure)
                    } else {
                        a.converted(&b.measure) == b.values
                    }
            } else if let (Ok(a), Ok(b)) = (strings(a, 0), strings(b, 1)) {
                a == b
            } else {
                // Nothing is nothing, whatever it might have contained.
                a.is_empty() && a.dims() == b.dims()
            }
        }
    }
}

/// Compares text. Values that are not text are never equal to anything.
pub(super) fn strcmp(evaluator: &mut Evaluator<'_>, call: &Call<'_>) -> Computed {
    let (a, b) = (&call.arguments[0], &call.arguments[1]);
    Ok(match (strings(a, 0), strings(b, 1)) {
        (Ok(a), Ok(b)) => Value::Logical(evaluator.zip(&a, &b, |a, b| a == b)?),
        _ => matches!((a, b), (Value::Characters(a), Value::Characters(b)) if a == b).into(),
    })
}

pub(super) fn value(evaluator: &mut Evaluator<'_>, call: &Call<'_>) -> Computed {
    let unit = call.text(1)?;
    let temperature = if call.len() > 2 {
        match call.text(2)?.as_str() {
            "linear" => Temperature::Difference,
            "affine" => Temperature::Absolute,
            other => {
                return Err(call.option(2, other).help("use 'linear' or 'affine'"));
            }
        }
    } else {
        Temperature::Absolute
    };
    evaluator.value_in(&call.arguments[0], &unit, temperature)
}

/// One in the unit of the argument, whatever its value is.
pub(super) fn unit(_: &mut Evaluator<'_>, call: &Call<'_>) -> Computed {
    let quantity = call.quantity(0)?;
    Ok(one_in(quantity.measure.unit()))
}

/// One in a unit, as a difference if it is a temperature.
pub(crate) fn one_in(unit: &Unit) -> Value {
    let unit = if unit.offset() == 0.0 { unit.clone() } else { Unit::si(unit.dimension()) };
    Value::quantity(Array::scalar(1.0), unit)
}

/// The first argument, unless the condition fails; then the message is the
/// error. So a function can refuse numbers that contradict each other.
pub(super) fn checked(_: &mut Evaluator<'_>, call: &Call<'_>) -> Computed {
    let message = call.text(2)?;
    let holds = truth(&call.arguments[1], 1)?;
    let holds = holds.single().copied().ok_or_else(|| {
        call.wrong(1, "a single condition").on(1, format!("is {}", call.arguments[1].describe()))
    })?;
    if holds {
        Ok(call.arguments[0].clone())
    } else {
        Err(Problem::new(message).on(1, "does not hold"))
    }
}

pub(super) fn double(_: &mut Evaluator<'_>, call: &Call<'_>) -> Computed {
    call.pure(0).map(Value::number)
}

pub(super) fn logical(_: &mut Evaluator<'_>, call: &Call<'_>) -> Computed {
    truth(&call.arguments[0], 0).map(Value::Logical)
}

/// Rounds, and limits to the range of an integer type; NaN becomes zero.
fn integer(values: &Array<f64>, least: f64, most: f64) -> Value {
    Value::number(values.map(|x| if x.is_nan() { 0.0 } else { x.round().clamp(least, most) }))
}

pub(super) fn int32(_: &mut Evaluator<'_>, call: &Call<'_>) -> Computed {
    Ok(integer(&call.pure(0)?, f64::from(i32::MIN), f64::from(i32::MAX)))
}

pub(super) fn uint32(_: &mut Evaluator<'_>, call: &Call<'_>) -> Computed {
    Ok(integer(&call.pure(0)?, 0.0, f64::from(u32::MAX)))
}
