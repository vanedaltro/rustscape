//! Functions that combine the elements along a dimension.

use rustscape_units::Unit;

use super::arguments::{Along, Call};
use super::linear;
use crate::value::array::Array;
use crate::value::data::Value;
use crate::value::evaluator::Evaluator;
use crate::value::measure::{Measure, Quantity, power, product, rescale};
use crate::value::number::from_size;
use crate::value::operators::truth;
use crate::value::problem::Problem;

type Computed = Result<Value, Problem>;

/// Combines each line along the dimension that an optional argument names.
fn reduce<T: Clone, R: Clone>(
    evaluator: &Evaluator<'_>,
    call: &Call<'_>,
    array: &Array<T>,
    combine: impl Fn(&[T]) -> R,
) -> Result<Array<R>, Problem> {
    let whole = || Array::scalar(combine(array.items()));
    match call.along(1, array.working_dimension())? {
        Along::All => Ok(whole()),
        // The sum of nothing at all is a single zero.
        Along::Dimension(_) if array.dims() == [0, 0] && call.len() == 1 => Ok(whole()),
        Along::Dimension(dimension) => {
            evaluator.along(array, dimension, 1, |line, out| out.push(combine(line)))
        }
    }
}

fn total(line: &[f64]) -> f64 {
    line.iter().fold(0.0, |sum, value| sum + value)
}

/// Numbers to add up. The sum of temperatures is hardly ever what was meant.
fn terms(evaluator: &mut Evaluator<'_>, call: &Call<'_>) -> Result<(Array<f64>, Unit), Problem> {
    let quantity = call.quantity(0)?;
    if quantity.measure.is_point() {
        evaluator.warn_kelvin(&quantity.measure, 0);
    }
    Ok(quantity.linear())
}

pub(super) fn sum(evaluator: &mut Evaluator<'_>, call: &Call<'_>) -> Computed {
    let (values, unit) = terms(evaluator, call)?;
    Ok(linear(reduce(evaluator, call, &values, total)?, unit))
}

pub(super) fn mean(evaluator: &mut Evaluator<'_>, call: &Call<'_>) -> Computed {
    let Quantity { values, measure } = call.quantity(0)?;
    let values = reduce(evaluator, call, &values, |line| total(line) / from_size(line.len()))?;
    Ok(Value::Real(Quantity { values, measure }))
}

pub(super) fn prod(evaluator: &mut Evaluator<'_>, call: &Call<'_>) -> Computed {
    let (values, unit) = call.linear(0)?;
    let count = match call.along(1, values.working_dimension())? {
        Along::All => values.len(),
        Along::Dimension(dimension) => values.size(dimension),
    };
    let (unit, factor) = power(&unit, from_size(count))
        .map_err(|problem| problem.on(0, format!("multiplies {count} numbers with unit {unit}")))?;
    let values = reduce(evaluator, call, &values, |line| line.iter().product::<f64>())?;
    Ok(linear(rescale(values, factor), unit))
}

pub(super) fn any(evaluator: &mut Evaluator<'_>, call: &Call<'_>) -> Computed {
    let values = present(call, false)?;
    Ok(Value::Logical(reduce(evaluator, call, &values, |line| line.contains(&true))?))
}

pub(super) fn all(evaluator: &mut Evaluator<'_>, call: &Call<'_>) -> Computed {
    let values = present(call, true)?;
    Ok(Value::Logical(reduce(evaluator, call, &values, |line| !line.contains(&false))?))
}

/// Truth values, with a given one where a number is NaN.
pub(super) fn present(call: &Call<'_>, nan: bool) -> Result<Array<bool>, Problem> {
    match &call.arguments[0] {
        Value::Real(quantity) if !quantity.measure.is_point() => {
            Ok(quantity.values.map(|x| if x.is_nan() { nan } else { *x != 0.0 }))
        }
        other => truth(other, 0),
    }
}

/// Replaces each element by a running result.
fn running(
    evaluator: &Evaluator<'_>,
    call: &Call<'_>,
    values: &Array<f64>,
    start: f64,
    combine: fn(f64, f64) -> f64,
) -> Result<Array<f64>, Problem> {
    let Along::Dimension(dimension) = call.along(1, values.working_dimension())? else {
        return Err(call.option(1, "all"));
    };
    evaluator.along(values, dimension, values.size(dimension), |line, out| {
        out.extend(line.iter().scan(start, |state, value| {
            *state = combine(*state, *value);
            Some(*state)
        }));
    })
}

