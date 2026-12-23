//! Reading elements of arrays. Positions count from one.

use super::array::Sizes;
use super::data::Value;
use super::evaluator::Evaluator;
use super::number::{from_size, to_integer};
use super::problem::Problem;

/// One subscript in `a(i, j)`.
#[derive(Debug, Clone, PartialEq)]
pub enum Index {
    /// A colon: everything along the dimension.
    All,
    /// Positions, or truth values that say what to keep.
    At(Value),
}

/// The value of `end` in a subscript of `value`.
///
/// `position` counts from zero and `count` is the number of subscripts. The
/// last subscript covers all remaining dimensions.
#[must_use]
pub fn end(value: &Value, position: usize, count: usize) -> Value {
    from_size(extent(value.dims(), position, count)).into()
}

/// How many positions a subscript can choose from.
fn extent(dims: &[usize], position: usize, count: usize) -> usize {
    if position < count.saturating_sub(1) {
        dims.get(position).copied().unwrap_or(1)
    } else {
        dims.iter().skip(position).product()
    }
}

impl Evaluator<'_> {
    /// The elements `value(subscripts)`.
    ///
    /// Problems count the array as operand zero, followed by the subscripts.
    ///
    /// # Errors
    ///
    /// Fails if a subscript is not a whole number from one to the size of its
    /// dimension, or the result is too large.
    pub fn index(&mut self, value: &Value, subscripts: &[Index]) -> Result<Value, Problem> {
        if subscripts.is_empty() {
            return Ok(value.clone());
        }
        let count = subscripts.len();
        let mut chosen = Vec::with_capacity(count);
        for (position, subscript) in subscripts.iter().enumerate() {
            chosen.push(positions(value, subscript, position, count)?);
        }
        if let ([subscript], [order]) = (subscripts, chosen.as_slice()) {
            let dims = linear_shape(value, subscript, order.len());
            self.reserve_copies(value, &dims)?;
            return Ok(value.gather(dims, order));
        }
        let dims: Vec<usize> = chosen.iter().map(Vec::len).collect();
        let total = self.reserve_copies(value, &dims)?;
        let mut order = vec![0];
        let mut stride = 1;
        for (position, along) in chosen.iter().enumerate() {
            let mut next = Vec::with_capacity(total.min(order.len() * along.len()));
            for offset in along {
                next.extend(order.iter().map(|base| base + offset * stride));
            }
            order = next;
            stride *= extent(value.dims(), position, count);
        }
        Ok(value.gather(dims, &order))
    }
}

/// The shape of `value(subscript)` with one subscript.
fn linear_shape(value: &Value, subscript: &Index, count: usize) -> Vec<usize> {
    let vector = |dims: &[usize]| dims.len() == 2 && dims.contains(&1);
    let Index::At(index) = subscript else {
        return vec![count, 1];
    };
    let shape = if let Value::Logical(mask) = index {
        // Truth values stand for the list of true positions.
        if mask.is_matrix() && mask.size(0) == 1 { vec![1, count] } else { vec![count, 1] }
    } else {
        index.dims().to_vec()
    };
    if vector(value.dims()) && !value.is_scalar() && vector(&shape) {
        return if value.dims()[0] == 1 { vec![1, count] } else { vec![count, 1] };
    }
    shape
}

/// The positions a subscript chooses, counted from zero.
fn positions(
    value: &Value,
    subscript: &Index,
    position: usize,
    count: usize,
) -> Result<Vec<usize>, Problem> {
    let size = extent(value.dims(), position, count);
    let Index::At(index) = subscript else {
        return Ok((0..size).collect());
    };
    let operand = position + 1;
    let outside = |found: usize| {
        let place = if count == 1 {
            format!("the array has {size} elements")
        } else {
            format!("dimension {operand} has size {size}")
        };
        Problem::new(format!("index {found} is out of range: {place}"))
            .code("index-out-of-range")
            .on(0, format!("is {}", Sizes(value.dims())))
            .on(operand, "is out of range")
    };
    if let Value::Logical(mask) = index {
        let chosen = mask.items().iter().enumerate().filter(|(_, keep)| **keep);
        return chosen.map(|(i, _)| if i < size { Ok(i) } else { Err(outside(i + 1)) }).collect();
    }
    let numbers = index.to_quantity().filter(|quantity| quantity.measure.is_dimensionless());
    let numbers = numbers.ok_or_else(|| {
        Problem::new("an index must be a number without a unit")
            .on(operand, format!("is {}", index.describe()))
    })?;
    let mut chosen = Vec::with_capacity(numbers.values.len());
    for number in numbers.to_si().items() {
        let whole = to_integer(*number).filter(|whole| *whole >= 1);
        let found = whole.and_then(|whole| usize::try_from(whole).ok()).ok_or_else(|| {
            Problem::new(format!("{number} is not an index"))
                .on(operand, "is used as an index")
                .help("an index is a whole number, and the first element has index 1")
        })?;
        if found > size {
            return Err(outside(found));
        }
        chosen.push(found - 1);
    }
    Ok(chosen)
}
