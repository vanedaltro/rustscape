//! Functions that query or change the arrangement of elements.

use super::arguments::Call;
use crate::value::array::{Array, Sizes};
use crate::value::data::Value;
use crate::value::evaluator::Evaluator;
use crate::value::number::from_size;
use crate::value::problem::Problem;

type Computed = Result<Value, Problem>;

pub(super) fn size(_: &mut Evaluator<'_>, call: &Call<'_>) -> Result<Vec<Value>, Problem> {
    let value = &call.arguments[0];
    if call.len() == 1 {
        let dims = value.dims();
        if call.outputs == 1 {
            let sizes = dims.iter().map(|size| from_size(*size)).collect();
            return Ok(vec![Value::number(Array::row(sizes))]);
        }
        // The last result covers all remaining dimensions.
        let last = call.outputs - 1;
        let mut sizes: Vec<Value> = (0..last).map(|d| from_size(value.size(d)).into()).collect();
        sizes.push(from_size(dims.iter().skip(last).product()).into());
        return Ok(sizes);
    }
    if call.outputs > 1 {
        return Err(Problem::new("`size` of one dimension is a single value"));
    }
    Ok(vec![from_size(value.size(call.dimension(1)?)).into()])
}

pub(super) fn numel(arguments: &[Value]) -> Value {
    from_size(arguments[0].len()).into()
}

pub(super) fn length(arguments: &[Value]) -> Value {
    let value = &arguments[0];
    let longest = value.dims().iter().copied().max().unwrap_or(0);
    from_size(if value.is_empty() { 0 } else { longest }).into()
}

pub(super) fn ndims(arguments: &[Value]) -> Value {
    from_size(arguments[0].dims().len()).into()
}

pub(super) fn isempty(arguments: &[Value]) -> Value {
    arguments[0].is_empty().into()
}

pub(super) fn reshape(evaluator: &mut Evaluator<'_>, call: &Call<'_>) -> Computed {
    let value = &call.arguments[0];
    let count = value.len();
    let dims = if let Some(open) =
        (1..call.len()).find(|i| !call.has(*i)).filter(|_| call.len() > 2)
    {
        let mut dims = Vec::with_capacity(call.len() - 1);
        for index in (1..call.len()).filter(|index| *index != open) {
            if !call.has(index) {
                return Err(Problem::new("only one size of `reshape` can be left open")
                    .on(open, "is left open")
                    .on(index, "is left open too"));
            }
            dims.push(single_size(call, index)?);
        }
        let known = dims.iter().try_fold(1_usize, |product, size| product.checked_mul(*size));
        let Some(known) = known.filter(|known| *known > 0 && count.is_multiple_of(*known)) else {
            return Err(Problem::new(format!(
                "{count} elements cannot be divided evenly among the given sizes"
            ))
            .on(0, format!("is {}", Sizes(value.dims()))));
        };
        dims.insert(open - 1, count / known);
        dims
    } else {
        call.sizes(1)?
    };
    let total = dims.iter().try_fold(1_usize, |product, size| product.checked_mul(*size));
    if total != Some(count) {
        return Err(Problem::new(format!(
            "cannot arrange {count} elements as {}; the number of elements must stay the same",
            Sizes(&dims)
        ))
        .code("size-mismatch")
        .on(0, format!("is {}", Sizes(value.dims()))));
    }
    evaluator.reserve(&dims)?;
    let order: Vec<usize> = (0..count).collect();
    Ok(value.gather(dims, &order))
}

fn single_size(call: &Call<'_>, index: usize) -> Result<usize, Problem> {
    let size = call.integer(index)?;
    Ok(usize::try_from(size).unwrap_or(0))
}

pub(super) fn repmat(evaluator: &mut Evaluator<'_>, call: &Call<'_>) -> Computed {
    let value = &call.arguments[0];
    let copies = call.sizes(1)?;
    let rank = copies.len().max(value.dims().len());
    let old: Vec<usize> = (0..rank).map(|d| value.size(d)).collect();
    let dims: Vec<usize> =
        (0..rank).map(|d| old[d].saturating_mul(copies.get(d).copied().unwrap_or(1))).collect();
    evaluator.reserve_copies(value, &dims)?;
    Ok(value.gather(dims.clone(), &select(&old, &dims, |d, i| i % old[d])))
}

