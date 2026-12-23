//! Physical dimensions, units and conversion.
//!
//! ```
//! use rustscape_units::{Registry, Temperature};
//!
//! let units = Registry::standard();
//! let km = units.parse("km")?;
//! let m = units.parse("m")?;
//! assert_eq!(km.convert(1.0, &m, Temperature::Absolute)?, 1000.0);
//! # Ok::<(), rustscape_units::UnitError>(())
//! ```

mod dimension;
mod expression;
mod registry;
mod unit;

pub use dimension::{Base, Dimension, Ratio};
pub use expression::{Symbol, UnitExpr};
pub use registry::Registry;
pub use unit::{Temperature, Unit, UnitError};
