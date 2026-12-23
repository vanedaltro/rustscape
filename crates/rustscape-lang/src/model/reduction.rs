//! Functions that combine elements along a dimension.

use rustscape_ir::{BinaryOp, Expr, ExprKind};
use rustscape_units::{Ratio, Unit};

use super::lowering::{Call, Lowered, combined};
use super::term::{Run, number, quantity};
use crate::value::{Array, Problem, Value, from_size, to_size};

/// Elements that a function with one sum for each element accepts.
const LINEAR_LIMIT: usize = 1000;

/// `sum`, `prod`, `any`, `all`, `min` and `max`.
pub(super) fn fold(call: &mut Call<'_>, op: BinaryOp) -> Lowered {
    let logical = matches!(op, BinaryOp::And | BinaryOp::Or);
    let extreme = matches!(op, BinaryOp::Minimum | BinaryOp::Maximum);
    if extreme && call.operands.len() == 2 {
        return call.pairwise(op, (0, 1));
    }
    let (items, unit) = if logical {
        (call.truths(0)?, None)
    } else {
        call.numbers(0).map(|(i, u)| (i, Some(u)))?
    };
    // The evaluator reads the other arguments and finds the resulting size.
    let mut arguments = vec![Value::number(items.map(|_| 1.0))];
    for index in 1..call.operands.len() {
        arguments.push(call.value(index)?);
    }
    let like = call.evaluator.call(call.name, &arguments)?;
    if items.is_empty() {
        let like = Run::constants(&like, call.origin);
        let (numbers, _) =
            like.ok_or_else(|| Problem::new("an empty array"))?.into_numbers(call.origin);
        return Ok(match unit {
            None => Run { items: numbers.map(|x| compare_zero(call, x)), unit: None },
            Some(unit) if op == BinaryOp::Multiply && unit.dimension().is_none() => {
                Run { items: numbers, unit: Some(Unit::one()) }
            }
            Some(unit) => {
                let zero = quantity(0.0, &unit, call.origin);
                Run { items: numbers.map(|_| zero.clone()), unit: Some(unit) }
            }
        });
    }
    let option = arguments.last().filter(|_| arguments.len() > 1);
    let lines: Vec<Vec<Expr>> = if option.and_then(Value::as_text).is_some() {
        vec![items.items().to_vec()]
    } else {
        let given = option.and_then(Value::to_quantity).and_then(|q| q.to_si().single().copied());
        let dimension = given.and_then(to_size).map_or(items.working_dimension(), |d| d.max(1) - 1);
        lines(&items, dimension)
    };
    let length = lines.first().map_or(0, Vec::len);
    let unit = match unit {
        Some(unit) if op == BinaryOp::Multiply && length != 1 => {
            let count = i32::try_from(length).ok().and_then(|n| Ratio::from_f64(f64::from(n)));
            let dimension = count.and_then(|count| unit.dimension().power(count));
            Some(dimension.map(Unit::si).ok_or_else(super::lowering::too_large)?)
        }
        other => other,
    };
    let joined: Option<Vec<Expr>> = lines.iter().map(|line| call.join(op, line)).collect();
    let joined = joined.unwrap_or_default();
    Array::new(like.dims().to_vec(), joined)
        .map(|items| Run { items, unit })
        .ok_or_else(|| Problem::new(format!("`{}` cannot be used in this way here", call.name)))
}

fn compare_zero(call: &Call<'_>, x: &Expr) -> Expr {
    call.binary(BinaryOp::NotEqual, x, &number(0.0, call.origin))
}

/// The lines of elements along a dimension.
fn lines(items: &Array<Expr>, dimension: usize) -> Vec<Vec<Expr>> {
    let along = items.along(dimension, 1, |line, out: &mut Vec<Vec<Expr>>| out.push(line.to_vec()));
    along.into_items()
}

/// `cumsum`, `movsum` and `diff`: each result is a sum of elements with fixed
/// factors, which the evaluator finds by trying one element after the other.
pub(super) fn linear(call: &mut Call<'_>) -> Lowered {
    let (items, unit) = call.numbers(0)?;
    if items.len() > LINEAR_LIMIT {
        let message = format!("`{}` of values that vary takes at most {LINEAR_LIMIT}", call.name);
        return Err(Problem::new(message).on(0, format!("has {} elements", items.len())));
    }
    let mut arguments = vec![Value::empty()];
    for index in 1..call.operands.len() {
        arguments.push(call.value(index)?);
    }
    let mut sums: Vec<Vec<Expr>> = Vec::new();
    let mut dims = Vec::new();
    for chosen in 0..=items.len() {
        // The last round has only zeros and finds the size of empty results.
        let mut one = vec![0.0; items.len()];
        if let Some(chosen) = one.get_mut(chosen) {
            *chosen = 1.0;
        }
        arguments[0] = Value::number(Array::build(items.dims().to_vec(), one));
        let result = call.evaluator.call(call.name, &arguments)?;
        let factors = result.to_quantity().map(|q| q.values.into_items()).unwrap_or_default();
        dims = result.dims().to_vec();
        sums.resize(factors.len(), Vec::new());
        for (sum, factor) in sums.iter_mut().zip(factors) {
            if factor == 1.0 {
                sum.push(items.items()[chosen].clone());
            } else if factor != 0.0 {
                let factor = number(factor, call.origin);
                sum.push(call.binary(BinaryOp::Multiply, &factor, &items.items()[chosen]));
            }
        }
    }
    let zero = quantity(0.0, &unit, call.origin);
    let sum = |terms: &Vec<Expr>| call.join(BinaryOp::Add, terms).unwrap_or_else(|| zero.clone());
    Ok(Run { items: Array::build(dims, sums.iter().map(sum).collect()), unit: Some(unit) })
}

