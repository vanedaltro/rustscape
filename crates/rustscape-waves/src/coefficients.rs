//! What a solver for potential flow has computed for bodies in waves.

use std::fmt;

use rustscape_ir::Diagnostic;

use crate::numbers::{Complex, Matrix};
use crate::{unusable, wave_number};

/// One of the six motions of a rigid body, and the force or moment along it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Motion {
    /// Along `x`.
    Surge,
    /// Along `y`.
    Sway,
    /// Along `z`, up.
    Heave,
    /// About `x`.
    Roll,
    /// About `y`.
    Pitch,
    /// About `z`.
    Yaw,
}

/// All motions in the order of rows and columns.
pub const MOTIONS: [Motion; 6] =
    [Motion::Surge, Motion::Sway, Motion::Heave, Motion::Roll, Motion::Pitch, Motion::Yaw];

impl Motion {
    /// Its place in the order of all motions, from zero.
    #[must_use]
    pub fn index(self) -> usize {
        self as usize
    }

    /// Whether it is a turn.
    #[must_use]
    pub fn turns(self) -> bool {
        self >= Self::Roll
    }

    /// Its name, such as `heave`.
    #[must_use]
    pub fn name(self) -> &'static str {
        ["surge", "sway", "heave", "roll", "pitch", "yaw"][self.index()]
    }

    /// The motion with a name.
    #[must_use]
    pub fn find(name: &str) -> Option<Self> {
        MOTIONS.into_iter().find(|own| own.name().eq_ignore_ascii_case(name.trim()))
    }
}

impl fmt::Display for Motion {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.name())
    }
}

/// One floating or fixed body.
#[derive(Debug, Clone, PartialEq)]
pub struct Body {
    /// Its name in the file.
    pub name: String,
    /// The motions that the file has. All coefficients of others are zero.
    pub motions: [bool; 6],
    /// The point about which moments and turns are taken, if the file says it.
    pub reference: Option<[f64; 3]>,
    /// The volume of the water that it displaces at rest, in cubic metres.
    pub volume: Option<f64>,
    /// The centre of this volume.
    pub centre_of_buoyancy: Option<[f64; 3]>,
    /// The centre of mass that the file assumes.
    pub centre_of_gravity: Option<[f64; 3]>,
    /// Force for each metre or radian of motion. It includes the weight of a body
    /// that floats at rest and has its centre of mass where the file says.
    pub stiffness: Option<Matrix>,
}

impl Body {
    pub(crate) fn new(name: String) -> Self {
        Self {
            name,
            motions: [true; 6],
            reference: None,
            volume: None,
            centre_of_buoyancy: None,
            centre_of_gravity: None,
            stiffness: None,
        }
    }
}

/// Wave forces: for each direction, for each row, for each frequency.
pub(crate) type Forces = Vec<Vec<Vec<Complex>>>;

/// The coefficients of one or more bodies over frequency and direction.
///
/// Matrices have six rows and six columns for each body, in the order of the
/// bodies. A row stands for a force or moment, and a column for a motion. Who
/// changes the lists has to keep their lengths in agreement.
#[derive(Debug, Clone, PartialEq)]
pub struct Coefficients {
    /// The program that computed them, as far as the file says.
    pub source: String,
    /// The density of the water in kg/m^3.
    pub density: f64,
    /// Gravity in m/s^2.
    pub gravity: f64,
    /// The depth of the water in metres; infinite for deep water.
    pub depth: f64,
    /// The bodies.
    pub bodies: Vec<Body>,
    /// Angular frequencies in rad/s, which grow.
    pub frequencies: Vec<f64>,
    /// The directions in which waves travel in radians, which grow.
    pub directions: Vec<f64>,
    /// The added mass at each frequency.
    pub added_mass: Vec<Matrix>,
    /// The damping at each frequency.
    pub damping: Vec<Matrix>,
    /// The added mass at infinite frequency, if the file has it.
    pub added_mass_infinite: Option<Matrix>,
    /// The added mass at frequency zero, if the file has it.
    pub added_mass_zero: Option<Matrix>,
    /// The force of a wave with an amplitude of one metre:
    /// `excitation[direction][row][frequency]`. The [crate](crate) says what the
    /// angle means.
    pub excitation: Vec<Vec<Vec<Complex>>>,
    /// The part of it that the undisturbed wave causes, if the file has it.
    pub froude_krylov: Option<Vec<Vec<Vec<Complex>>>>,
}