pub(super) fn cumsum(evaluator: &mut Evaluator<'_>, call: &Call<'_>) -> Computed {
    let (values, unit) = terms(evaluator, call)?;
    Ok(linear(running(evaluator, call, &values, 0.0, |a, b| a + b)?, unit))
}

pub(super) fn cumprod(evaluator: &mut Evaluator<'_>, call: &Call<'_>) -> Computed {
    let values = call.pure(0)?;
    Ok(Value::number(running(evaluator, call, &values, 1.0, |a, b| a * b)?))
}

/// Sums over a window that moves along a dimension and is cut off at the ends.
pub(super) fn movsum(evaluator: &mut Evaluator<'_>, call: &Call<'_>) -> Computed {
    let (values, unit) = terms(evaluator, call)?;
    let window = call.pure(1)?;
    let expected = || call.wrong(1, "a positive whole number, or two that are not negative");
    let whole: Vec<usize> = window
        .items()
        .iter()
        .filter(|size| **size >= 0.0)
        .filter_map(|size| crate::value::number::to_size(*size))
        .collect();
    let (before, after) = match (window.len(), whole.as_slice()) {
        // An even window has one more element before than after.
        (1, [size]) if *size > 0 => (size / 2, (size - 1) / 2),
        (2, [before, after]) => (*before, *after),
        _ => return Err(expected()),
    };
    let dimension = if call.len() > 2 { call.dimension(2)? } else { values.working_dimension() };
    let length = values.size(dimension);
    let width = before.saturating_add(after).saturating_add(1).min(length.max(1));
    evaluator.work(&[values.len(), width])?;
    let sums = evaluator.along(&values, dimension, length, |line, out| {
        out.extend((0..line.len()).map(|i| {
            let end = i.saturating_add(after).saturating_add(1).min(line.len());
            total(&line[i.saturating_sub(before)..end])
        }));
    })?;
    Ok(linear(sums, unit))
}

pub(super) fn diff(evaluator: &mut Evaluator<'_>, call: &Call<'_>) -> Computed {
    let Quantity { mut values, measure } = call.quantity(0)?;
    let times = if call.has(1) { call.integer(1)? } else { 1 };
    if times < 1 {
        return Err(call.wrong(1, "a positive whole number").on(1, format!("is {times}")));
    }
    let given = if call.len() > 2 { Some(call.dimension(2)?) } else { None };
    let longest = values.dims().iter().sum::<usize>();
    evaluator.work(&[values.len(), usize::try_from(times).unwrap_or(usize::MAX).min(longest)])?;
    for _ in 0..times {
        let dimension = given.unwrap_or_else(|| values.working_dimension());
        let Some(length) = values.size(dimension).checked_sub(1) else {
            break;
        };
        values = evaluator.along(&values, dimension, length, |line, out| {
            out.extend(line.windows(2).map(|pair| pair[1] - pair[0]));
        })?;
        if values.dims() == [0, 1] && given.is_none() {
            values = Array::build(vec![0, 0], Vec::new());
        }
    }
    Ok(linear(values, measure.unit().clone()))
}

/// The area under straight lines through the points.
pub(super) fn trapz(evaluator: &mut Evaluator<'_>, call: &Call<'_>) -> Computed {
    let heights = usize::from(call.len() > 1 && call.has(1));
    let (values, unit) = call.linear(heights)?;
    let dimension = if call.len() > 2 { call.dimension(2)? } else { values.working_dimension() };
    let length = values.size(dimension);
    let (widths, unit, factor) = if heights == 0 {
        (vec![1.0; length.saturating_sub(1)], unit, 1.0)
    } else {
        let positions = call.quantity(0)?;
        if !positions.values.is_vector() || positions.values.len() != length {
            return Err(call
                .wrong(0, &format!("a vector of {length} positions"))
                .on(0, format!("is {}", call.arguments[0].describe())));
        }
        let widths = positions.values.items().windows(2).map(|pair| pair[1] - pair[0]).collect();
        let (unit, factor) = product(positions.measure.unit(), &unit)?;
        (widths, unit, factor)
    };
    let areas = evaluator.along(&values, dimension, 1, |line, out| {
        let pieces = line.windows(2).zip(&widths);
        out.push(pieces.fold(0.0, |sum, (pair, width)| sum + width * (pair[0] + pair[1]) / 2.0));
    })?;
    let areas = if values.dims() == [0, 0] { Array::scalar(0.0) } else { areas };
    Ok(Value::Real(Quantity { values: rescale(areas, factor), measure: Measure::linear(unit) }))
}
