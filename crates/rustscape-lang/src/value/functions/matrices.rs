//! Elementwise functions with units, and linear algebra.

use rustscape_units::{Ratio, Unit};

use super::arguments::Call;
use super::{complex, linear};
use crate::value::array::{Array, Sizes};
use crate::value::data::Value;
use crate::value::evaluator::{Evaluator, mismatch};
use crate::value::linear::{Factors, identity, largest_singular_value};
use crate::value::measure::{power, product, quotient, rescale};
use crate::value::number::from_size;
use crate::value::operators::transpose as swap;
use crate::value::problem::Problem;

type Computed = Result<Value, Problem>;

pub(super) fn abs(_: &mut Evaluator<'_>, call: &Call<'_>) -> Computed {
    let (values, unit) = call.linear(0)?;
    Ok(linear(values.map(|x| x.abs()), unit))
}

pub(super) fn sign(_: &mut Evaluator<'_>, call: &Call<'_>) -> Computed {
    let (values, _) = call.linear(0)?;
    Ok(Value::number(values.map(|x| if *x == 0.0 { 0.0 } else { x.signum() })))
}

pub(super) fn sqrt(_: &mut Evaluator<'_>, call: &Call<'_>) -> Computed {
    let (values, unit) = call.linear(0)?;
    if let Some(negative) = values.items().iter().find(|x| **x < 0.0) {
        return Err(complex("sqrt", *negative));
    }
    let half = Ratio::new(1, 2).and_then(|half| unit.dimension().power(half));
    let half = half.ok_or_else(|| {
        Problem::new("the unit of this square root has an exponent that is too large")
            .on(0, format!("has unit {unit}"))
    })?;
    Ok(linear(rescale(values.map(|x| x.sqrt()), unit.scale().sqrt()), Unit::si(half)))
}

/// The remainder with the sign of the first number.
///
/// It is exact, except that a multiple of a fraction such as 0.1, which is
/// itself rounded, has no remainder.
fn remainder(a: f64, b: f64) -> f64 {
    let quotient = a / b;
    let whole = quotient.round();
    let multiple = b.fract() != 0.0
        && whole != 0.0
        && (quotient - whole).abs() <= f64::EPSILON * quotient.abs();
    if multiple { 0.0 } else { a % b }
}

/// The remainder with the sign of the divisor; the first number if the divisor
/// is zero.
fn modulo(a: f64, b: f64) -> f64 {
    if b == 0.0 {
        return a;
    }
    let remainder = remainder(a, b);
    if remainder != 0.0 && (remainder < 0.0) != (b < 0.0) { remainder + b } else { remainder }
}

pub(super) fn modulus(evaluator: &mut Evaluator<'_>, call: &Call<'_>) -> Computed {
    let (a, b, unit) = call.linear_pair(evaluator)?;
    Ok(linear(evaluator.zip(&a, &b, |a, b| modulo(*a, *b))?, unit))
}

pub(super) fn rem(evaluator: &mut Evaluator<'_>, call: &Call<'_>) -> Computed {
    let (a, b, unit) = call.linear_pair(evaluator)?;
    Ok(linear(evaluator.zip(&a, &b, |a, b| remainder(*a, *b))?, unit))
}

pub(super) fn hypot(evaluator: &mut Evaluator<'_>, call: &Call<'_>) -> Computed {
    let (a, b, unit) = call.linear_pair(evaluator)?;
    Ok(linear(evaluator.zip(&a, &b, |a, b| a.hypot(*b))?, unit))
}

pub(super) fn atan2(evaluator: &mut Evaluator<'_>, call: &Call<'_>) -> Computed {
    let (a, b, _) = call.linear_pair(evaluator)?;
    Ok(Value::number(evaluator.zip(&a, &b, |a, b| a.atan2(*b))?))
}

pub(super) fn transpose(_: &mut Evaluator<'_>, call: &Call<'_>) -> Computed {
    swap(&call.arguments[0])
}

/// A square matrix of numbers and its size.
fn square(call: &Call<'_>) -> Result<(Array<f64>, Unit, usize), Problem> {
    let (values, unit) = call.linear(0)?;
    let size = values.size(0);
    if !values.is_matrix() || values.size(1) != size {
        return Err(call.wrong(0, "a square matrix").on(0, format!("is {}", Sizes(values.dims()))));
    }
    Ok((values, unit, size))
}

pub(super) fn det(evaluator: &mut Evaluator<'_>, call: &Call<'_>) -> Computed {
    let (values, unit, size) = square(call)?;
    evaluator.work(&[size, size, size])?;
    let (unit, factor) = power(&unit, from_size(size))?;
    Ok(linear(rescale(Array::scalar(Factors::new(&values).determinant()), factor), unit))
}

pub(super) fn inv(evaluator: &mut Evaluator<'_>, call: &Call<'_>) -> Computed {
    let (values, unit, size) = square(call)?;
    evaluator.work(&[size, size, size, 2])?;
    let (unit, factor) = quotient(&Unit::one(), &unit)?;
    let inverse = evaluator.solve_square(&values, &identity(size, size), 0)?;
    Ok(linear(rescale(inverse, factor), unit))
}

pub(super) fn trace(_: &mut Evaluator<'_>, call: &Call<'_>) -> Computed {
    let (values, unit, size) = square(call)?;
    let sum = (0..size).fold(0.0, |sum, i| sum + values.items()[i * (size + 1)]);
    Ok(linear(Array::scalar(sum), unit))
}