impl Coefficients {
    /// The row and column of a motion of a body.
    #[must_use]
    pub fn place(body: usize, motion: Motion) -> usize {
        6 * body + motion.index()
    }

    /// How a message names a row, such as `heave of float`.
    #[must_use]
    pub fn name(&self, place: usize) -> String {
        let motion = MOTIONS[place % 6];
        match self.bodies.get(place / 6) {
            Some(body) if self.bodies.len() > 1 => format!("{motion} of {}", body.name),
            _ => motion.to_string(),
        }
    }

    /// Whether the file has this row.
    #[must_use]
    pub fn has(&self, place: usize) -> bool {
        self.bodies.get(place / 6).is_some_and(|body| body.motions[place % 6])
    }

    /// The number of the body with a name or, counted from one, a number.
    ///
    /// # Errors
    /// Fails if there is none.
    pub fn body(&self, name: &str) -> Result<usize, Diagnostic> {
        let named = self.bodies.iter().position(|body| body.name == name);
        let counted = || name.parse::<usize>().ok()?.checked_sub(1);
        named.or_else(counted).filter(|body| *body < self.bodies.len()).ok_or_else(|| {
            let all: Vec<_> = self.bodies.iter().map(|body| body.name.as_str()).collect();
            unusable(format!("there is no body `{name}`; the file has {}", all.join(", ")))
        })
    }

    /// The values of an element of the damping over all frequencies.
    pub(crate) fn series(list: &[Matrix], row: usize, column: usize) -> Vec<f64> {
        list.iter().map(|own| own[(row, column)]).collect()
    }

    /// The complex force of a wave with an amplitude of one metre, between the
    /// frequencies and directions of the table.
    ///
    /// Between two values, the force is taken along a straight line in the
    /// complex plane, after the way of the wave to the body was taken out.
    ///
    /// # Errors
    /// Fails outside the table: what a body does there is not known.
    pub fn wave_force(
        &self,
        place: usize,
        frequency: f64,
        direction: f64,
    ) -> Result<Complex, Diagnostic> {
        if self.directions.is_empty() {
            return Err(unusable("the file has no wave forces"));
        }
        let list = &self.frequencies;
        let outside = || {
            unusable(format!(
                "there is no wave force at {frequency:.4} rad/s: the table has {:.4} to {:.4} rad/s",
                list.first().copied().unwrap_or(f64::NAN),
                list.last().copied().unwrap_or(f64::NAN),
            ))
        };
        if place >= 6 * self.bodies.len() {
            return Err(unusable("there is no such body"));
        }
        let (low, part) = between(list, frequency).ok_or_else(outside)?;
        let [(first, first_part), (second, second_part)] = self.beside(direction)?;
        let own = |heading: usize| -> Complex {
            let row = &self.excitation[heading][place];
            let at = |index: usize| {
                let way = self.way(place / 6, list[index], self.directions[heading]);
                row[index] * Complex::polar(1.0, way)
            };
            if part == 0.0 { at(low) } else { at(low).times(1.0 - part) + at(low + 1).times(part) }
        };
        let mut force = own(first).times(first_part);
        if second_part > 0.0 {
            force = force + own(second).times(second_part);
        }
        Ok(force * Complex::polar(1.0, -self.way(place / 6, frequency, direction)))
    }

    /// The angle by which a wave comes later to a body than to the origin.
    pub(crate) fn way(&self, body: usize, frequency: f64, direction: f64) -> f64 {
        let [x, y, _] = self.bodies[body].reference.unwrap_or_default();
        if x == 0.0 && y == 0.0 {
            return 0.0;
        }
        let (sine, cosine) = libm::sincos(direction);
        wave_number(frequency, self.depth, self.gravity) * (x * cosine + y * sine)
    }

    /// The directions of the table beside one, each with its part.
    fn beside(&self, direction: f64) -> Result<[(usize, f64); 2], Diagnostic> {
        const TURN: f64 = 2.0 * std::f64::consts::PI;
        /// Directions this close are the same. Files have few digits.
        const SAME: f64 = 1e-5;
        let list = &self.directions;
        let apart = |to: f64, from: f64| {
            let way = libm::fmod(to - from, TURN);
            if way < -SAME { way + TURN } else { way }
        };
        for (index, own) in list.iter().enumerate() {
            let way = apart(direction, *own);
            if way.abs() <= SAME || (TURN - way).abs() <= SAME {
                return Ok([(index, 1.0), (index, 0.0)]);
            }
        }
        let gaps = (0..list.len()).filter(|_| list.len() > 1).map(|k| (k, (k + 1) % list.len()));
        for (from, to) in gaps {
            let gap = apart(list[to], list[from]);
            let way = apart(direction, list[from]);
            // Half a turn between two directions says nothing about those between.
            if way < gap && gap < 0.5 * std::f64::consts::PI + SAME {
                return Ok([(from, 1.0 - way / gap), (to, way / gap)]);
            }
        }
        let degrees = |own: &f64| format!("{:.1}", own.to_degrees());
        let known: Vec<_> = list.iter().map(degrees).collect();
        Err(unusable(format!(
            "there is no wave force for the direction {} degrees: the table has {} degrees",
            degrees(&direction),
            known.join(", ")
        )))
    }

