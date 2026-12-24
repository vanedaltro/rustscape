//! Units of variables.
//!
//! The equations of rustscape are in SI units. A unit of FMI says how its own
//! numbers follow from those.

use std::fmt::Write;
use std::sync::LazyLock;

use rustscape_units::{Registry, Temperature};

static REGISTRY: LazyLock<Registry> = LazyLock::new(Registry::standard);

/// How the numbers of a variable follow from values in SI units.
#[derive(Debug, Clone, PartialEq)]
pub struct Conversion {
    /// The unit in which people see it, in the words of rustscape.
    pub shown: String,
    /// The same quantity in SI units.
    pub si: String,
    /// A value in SI units is the number times `factor` plus `offset`.
    pub factor: f64,
    pub offset: f64,
}

impl Conversion {
    /// The base units in the order of the exponents.
    pub const BASE: [&'static str; 8] = ["kg", "m", "s", "A", "K", "mol", "cd", "rad"];

    /// Plain numbers.
    pub fn none() -> Self {
        Self { shown: "1".to_owned(), si: "1".to_owned(), factor: 1.0, offset: 0.0 }
    }

    /// A unit from its definition. The name is used if rustscape means the same
    /// by it.
    pub fn new(name: &str, exponents: [i32; 8], factor: f64, offset: f64) -> Option<Self> {
        let mut si = String::new();
        for (exponent, symbol) in exponents.iter().zip(Self::BASE) {
            if *exponent == 0 {
                continue;
            }
            let _ = write!(si, "{}{symbol}", if si.is_empty() { "" } else { "*" });
            if *exponent != 1 {
                let _ = write!(si, "^{exponent}");
            }
        }
        if si.is_empty() {
            si.push('1');
        }
        let meaning = REGISTRY.parse(&si).ok()?;
        let same = |own: &rustscape_units::Unit| {
            let close = |value: f64, expected: f64| {
                (value - expected).abs() <= 1e-12 * expected.abs().max(factor.abs())
            };
            own.is_commensurate(&meaning)
                && close(own.to_si(0.0, Temperature::Absolute), offset)
                && close(own.to_si(1.0, Temperature::Absolute), factor + offset)
        };
        let shown = if plain(name) && REGISTRY.parse(name).is_ok_and(|own| same(&own)) {
            name.trim().to_owned()
        } else {
            si.clone()
        };
        Some(Self { shown, si, factor, offset })
    }

    /// A unit without a definition whose name rustscape knows.
    pub fn named(name: &str) -> Option<Self> {
        let unit = REGISTRY.parse(name).ok().filter(|_| plain(name))?;
        let zero = unit.to_si(0.0, Temperature::Absolute);
        let si = rustscape_units::Unit::si(unit.dimension()).to_string();
        REGISTRY.parse(&si).ok()?;
        let factor = unit.to_si(1.0, Temperature::Absolute) - zero;
        Some(Self { shown: name.trim().to_owned(), si, factor, offset: zero })
    }

    /// The same unit for a difference of two values.
    pub fn relative(self) -> Self {
        if self.offset == 0.0 {
            return self;
        }
        Self { shown: self.si.clone(), offset: 0.0, ..self }
    }

    pub fn to_si(&self, value: f64) -> f64 {
        self.factor * value + self.offset
    }

    pub fn of_si(&self, value: f64) -> f64 {
        (value - self.offset) / self.factor
    }

    /// The number for the unit in which people see it.
    pub fn to_shown(&self, value: f64) -> f64 {
        if self.shown == self.si { self.to_si(value) } else { value }
    }
}

/// Whether a name can stand between quotes in a text.
fn plain(name: &str) -> bool {
    name.chars().all(|c| c.is_ascii() && !c.is_ascii_control() && !matches!(c, '\'' | '"'))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn definitions_become_units() {
        let speed = Conversion::new("m/s", [0, 1, -1, 0, 0, 0, 0, 0], 1.0, 0.0).unwrap();
        assert_eq!((&*speed.shown, &*speed.si), ("m/s", "m*s^-1"));
        // Modelica writes squares like this.
        let gravity = Conversion::new("m/s2", [0, 1, -2, 0, 0, 0, 0, 0], 1.0, 0.0).unwrap();
        assert_eq!(gravity.si, "m*s^-2");
        assert!(REGISTRY.parse(&gravity.shown).is_ok());
        // 25 degrees Celsius are 298.15 K.
        let celsius = Conversion::new("degC", [0, 0, 0, 0, 1, 0, 0, 0], 1.0, 273.15).unwrap();
        assert!((celsius.to_si(25.0) - 298.15).abs() < 1e-12);
        assert!((celsius.of_si(298.15) - 25.0).abs() < 1e-12);
        assert_eq!(celsius.relative().to_si(25.0), 25.0);
        // One turn in a minute.
        let turn = std::f64::consts::TAU / 60.0;
        let rpm = Conversion::new("rpm", [0, 0, -1, 0, 0, 0, 0, 1], turn, 0.0).unwrap();
        assert!((rpm.to_si(60.0) - std::f64::consts::TAU).abs() < 1e-12);
        // A name that means something else here must not be used.
        let odd = Conversion::new("V", [0, 1, 0, 0, 0, 0, 0, 0], 0.5, 0.0).unwrap();
        assert_eq!((&*odd.shown, odd.to_shown(3.0)), ("m", 1.5));
        assert!(Conversion::new("x", [i32::MAX, 0, 0, 0, 0, 0, 0, 0], 1.0, 0.0).is_none());
    }

    #[test]
    fn common_names_need_no_definition() {
        let kilo = Conversion::named("kV").unwrap();
        assert!((kilo.to_si(2.0) - 2000.0).abs() < 1e-9);
        assert!(REGISTRY.parse(&kilo.si).unwrap().is_commensurate(&REGISTRY.parse("V").unwrap()));
        assert_eq!(Conversion::named("furlong per fortnight"), None);
        assert_eq!(Conversion::named("'V'"), None);
        assert_eq!(Conversion::none().to_si(3.0), 3.0);
    }
}
