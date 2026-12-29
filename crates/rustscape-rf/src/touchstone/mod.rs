//! Files with S-parameters, as most programs and measuring devices write them.
//!
//! The rules are those of the *Touchstone File Format Specification*, version
//! 2.0, of the IBIS Open Forum (2009), which also describes the older files.

mod read;
mod write;

use std::path::Path;

use rustscape_ir::Diagnostic;
use rustscape_solve::Complex;

use crate::matrix::{Matrix, ONE, ZERO};
use crate::network::Network;
use crate::noise::NoiseParameters;

pub use write::WriteOptions;

/// The version of a file.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Version {
    /// 1.0 and 1.1, which almost every program reads. All ports have one
    /// reference.
    #[default]
    One,
    /// 2.0, with a reference for each port.
    Two,
}

/// How a complex number is written.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Format {
    /// Real and imaginary part.
    #[default]
    RealImaginary,
    /// Size, and angle in degrees.
    MagnitudeAngle,
    /// Size in decibels, and angle in degrees. A zero is written as -1000 dB.
    DecibelAngle,
}

/// The unit of the frequencies.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum FrequencyUnit {
    /// Hertz.
    #[default]
    Hertz,
    /// Kilohertz.
    Kilohertz,
    /// Megahertz.
    Megahertz,
    /// Gigahertz.
    Gigahertz,
}

/// What the numbers of a file are.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Parameter {
    /// S-parameters.
    #[default]
    S,
    /// Admittances.
    Y,
    /// Impedances.
    Z,
    /// Hybrid parameters of a two-port: `v1` and `i2` from `i1` and `v2`.
    H,
    /// Inverse hybrid parameters: `i1` and `v2` from `v1` and `i2`.
    G,
}

impl FrequencyUnit {
    /// The power of ten.
    fn power(self) -> i32 {
        match self {
            Self::Hertz => 0,
            Self::Kilohertz => 3,
            Self::Megahertz => 6,
            Self::Gigahertz => 9,
        }
    }

    /// All units.
    pub const ALL: [Self; 4] = [Self::Hertz, Self::Kilohertz, Self::Megahertz, Self::Gigahertz];

    /// Its name in files, such as `MHz`.
    #[must_use]
    pub fn name(self) -> &'static str {
        match self {
            Self::Hertz => "Hz",
            Self::Kilohertz => "kHz",
            Self::Megahertz => "MHz",
            Self::Gigahertz => "GHz",
        }
    }
}

impl Format {
    /// All formats.
    pub const ALL: [Self; 3] = [Self::RealImaginary, Self::MagnitudeAngle, Self::DecibelAngle];

    /// Its name in files: `RI`, `MA` or `DB`.
    #[must_use]
    pub fn name(self) -> &'static str {
        match self {
            Self::RealImaginary => "RI",
            Self::MagnitudeAngle => "MA",
            Self::DecibelAngle => "DB",
        }
    }

    fn read(self, a: f64, b: f64) -> Complex {
        let size = match self {
            Self::RealImaginary => return Complex::new(a, b),
            Self::MagnitudeAngle => a,
            Self::DecibelAngle => libm::pow(10.0, a / 20.0),
        };
        polar(size, b)
    }

    fn write(self, value: Complex) -> (f64, f64) {
        let size = libm::hypot(value.re, value.im);
        let angle = libm::atan2(value.im, value.re).to_degrees();
        match self {
            Self::RealImaginary => (value.re, value.im),
            Self::MagnitudeAngle => (size, angle),
            Self::DecibelAngle => (if size > 0.0 { 20.0 * libm::log10(size) } else { -1e3 }, angle),
        }
    }
}

/// A number from its size and its angle in degrees. Quarters of a turn are
/// exact.
fn polar(size: f64, degrees: f64) -> Complex {
    let turn = degrees % 360.0;
    let quarters = [(0.0, (1.0, 0.0)), (90.0, (0.0, 1.0)), (180.0, (-1.0, 0.0))];
    let more = [(270.0, (0.0, -1.0))];
    for (angle, (re, im)) in quarters.into_iter().chain(more) {
        if turn == angle || turn + 360.0 == angle {
            return Complex::new(size * re, size * im);
        }
    }
    let angle = turn.to_radians();
    Complex::new(size * libm::cos(angle), size * libm::sin(angle))
}

impl Parameter {
    /// All kinds.
    pub const ALL: [Self; 5] = [Self::S, Self::Y, Self::Z, Self::H, Self::G];

