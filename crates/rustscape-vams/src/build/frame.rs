//! Variables of the statements that are being run.

use std::rc::Rc;

use super::number::Num;
use crate::model::{Body, Function, Parameter, Value, VariableId};

/// The values of all variables, each with all of its elements. In a module,
/// those of its branches follow.
pub(super) type Env = Vec<Rc<Vec<Num>>>;

/// The statements of a module, function or paramset with their variables.
pub(super) struct Frame<'a> {
    pub body: &'a Body,
    pub parameters: &'a [Parameter],
    pub functions: &'a [Function],
    pub env: Env,
    /// The variable with the result of a function.
    pub result: Option<VariableId>,
    /// The variables of the module that a paramset sees.
    pub outer: Option<Env>,
}

/// Something that every value has only once.
pub(super) type Texts<'t> = &'t mut dyn FnMut(&str) -> f64;

/// A value of the program as a number. Texts are numbered.
pub(super) fn number(value: &Value, texts: Texts<'_>) -> f64 {
    match value {
        Value::Integer(value) => f64::from(*value),
        Value::Real(value) => *value,
        Value::String(text) => texts(text),
    }
}
