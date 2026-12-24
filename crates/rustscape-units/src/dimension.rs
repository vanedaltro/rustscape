//! Exponents of the seven SI base units.

use std::fmt;

use serde::{Deserialize, Serialize};

/// Largest numerator or denominator of an exponent.
const LIMIT: i64 = 10_000;

/// A rational exponent in lowest terms with a positive denominator.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(try_from = "(i32, i32)", into = "(i32, i32)")]
pub struct Ratio {
    numerator: i32,
    denominator: i32,
}

impl Ratio {
    /// Zero.
    pub const ZERO: Self = Self { numerator: 0, denominator: 1 };
    /// One.
    pub const ONE: Self = Self { numerator: 1, denominator: 1 };
    /// Minus one.
    pub const MINUS_ONE: Self = Self { numerator: -1, denominator: 1 };

    /// Creates `numerator / denominator`, or `None` if the denominator is
    /// zero or the reduced fraction is unreasonably large.
    #[must_use]
    pub fn new(numerator: i64, denominator: i64) -> Option<Self> {
        if denominator == 0 {
            return None;
        }
        let (mut a, mut b) = (numerator.unsigned_abs(), denominator.unsigned_abs());
        while b != 0 {
            (a, b) = (b, a % b);
        }
        let divisor = i64::try_from(a).ok()? * denominator.signum();
        let (numerator, denominator) = (numerator / divisor, denominator / divisor);
        if numerator.abs() > LIMIT || denominator > LIMIT {
            return None;
        }
        Some(Self {
            numerator: i32::try_from(numerator).ok()?,
            denominator: i32::try_from(denominator).ok()?,
        })
    }

    /// Finds a simple fraction equal to `value`, trying denominators up to 12.
    #[must_use]
    pub fn from_f64(value: f64) -> Option<Self> {
        if !value.is_finite() {
            return None;
        }
        (1..=12_i32).find_map(|denominator| {
            let scaled = value * f64::from(denominator);
            let rounded = scaled.round();
            if (scaled - rounded).abs() > 1e-12 * rounded.abs().max(1.0) || rounded.abs() > 10_000.0
            {
                return None;
            }
            #[allow(clippy::cast_possible_truncation)]
            Self::new(rounded as i64, i64::from(denominator))
        })
    }

    /// The numerator, which carries the sign.
    #[must_use]
    pub fn numerator(self) -> i32 {
        self.numerator
    }

    /// The denominator, always positive.
    #[must_use]
    pub fn denominator(self) -> i32 {
        self.denominator
    }

    /// Whether this is zero.
    #[must_use]
    pub fn is_zero(self) -> bool {
        self.numerator == 0
    }

    /// The nearest floating-point value.
    #[must_use]
    pub fn to_f64(self) -> f64 {
        f64::from(self.numerator) / f64::from(self.denominator)
    }

    pub(crate) fn add(self, other: Self) -> Option<Self> {
        let (a, b) = (i64::from(self.numerator), i64::from(self.denominator));
        let (c, d) = (i64::from(other.numerator), i64::from(other.denominator));
        Self::new(a * d + c * b, b * d)
    }

    pub(crate) fn mul(self, other: Self) -> Option<Self> {
        Self::new(
            i64::from(self.numerator) * i64::from(other.numerator),
            i64::from(self.denominator) * i64::from(other.denominator),
        )
    }
}

impl TryFrom<(i32, i32)> for Ratio {
    type Error = String;

    fn try_from((numerator, denominator): (i32, i32)) -> Result<Self, String> {
        Self::new(numerator.into(), denominator.into())
            .ok_or_else(|| format!("invalid exponent {numerator}/{denominator}"))
    }
}

impl From<Ratio> for (i32, i32) {
    fn from(ratio: Ratio) -> Self {
        (ratio.numerator, ratio.denominator)
    }
}

/// Writes the exponent as it appears after `^`.
impl fmt::Display for Ratio {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.denominator == 1 {
            write!(f, "{}", self.numerator)
        } else {
            write!(f, "({}/{})", self.numerator, self.denominator)
        }
    }
}

/// An SI base unit.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[allow(missing_docs)]
pub enum Base {
    Kilogram,
    Metre,
    Second,
    Ampere,
    Kelvin,
    Mole,
    Candela,
}

const SYMBOLS: [&str; 7] = ["kg", "m", "s", "A", "K", "mol", "cd"];

/// The physical dimension of a quantity.
///
/// Angles are dimensionless.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Dimension([Ratio; 7]);

impl Dimension {
    /// The dimension of a pure number.
    pub const NONE: Self = Self([Ratio::ZERO; 7]);

    /// The dimension of a base unit.
    #[must_use]
    pub fn base(base: Base) -> Self {
        let mut exponents = [Ratio::ZERO; 7];
        exponents[base as usize] = Ratio::ONE;
        Self(exponents)
    }

    /// The power of a base unit.
    #[must_use]
    pub fn exponent(&self, base: Base) -> Ratio {
        self.0[base as usize]
    }

    /// Whether this is a pure number.
    #[must_use]
    pub fn is_none(&self) -> bool {
        *self == Self::NONE
    }

    /// Multiplies two dimensions; `None` if an exponent becomes too large.
    #[must_use]
    pub fn multiply(&self, other: &Self) -> Option<Self> {
        let mut result = *self;
        for (left, right) in result.0.iter_mut().zip(other.0) {
            *left = left.add(right)?;
        }
        Some(result)
    }

    /// Raises to a power; `None` if an exponent becomes too large.
    #[must_use]
    pub fn power(&self, exponent: Ratio) -> Option<Self> {
        let mut result = *self;
        for value in &mut result.0 {
            *value = value.mul(exponent)?;
        }
        Some(result)
    }
}

/// Writes SI base units, for example `kg*m^2*s^-3`.
impl fmt::Display for Dimension {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let mut separator = "";
        for (symbol, exponent) in SYMBOLS.iter().zip(self.0) {
            if exponent.is_zero() {
                continue;
            }
            write!(f, "{separator}{symbol}")?;
            if exponent != Ratio::ONE {
                write!(f, "^{exponent}")?;
            }
            separator = "*";
        }
        if separator.is_empty() { write!(f, "1") } else { Ok(()) }
    }
}
