//! Functions that compare elements with each other.

use std::cmp::Ordering;

use super::arguments::{Along, Call};
use super::reduce::present;
use crate::value::array::Array;
use crate::value::data::Value;
use crate::value::evaluator::Evaluator;
use crate::value::measure::Quantity;
use crate::value::number::from_size;
use crate::value::problem::Problem;

type Several = Result<Vec<Value>, Problem>;

pub(super) fn min(evaluator: &mut Evaluator<'_>, call: &Call<'_>) -> Several {
    extreme(evaluator, call, |a, b| a < b)
}

pub(super) fn max(evaluator: &mut Evaluator<'_>, call: &Call<'_>) -> Several {
    extreme(evaluator, call, |a, b| a > b)
}

/// The element that beats all others. NaN loses against every number.
fn extreme(evaluator: &mut Evaluator<'_>, call: &Call<'_>, beats: fn(f64, f64) -> bool) -> Several {
    let wins = |a: f64, b: f64| beats(a, b) || (b.is_nan() && !a.is_nan());
    if call.len() == 2 || call.has(1) {
        if call.len() > 2 || call.outputs > 1 {
            return Err(Problem::new(format!(
                "`{}` of two arrays has one result and no dimension",
                call.name
            )));
        }
        let (a, b, measure) = call.pair(evaluator, (0, 1))?;
        let values = evaluator.zip(&a, &b, |a, b| if wins(*b, *a) { *b } else { *a })?;
        return Ok(vec![Value::Real(Quantity { values, measure })]);
    }
    let Quantity { values, measure } = call.quantity(0)?;
    let best = |line: &[f64]| {
        let mut best = 0;
        for (i, value) in line.iter().enumerate() {
            if wins(*value, line[best]) {
                best = i;
            }
        }
        (line[best], from_size(best + 1))
    };
    let pairs = match call.along(2, values.working_dimension())? {
        Along::All if values.is_empty() => Array::build(vec![0, 0], Vec::new()),
        Along::Dimension(dimension) if values.size(dimension) == 0 => {
            Array::build(values.dims().to_vec(), Vec::new())
        }
        Along::All => Array::scalar(best(values.items())),
        Along::Dimension(dimension) => {
            evaluator.along(&values, dimension, 1, |line, out| out.push(best(line)))?
        }
    };
    let values = pairs.map(|(value, _)| *value);
    let positions = pairs.map(|(_, position)| *position);
    Ok(vec![Value::Real(Quantity { values, measure }), Value::number(positions)])
}

/// Orders numbers with NaN last. Zero and minus zero are equal.
fn ascending(a: f64, b: f64) -> Ordering {
    a.partial_cmp(&b).unwrap_or_else(|| a.is_nan().cmp(&b.is_nan()))
}

pub(super) fn sort(evaluator: &mut Evaluator<'_>, call: &Call<'_>) -> Several {
    let Quantity { values, measure } = call.quantity(0)?;
    let mut dimension = values.working_dimension();
    let mut descending = false;
    for index in 1..call.len() {
        match call.arguments[index].as_text().filter(|_| call.has(index)) {
            Some(direction) if direction == "ascend" => descending = false,
            Some(direction) if direction == "descend" => descending = true,
            Some(option) => return Err(call.option(index, &option)),
            None => dimension = call.dimension(index)?,
        }
    }
    let pairs = evaluator.along(&values, dimension, values.size(dimension), |line, out| {
        let mut pairs: Vec<(f64, usize)> =
            line.iter().enumerate().map(|(i, value)| (*value, i + 1)).collect();
        // Equal elements keep their order in both directions.
        pairs.sort_by(
            |(a, _), (b, _)| if descending { ascending(*b, *a) } else { ascending(*a, *b) },
        );
        out.extend(pairs);
    })?;
    let values = pairs.map(|(value, _)| *value);
    let positions = pairs.map(|(_, position)| from_size(*position));
    Ok(vec![Value::Real(Quantity { values, measure }), Value::number(positions)])
}

/// Different elements in ascending order, where each occurs first, and which
/// of them each element is. Every NaN differs from every other.
pub(super) fn unique(_: &mut Evaluator<'_>, call: &Call<'_>) -> Several {
    let Quantity { values, measure } = call.quantity(0)?;
    let mut order: Vec<usize> = (0..values.len()).collect();
    order.sort_by(|a, b| ascending(values.items()[*a], values.items()[*b]));
    let mut different: Vec<f64> = Vec::new();
    let mut first = Vec::new();
    let mut which = vec![0.0; values.len()];
    for position in order {
        let value = values.items()[position];
        if different.last() != Some(&value) {
            different.push(value);
            first.push(from_size(position + 1));
        }
        which[position] = from_size(different.len());
    }
    let row = values.dims()[0] == 1 && values.is_matrix() && values.len() != 1;
    let different = if row {
        Array::row(different)
    } else if values.dims() == [0, 0] {
        Array::build(vec![0, 0], different)
    } else {
        Array::column(different)
    };
    Ok(vec![
        Value::Real(Quantity { values: different, measure }),
        Value::number(Array::column(first)),
        Value::number(Array::column(which)),
    ])
}

/// Positions of elements that are not zero.
pub(super) fn find(_: &mut Evaluator<'_>, call: &Call<'_>) -> Several {
    let truth = present(call, true)?;
    let mut found: Vec<usize> = (0..truth.len()).filter(|i| truth.items()[*i]).collect();
    if call.len() > 1 {
        let count = usize::try_from(call.integer(1)?).ok().filter(|count| *count > 0);
        let count = count.ok_or_else(|| call.wrong(1, "a positive whole number"))?;
        let side = if call.len() > 2 { call.text(2)? } else { "first".to_owned() };
        match side.as_str() {
            "first" => found.truncate(count),
            "last" => drop(found.drain(..found.len().saturating_sub(count))),
            _ => return Err(call.option(2, &side)),
        }
    }
    let shaped = |numbers: Vec<f64>| {
        let nothing = truth.dims() == [0, 0] || (truth.len() == 1 && numbers.is_empty());
        Value::number(if nothing {
            Array::build(vec![0, 0], numbers)
        } else if truth.is_matrix() && truth.size(0) == 1 && truth.len() != 1 {
            Array::row(numbers)
        } else {
            Array::column(numbers)
        })
    };
    if call.outputs == 1 {
        return Ok(vec![shaped(found.iter().map(|i| from_size(i + 1)).collect())]);
    }
    let rows = truth.size(0);
    Ok(vec![
        shaped(found.iter().map(|i| from_size(i % rows + 1)).collect()),
        shaped(found.iter().map(|i| from_size(i / rows + 1)).collect()),
    ])
}