    /// Its name in files, which is one letter.
    #[must_use]
    pub fn name(self) -> &'static str {
        match self {
            Self::S => "S",
            Self::Y => "Y",
            Self::Z => "Z",
            Self::H => "H",
            Self::G => "G",
        }
    }

    /// The unit of an entry in terms of the reference resistance, by which the
    /// older files divide.
    fn unit(self, row: usize, column: usize, resistance: f64) -> f64 {
        match (self, row, column) {
            (Self::Y, ..) | (Self::H, 1, 1) | (Self::G, 0, 0) => 1.0 / resistance,
            (Self::Z, ..) | (Self::H, 0, 0) | (Self::G, 1, 1) => resistance,
            _ => 1.0,
        }
    }

    /// The network for matrices with numbers of this kind.
    ///
    /// # Errors
    ///
    /// Fails like [`Network::new`], and if there are no S-parameters for them.
    pub fn network(
        self,
        frequencies: Vec<f64>,
        references: Vec<Complex>,
        list: Vec<Matrix>,
    ) -> Result<Network, Diagnostic> {
        match self {
            Self::S => Network::new(frequencies, references, list),
            Self::Y => Network::from_admittances(frequencies, references, list),
            Self::Z => Network::from_impedances(frequencies, references, list),
            Self::H => Network::from_hybrids(frequencies, references, &list, false),
            Self::G => Network::from_hybrids(frequencies, references, &list, true),
        }
    }

    /// The matrices of this kind that belong to a network.
    ///
    /// # Errors
    ///
    /// Fails if the network has none, and for H and G if it has not two ports.
    pub fn matrices(self, network: &Network) -> Result<Vec<Matrix>, Diagnostic> {
        let hybrids = |inverse: bool| {
            // From A, B, C and D, whose current leaves port 2.
            let one = |(own, frequency): (&Matrix, &f64)| {
                let [a, b, c, d] = [(0, 0), (0, 1), (1, 0), (1, 1)].map(|place| own[place]);
                let (below, first, last) = if inverse { (a, c, b) } else { (d, b, c) };
                if below == ZERO {
                    let text = format!("there are no hybrid parameters at {frequency} Hz");
                    return Err(Diagnostic::error("no-such-form", text));
                }
                let determinant = (a * d - b * c) / below;
                let across = ONE / below;
                let numbers = if inverse {
                    vec![first / below, -determinant, across, last / below]
                } else {
                    vec![first / below, determinant, -across, last / below]
                };
                Ok(Matrix::from_rows(2, 2, numbers).unwrap_or_default())
            };
            network.chains()?.iter().zip(network.frequencies()).map(one).collect()
        };
        match self {
            Self::S => Ok(network.matrices().to_vec()),
            Self::Y => network.admittances(),
            Self::Z => network.impedances(),
            Self::H => hybrids(false),
            Self::G => hybrids(true),
        }
    }
}

/// What a Touchstone file has.
#[derive(Debug, Clone, PartialEq)]
#[non_exhaustive]
pub struct Touchstone {
    /// The S-parameters, also if the file has another form.
    pub network: Network,
    /// The noise of a two-port, with frequencies in Hz. They need not be those of
    /// the network.
    pub noise: Vec<(f64, NoiseParameters)>,
    /// The comments, without their marks and without those that stand behind
    /// numbers.
    pub comments: Vec<String>,
    /// The version.
    pub version: Version,
    /// The form in which the file has its numbers.
    pub parameter: Parameter,
    /// What to know about the file, such as lines that were passed over.
    pub warnings: Vec<Diagnostic>,
}

impl Touchstone {
    /// What a file is to have.
    #[must_use]
    pub fn new(network: Network) -> Self {
        Self {
            network,
            noise: Vec::new(),
            comments: Vec::new(),
            version: Version::One,
            parameter: Parameter::S,
            warnings: Vec::new(),
        }
    }

    /// Reads a file. The number of ports of an older file is the number in the
    /// ending of its name, as in `filter.s2p`.
    ///
    /// # Errors
    ///
    /// Fails if the file cannot be read or has a mistake. The message names the
    /// line.
    pub fn open(path: impl AsRef<Path>) -> Result<Self, Diagnostic> {
        let path = path.as_ref();
        let shown = path.display().to_string();
        let error = |problem: std::io::Error| {
            Diagnostic::error("unreadable", format!("cannot open `{shown}`: {problem}"))
        };
        let bytes = std::fs::read(path).map_err(error)?;
        // Comments of old programs have letters of many alphabets.
        let text = String::from_utf8_lossy(&bytes);
        let ending = path.extension().and_then(|own| own.to_str()).unwrap_or_default();
        Self::parse(&shown, &text, ports_of(ending))
    }

    /// Reads a text. `ports` is the number of ports, which an older file does not
    /// say itself. Without it, one and two ports are recognised by the first line
    /// of numbers.
    ///
    /// # Errors
    ///
    /// Fails if the text has a mistake. The message has `name` and the line.
    pub fn parse(name: &str, text: &str, ports: Option<usize>) -> Result<Self, Diagnostic> {
        read::read(name, text, ports)
    }
}

/// The number in endings such as `s2p`.
fn ports_of(ending: &str) -> Option<usize> {
    let own = ending.to_ascii_lowercase();
    own.strip_prefix('s')?.strip_suffix('p')?.parse().ok().filter(|count| *count > 0)
}
