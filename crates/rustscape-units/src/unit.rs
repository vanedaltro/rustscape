//! Units and conversion.

use std::fmt;

use serde::{Deserialize, Serialize};

use crate::dimension::{Dimension, Ratio};

/// Whether a temperature is a point on the scale or an interval.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Temperature {
    /// A point on the scale: 25 degC is 298.15 K.
    Absolute,
    /// An interval: 25 degC is 25 K.
    Difference,
}

/// A unit of measurement, defined by its relation to SI.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Unit {
    pub(crate) label: String,
    pub(crate) dimension: Dimension,
    pub(crate) scale: f64,
    pub(crate) offset: f64,
    /// Powers of an angle unit and of a cyclic frequency unit. They do not
    /// affect commensurability, only the warning about a missing factor 2*pi.
    pub(crate) angle: Ratio,
    pub(crate) cycle: Ratio,
}

impl Unit {
    /// The unit of a pure number.
    #[must_use]
    pub fn one() -> Self {
        Self::si(Dimension::NONE)
    }

    /// The coherent SI unit of a dimension.
    #[must_use]
    pub fn si(dimension: Dimension) -> Self {
        Self {
            label: dimension.to_string(),
            dimension,
            scale: 1.0,
            offset: 0.0,
            angle: Ratio::ZERO,
            cycle: Ratio::ZERO,
        }
    }

    /// The physical dimension.
    #[must_use]
    pub fn dimension(&self) -> Dimension {
        self.dimension
    }

    /// The SI value of a difference of one unit.
    #[must_use]
    pub fn scale(&self) -> f64 {
        self.scale
    }

    /// The SI value of zero on this scale; not zero only for temperatures
    /// such as degrees Celsius.
    #[must_use]
    pub fn offset(&self) -> f64 {
        self.offset
    }

    /// Whether values may be added to and compared with values in `other`.
    #[must_use]
    pub fn is_commensurate(&self, other: &Self) -> bool {
        self.dimension == other.dimension
    }

    /// Whether one unit counts cycles and the other angle, as `Hz` and
    /// `rad/s` do. Converting between them does not apply the factor 2*pi.
    #[must_use]
    pub fn mixes_cycles_and_angle(&self, other: &Self) -> bool {
        let differs = |a: &Self, b: &Self| {
            !a.cycle.is_zero() && a.angle.is_zero() && !b.angle.is_zero() && b.cycle.is_zero()
        };
        self.is_commensurate(other) && (differs(self, other) || differs(other, self))
    }

    /// Converts a value in this unit to SI.
    #[must_use]
    pub fn to_si(&self, value: f64, temperature: Temperature) -> f64 {
        match temperature {
            Temperature::Absolute => value * self.scale + self.offset,
            Temperature::Difference => value * self.scale,
        }
    }

    /// Converts an SI value to this unit.
    #[must_use]
    pub fn from_si(&self, value: f64, temperature: Temperature) -> f64 {
        match temperature {
            Temperature::Absolute => (value - self.offset) / self.scale,
            Temperature::Difference => value / self.scale,
        }
    }

    /// Converts a value in this unit to `target`.
    ///
    /// # Errors
    ///
    /// Fails if the units have different dimensions.
    pub fn convert(
        &self,
        value: f64,
        target: &Self,
        temperature: Temperature,
    ) -> Result<f64, UnitError> {
        if !self.is_commensurate(target) {
            return Err(UnitError::Incommensurate {
                left: self.to_string(),
                right: target.to_string(),
            });
        }
        if self.scale == target.scale && self.offset == target.offset {
            return Ok(value);
        }
        Ok(target.from_si(self.to_si(value, temperature), temperature))
    }

    /// The unit of a product. The result is labelled in SI base units.
    #[must_use]
    pub fn multiply(&self, other: &Self) -> Option<Self> {
        let dimension = self.dimension.multiply(&other.dimension)?;
        Some(Self {
            label: dimension.to_string(),
            dimension,
            scale: self.scale * other.scale,
            offset: 0.0,
            angle: self.angle.add(other.angle)?,
            cycle: self.cycle.add(other.cycle)?,
        })
    }

    /// The unit of a power. The result is labelled in SI base units.
    #[must_use]
    pub fn power(&self, exponent: Ratio) -> Option<Self> {
        let dimension = self.dimension.power(exponent)?;
        Some(Self {
            label: dimension.to_string(),
            dimension,
            scale: if exponent.denominator() == 1 {
                self.scale.powi(exponent.numerator())
            } else {
                self.scale.powf(exponent.to_f64())
            },
            offset: 0.0,
            angle: self.angle.mul(exponent)?,
            cycle: self.cycle.mul(exponent)?,
        })
    }
}

/// Writes the unit as the user wrote it.
impl fmt::Display for Unit {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.label)
    }
}

/// A problem with a unit. Positions are byte offsets in the unit expression.
#[derive(Debug, Clone, PartialEq, Eq)]
#[allow(missing_docs)]
pub enum UnitError {
    /// The expression is malformed.
    Syntax { position: usize, message: String },
    /// The symbol is not registered.
    Unknown { position: usize, symbol: String },
    /// A unit with an offset is part of a larger expression.
    Offset { position: usize, symbol: String, suggestion: String },
    /// An exponent is too large to be meaningful.
    Exponent { position: usize },
    /// The units have different dimensions.
    Incommensurate { left: String, right: String },
    /// The symbol already means something else.
    Conflict { symbol: String, existing: String },
    /// A user definition is not usable.
    Definition { symbol: String, message: String },
}

impl UnitError {
    /// Where in the unit expression the problem is, if it is in one.
    #[must_use]
    pub fn position(&self) -> Option<usize> {
        match self {
            Self::Syntax { position, .. }
            | Self::Unknown { position, .. }
            | Self::Offset { position, .. }
            | Self::Exponent { position } => Some(*position),
            _ => None,
        }
    }
}

impl fmt::Display for UnitError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Syntax { position, message } => {
                write!(f, "{message} at character {} of the unit", position + 1)
            }
            Self::Unknown { position, symbol } => {
                write!(f, "unknown unit `{symbol}` at character {} of the unit", position + 1)
            }
            Self::Offset { symbol, suggestion, .. } => write!(
                f,
                "`{symbol}` has an offset and cannot be part of a compound unit; \
                 use the temperature difference `{suggestion}`"
            ),
            Self::Exponent { position } => {
                write!(f, "the exponent at character {} of the unit is too large", position + 1)
            }
            Self::Incommensurate { left, right } => {
                write!(f, "`{left}` and `{right}` have different dimensions")
            }
            Self::Conflict { symbol, existing } => {
                write!(f, "unit `{symbol}` is already defined as {existing}")
            }
            Self::Definition { symbol, message } => {
                write!(f, "cannot define unit `{symbol}`: {message}")
            }
        }
    }
}

impl std::error::Error for UnitError {}
