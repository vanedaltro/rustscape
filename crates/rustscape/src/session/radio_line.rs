//! Lines from their impedances or their dimensions, as all languages have them.

use std::fmt::Write as _;

use super::{Outcome, RadioNetwork, TimeModel};
use crate::Diagnostic;
use crate::rf::{
    Complex, Coplanar, CoupledMicrostrip, CoupledStripline, Guide, Line, LineOptions, Microstrip,
    Stripline, Substrate,
};

/// The speed of light in vacuum in m/s.
const LIGHT: f64 = 299_792_458.0;

/// The names of lines on boards.
const KINDS: [&str; 6] = [
    "microstrip",
    "coupled-microstrip",
    "stripline",
    "coupled-stripline",
    "coplanar",
    "coplanar-backed",
];

/// A piece of cable or a strip on a board, the same everywhere along its length.
///
/// ```
/// use rustscape::rf::Substrate;
/// use rustscape::session::RadioLine;
///
/// // How wide is a line with 50 ohms on a usual board, and how long is a wave on it?
/// let board = Substrate { thickness: 35e-6, ..Substrate::new(4.3, 1.5e-3) };
/// let line = RadioLine::with_impedances("microstrip", &board, &[50.0], 2.4e9)?;
/// let wave = &line.waves(2.4e9)?[0];
/// assert!((wave.impedance - 50.0).abs() < 1e-6);
/// assert!((line.width().unwrap() - 2.88e-3).abs() < 0.05e-3);
/// assert!((wave.wavelength - 0.0686).abs() < 0.001);
/// # Ok::<(), rustscape::session::Error>(())
/// ```
#[derive(Debug, Clone, PartialEq)]
pub struct RadioLine(Kind);

#[derive(Debug, Clone, PartialEq)]
enum Kind {
    Uniform { line: Line, modes: Vec<Mode> },
    Microstrip(Microstrip),
    CoupledMicrostrip(CoupledMicrostrip),
    Stripline(Stripline),
    CoupledStripline(CoupledStripline),
    Coplanar(Coplanar),
}

/// One wave on a line that is given by its impedances.
#[derive(Debug, Clone, PartialEq)]
struct Mode {
    impedance: f64,
    permittivity: f64,
    /// The attenuation at 0 Hz, which resistance and conductance cause together.
    at_rest: f64,
    whole: Line,
    /// The same without the losses of the metal.
    board: Line,
}

/// The losses of a line that is given by its impedances.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LineLosses {
    /// The resistance of each conductor in ohms for each metre.
    pub resistance: f64,
    /// What the skin effect adds, in ohms for each metre and root of a hertz.
    pub skin: f64,
    /// The conductance of each conductor in siemens for each metre.
    pub conductance: f64,
    /// The loss tangent of the dielectric.
    pub loss_tangent: f64,
    /// The frequency in Hz where it has this loss tangent and the permittivity counts.
    pub frequency: f64,
}

impl Default for LineLosses {
    fn default() -> Self {
        Self { resistance: 0.0, skin: 0.0, conductance: 0.0, loss_tangent: 0.0, frequency: 1e9 }
    }
}

/// What a wave on a line does at one frequency.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LineWave {
    /// The impedance in ohms, without losses. That of an even or odd mode is that of one
    /// conductor.
    pub impedance: f64,
    /// The effective permittivity: the square of the speed of light over that of the
    /// wave.
    pub permittivity: f64,
    /// The attenuation by the metal in nepers for each metre. One neper is 8.686 dB.
    pub conductor: f64,
    /// The attenuation by the dielectric in nepers for each metre.
    pub dielectric: f64,
    /// The length of a wave in metres, infinite at 0 Hz.
    pub wavelength: f64,
}

impl LineWave {
    fn new(own: &Guide, frequency: f64) -> Self {
        Self {
            impedance: own.impedance,
            permittivity: own.permittivity,
            conductor: own.conductor,
            dielectric: own.dielectric,
            wavelength: LIGHT / (frequency * own.permittivity.sqrt()),
        }
    }
}

fn unusable(text: impl Into<String>) -> Diagnostic {
    Diagnostic::error("invalid-argument", text)
}

/// The kind of a line on a board.
fn known(kind: &str) -> Result<&'static str, Diagnostic> {
    KINDS.into_iter().find(|own| *own == kind).ok_or_else(|| {
        unusable(format!("there is no line `{kind}`"))
            .help(format!("choose one of {}", KINDS.join(", ")))
    })
}

