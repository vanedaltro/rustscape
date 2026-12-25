//! Known units and user definitions.

use std::collections::BTreeMap;
use std::f64::consts::PI;

use crate::dimension::{Base, Dimension, Ratio};
use crate::expression::{UnitExpr, is_symbol_start};
use crate::unit::{Unit, UnitError};

/// The units that expressions may refer to.
#[derive(Debug, Clone)]
pub struct Registry {
    units: BTreeMap<String, Entry>,
}

#[derive(Debug, Clone)]
struct Entry {
    unit: Unit,
    definition: String,
}

/// Units with an exact or published conversion factor. Factors follow NIST
/// SP 811; those defined exactly are written as their definition.
const DERIVED: &[(&str, f64, &str)] = &[
    // Mass
    ("g", 1e-3, "kg"),
    ("mg", 1e-6, "kg"),
    ("t", 1e3, "kg"),
    ("lbm", 0.453_592_37, "kg"),
    ("oz", 0.453_592_37 / 16.0, "kg"),
    ("slug", 0.453_592_37 * 9.806_65 / 0.3048, "kg"),
    // Length
    ("km", 1e3, "m"),
    ("cm", 1e-2, "m"),
    ("mm", 1e-3, "m"),
    ("um", 1e-6, "m"),
    ("nm", 1e-9, "m"),
    ("in", 0.0254, "m"),
    ("ft", 0.3048, "m"),
    ("yd", 0.9144, "m"),
    ("mi", 1609.344, "m"),
    // Time
    ("ms", 1e-3, "s"),
    ("us", 1e-6, "s"),
    ("ns", 1e-9, "s"),
    ("min", 60.0, "s"),
    ("hr", 3600.0, "s"),
    ("d", 86400.0, "s"),
    // Angle; `rad` is defined separately
    ("mrad", 1e-3, "rad"),
    ("deg", PI / 180.0, "rad"),
    ("rev", 2.0 * PI, "rad"),
    ("rpm", 1.0, "rev/min"),
    // Frequency; `Hz` is defined separately
    ("kHz", 1e3, "Hz"),
    ("MHz", 1e6, "Hz"),
    ("GHz", 1e9, "Hz"),
    // Force
    ("N", 1.0, "kg*m/s^2"),
    ("mN", 1e-3, "N"),
    ("kN", 1e3, "N"),
    ("dyn", 1e-5, "N"),
    ("lbf", 0.453_592_37 * 9.806_65, "N"),
    // Energy
    ("J", 1.0, "N*m"),
    ("uJ", 1e-6, "J"),
    ("mJ", 1e-3, "J"),
    ("kJ", 1e3, "J"),
    ("MJ", 1e6, "J"),
    ("Wh", 3600.0, "J"),
    ("kWh", 3.6e6, "J"),
    ("eV", 1.602_176_634e-19, "J"),
    ("Btu_IT", 1_055.055_852_62, "J"),
    // Power
    ("W", 1.0, "J/s"),
    ("uW", 1e-6, "W"),
    ("mW", 1e-3, "W"),
    ("kW", 1e3, "W"),
    ("MW", 1e6, "W"),
    ("hp", 550.0 * 0.3048 * 0.453_592_37 * 9.806_65, "W"),
    // Apparent and reactive power, which are watts to the rules for units
    ("VA", 1.0, "W"),
    ("kVA", 1e3, "VA"),
    ("MVA", 1e6, "VA"),
    ("var", 1.0, "W"),
    ("kvar", 1e3, "var"),
    ("Mvar", 1e6, "var"),
    // Pressure
    ("Pa", 1.0, "N/m^2"),
    ("kPa", 1e3, "Pa"),
    ("MPa", 1e6, "Pa"),
    ("GPa", 1e9, "Pa"),
    ("bar", 1e5, "Pa"),
    ("mbar", 1e2, "Pa"),
    ("atm", 101_325.0, "Pa"),
    ("psi", 0.453_592_37 * 9.806_65 / (0.0254 * 0.0254), "Pa"),
    // Speed and volume
    ("mph", 1.0, "mi/hr"),
    ("kph", 1.0, "km/hr"),
    ("l", 1e-3, "m^3"),
    ("ml", 1e-6, "m^3"),
    ("gal", 231.0 * 0.0254 * 0.0254 * 0.0254, "m^3"),
    ("lpm", 1.0, "l/min"),
    ("gpm", 1.0, "gal/min"),
    // Viscosity
    ("P", 0.1, "Pa*s"),
    ("cP", 1e-3, "Pa*s"),
    ("St", 1e-4, "m^2/s"),
    ("cSt", 1e-6, "m^2/s"),
    // Light
    ("lm", 1.0, "cd"),
    ("lx", 1.0, "lm/m^2"),
    // Electrical
    ("kA", 1e3, "A"),
    ("mA", 1e-3, "A"),
    ("uA", 1e-6, "A"),
    ("nA", 1e-9, "A"),
    ("pA", 1e-12, "A"),
    ("C", 1.0, "A*s"),
    ("Ah", 3600.0, "C"),
    ("V", 1.0, "W/A"),
    ("uV", 1e-6, "V"),
    ("mV", 1e-3, "V"),
    ("kV", 1e3, "V"),
    ("Ohm", 1.0, "V/A"),
    ("mOhm", 1e-3, "Ohm"),
    ("kOhm", 1e3, "Ohm"),
    ("MOhm", 1e6, "Ohm"),
    ("S", 1.0, "A/V"),
    ("mS", 1e-3, "S"),
    ("uS", 1e-6, "S"),
    ("F", 1.0, "C/V"),
    ("mF", 1e-3, "F"),
    ("uF", 1e-6, "F"),
    ("nF", 1e-9, "F"),
    ("pF", 1e-12, "F"),
    // Magnetic
    ("Wb", 1.0, "V*s"),
    ("mWb", 1e-3, "Wb"),
    ("T", 1.0, "Wb/m^2"),
    ("mT", 1e-3, "T"),
    ("G", 1e-4, "T"),
    ("H", 1.0, "Wb/A"),
    ("mH", 1e-3, "H"),
    ("uH", 1e-6, "H"),
    ("nH", 1e-9, "H"),
    // Temperature differences
    ("deltaK", 1.0, "K"),
    ("deltadegC", 1.0, "K"),
    ("deltadegF", 5.0 / 9.0, "K"),
    ("deltadegR", 5.0 / 9.0, "K"),
    ("degR", 5.0 / 9.0, "K"),
];

