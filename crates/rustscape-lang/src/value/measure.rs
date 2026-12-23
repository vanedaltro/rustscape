//! Units of values, and how operations combine them.

use std::fmt;
use std::sync::LazyLock;

use rustscape_units::{Base, Dimension, Ratio, Registry, Temperature, Unit};

use super::array::Array;
use super::evaluator::Evaluator;
use super::problem::Problem;

/// How numbers are to be read: their unit and, for a unit such as `degC`,
/// whether they are points on the scale or intervals.
#[derive(Debug, Clone, PartialEq)]
pub struct Measure {
    unit: Unit,
    temperature: Temperature,
}

impl Measure {
    /// Without a unit.
    #[must_use]
    pub fn one() -> Self {
        Self { unit: Unit::one(), temperature: Temperature::Absolute }
    }

    /// A unit. The kind of temperature matters only if the unit has an offset.
    #[must_use]
    pub fn new(unit: Unit, temperature: Temperature) -> Self {
        let temperature = if unit.offset() == 0.0 { Temperature::Absolute } else { temperature };
        Self { unit, temperature }
    }

    /// A unit whose numbers are differences or were converted to an absolute
    /// scale, so an offset must not be applied.
    pub(crate) fn linear(unit: Unit) -> Self {
        Self::new(unit, Temperature::Difference)
    }

    /// The unit.
    #[must_use]
    pub fn unit(&self) -> &Unit {
        &self.unit
    }

    /// Whether numbers are points on the scale; meaningful only if the unit
    /// has an offset.
    #[must_use]
    pub fn temperature(&self) -> Temperature {
        self.temperature
    }

    /// Whether these are pure numbers, in any dimensionless unit.
    #[must_use]
    pub fn is_dimensionless(&self) -> bool {
        self.unit.dimension().is_none()
    }

    /// Points on a scale whose zero is not zero kelvin.
    pub(crate) fn is_point(&self) -> bool {
        self.unit.offset() != 0.0 && self.temperature == Temperature::Absolute
    }

    /// Explicitly intervals on such a scale.
    fn is_interval(&self) -> bool {
        self.unit.offset() != 0.0 && self.temperature == Temperature::Difference
    }

    fn same_scale(&self, other: &Self) -> bool {
        self.unit.scale() == other.unit.scale()
            && self.is_point() == other.is_point()
            && (!self.is_point() || self.unit.offset() == other.unit.offset())
    }

    fn describe(&self) -> String {
        let (label, base) = (self.to_string(), self.unit.dimension().to_string());
        if label == base {
            format!("has unit {label}")
        } else {
            format!("has unit {label} ({base})")
        }
    }
}

/// Writes the unit, marking temperature intervals.
impl fmt::Display for Measure {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}{}", self.unit, if self.is_interval() { " (difference)" } else { "" })
    }
}

/// Numbers that share a unit.
#[derive(Debug, Clone, PartialEq)]
pub struct Quantity {
    /// The numbers, in that unit.
    pub values: Array<f64>,
    /// The unit.
    pub measure: Measure,
}

impl Quantity {
    /// The numbers in SI units. Temperatures on a scale are in kelvin.
    #[must_use]
    pub fn to_si(&self) -> Array<f64> {
        if self.measure.unit.scale() == 1.0 && !self.measure.is_point() {
            return self.values.clone();
        }
        self.values.map(|value| self.measure.unit.to_si(*value, self.measure.temperature))
    }

    /// The numbers in another unit of the same dimension.
    pub(crate) fn converted(&self, target: &Measure) -> Array<f64> {
        if self.measure.same_scale(target) {
            return self.values.clone();
        }
        if !self.measure.is_point() && !target.is_point() {
            return self
                .values
                .map(change_of_scale(self.measure.unit.scale(), target.unit.scale()));
        }
        self.values.map(|value| {
            let si = self.measure.unit.to_si(*value, self.measure.temperature);
            target.unit.from_si(si, target.temperature)
        })
    }

    /// The same quantity on a scale that starts at zero: `degC` becomes `K`.
    pub(crate) fn linear(self) -> (Array<f64>, Unit) {
        if self.measure.is_point() {
            (self.to_si(), Unit::si(self.measure.unit.dimension()))
        } else {
            (self.values, self.measure.unit)
        }
    }
}