/// Source positions for an array of size `new`, taking along each dimension
/// the element that `choose` names.
fn select(old: &[usize], new: &[usize], choose: impl Fn(usize, usize) -> usize) -> Vec<usize> {
    let mut order = vec![0];
    let mut stride = 1;
    for (dimension, size) in new.iter().enumerate() {
        let mut next = Vec::with_capacity(order.len() * size);
        for i in 0..*size {
            let offset = choose(dimension, i) * stride;
            next.extend(order.iter().map(|base| base + offset));
        }
        order = next;
        stride *= old[dimension];
    }
    order
}

pub(super) fn cat(evaluator: &mut Evaluator<'_>, call: &Call<'_>) -> Computed {
    evaluator.concatenate(call.dimension(0)?, &call.arguments[1..]).map_err(|p| p.shifted(1))
}

pub(super) fn horzcat(evaluator: &mut Evaluator<'_>, call: &Call<'_>) -> Computed {
    evaluator.concatenate(1, call.arguments)
}

pub(super) fn vertcat(evaluator: &mut Evaluator<'_>, call: &Call<'_>) -> Computed {
    evaluator.concatenate(0, call.arguments)
}

fn flip(value: &Value, dimension: usize) -> Value {
    let dims = value.dims().to_vec();
    let order = select(&dims, &dims, |d, i| if d == dimension { dims[d] - 1 - i } else { i });
    value.gather(dims, &order)
}

pub(super) fn fliplr(arguments: &[Value]) -> Value {
    flip(&arguments[0], 1)
}

pub(super) fn flipud(arguments: &[Value]) -> Value {
    flip(&arguments[0], 0)
}

pub(super) fn circshift(_: &mut Evaluator<'_>, call: &Call<'_>) -> Computed {
    let value = &call.arguments[0];
    let dims = value.dims().to_vec();
    let mut shifts = vec![0; dims.len()];
    if call.len() == 3 {
        let (shift, dimension) = (call.integer(1)?, call.dimension(2)?);
        if let Some(target) = shifts.get_mut(dimension) {
            *target = shift;
        }
    } else if value.is_empty() || call.arguments[1].is_scalar() {
        shifts[value.working_dimension()] = call.integer(1)?;
    } else {
        let given = call.pure(1)?;
        for (dimension, number) in given.items().iter().enumerate() {
            let shift = crate::value::number::to_integer(*number).ok_or_else(|| {
                call.wrong(1, "whole numbers").on(1, format!("contains {number}"))
            })?;
            if let Some(target) = shifts.get_mut(dimension) {
                *target = shift;
            }
        }
    }
    let shifts: Vec<usize> = shifts
        .iter()
        .zip(&dims)
        .map(|(shift, size)| {
            let size = i64::try_from((*size).max(1)).unwrap_or(i64::MAX);
            usize::try_from(shift.rem_euclid(size)).unwrap_or(0)
        })
        .collect();
    let order = select(&dims, &dims, |d, i| (i + dims[d] - shifts[d]) % dims[d]);
    Ok(value.gather(dims.clone(), &order))
}

/// Builds a matrix from a diagonal, or reads the diagonal of a matrix.
pub(super) fn diag(evaluator: &mut Evaluator<'_>, call: &Call<'_>) -> Computed {
    let value = &call.arguments[0];
    let &[rows, columns] = value.dims() else {
        return Err(call.wrong(0, "a vector or a matrix"));
    };
    let offset = if call.len() > 1 { call.integer(1)? } else { 0 };
    let distance = usize::try_from(offset.unsigned_abs()).unwrap_or(usize::MAX);
    // Where the diagonal starts.
    let (row, column) = if offset < 0 { (distance, 0) } else { (0, distance) };
    if rows != 1 && columns != 1 {
        let count = rows.saturating_sub(row).min(columns.saturating_sub(column));
        let order: Vec<usize> = (0..count).map(|i| row + i + (column + i) * rows).collect();
        return Ok(value.gather(vec![count, 1], &order));
    }
    let quantity = call.quantity(0)?;
    let size = value.len().saturating_add(distance);
    let mut items = vec![0.0; evaluator.reserve(&[size, size])?];
    for (i, item) in quantity.values.items().iter().enumerate() {
        items[row + i + (column + i) * size] = *item;
    }
    if quantity.measure.is_point() {
        return Err(Problem::new("a diagonal matrix of temperatures would contain zero kelvin")
            .on(0, format!("has unit {}", quantity.measure)));
    }
    Ok(super::linear(Array::build(vec![size, size], items), quantity.measure.unit().clone()))
}