impl Default for Registry {
    fn default() -> Self {
        Self::standard()
    }
}

impl Registry {
    /// The SI units and the common engineering units.
    ///
    /// # Panics
    ///
    /// Never in practice: the built-in table is covered by tests.
    #[must_use]
    pub fn standard() -> Self {
        let mut registry = Self { units: BTreeMap::new() };
        for (symbol, base) in [
            ("kg", Base::Kilogram),
            ("m", Base::Metre),
            ("s", Base::Second),
            ("A", Base::Ampere),
            ("K", Base::Kelvin),
            ("mol", Base::Mole),
            ("cd", Base::Candela),
        ] {
            registry.insert(symbol, Unit::si(Dimension::base(base)), "an SI base unit");
        }
        registry.insert("rad", Unit { angle: Ratio::ONE, ..Unit::one() }, "the SI unit of angle");
        let per_second = registry.parse("1/s").expect("valid built-in unit");
        registry.insert("Hz", Unit { cycle: Ratio::ONE, ..per_second }, "one cycle per second");
        for (symbol, factor, expression) in DERIVED {
            registry.define(symbol, *factor, expression).expect("valid built-in unit");
        }
        let kelvin = Unit::si(Dimension::base(Base::Kelvin));
        registry.insert("degC", Unit { offset: 273.15, ..kelvin.clone() }, "K, offset by 273.15");
        let fahrenheit = Unit { scale: 5.0 / 9.0, offset: 459.67 * 5.0 / 9.0, ..kelvin };
        registry.insert("degF", fahrenheit, "5/9 K, offset by 459.67 degF");
        registry
    }