impl Mode {
    fn new(impedance: f64, permittivity: f64, own: &LineLosses) -> Result<Self, Diagnostic> {
        let board = losses(Line::single(impedance, permittivity)?, own, false)?;
        let whole = losses(Line::single(impedance, permittivity)?, own, true)?;
        let at_rest = (own.resistance * own.conductance).sqrt();
        Ok(Self { impedance, permittivity, at_rest, whole, board })
    }

    fn at(&self, frequency: f64) -> Result<LineWave, Diagnostic> {
        let mut own = LineWave {
            impedance: self.impedance,
            permittivity: self.permittivity,
            conductor: self.at_rest,
            dielectric: 0.0,
            wavelength: f64::INFINITY,
        };
        if frequency > 0.0 {
            let slowness = self.whole.wave(frequency)?.1;
            own.dielectric = self.board.wave(frequency)?.1.re;
            own.conductor = (slowness.re - own.dielectric).max(0.0);
            own.wavelength = std::f64::consts::TAU / slowness.im;
            let slower = LIGHT / (frequency * own.wavelength);
            own.permittivity = slower * slower;
        }
        Ok(own)
    }
}

/// Gives every conductor of a line the same losses.
fn losses(line: Line, own: &LineLosses, metal: bool) -> Result<Line, Diagnostic> {
    let count = line.conductors();
    let each = |value: f64| -> Vec<f64> {
        (0..count * count).map(|k| if k % (count + 1) == 0 { value } else { 0.0 }).collect()
    };
    let mut line = line.with_conductance(&each(own.conductance))?;
    if own.loss_tangent != 0.0 {
        line = line.with_loss_tangent(own.loss_tangent, own.frequency)?;
    }
    if metal {
        line = line.with_resistance(&each(own.resistance))?.with_skin(&each(own.skin))?;
    }
    Ok(line)
}

impl RadioLine {
    /// A line with one conductor from its impedance in ohms and its effective
    /// permittivity, or with two equal ones from both numbers of the even and then of
    /// the odd mode.
    ///
    /// # Errors
    ///
    /// Fails for other counts, if a number is not above zero, or if the losses have no
    /// meaning.
    pub fn new(impedances: &[f64], permittivities: &[f64], own: &LineLosses) -> Outcome<Self> {
        let line = match (impedances, permittivities) {
            ([z], [e]) => Line::single(*z, *e)?,
            ([even, odd], [slow, fast]) => Line::pair((*even, *slow), (*odd, *fast))?,
            _ => {
                let text = "a line needs one impedance and one permittivity, or two of each";
                return Err(unusable(text)
                    .help("two are those of the even and the odd mode")
                    .into());
            }
        };
        let modes = impedances.iter().zip(permittivities);
        let modes = modes.map(|(z, e)| Mode::new(*z, *e, own)).collect::<Result<_, _>>()?;
        Ok(Self(Kind::Uniform { line: losses(line, own, true)?, modes }))
    }

    /// A line on a board from its width in metres. Two strips also have a gap between
    /// them, and a coplanar line has two of them beside it. The kinds are `microstrip`,
    /// `coupled-microstrip`, `stripline`, `coupled-stripline`, `coplanar`, and
    /// `coplanar-backed` with a plane below the board.
    ///
    /// # Errors
    ///
    /// Fails for another kind, a gap too many or too few, and dimensions without a
    /// meaning.
    pub fn on_board(kind: &str, board: &Substrate, width: f64, gap: Option<f64>) -> Outcome<Self> {
        let kind = known(kind)?;
        let board = board.clone();
        let own = match (kind, gap) {
            ("microstrip", None) => Kind::Microstrip(Microstrip::new(board, width)?),
            ("stripline", None) => Kind::Stripline(Stripline::new(board, width)?),
            ("coupled-microstrip", Some(gap)) => {
                Kind::CoupledMicrostrip(CoupledMicrostrip::new(board, width, gap)?)
            }
            ("coupled-stripline", Some(gap)) => {
                Kind::CoupledStripline(CoupledStripline::new(board, width, gap)?)
            }
            ("coplanar" | "coplanar-backed", Some(gap)) => {
                let mut own = Coplanar::new(board, width, gap)?;
                own.backed = kind == "coplanar-backed";
                Kind::Coplanar(own)
            }
            (_, None) => return Err(unusable(format!("a line `{kind}` needs a gap")).into()),
            _ => return Err(unusable(format!("a line `{kind}` has no gap")).into()),
        };
        Ok(Self(own))
    }

