//! Arrays of any number of dimensions.

use std::fmt;

/// Items arranged in two or more dimensions, stored column by column.
///
/// A scalar is one by one. Trailing dimensions of size one are not kept.
#[derive(Debug, Clone, PartialEq)]
pub struct Array<T> {
    dims: Vec<usize>,
    items: Vec<T>,
}

impl<T> Array<T> {
    /// Creates an array, or `None` if the number of items is not the product
    /// of the sizes, a size is above `u32::MAX`, or the sizes other than zero
    /// have a product that cannot be represented.
    #[must_use]
    pub fn new(dims: Vec<usize>, items: Vec<T>) -> Option<Self> {
        let possible = dims.iter().all(|size| u32::try_from(*size).is_ok());
        // Parts of the product are needed even if there are no items.
        let fits = dims.iter().try_fold(1_usize, |count, size| count.checked_mul((*size).max(1)));
        (possible && fits.is_some() && dims.iter().product::<usize>() == items.len())
            .then(|| Self::build(dims, items))
    }

    /// Creates an array whose sizes are known to fit.
    pub(crate) fn build(mut dims: Vec<usize>, items: Vec<T>) -> Self {
        debug_assert_eq!(dims.iter().product::<usize>(), items.len());
        while dims.len() > 2 && dims.last() == Some(&1) {
            dims.pop();
        }
        while dims.len() < 2 {
            dims.push(1);
        }
        Self { dims, items }
    }

    /// One item.
    #[must_use]
    pub fn scalar(item: T) -> Self {
        Self { dims: vec![1, 1], items: vec![item] }
    }

    /// One row.
    #[must_use]
    pub fn row(items: Vec<T>) -> Self {
        Self { dims: vec![1, items.len()], items }
    }

    /// One column.
    #[must_use]
    pub fn column(items: Vec<T>) -> Self {
        Self { dims: vec![items.len(), 1], items }
    }

    /// The size of each dimension; at least two.
    #[must_use]
    pub fn dims(&self) -> &[usize] {
        &self.dims
    }

    /// The size of a dimension counted from zero; one beyond the last.
    #[must_use]
    pub fn size(&self, dimension: usize) -> usize {
        self.dims.get(dimension).copied().unwrap_or(1)
    }

    /// The items, column by column.
    #[must_use]
    pub fn items(&self) -> &[T] {
        &self.items
    }

    /// Takes the items, column by column.
    #[must_use]
    pub fn into_items(self) -> Vec<T> {
        self.items
    }

    /// Number of items.
    #[must_use]
    pub fn len(&self) -> usize {
        self.items.len()
    }

    /// Whether there are no items.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.items.is_empty()
    }

    /// The item, if there is exactly one.
    #[must_use]
    pub fn single(&self) -> Option<&T> {
        if let [item] = self.items.as_slice() { Some(item) } else { None }
    }

    /// Whether this is one row or one column, including a scalar.
    #[must_use]
    pub fn is_vector(&self) -> bool {
        self.dims.len() == 2 && self.dims.contains(&1)
    }

    /// Whether this has at most rows and columns.
    #[must_use]
    pub fn is_matrix(&self) -> bool {
        self.dims.len() == 2
    }

    /// Applies a function to each item.
    pub(crate) fn map<R>(&self, function: impl FnMut(&T) -> R) -> Array<R> {
        Array { dims: self.dims.clone(), items: self.items.iter().map(function).collect() }
    }

    /// The first dimension whose size is not one, counted from zero.
    pub(crate) fn working_dimension(&self) -> usize {
        self.dims.iter().position(|size| *size != 1).unwrap_or(0)
    }

    /// Distance between neighbours along a dimension.
    pub(crate) fn stride(&self, dimension: usize) -> usize {
        self.dims.iter().take(dimension).product()
    }
}

impl<T: Clone> Array<T> {
    /// Collects items by position into an array with the given sizes.
    pub(crate) fn gather(&self, dims: Vec<usize>, order: &[usize]) -> Self {
        Self::build(dims, order.iter().map(|position| self.items[*position].clone()).collect())
    }

    /// Replaces each line of items along a dimension by `length` new ones,
    /// which `function` appends to its second argument.
    pub(crate) fn along<R: Clone>(
        &self,
        dimension: usize,
        length: usize,
        mut function: impl FnMut(&[T], &mut Vec<R>),
    ) -> Array<R> {
        let mut dims = self.dims.clone();
        dims.resize(dims.len().max(dimension + 1), 1);
        let (stride, old) = (self.stride(dimension), dims[dimension]);
        let outer: usize = dims[dimension + 1..].iter().product();
        dims[dimension] = length;
        let mut lines = Vec::with_capacity(stride * length * outer);
        let mut line = Vec::with_capacity(old);
        for start in (0..outer).flat_map(|o| (0..stride).map(move |i| i + o * stride * old)) {
            line.clear();
            line.extend((0..old).map(|k| self.items[start + k * stride].clone()));
            function(&line, &mut lines);
        }
        let mut items = Vec::with_capacity(lines.len());
        for block in 0..outer {
            for k in 0..length {
                items.extend((0..stride).map(|i| lines[(block * stride + i) * length + k].clone()));
            }
        }
        Array::build(dims, items)
    }
}

/// Writes sizes as `2x3`.
pub(crate) struct Sizes<'a>(pub &'a [usize]);

impl fmt::Display for Sizes<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        for (position, size) in self.0.iter().enumerate() {
            write!(f, "{}{size}", if position == 0 { "" } else { "x" })?;
        }
        Ok(())
    }
}