/// Sums of products along the dimension given or the first that is not one.
pub(super) fn dot(evaluator: &mut Evaluator<'_>, call: &Call<'_>) -> Computed {
    let ((mut a, left), (mut b, right)) = (call.linear(0)?, call.linear(1)?);
    let (unit, factor) = product(&left, &right)?;
    if a.is_vector() && b.is_vector() && a.len() == b.len() && call.len() < 3 {
        // A row and a column fit too.
        (a, b) = (Array::column(a.into_items()), Array::column(b.into_items()));
    }
    if a.dims() != b.dims() {
        return Err(mismatch(a.dims(), b.dims()));
    }
    let dimension = if call.len() > 2 { call.dimension(2)? } else { a.working_dimension() };
    let products = evaluator.zip(&a, &b, |a, b| a * b)?;
    if products.dims() == [0, 0] {
        return Ok(linear(Array::scalar(0.0), unit));
    }
    let sums = evaluator.along(&products, dimension, 1, |line, out| {
        out.push(line.iter().fold(0.0, |sum, value| sum + value));
    })?;
    Ok(linear(rescale(sums, factor), unit))
}

pub(super) fn cross(evaluator: &mut Evaluator<'_>, call: &Call<'_>) -> Computed {
    let ((a, left), (mut b, right)) = (call.linear(0)?, call.linear(1)?);
    let (unit, factor) = product(&left, &right)?;
    if a.is_vector() && b.is_vector() && a.len() == 3 && b.len() == 3 && call.len() < 3 {
        b = Array::build(a.dims().to_vec(), b.into_items());
    }
    if a.dims() != b.dims() {
        return Err(mismatch(a.dims(), b.dims()));
    }
    let dimension = if call.len() > 2 {
        Some(call.dimension(2)?).filter(|dimension| a.size(*dimension) == 3)
    } else {
        a.dims().iter().position(|size| *size == 3)
    };
    let dimension = dimension.ok_or_else(|| {
        Problem::new("a cross product needs a dimension of size 3")
            .on(0, format!("is {}", Sizes(a.dims())))
            .on(1, format!("is {}", Sizes(b.dims())))
    })?;
    let pairs = evaluator.zip(&a, &b, |a, b| (*a, *b))?;
    let result = evaluator.along(&pairs, dimension, 3, |line, out| {
        out.extend((0..3).map(|i| {
            let (next, last) = (line[(i + 1) % 3], line[(i + 2) % 3]);
            next.0 * last.1 - last.0 * next.1
        }));
    })?;
    Ok(linear(rescale(result, factor), unit))
}

pub(super) fn norm(evaluator: &mut Evaluator<'_>, call: &Call<'_>) -> Computed {
    let (values, unit) = call.linear(0)?;
    if !values.is_matrix() {
        return Err(call.wrong(0, "a vector or a matrix"));
    }
    let kind = match call.arguments.get(1) {
        None => 2.0,
        Some(option) => match option.as_text().filter(|_| call.has(1)).as_deref() {
            Some("fro") => {
                let sum = values.items().iter().fold(0.0_f64, |norm, x| norm.hypot(*x));
                return Ok(linear(Array::scalar(sum), unit));
            }
            Some("inf" | "Inf") => f64::INFINITY,
            Some(other) => return Err(call.option(1, other)),
            None => call.number(1)?,
        },
    };
    if kind.is_nan() {
        return Err(call.wrong(1, "a number").on(1, "is NaN"));
    }
    let result = if values.is_empty() {
        0.0
    } else if values.is_vector() {
        vector_norm(values.items(), kind)
    } else {
        matrix_norm(evaluator, call, &values, kind)?
    };
    Ok(linear(Array::scalar(result), unit))
}

fn vector_norm(items: &[f64], kind: f64) -> f64 {
    let sizes = || items.iter().map(|x| x.abs());
    let nan = items.iter().any(|x| x.is_nan());
    if nan {
        f64::NAN
    } else if kind == f64::INFINITY {
        sizes().fold(0.0, f64::max)
    } else if kind == f64::NEG_INFINITY {
        sizes().fold(f64::INFINITY, f64::min)
    } else if kind == 1.0 {
        sizes().sum()
    } else if kind == 2.0 {
        // Dividing by the largest keeps the squares in range.
        let largest = sizes().fold(0.0, f64::max);
        if largest == 0.0 || largest.is_infinite() {
            return largest;
        }
        let plain = sizes().map(|x| x * x).sum::<f64>();
        if plain.is_normal() {
            plain.sqrt()
        } else {
            largest * sizes().map(|x| (x / largest).powi(2)).sum::<f64>().sqrt()
        }
    } else {
        sizes().map(|x| x.powf(kind)).sum::<f64>().powf(1.0 / kind)
    }
}

fn matrix_norm(
    evaluator: &Evaluator<'_>,
    call: &Call<'_>,
    values: &Array<f64>,
    kind: f64,
) -> Result<f64, Problem> {
    let sums = |dimension: usize| {
        let sums = evaluator.along(values, dimension, 1, |line, out| {
            out.push(line.iter().map(|x| x.abs()).sum::<f64>());
        })?;
        // A NaN must not get lost in the comparison.
        Ok(sums.items().iter().fold(0.0_f64, |a, b| if b.is_nan() || *b > a { *b } else { a }))
    };
    if kind == 1.0 {
        sums(0)
    } else if kind == f64::INFINITY {
        sums(1)
    } else if kind == 2.0 {
        let (rows, columns) = (values.size(0), values.size(1));
        // About ten rounds of rotations of all pairs of columns.
        evaluator.work(&[rows, columns, rows.min(columns), 10])?;
        Ok(largest_singular_value(values))
    } else {
        Err(call.wrong(1, "1, 2, inf or 'fro' for a matrix").on(1, format!("is {kind}")))
    }
}