    /// The line on a board that has an impedance in ohms at a frequency in Hz: a
    /// `microstrip`, a `stripline`, or a `coupled-microstrip` for the impedances of the
    /// even and the odd mode.
    ///
    /// # Errors
    ///
    /// Fails for other kinds and counts, and if no width that was tried has them.
    pub fn with_impedances(
        kind: &str,
        board: &Substrate,
        impedances: &[f64],
        frequency: f64,
    ) -> Outcome<Self> {
        let kind = known(kind)?;
        if !(frequency >= 0.0 && frequency.is_finite()) {
            return Err(unusable(format!("{frequency} Hz is not a frequency")).into());
        }
        let board = board.clone();
        let own = match (kind, impedances) {
            ("microstrip", [z]) => {
                Kind::Microstrip(Microstrip::with_impedance(board, *z, frequency)?)
            }
            ("stripline", [z]) => Kind::Stripline(Stripline::with_impedance(board, *z)?),
            ("coupled-microstrip", [even, odd]) => Kind::CoupledMicrostrip(
                CoupledMicrostrip::with_impedances(board, (*even, *odd), frequency)?,
            ),
            ("microstrip" | "stripline", _) => {
                return Err(unusable(format!("a line `{kind}` has one impedance")).into());
            }
            ("coupled-microstrip", _) => {
                let text = "two strips need the impedances of the even and the odd mode";
                return Err(unusable(text).into());
            }
            _ => {
                let text = format!("dimensions for an impedance are not known for `{kind}`");
                return Err(unusable(text).help("try some widths and gaps").into());
            }
        };
        Ok(Self(own))
    }

