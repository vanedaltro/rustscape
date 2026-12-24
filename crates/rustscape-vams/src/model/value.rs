//! Types and values.

use std::fmt;
use std::sync::Arc;

/// The type of a variable, parameter or expression.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Type {
    /// A whole number of 32 bits with a sign.
    Integer,
    /// A floating-point number.
    Real,
    /// A text.
    String,
}

impl fmt::Display for Type {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Integer => "integer",
            Self::Real => "real",
            Self::String => "string",
        })
    }
}

/// A value that is known before the simulation.
#[derive(Debug, Clone, PartialEq)]
pub enum Value {
    /// A whole number.
    Integer(i32),
    /// A floating-point number. Only the limits of ranges can be infinite.
    Real(f64),
    /// A text.
    String(Arc<str>),
}

impl fmt::Display for Value {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Integer(value) => write!(f, "{value}"),
            Self::Real(value) => write!(f, "{value:?}"),
            Self::String(value) => write!(f, "{:?}", &**value),
        }
    }
}

/// The nearest whole number, away from zero in the middle between two.
/// Nothing if it does not fit.
#[expect(clippy::cast_possible_truncation, reason = "the range is checked")]
pub(crate) fn round(value: f64) -> Option<i32> {
    let rounded = value.round();
    let fits = rounded >= f64::from(i32::MIN) && rounded <= f64::from(i32::MAX);
    fits.then_some(rounded as i32)
}

impl Value {
    /// The type of the value.
    #[must_use]
    pub const fn ty(&self) -> Type {
        match self {
            Self::Integer(_) => Type::Integer,
            Self::Real(_) => Type::Real,
            Self::String(_) => Type::String,
        }
    }

    /// The value as a floating-point number, unless it is a text.
    #[must_use]
    pub fn real(&self) -> Option<f64> {
        match self {
            Self::Integer(value) => Some(f64::from(*value)),
            Self::Real(value) => Some(*value),
            Self::String(_) => None,
        }
    }

    /// The value as a whole number, unless it is something else.
    #[must_use]
    pub const fn integer(&self) -> Option<i32> {
        if let Self::Integer(value) = self { Some(*value) } else { None }
    }

    /// The value that a variable has before the first assignment.
    #[must_use]
    pub fn zero(ty: Type) -> Self {
        match ty {
            Type::Integer => Self::Integer(0),
            Type::Real => Self::Real(0.0),
            Type::String => Self::String("".into()),
        }
    }

    pub(crate) fn is_true(&self) -> bool {
        self.real().is_some_and(|value| value != 0.0)
    }

    /// The value in another type, as an assignment converts it. Nothing
    /// between texts and numbers and for numbers that do not fit.
    pub(crate) fn convert(&self, ty: Type) -> Option<Self> {
        match (self, ty) {
            (Self::Integer(value), Type::Real) => Some(Self::Real(f64::from(*value))),
            (Self::Real(value), Type::Integer) => round(*value).map(Self::Integer),
            _ if self.ty() == ty => Some(self.clone()),
            _ => None,
        }
    }

    /// Something that is equal for the same value only.
    pub(crate) fn key(&self) -> String {
        match self {
            Self::Real(value) => format!("r{:x}", value.to_bits()),
            _ => format!("{}{self}", if matches!(self, Self::Integer(_)) { 'i' } else { 's' }),
        }
    }
}

/// The range in the declaration of an array or bus, such as `[3:0]`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Range {
    /// The first index, which may be the larger one.
    pub first: i32,
    /// The last index.
    pub last: i32,
}

impl Range {
    /// The number of elements.
    #[must_use]
    pub fn len(self) -> usize {
        self.first.abs_diff(self.last) as usize + 1
    }

    /// Always false, since a range has at least one element.
    #[must_use]
    pub const fn is_empty(self) -> bool {
        false
    }

    /// How many elements stand before the one with an index.
    #[must_use]
    pub fn position(self, index: i32) -> Option<usize> {
        let low = self.first.min(self.last);
        let high = self.first.max(self.last);
        (low..=high).contains(&index).then(|| self.first.abs_diff(index) as usize)
    }

    /// The index of the element at a position.
    #[must_use]
    pub fn index(self, position: usize) -> i32 {
        let position = i32::try_from(position).unwrap_or(i32::MAX);
        if self.first <= self.last {
            self.first.saturating_add(position)
        } else {
            self.first.saturating_sub(position)
        }
    }
}

impl fmt::Display for Range {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "[{}:{}]", self.first, self.last)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rounds_away_from_zero() {
        for (value, rounded) in [(2.5, 3), (-2.5, -3), (0.4, 0), (-0.5, -1), (35.7, 36)] {
            assert_eq!(round(value), Some(rounded), "{value}");
        }
        for value in [3e9, -3e9, f64::NAN, f64::INFINITY] {
            assert_eq!(round(value), None, "{value}");
        }
        assert_eq!(round(2_147_483_647.4), Some(i32::MAX));
    }

    #[test]
    fn counts_positions_in_both_directions() {
        let (up, down) = (Range { first: 1, last: 4 }, Range { first: 3, last: 0 });
        assert_eq!((up.len(), down.len()), (4, 4));
        assert_eq!((up.position(1), up.position(4), up.position(5)), (Some(0), Some(3), None));
        assert_eq!((down.position(3), down.position(0)), (Some(0), Some(3)));
        assert_eq!((up.index(2), down.index(2)), (3, 1));
        assert_eq!(Range { first: i32::MIN, last: i32::MAX }.len(), 1 << 32);
    }
}