/// Converts numbers between units that differ by a factor.
///
/// Scales such as 0.01 are not exact, but most ratios are meant to be whole.
/// Using the whole ratio makes 7 `cm` exactly 70 `mm` and 0.07 `m`.
fn change_of_scale(from: f64, to: f64) -> impl Fn(&f64) -> f64 {
    let whole = |ratio: f64| {
        let near = ratio.round();
        (near >= 1.0 && (ratio - near).abs() <= 4.0 * f64::EPSILON * near).then_some(near)
    };
    let (up, down) = (whole(from / to), whole(to / from));
    move |value| match (up, down) {
        (Some(factor), _) => value * factor,
        (_, Some(divisor)) => value / divisor,
        _ => value * from / to,
    }
}

/// Whether a number in this unit is the number itself.
fn is_plain(unit: &Unit) -> bool {
    unit.dimension().is_none() && unit.scale() == 1.0
}

/// Units used to find out whether a unit counts cycles or angle.
static PROBES: LazyLock<Option<(Unit, Unit)>> = LazyLock::new(|| {
    let registry = Registry::standard();
    let (radian, hertz) = (registry.parse("rad").ok()?, registry.parse("Hz").ok()?);
    Some((radian, hertz.multiply(&Unit::si(Dimension::base(Base::Second)))?))
});

/// The unit after scaling by a pure number, and the factor on the numbers.
///
/// Scaling a frequency may well apply the missing `2*pi`, so its unit no
/// longer says whether it counts cycles or angle.
fn scaled(unit: &Unit) -> (Unit, f64) {
    let plain = Unit::si(unit.dimension());
    let counts = !unit.dimension().is_none()
        && PROBES.as_ref().is_some_and(|(angle, cycle)| {
            [angle, cycle].into_iter().any(|probe| {
                probe.multiply(&plain).is_some_and(|probe| unit.mixes_cycles_and_angle(&probe))
            })
        });
    if counts { (plain, unit.scale()) } else { (unit.clone(), 1.0) }
}

pub(crate) fn too_large() -> Problem {
    Problem::new("the unit of this expression has an exponent that is too large")
        .code("unit-too-large")
}

/// The unit of a product, and the factor on the product of the numbers.
pub(crate) fn product(left: &Unit, right: &Unit) -> Result<(Unit, f64), Problem> {
    if is_plain(right) {
        return Ok(scaled(left));
    }
    if is_plain(left) {
        return Ok(scaled(right));
    }
    let dimension = left.dimension().multiply(&right.dimension()).ok_or_else(too_large)?;
    Ok((Unit::si(dimension), left.scale() * right.scale()))
}

/// The unit of a quotient, and the factor on the quotient of the numbers.
pub(crate) fn quotient(left: &Unit, right: &Unit) -> Result<(Unit, f64), Problem> {
    if is_plain(right) {
        return Ok(scaled(left));
    }
    let inverse = right.dimension().power(Ratio::MINUS_ONE);
    let dimension = inverse.and_then(|inverse| left.dimension().multiply(&inverse));
    Ok((Unit::si(dimension.ok_or_else(too_large)?), left.scale() / right.scale()))
}

/// The unit of a power, and the factor on the power of the numbers.
pub(crate) fn power(unit: &Unit, exponent: f64) -> Result<(Unit, f64), Problem> {
    if is_plain(unit) || exponent == 0.0 {
        return Ok((Unit::one(), 1.0));
    }
    if exponent == 1.0 {
        return Ok((unit.clone(), 1.0));
    }
    let factor = unit.scale().powf(exponent);
    if unit.dimension().is_none() {
        return Ok((Unit::one(), factor));
    }
    let ratio = Ratio::from_f64(exponent).ok_or_else(|| {
        Problem::new("a quantity with a unit can be raised only to a simple fraction")
            .help("use `value` to get a pure number, and give the result a unit")
    })?;
    let dimension = unit.dimension().power(ratio).ok_or_else(too_large)?;
    Ok((Unit::si(dimension), factor))
}

/// Multiplies numbers by the factor that a change of unit needs.
pub(crate) fn rescale(values: Array<f64>, factor: f64) -> Array<f64> {
    if factor == 1.0 { values } else { values.map(|value| value * factor) }
}