/// The numbers of an operand without their values, for finding sizes.
fn like(items: &Array<Expr>) -> Value {
    Value::number(items.map(|_| 1.0))
}

/// Arguments for the evaluator that have the right sizes, and the dimension if
/// one is given.
fn sized(call: &mut Call<'_>, a: &Array<Expr>, b: &Array<Expr>) -> Result<Value, Problem> {
    let mut arguments = vec![like(a), like(b)];
    if call.operands.len() > 2 {
        arguments.push(call.value(2)?);
    }
    call.evaluator.call(call.name, &arguments)
}

/// The dimension given as third argument, or the default.
fn dimension(call: &mut Call<'_>, default: usize) -> Result<usize, Problem> {
    if call.operands.len() < 3 {
        return Ok(default);
    }
    let given = call.value(2)?.to_quantity().and_then(|q| q.to_si().single().copied());
    Ok(given.and_then(to_size).map_or(default, |d| d.max(1) - 1))
}

/// `sum(a .* b)`
pub(super) fn dot(call: &mut Call<'_>) -> Lowered {
    let ((a, left), (b, right)) = (call.numbers(0)?, call.numbers(1)?);
    let unit = combined(&left, &right, Ratio::ONE)?;
    let result = sized(call, &a, &b)?;
    // Two vectors may lie in different directions.
    let (a, b) = if a.is_vector() && b.is_vector() && call.operands.len() == 2 {
        (Array::column(a.into_items()), Array::column(b.into_items()))
    } else {
        (a, b)
    };
    let default = a.working_dimension();
    let along = dimension(call, default)?;
    let products = call.zip(BinaryOp::Multiply, &a, &b)?;
    let zero = quantity(0.0, &unit, call.origin);
    let sum = |line: Vec<Expr>| call.join(BinaryOp::Add, &line).unwrap_or_else(|| zero.clone());
    let items: Vec<Expr> = if products.is_empty() {
        vec![zero.clone(); result.len()]
    } else {
        lines(&products, along).into_iter().map(sum).collect()
    };
    Array::new(result.dims().to_vec(), items)
        .map(|items| Run { items, unit: Some(unit) })
        .ok_or_else(|| Problem::new("`dot` cannot be used in this way here"))
}

/// The vector product along a dimension of size three.
pub(super) fn cross(call: &mut Call<'_>) -> Lowered {
    let ((a, left), (b, right)) = (call.numbers(0)?, call.numbers(1)?);
    let unit = combined(&left, &right, Ratio::ONE)?;
    let result = sized(call, &a, &b)?;
    let default = a.dims().iter().position(|size| *size == 3).unwrap_or(0);
    let along = dimension(call, default)?;
    // The result has the size of the arguments, or of the first of two vectors.
    let stride: usize = result.dims().iter().take(along).product();
    let vectors = a.is_vector() && b.is_vector();
    let stride = if vectors { 1 } else { stride };
    let element = |position: usize| {
        let place = (position / stride) % 3;
        let base = position - place * stride;
        let (one, two) = (base + (place + 1) % 3 * stride, base + (place + 2) % 3 * stride);
        let product =
            |i: usize, j: usize| call.binary(BinaryOp::Multiply, &a.items()[i], &b.items()[j]);
        call.binary(BinaryOp::Subtract, &product(one, two), &product(two, one))
    };
    let items = (0..result.len()).map(element).collect();
    Ok(Run { items: Array::build(result.dims().to_vec(), items), unit: Some(unit) })
}

/// `nozc(x)`: the same value, whose jumps do not interrupt the solver.
pub(super) fn quiet(call: &mut Call<'_>) -> Lowered {
    let run = call.run(0)?;
    let items = run
        .items
        .map(|item| call.node(ExprKind::Unary(rustscape_ir::UnaryOp::Quiet, item.clone())));
    Ok(Run { items, unit: run.unit.clone() })
}

/// Positions counted from zero, for the evaluator to choose from.
pub(super) fn positions(dims: &[usize]) -> Value {
    let count = dims.iter().product();
    Value::number(Array::build(dims.to_vec(), (0..count).map(from_size).collect()))
}