    /// Its kind: one of those of [`on_board`](Self::on_board), or `uniform`.
    #[must_use]
    pub fn kind(&self) -> &'static str {
        match &self.0 {
            Kind::Uniform { .. } => "uniform",
            Kind::Microstrip(_) => KINDS[0],
            Kind::CoupledMicrostrip(_) => KINDS[1],
            Kind::Stripline(_) => KINDS[2],
            Kind::CoupledStripline(_) => KINDS[3],
            Kind::Coplanar(own) => KINDS[if own.backed { 5 } else { 4 }],
        }
    }

    /// The width of a strip in metres, if there is one.
    #[must_use]
    pub fn width(&self) -> Option<f64> {
        match &self.0 {
            Kind::Uniform { .. } => None,
            Kind::Microstrip(own) => Some(own.width),
            Kind::CoupledMicrostrip(own) => Some(own.width),
            Kind::Stripline(own) => Some(own.width),
            Kind::CoupledStripline(own) => Some(own.width),
            Kind::Coplanar(own) => Some(own.width),
        }
    }

    /// The gap between two strips, or beside a coplanar one, in metres.
    #[must_use]
    pub fn gap(&self) -> Option<f64> {
        match &self.0 {
            Kind::CoupledMicrostrip(own) => Some(own.gap),
            Kind::CoupledStripline(own) => Some(own.gap),
            Kind::Coplanar(own) => Some(own.slot),
            _ => None,
        }
    }

    /// The number of conductors without the return: one or two.
    #[must_use]
    pub fn conductors(&self) -> usize {
        match &self.0 {
            Kind::Uniform { modes, .. } => modes.len(),
            Kind::CoupledMicrostrip(_) | Kind::CoupledStripline(_) => 2,
            _ => 1,
        }
    }

    /// How much longer a microstrip seems that ends open, in metres. Others have no
    /// such formula.
    #[must_use]
    pub fn open_end(&self) -> Option<f64> {
        match &self.0 {
            Kind::Microstrip(own) => Some(own.open_end()),
            _ => None,
        }
    }

    /// The wave on the line at a frequency in Hz. Two conductors have two, the even mode
    /// and then the odd one.
    ///
    /// # Errors
    ///
    /// Fails if the frequency is below zero or not finite.
    pub fn waves(&self, frequency: f64) -> Outcome<Vec<LineWave>> {
        if !(frequency >= 0.0 && frequency.is_finite()) {
            return Err(unusable(format!("{frequency} Hz is not a frequency")).into());
        }
        let both = |(even, odd): (Guide, Guide)| vec![even, odd];
        let list = match &self.0 {
            Kind::Uniform { modes, .. } => {
                return Ok(modes.iter().map(|own| own.at(frequency)).collect::<Result<_, _>>()?);
            }
            Kind::Microstrip(own) => vec![own.at(frequency)],
            Kind::CoupledMicrostrip(own) => both(own.at(frequency)),
            Kind::Stripline(own) => vec![own.at(frequency)],
            Kind::CoupledStripline(own) => both(own.at(frequency)),
            Kind::Coplanar(own) => vec![own.at(frequency)],
        };
        Ok(list.iter().map(|own| LineWave::new(own, frequency)).collect())
    }

    /// Where formulas are used outside of their range, between two frequencies in Hz.
    #[must_use]
    pub fn warnings(&self, lowest: f64, highest: f64) -> Vec<Diagnostic> {
        match &self.0 {
            Kind::Uniform { .. } => Vec::new(),
            Kind::Microstrip(own) => own.warnings(lowest, highest),
            Kind::CoupledMicrostrip(own) => own.warnings(lowest, highest),
            Kind::Stripline(own) => own.warnings(lowest, highest),
            Kind::CoupledStripline(own) => own.warnings(highest),
            Kind::Coplanar(own) => own.warnings(highest),
        }
    }

    /// The S-parameters of a piece with a length in metres at frequencies in Hz. Ports 1
    /// and 2 are the near and the far end of the first conductor, 3 and 4 those of the
    /// second. There is a reference in ohms for each port, or one for all.
    ///
    /// # Errors
    ///
    /// Fails if a number has no meaning.
    pub fn network(
        &self,
        length: f64,
        frequencies: &[f64],
        references: &[Complex],
    ) -> Outcome<RadioNetwork> {
        let ports = 2 * self.conductors();
        let own = match references {
            [one] => vec![*one; ports],
            all if all.len() == ports => all.to_vec(),
            _ => return Err(unusable(format!("{ports} ports need as many references")).into()),
        };
        let two = [own[0], own[1]];
        let four = || [own[0], own[1], own[2], own[3]];
        let network = match &self.0 {
            Kind::Uniform { line, .. } => line.network(length, frequencies, &own),
            Kind::Microstrip(line) => line.network(length, frequencies, two),
            Kind::CoupledMicrostrip(line) => line.network(length, frequencies, four()),
            Kind::Stripline(line) => line.network(length, frequencies, two),
            Kind::CoupledStripline(line) => line.network(length, frequencies, four()),
            Kind::Coplanar(line) => line.network(length, frequencies, two),
        }?;
        let ends = (frequencies.first(), frequencies.last());
        let warnings = match ends {
            (Some(lowest), Some(highest)) => self.warnings(*lowest, *highest),
            _ => Vec::new(),
        };
        Ok(RadioNetwork::from(network).with(&self.describe(length), warnings))
    }

    fn describe(&self, length: f64) -> String {
        let size = match (self.width(), self.gap()) {
            (Some(width), Some(gap)) => format!(", {width} m wide with a gap of {gap} m"),
            (Some(width), None) => format!(", {width} m wide"),
            _ => String::new(),
        };
        format!("a line `{}`, {length} m long{size}", self.kind())
    }

    /// A component `name` for runs over time, with a length in metres. Over time, a line
    /// on a board has the impedance and the speed that it has at the frequency `at` in
    /// Hz, or without it at the highest one of the options; its losses grow with the
    /// frequency.
    ///
    /// # Errors
    ///
    /// Fails if the losses are too large for a model with these options, or if a
    /// component cannot have this name.
    pub fn over_time(
        &self,
        name: &str,
        length: f64,
        at: Option<f64>,
        options: &LineOptions,
    ) -> Outcome<TimeModel> {
        let at = at.unwrap_or(options.highest);
        if !(at >= 0.0 && at.is_finite()) {
            return Err(unusable(format!("{at} Hz is not a frequency")).into());
        }
        let line = match &self.0 {
            Kind::Uniform { line, .. } => line.clone(),
            Kind::Microstrip(own) => own.line(at)?,
            Kind::CoupledMicrostrip(own) => own.line(at)?,
            Kind::Stripline(own) => own.line(at)?,
            Kind::CoupledStripline(own) => own.line(at)?,
            Kind::Coplanar(own) => own.line(at)?,
        };
        let model = line.over_time(length, options)?;
        let mut source = self.describe(length);
        if !matches!(self.0, Kind::Uniform { .. }) {
            let _ = write!(source, ", as it is at {at} Hz");
        }
        Ok(TimeModel {
            text: model.text(name, &source)?,
            error: model.error,
            worst: model.worst,
            states: model.states(),
            delays: model.delays,
        })
    }
}
