//! Values known at compile time, and what can be computed with them.
//!
//! Declarations contain expressions such as `{2 * numel(R), 'Ohm'}` that need
//! an answer before a model exists. An [`Evaluator`] computes them, one
//! operation at a time: whoever walks the source calls it for each operator,
//! index, bracket and function call, from the inside out.
//!
//! ```
//! use rustscape_lang::value::{BinaryOperator, Evaluator, Value};
//! use rustscape_units::{Registry, Temperature};
//!
//! let units = Registry::standard();
//! let mut evaluator = Evaluator::new(&units);
//! // {[1 2 3], 'cm'} * 2
//! let row = evaluator.matrix(&[vec![1.0.into(), 2.0.into(), 3.0.into()]])?;
//! let lengths = evaluator.with_unit(&row, "cm", Temperature::Absolute)?;
//! let doubled = evaluator.binary(BinaryOperator::Multiply, &lengths, &2.0.into())?;
//! let total = evaluator.call("sum", &[doubled])?;
//! assert_eq!(evaluator.call("value", &[total, Value::characters("mm")])?, Value::from(120.0));
//! # Ok::<(), rustscape_lang::value::Problem>(())
//! ```
//!
//! Failures are [`Problem`]s, which say what is wrong with which operand. Only
//! the caller knows where the operands were written, so it turns a problem
//! into a diagnostic with [`Problem::locate`].

mod array;
mod concatenate;
mod data;
mod evaluator;
mod functions;
mod guide;
mod index;
mod linear;
pub(crate) mod measure;
mod number;
mod operators;
mod problem;
mod range;

pub use array::Array;
pub use data::{Member, Value};
pub use evaluator::{DEFAULT_ELEMENT_LIMIT, Evaluator};
pub use functions::{
    Function, Group, Lowering, TimeOperator, UnitRule, Varying, function, functions, suggest,
    time_operator, time_operators,
};
pub use guide::guide;
pub use index::{Index, end};
pub use measure::{Measure, Quantity};
pub use operators::{BinaryOperator, UnaryOperator};
pub use problem::Problem;

pub(crate) use functions::one_in;
pub(crate) use number::{from_size, to_integer, to_size};