    fn insert(&mut self, symbol: &str, mut unit: Unit, definition: &str) {
        symbol.clone_into(&mut unit.label);
        self.units.insert(symbol.to_owned(), Entry { unit, definition: definition.to_owned() });
    }

    /// Defines `symbol` as `factor` times `expression`.
    ///
    /// Repeating an existing definition has no effect.
    ///
    /// # Errors
    ///
    /// Fails if the symbol has another meaning, or the definition is invalid.
    pub fn define(&mut self, symbol: &str, factor: f64, expression: &str) -> Result<(), UnitError> {
        let invalid = |message: &str| UnitError::Definition {
            symbol: symbol.to_owned(),
            message: message.to_owned(),
        };
        let valid_name = symbol.starts_with(is_symbol_start)
            && symbol.chars().all(|c| is_symbol_start(c) || c.is_ascii_digit());
        if !valid_name {
            return Err(invalid(
                "a name is letters, digits and `_`, and cannot start with a digit",
            ));
        }
        if !(factor.is_finite() && factor > 0.0) {
            return Err(invalid("the factor must be positive and finite"));
        }
        let base = self.parse(expression)?;
        if base.offset != 0.0 {
            return Err(invalid("it cannot be based on a unit with an offset"));
        }
        let unit = Unit { label: symbol.to_owned(), scale: base.scale * factor, ..base };
        match self.units.get(symbol) {
            Some(existing) if existing.unit == unit => Ok(()),
            Some(existing) => Err(UnitError::Conflict {
                symbol: symbol.to_owned(),
                existing: existing.definition.clone(),
            }),
            None => {
                self.insert(symbol, unit, &format!("{factor} {expression}"));
                Ok(())
            }
        }
    }

    /// The symbols of all units in alphabetical order, each with a short text
    /// that says what it is.
    pub fn symbols(&self) -> impl Iterator<Item = (&str, &str)> {
        self.units.iter().map(|(symbol, entry)| (symbol.as_str(), entry.definition.as_str()))
    }

    /// Parses a unit expression.
    ///
    /// # Errors
    ///
    /// Returns the position of a syntax error, an unknown symbol or a
    /// misplaced offset unit.
    pub fn parse(&self, source: &str) -> Result<Unit, UnitError> {
        let expression = UnitExpr::parse(source)?;
        let unit = if let UnitExpr::Symbol(symbol) = &expression {
            self.lookup(&symbol.name, symbol.position)?.clone()
        } else {
            self.resolve(&expression)?
        };
        Ok(Unit { label: source.trim().to_owned(), ..unit })
    }

    fn lookup(&self, name: &str, position: usize) -> Result<&Unit, UnitError> {
        self.units
            .get(name)
            .map(|entry| &entry.unit)
            .ok_or_else(|| UnitError::Unknown { position, symbol: name.to_owned() })
    }

    /// Resolves part of a compound expression, where offsets have no meaning.
    fn resolve(&self, expression: &UnitExpr) -> Result<Unit, UnitError> {
        let too_large = UnitError::Exponent { position: 0 };
        match expression {
            UnitExpr::One => Ok(Unit::one()),
            UnitExpr::Symbol(symbol) => {
                let unit = self.lookup(&symbol.name, symbol.position)?;
                if unit.offset != 0.0 {
                    return Err(UnitError::Offset {
                        position: symbol.position,
                        symbol: symbol.name.clone(),
                        suggestion: format!("delta{}", symbol.name),
                    });
                }
                Ok(unit.clone())
            }
            UnitExpr::Multiply(left, right) => {
                self.resolve(left)?.multiply(&self.resolve(right)?).ok_or(too_large)
            }
            UnitExpr::Divide(left, right) => {
                let (left, right) = (self.resolve(left)?, self.resolve(right)?);
                let inverse = right.power(Ratio::MINUS_ONE);
                inverse.and_then(|inverse| left.multiply(&inverse)).ok_or(too_large)
            }
            UnitExpr::Power(base, exponent) => {
                self.resolve(base)?.power(*exponent).ok_or(too_large)
            }
        }
    }
}
