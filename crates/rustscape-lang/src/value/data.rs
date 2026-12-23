//! The kinds of value.

use std::sync::Arc;

use rustscape_units::Unit;

use super::array::{Array, Sizes};
use super::measure::{Measure, Quantity};

/// A member of an enumeration.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Member {
    /// Qualified name of the enumeration.
    pub enumeration: Arc<str>,
    /// Name of the member.
    pub name: Arc<str>,
    /// Its number. Members with equal numbers are aliases of each other.
    pub value: i32,
}

/// A value known at compile time. Every value is an array.
///
/// Equality of two values compares how they are represented; use the function
/// `isequal` to compare quantities in different units.
#[derive(Debug, Clone, PartialEq)]
pub enum Value {
    /// Numbers, with one unit for all of them.
    Real(Quantity),
    /// Truth values.
    Logical(Array<bool>),
    /// Characters. Text in single quotes is one row of them.
    Characters(Array<char>),
    /// Strings. Text in double quotes is one of them.
    Strings(Array<String>),
    /// Members of one enumeration.
    Members(Array<Member>),
}

/// Applies the same expression to the array of any kind of value.
macro_rules! with_array {
    ($value:expr, $array:ident => $body:expr) => {
        match $value {
            Value::Real(Quantity { values: $array, .. }) => $body,
            Value::Logical($array) => $body,
            Value::Characters($array) => $body,
            Value::Strings($array) => $body,
            Value::Members($array) => $body,
        }
    };
}

impl Value {
    /// Numbers without a unit.
    #[must_use]
    pub fn number(values: Array<f64>) -> Self {
        Self::Real(Quantity { values, measure: Measure::one() })
    }

    /// Numbers in a unit. Temperatures are points on the scale.
    #[must_use]
    pub fn quantity(values: Array<f64>, unit: Unit) -> Self {
        let measure = Measure::new(unit, rustscape_units::Temperature::Absolute);
        Self::Real(Quantity { values, measure })
    }

    /// Text in single quotes.
    #[must_use]
    pub fn characters(text: &str) -> Self {
        let characters: Vec<char> = text.chars().collect();
        Self::Characters(if characters.is_empty() {
            Array::build(vec![0, 0], characters)
        } else {
            Array::row(characters)
        })
    }

    /// Text in double quotes.
    #[must_use]
    pub fn string(text: &str) -> Self {
        Self::Strings(Array::scalar(text.to_owned()))
    }

    /// The empty array `[]`.
    #[must_use]
    pub fn empty() -> Self {
        Self::number(Array::build(vec![0, 0], Vec::new()))
    }

    /// The size of each dimension; at least two.
    #[must_use]
    pub fn dims(&self) -> &[usize] {
        with_array!(self, array => array.dims())
    }

    /// Number of elements.
    #[must_use]
    pub fn len(&self) -> usize {
        with_array!(self, array => array.len())
    }

    /// Whether there are no elements.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// Whether this is a single element.
    #[must_use]
    pub fn is_scalar(&self) -> bool {
        self.len() == 1
    }

    /// The text, if this is one string or one row of characters.
    #[must_use]
    pub fn as_text(&self) -> Option<String> {
        match self {
            Self::Strings(strings) => strings.single().cloned(),
            Self::Characters(text) if text.is_empty() || text.dims()[0] == 1 => {
                text.is_matrix().then(|| text.items().iter().collect())
            }
            _ => None,
        }
    }

    /// The numbers and their unit, if this is numeric.
    #[must_use]
    pub fn as_quantity(&self) -> Option<&Quantity> {
        if let Self::Real(quantity) = self { Some(quantity) } else { None }
    }

    /// Truth values as zero and one and members as their numbers; `None` for
    /// text.
    pub(crate) fn to_quantity(&self) -> Option<Quantity> {
        let plain = |values| Some(Quantity { values, measure: Measure::one() });
        match self {
            Self::Real(quantity) => Some(quantity.clone()),
            Self::Logical(array) => plain(array.map(|item| f64::from(u8::from(*item)))),
            Self::Members(array) => plain(array.map(|member| f64::from(member.value))),
            Self::Characters(_) | Self::Strings(_) => None,
        }
    }

    /// Collects elements by position, keeping kind and unit.
    pub(crate) fn gather(&self, dims: Vec<usize>, order: &[usize]) -> Self {
        match self {
            Self::Real(quantity) => Self::Real(Quantity {
                values: quantity.values.gather(dims, order),
                measure: quantity.measure.clone(),
            }),
            Self::Logical(array) => Self::Logical(array.gather(dims, order)),
            Self::Characters(array) => Self::Characters(array.gather(dims, order)),
            Self::Strings(array) => Self::Strings(array.gather(dims, order)),
            Self::Members(array) => Self::Members(array.gather(dims, order)),
        }
    }

    /// The first dimension whose size is not one, counted from zero.
    pub(crate) fn working_dimension(&self) -> usize {
        with_array!(self, array => array.working_dimension())
    }

    /// The size of a dimension counted from zero; one beyond the last.
    pub(crate) fn size(&self, dimension: usize) -> usize {
        self.dims().get(dimension).copied().unwrap_or(1)
    }

    /// Completes a sentence that starts with "this is", for messages.
    #[must_use]
    pub fn describe(&self) -> String {
        let (one, many) = match self {
            Self::Real(quantity) => {
                let unit = quantity.measure.to_string();
                if unit == "1" {
                    ("a number".to_owned(), "numbers".to_owned())
                } else {
                    (format!("a number with unit {unit}"), format!("numbers with unit {unit}"))
                }
            }
            Self::Logical(_) => ("a truth value".to_owned(), "truth values".to_owned()),
            Self::Characters(_) => ("text".to_owned(), "characters".to_owned()),
            Self::Strings(_) => ("text".to_owned(), "strings".to_owned()),
            Self::Members(array) => match array.items().first() {
                Some(member) => (
                    format!("a member of `{}`", member.enumeration),
                    format!("members of `{}`", member.enumeration),
                ),
                None => (String::new(), "enumeration members".to_owned()),
            },
        };
        let text = matches!(self, Self::Characters(_)) && self.dims()[0] <= 1;
        if self.is_scalar() || text {
            one
        } else {
            format!("a {} array of {many}", Sizes(self.dims()))
        }
    }
}

/// A number without a unit.
impl From<f64> for Value {
    fn from(value: f64) -> Self {
        Self::number(Array::scalar(value))
    }
}

/// A truth value.
impl From<bool> for Value {
    fn from(value: bool) -> Self {
        Self::Logical(Array::scalar(value))
    }
}

/// A member of an enumeration.
impl From<Member> for Value {
    fn from(member: Member) -> Self {
        Self::Members(Array::scalar(member))
    }
}
