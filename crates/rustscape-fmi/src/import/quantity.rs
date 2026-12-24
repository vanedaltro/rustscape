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
    /// The same for the number that people see.
    display: (f64, f64),
}

impl Conversion {
    /// The base units in the order of the exponents.
    pub const BASE: [&'static str; 8] = ["kg", "m", "s", "A", "K", "mol", "cd", "rad"];

    /// Plain numbers.
    pub fn none() -> Self {
        Self {
            shown: "1".to_owned(),
            si: "1".to_owned(),
            factor: 1.0,
            offset: 0.0,
            display: (1.0, 0.0),
        }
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
        let (shown, display) = if plain(name) && REGISTRY.parse(name).is_ok_and(|own| same(&own)) {
            (name.trim().to_owned(), (1.0, 0.0))
        } else {
            (si.clone(), (factor, offset))
        };
        Some(Self { shown, si, factor, offset, display })
    }

    /// The same, but people see it in another unit, whose numbers are those of
    /// this one times `factor` plus `offset`, or `factor` divided by them.
    /// Nothing changes if rustscape means something else by the name.
    pub fn displayed(&self, name: &str, factor: f64, offset: f64, inverse: bool) -> Self {
        let same = |own: rustscape_units::Unit| {
            let close = |value: f64| {
                let expected = self.to_si(value);
                let found = own.to_si(factor * value + offset, Temperature::Absolute);
                (found - expected).abs() <= 1e-12 * expected.abs().max(self.factor.abs())
            };
            REGISTRY.parse(&self.si).is_ok_and(|si| own.is_commensurate(&si))
                && close(0.0)
                && close(1.0)
        };
        if inverse || !plain(name) || !REGISTRY.parse(name).is_ok_and(same) {
            return self.clone();
        }
        Self { shown: name.trim().to_owned(), display: (factor, offset), ..self.clone() }
    }

    /// A unit without a definition whose name rustscape knows.
    pub fn named(name: &str) -> Option<Self> {
        let unit = REGISTRY.parse(name).ok().filter(|_| plain(name))?;
        let zero = unit.to_si(0.0, Temperature::Absolute);
        let si = rustscape_units::Unit::si(unit.dimension()).to_string();
        REGISTRY.parse(&si).ok()?;
        let factor = unit.to_si(1.0, Temperature::Absolute) - zero;
        let display = (1.0, 0.0);
        Some(Self { shown: name.trim().to_owned(), si, factor, offset: zero, display })
    }

    /// The same unit for a difference of two values.
    pub fn relative(self) -> Self {
        if self.offset == 0.0 && self.display.1 == 0.0 {
            return self;
        }
        Self { shown: self.si.clone(), offset: 0.0, display: (self.factor, 0.0), ..self }
    }

    pub fn to_si(&self, value: f64) -> f64 {
        self.factor * value + self.offset
    }

    pub fn of_si(&self, value: f64) -> f64 {
        (value - self.offset) / self.factor
    }

    /// The number for the unit in which people see it.
    pub fn to_shown(&self, value: f64) -> f64 {
        self.display.0 * value + self.display.1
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
    fn people_see_the_unit_for_display() {
        let volt = Conversion::new("V", [1, 2, -3, -1, 0, 0, 0, 0], 1.0, 0.0).unwrap();
        let milli = volt.displayed("mV", 1000.0, 0.0, false);
        assert_eq!((&*milli.shown, milli.to_shown(0.25), milli.to_si(0.25)), ("mV", 250.0, 0.25));
        // Wrong factors, other dimensions and inverse units do not count.
        assert_eq!(volt.displayed("mV", 100.0, 0.0, false), volt);
        assert_eq!(volt.displayed("mA", 1000.0, 0.0, false), volt);
        assert_eq!(volt.displayed("mV", 1000.0, 0.0, true), volt);
        let kelvin = Conversion::new("K", [0, 0, 0, 0, 1, 0, 0, 0], 1.0, 0.0).unwrap();
        let celsius = kelvin.displayed("degC", 1.0, -273.15, false);
        assert!((celsius.to_shown(298.15) - 25.0).abs() < 1e-12);
        // A difference of 25 K is no temperature of -248.15 degrees Celsius.
        let own = celsius.relative();
        assert_eq!((&*own.shown, own.to_shown(25.0)), ("K", 25.0));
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