impl Evaluator<'_> {
    /// Checks that two quantities may be added or compared. `operands` are
    /// their positions in the operation.
    pub(crate) fn commensurate(
        &mut self,
        action: &str,
        operands: (usize, usize),
        left: &Measure,
        right: &Measure,
    ) -> Result<(), Problem> {
        let about = |problem: Problem| {
            problem.on(operands.0, left.describe()).on(operands.1, right.describe())
        };
        if !left.unit.is_commensurate(&right.unit) {
            let problem = about(
                Problem::new(format!("cannot {action} `{left}` and `{right}`"))
                    .code("unit-mismatch"),
            );
            let unit = match (is_plain(&left.unit), is_plain(&right.unit)) {
                (true, false) => right,
                (false, true) => left,
                _ => return Err(problem),
            };
            return Err(problem.help(format!("give the number a unit, as in `{{1, '{unit}'}}`")));
        }
        if left.unit.mixes_cycles_and_angle(&right.unit) {
            let message =
                format!("`{left}` and `{right}` differ by a factor of 2*pi that is not applied");
            self.warn(
                about(Problem::warning(message))
                    .help("multiply the frequency by 2*pi to get an angular velocity"),
            );
        }
        Ok(())
    }

    /// Like [`Evaluator::commensurate`], for operations that need both to be
    /// points on a scale or both to be intervals.
    pub(crate) fn comparable(
        &mut self,
        action: &str,
        operands: (usize, usize),
        left: &Measure,
        right: &Measure,
    ) -> Result<(), Problem> {
        self.commensurate(action, operands, left, right)?;
        if (left.is_point() && right.is_interval()) || (left.is_interval() && right.is_point()) {
            return Err(Problem::new(format!(
                "cannot {action} a temperature and a temperature difference"
            ))
            .code("unit-mismatch")
            .on(operands.0, left.describe())
            .on(operands.1, right.describe()));
        }
        Ok(())
    }

    /// Converts two quantities to the coarser of their units.
    pub(crate) fn unify(
        &mut self,
        action: &str,
        operands: (usize, usize),
        left: &Quantity,
        right: &Quantity,
    ) -> Result<(Array<f64>, Array<f64>, Measure), Problem> {
        let (a, b) = (&left.measure, &right.measure);
        self.comparable(action, operands, a, b)?;
        let target = match (a.is_point(), b.is_point()) {
            (true, false) => a,
            (false, true) => b,
            _ if b.unit.scale() > a.unit.scale() => b,
            _ => a,
        };
        Ok((left.converted(target), right.converted(target), target.clone()))
    }

    /// Adds or, with `sign` minus one, subtracts.
    ///
    /// A temperature plus a difference is a temperature, and the difference of
    /// two temperatures is a difference. Everything else happens in kelvin,
    /// exactly as in an equation.
    pub(crate) fn additive(
        &mut self,
        action: &str,
        sign: f64,
        left: Quantity,
        right: Quantity,
    ) -> Result<Quantity, Problem> {
        self.commensurate(action, (0, 1), &left.measure, &right.measure)?;
        let (a, b) = (left.measure.clone(), right.measure.clone());
        let (left, right, measure) = match (a.is_point(), b.is_point()) {
            (true, false) => {
                let step = Measure::linear(a.unit.clone());
                (left.values, right.converted(&step), a)
            }
            (false, true) if sign > 0.0 => {
                let step = Measure::linear(b.unit.clone());
                (left.converted(&step), right.values, b)
            }
            (true, true) if sign < 0.0 => {
                let (left, right, common) = self.unify(action, (0, 1), &left, &right)?;
                (left, right, Measure::linear(common.unit))
            }
            (false, false) => {
                let (left, right, common) = self.unify(action, (0, 1), &left, &right)?;
                (left, right, Measure::linear(common.unit))
            }
            _ => {
                if a.is_point() {
                    self.warn_kelvin(&a, 0);
                } else if a.is_interval() {
                    // A difference minus a temperature has no meaning.
                    self.warn_kelvin(&b, 1);
                }
                (
                    left.to_si(),
                    right.to_si(),
                    Measure::new(Unit::si(a.unit.dimension()), Temperature::Absolute),
                )
            }
        };
        let values = self.zip(&left, &right, |a, b| a + sign * b)?;
        Ok(Quantity { values, measure })
    }

    /// Notes that a temperature is about to be used in kelvin where that is
    /// probably not what was meant.
    pub(crate) fn warn_kelvin(&mut self, measure: &Measure, operand: usize) {
        self.warn(
            Problem::warning(format!("this temperature in `{measure}` is converted to kelvin"))
                .on(operand, "is a point on the scale")
                .help("if it is a temperature difference, use a unit such as `deltadegC`"),
        );
    }
}