    /// Fails if lists do not have the sizes that they must have, and puts
    /// frequencies and directions in order.
    pub(crate) fn finish(mut self) -> Result<Self, Diagnostic> {
        let size = 6 * self.bodies.len();
        let square = |own: &Matrix| own.rows() == size && own.columns() == size;
        let count = self.frequencies.len();
        let fits = |forces: &Forces| {
            forces.len() == self.directions.len()
                && forces.iter().all(|own| own.len() == size)
                && forces.iter().flatten().all(|own| own.len() == count)
        };
        let good = self.added_mass.len() == count
            && self.damping.len() == count
            && self.added_mass.iter().chain(&self.damping).all(square)
            && self.added_mass_infinite.iter().chain(&self.added_mass_zero).all(square)
            && fits(&self.excitation)
            && self.froude_krylov.as_ref().is_none_or(fits)
            && self
                .bodies
                .iter()
                .filter_map(|own| own.stiffness.as_ref())
                .all(|own| own.rows() == 6 && own.columns() == 6);
        if !good {
            return Err(damaged("the lists of the file do not have the same length"));
        }
        if self.bodies.is_empty() || count == 0 {
            return Err(damaged("the file has no coefficients of a body"));
        }
        let positive = |own: f64| own > 0.0 && own.is_finite();
        if !(positive(self.density) && positive(self.gravity) && self.depth > 0.0) {
            return Err(damaged("density, gravity and depth must be above zero"));
        }
        if !self.frequencies.iter().all(|own| positive(*own)) {
            return Err(damaged("a frequency is not a number above zero"));
        }
        if !self.directions.iter().all(|own| own.is_finite()) {
            return Err(damaged("a direction is not a number"));
        }
        let order = ordered(&self.frequencies, "frequency")?;
        let sorted = |list: &[f64], order: &[usize]| order.iter().map(|k| list[*k]).collect();
        self.frequencies = sorted(&self.frequencies, &order);
        let matrices =
            |list: &[Matrix]| -> Vec<Matrix> { order.iter().map(|k| list[*k].clone()).collect() };
        self.added_mass = matrices(&self.added_mass);
        self.damping = matrices(&self.damping);
        let turns = ordered(&self.directions, "direction")?;
        self.directions = sorted(&self.directions, &turns);
        let turned = |own: &Forces| -> Forces {
            let row = |row: &Vec<Complex>| order.iter().map(|k| row[*k]).collect();
            turns.iter().map(|k| own[*k].iter().map(row).collect()).collect()
        };
        let waves = std::mem::take(&mut self.excitation);
        self.excitation = turned(&waves);
        self.froude_krylov = self.froude_krylov.as_ref().map(turned);
        Ok(self)
    }
}

/// The order in which the values grow.
fn ordered(list: &[f64], what: &str) -> Result<Vec<usize>, Diagnostic> {
    let mut order: Vec<usize> = (0..list.len()).collect();
    order.sort_by(|a, b| list[*a].total_cmp(&list[*b]));
    match order.windows(2).find(|pair| list[pair[0]] >= list[pair[1]]) {
        Some(pair) => Err(damaged(format!("the {what} {} is there twice", list[pair[0]]))),
        None => Ok(order),
    }
}

/// The interval of a growing list with a value, and where in it the value is.
/// The number of the interval has another value after it if the part is not
/// zero.
pub(crate) fn between(list: &[f64], value: f64) -> Option<(usize, f64)> {
    let above = list.partition_point(|own| *own <= value);
    let low = above.checked_sub(1)?;
    if list[low] == value {
        return Some((low, 0.0));
    }
    let high = list.get(above)?;
    Some((low, (value - list[low]) / (high - list[low])))
}

/// The error for a file that does not follow the rules.
pub(crate) fn damaged(why: impl Into<String>) -> Diagnostic {
    Diagnostic::error("invalid-coefficients", why)
}
