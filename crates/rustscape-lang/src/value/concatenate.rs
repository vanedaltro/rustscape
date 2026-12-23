//! Brackets: joining values into arrays.

use super::array::{Array, Sizes};
use super::data::Value;
use super::evaluator::Evaluator;
use super::measure::{Measure, Quantity};
use super::operators::{numeric, strings};
use super::problem::Problem;

impl Evaluator<'_> {
    /// The array `[a b; c d]`, from rows of elements that may be arrays.
    ///
    /// Problems count the elements in source order.
    ///
    /// # Errors
    ///
    /// Fails if sizes, units or kinds do not fit.
    pub fn matrix(&mut self, rows: &[Vec<Value>]) -> Result<Value, Problem> {
        let elements: Vec<Value> = rows.iter().flatten().cloned().collect();
        let elements = self.harmonise(&elements)?;
        let mut parts = Vec::with_capacity(rows.len());
        let mut start = 0;
        for row in rows {
            let part = &elements[start..start + row.len()];
            parts.push(self.join(1, part, |i| start + i)?);
            start += row.len();
        }
        // A row is blamed on its first element.
        let first: Vec<usize> = rows
            .iter()
            .scan(0, |start, row| {
                *start += row.len();
                Some(*start - row.len())
            })
            .collect();
        self.join(0, &parts, |i| first[i])
    }

    /// Joins values along a dimension, counted from zero.
    ///
    /// # Errors
    ///
    /// Fails if sizes, units or kinds do not fit.
    pub fn concatenate(&mut self, dimension: usize, parts: &[Value]) -> Result<Value, Problem> {
        Self::check_dimension(dimension)?;
        let parts = self.harmonise(parts)?;
        self.join(dimension, &parts, |i| i)
    }

    /// Converts all parts to one kind and unit: those of the first part that
    /// is not empty.
    fn harmonise(&mut self, parts: &[Value]) -> Result<Vec<Value>, Problem> {
        // Next to strings, empty text is an empty string and not nothing.
        let strung = parts.iter().any(|part| matches!(part, Value::Strings(_)));
        let nothing = |value: &Value| {
            value.dims() == [0, 0] && !(strung && matches!(value, Value::Characters(_)))
        };
        let kind = |value: &Value| match value {
            Value::Real(_) | Value::Logical(_) => 0,
            Value::Characters(_) | Value::Strings(_) => 1,
            Value::Members(_) => 2,
        };
        let used: Vec<usize> = (0..parts.len()).filter(|i| !nothing(&parts[*i])).collect();
        let Some(&first) = used.first() else {
            return Ok(parts.to_vec());
        };
        for &other in &used {
            let (a, b) = (&parts[first], &parts[other]);
            let foreign = match (a, b) {
                (Value::Members(a), Value::Members(b)) => {
                    let name = |array: &Array<super::data::Member>| {
                        array.items().first().map(|member| member.enumeration.clone())
                    };
                    name(a).zip(name(b)).is_some_and(|(a, b)| a != b)
                }
                _ => kind(a) != kind(b),
            };
            if foreign {
                return Err(Problem::new("cannot put values of different kinds in one array")
                    .on(first, format!("is {}", a.describe()))
                    .on(other, format!("is {}", b.describe())));
            }
        }
        let any = |test: fn(&Value) -> bool| used.iter().any(|i| test(&parts[*i]));
        let numbers = any(|value| matches!(value, Value::Real(_)));
        let text = any(|value| matches!(value, Value::Strings(_)));
        let measure = parts[first].to_quantity().map_or_else(Measure::one, |q| q.measure);
        let mut result = parts.to_vec();
        for &i in &used {
            if numbers {
                let quantity = numeric(&parts[i], i)?;
                self.comparable("put in one array", (first, i), &measure, &quantity.measure)?;
                let values = quantity.converted(&measure);
                result[i] = Value::Real(Quantity { values, measure: measure.clone() });
            } else if text {
                result[i] = Value::Strings(strings(&parts[i], i)?);
            }
        }
        Ok(result)
    }

    /// Joins parts of one kind and unit. `operand` tells which operand a part
    /// comes from.
    fn join(
        &self,
        dimension: usize,
        parts: &[Value],
        operand: impl Fn(usize) -> usize,
    ) -> Result<Value, Problem> {
        // `[]` fits everywhere.
        let used: Vec<usize> = (0..parts.len()).filter(|i| parts[*i].dims() != [0, 0]).collect();
        let Some(&first) = used.first() else {
            return Ok(parts.first().cloned().unwrap_or_else(Value::empty));
        };
        let rank = used.iter().map(|i| parts[*i].dims().len()).fold(dimension + 1, usize::max);
        let mut dims: Vec<usize> = (0..rank).map(|d| parts[first].size(d)).collect();
        dims[dimension] = 0;
        for &i in &used {
            let part = &parts[i];
            if (0..rank).any(|d| d != dimension && part.size(d) != dims[d]) {
                let what = match dimension {
                    0 => "columns".to_owned(),
                    1 => "rows".to_owned(),
                    _ => format!("sizes outside dimension {}", dimension + 1),
                };
                return Err(Problem::new(format!("parts of this array have different {what}"))
                    .code("size-mismatch")
                    .on(operand(first), format!("is {}", Sizes(parts[first].dims())))
                    .on(operand(i), format!("is {}", Sizes(part.dims()))));
            }
            dims[dimension] = dims[dimension].saturating_add(part.size(dimension));
        }
        self.reserve(&dims)?;
        let block: usize = dims[..dimension].iter().product();
        let outer: usize = dims[dimension + 1..].iter().product();
        let mut order = Vec::new();
        for o in 0..outer {
            let mut start = 0;
            for &i in &used {
                let length = block * parts[i].size(dimension);
                order.extend(start + o * length..start + (o + 1) * length);
                start += parts[i].len();
            }
        }
        let used: Vec<&Value> = used.iter().map(|i| &parts[*i]).collect();
        Ok(chain(&used).gather(dims, &order))
    }
}

/// All elements of parts of one kind and unit, one part after the other.
fn chain(parts: &[&Value]) -> Value {
    macro_rules! column {
        ($kind:ident) => {
            Value::$kind(Array::column(
                parts
                    .iter()
                    .filter_map(
                        |part| if let Value::$kind(a) = part { Some(a.items()) } else { None },
                    )
                    .flatten()
                    .cloned()
                    .collect(),
            ))
        };
    }
    match parts.first() {
        Some(Value::Logical(_)) => column!(Logical),
        Some(Value::Characters(_)) => column!(Characters),
        Some(Value::Strings(_)) => column!(Strings),
        Some(Value::Members(_)) => column!(Members),
        Some(Value::Real(first)) => {
            let quantities = parts.iter().filter_map(|part| part.as_quantity());
            let items = quantities.flat_map(|quantity| quantity.values.items()).copied().collect();
            Value::Real(Quantity { values: Array::column(items), measure: first.measure.clone() })
        }
        None => Value::empty(),
    }
}
