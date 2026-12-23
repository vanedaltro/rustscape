//! Functions that create arrays.

use std::f64::consts::PI;

use super::arguments::Call;
use crate::value::array::Array;
use crate::value::data::Value;
use crate::value::evaluator::Evaluator;
use crate::value::linear::identity;
use crate::value::measure::Quantity;
use crate::value::number::{from_size, to_size};
use crate::value::problem::Problem;

type Computed = Result<Value, Problem>;

fn filled(evaluator: &Evaluator<'_>, call: &Call<'_>, value: f64) -> Computed {
    let dims = call.sizes(0)?;
    let count = evaluator.reserve(&dims)?;
    Ok(Value::number(Array::build(dims, vec![value; count])))
}

fn filled_logical(evaluator: &Evaluator<'_>, call: &Call<'_>, value: bool) -> Computed {
    let dims = call.sizes(0)?;
    let count = evaluator.reserve(&dims)?;
    Ok(Value::Logical(Array::build(dims, vec![value; count])))
}

pub(super) fn zeros(evaluator: &mut Evaluator<'_>, call: &Call<'_>) -> Computed {
    filled(evaluator, call, 0.0)
}

pub(super) fn ones(evaluator: &mut Evaluator<'_>, call: &Call<'_>) -> Computed {
    filled(evaluator, call, 1.0)
}

pub(super) fn infinity(evaluator: &mut Evaluator<'_>, call: &Call<'_>) -> Computed {
    filled(evaluator, call, f64::INFINITY)
}

pub(super) fn nan(evaluator: &mut Evaluator<'_>, call: &Call<'_>) -> Computed {
    filled(evaluator, call, f64::NAN)
}

pub(super) fn yes(evaluator: &mut Evaluator<'_>, call: &Call<'_>) -> Computed {
    filled_logical(evaluator, call, true)
}

pub(super) fn no(evaluator: &mut Evaluator<'_>, call: &Call<'_>) -> Computed {
    filled_logical(evaluator, call, false)
}

pub(super) fn pi(_: &[Value]) -> Value {
    PI.into()
}

/// Distance to the next larger number.
pub(super) fn eps(_: &mut Evaluator<'_>, call: &Call<'_>) -> Computed {
    if call.len() == 0 {
        return Ok(f64::EPSILON.into());
    }
    Ok(Value::number(call.pure(0)?.map(|x| {
        let size = x.abs();
        if size == f64::MAX {
            size - size.next_down()
        } else if size.is_finite() {
            size.next_up() - size
        } else {
            f64::NAN
        }
    })))
}

pub(super) fn eye(evaluator: &mut Evaluator<'_>, call: &Call<'_>) -> Computed {
    let dims = call.sizes(0)?;
    let &[rows, columns] = dims.as_slice() else {
        return Err(Problem::new("`eye` creates matrices, which have two dimensions"));
    };
    evaluator.reserve(&dims)?;
    Ok(Value::number(identity(rows, columns)))
}

/// Number of points; a negative number counts as zero.
fn points(call: &Call<'_>, default: usize) -> Result<usize, Problem> {
    if call.len() < 3 {
        return Ok(default);
    }
    let count = call.number(2)?;
    to_size(count.floor())
        .ok_or_else(|| call.wrong(2, "a finite number").on(2, format!("is {count}")))
}

/// Evenly spaced numbers that end exactly at the last one.
fn spaced(first: f64, last: f64, count: usize) -> Vec<f64> {
    let gaps = from_size(count.saturating_sub(1));
    let width = last - first;
    // Whole numbers stay whole if the division comes last.
    let direct = (width * gaps).is_finite();
    (0..count)
        .map(|i| {
            let i = from_size(i);
            if i == gaps {
                last
            } else if i == 0.0 || first == last {
                first
            } else if direct {
                first + i * width / gaps
            } else {
                first * ((gaps - i) / gaps) + last * (i / gaps)
            }
        })
        .collect()
}

pub(super) fn linspace(evaluator: &mut Evaluator<'_>, call: &Call<'_>) -> Computed {
    let (first, last, measure) = call.pair(evaluator, (0, 1))?;
    let single = |array: &Array<f64>, index: usize| {
        array.single().copied().ok_or_else(|| {
            call.wrong(index, "a single number")
                .on(index, format!("is {}", call.arguments[index].describe()))
        })
    };
    let (first, last) = (single(&first, 0)?, single(&last, 1)?);
    let count = points(call, 100)?;
    evaluator.reserve(&[1, count])?;
    Ok(Value::Real(Quantity { values: Array::row(spaced(first, last, count)), measure }))
}

pub(super) fn logspace(evaluator: &mut Evaluator<'_>, call: &Call<'_>) -> Computed {
    let (first, mut last) = (call.number(0)?, call.number(1)?);
    let count = points(call, 50)?;
    evaluator.reserve(&[1, count])?;
    // By convention, a last exponent of pi means that the last value is pi.
    if last == PI {
        last = PI.log10();
    }
    let exponents = spaced(first, last, count);
    Ok(Value::number(Array::row(exponents.iter().map(|x| 10_f64.powf(*x)).collect())))
}

/// Coordinates of a grid, each repeated along all dimensions but its own.
/// `place` gives the dimension that an axis varies along.
fn grid(
    evaluator: &Evaluator<'_>,
    call: &Call<'_>,
    rank: usize,
    place: impl Fn(usize) -> usize,
) -> Result<Vec<Value>, Problem> {
    if call.len() > 1 && call.len() < call.outputs {
        return Err(Problem::new(format!(
            "`{}` returns as many grids as it gets vectors",
            call.name
        )));
    }
    let axis = |i: usize| &call.arguments[if call.len() == 1 { 0 } else { i }];
    let mut dims = vec![1; rank];
    for i in 0..rank {
        dims[place(i)] = axis(i).len();
    }
    let count = evaluator.reserve(&dims)?;
    let mut results = Vec::with_capacity(call.outputs);
    for output in 0..call.outputs {
        evaluator.reserve_copies(axis(output), &dims)?;
        let dimension = place(output);
        let stride: usize = dims[..dimension].iter().product();
        let order: Vec<usize> = (0..count).map(|i| i / stride % dims[dimension]).collect();
        results.push(axis(output).gather(dims.clone(), &order));
    }
    Ok(results)
}

pub(super) fn meshgrid(
    evaluator: &mut Evaluator<'_>,
    call: &Call<'_>,
) -> Result<Vec<Value>, Problem> {
    let rank = call.len().max(call.outputs).max(2);
    // The first axis runs along a row, so it varies with the column.
    grid(evaluator, call, rank, |axis| if axis < 2 { 1 - axis } else { axis })
}

pub(super) fn ndgrid(
    evaluator: &mut Evaluator<'_>,
    call: &Call<'_>,
) -> Result<Vec<Value>, Problem> {
    grid(evaluator, call, call.len().max(call.outputs).max(2), |axis| axis)
}
