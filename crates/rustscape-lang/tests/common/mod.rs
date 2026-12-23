//! Short ways to write values.
#![allow(dead_code)]

use std::sync::LazyLock;

use rustscape_lang::value::{Array, Evaluator, Member, Problem, Value};
use rustscape_units::{Registry, Temperature};

static UNITS: LazyLock<Registry> = LazyLock::new(Registry::standard);

pub fn evaluator() -> Evaluator<'static> {
    Evaluator::new(&UNITS)
}

/// Numbers in rows, as in `1 2; 3 4`.
pub fn m(text: &str) -> Value {
    let rows: Vec<Vec<f64>> = text
        .split(';')
        .map(|row| row.split_whitespace().map(|item| item.parse().unwrap()).collect())
        .collect();
    let columns = rows[0].len();
    if columns == 0 {
        return Value::empty();
    }
    let items = (0..columns).flat_map(|c| rows.iter().map(move |row| row[c])).collect();
    Value::number(Array::new(vec![rows.len(), columns], items).unwrap())
}

/// Truth values in rows of zeros and ones.
pub fn l(text: &str) -> Value {
    evaluator().call("logical", &[m(text)]).unwrap()
}

/// Numbers with a unit.
pub fn q(text: &str, unit: &str) -> Value {
    evaluator().with_unit(&m(text), unit, Temperature::Absolute).unwrap()
}

/// Temperature intervals.
pub fn dq(text: &str, unit: &str) -> Value {
    evaluator().with_unit(&m(text), unit, Temperature::Difference).unwrap()
}

/// Text in single quotes.
pub fn c(text: &str) -> Value {
    Value::characters(text)
}

/// Text in double quotes.
pub fn s(text: &str) -> Value {
    Value::string(text)
}

/// An array of any shape, column by column.
pub fn nd(dims: &[usize], items: &str) -> Value {
    let items = items.split_whitespace().map(|item| item.parse().unwrap()).collect();
    Value::number(Array::new(dims.to_vec(), items).unwrap())
}

/// An empty array with a shape.
pub fn hollow(dims: &[usize]) -> Value {
    nd(dims, "")
}

pub fn member(enumeration: &str, name: &str, value: i32) -> Value {
    Member { enumeration: enumeration.into(), name: name.into(), value }.into()
}

pub fn call(name: &str, arguments: &[Value]) -> Result<Value, Problem> {
    evaluator().call(name, arguments)
}

/// Whether kinds, sizes and units are equal and numbers agree to `relative`.
/// NaN agrees with NaN.
pub fn agree(a: &Value, b: &Value, relative: f64) -> bool {
    let (Some(x), Some(y)) = (a.as_quantity(), b.as_quantity()) else {
        return a == b;
    };
    a.dims() == b.dims()
        && x.measure.unit().is_commensurate(y.measure.unit())
        && x.to_si().items().iter().zip(y.to_si().items()).all(|(x, y)| {
            x == y || (x.is_nan() && y.is_nan()) || (x - y).abs() <= relative * x.abs().max(y.abs())
        })
}

#[track_caller]
pub fn assert_agree(found: &Value, expected: &Value) {
    assert!(agree(found, expected, 1e-14), "found {found:?}\nexpected {expected:?}");
}
