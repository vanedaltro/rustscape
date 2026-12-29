//! What to look for, and how.

use std::f64::consts::TAU;

use rustscape_ir::Diagnostic;

/// One of the frequencies that everything repeats with.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Tone {
    /// The frequency in hertz.
    pub frequency: f64,
    /// The highest harmonic that is kept.
    pub harmonics: u32,
}

/// A wave for an input of the model: `mean + amplitude cos(2 pi frequency t + phase)`.
#[derive(Debug, Clone, PartialEq)]
pub struct Drive {
    /// The name of the input.
    pub input: String,
    /// The mean, in the SI unit of the input.
    pub mean: f64,
    /// The peak amplitude, in the same unit.
    pub amplitude: f64,
    /// The frequency in hertz: that of a tone or a harmonic of one.
    pub frequency: f64,
    /// The phase in radians.
    pub phase: f64,
}

impl Drive {
    /// The value at a time in seconds.
    #[must_use]
    pub fn value(&self, time: f64) -> f64 {
        self.mean + self.amplitude * libm::cos(TAU * self.frequency * time + self.phase)
    }
}

/// Which periodic steady state to find.
///
/// ```
/// use rustscape_periodic::Request;
///
/// // A mixer: a strong tone and a weak one.
/// let request = Request::two_tones(100e6, 107e6);
/// assert_eq!(request.order, 7);
/// let request = Request::one_tone(1e3).with_harmonics(40);
/// assert_eq!(request.tones[0].harmonics, 40);
/// ```
#[derive(Debug, Clone, PartialEq)]
#[non_exhaustive]
pub struct Request {
    /// One tone or two. For an oscillator, the first guess of its frequency.
    pub tones: Vec<Tone>,
    /// Of the products `a f1 + b f2` of two tones, those with `|a| + |b|` up to
    /// this number are kept.
    pub order: u32,
    /// Waves for inputs of the model, besides the sources that it contains.
    pub drives: Vec<Drive>,
    /// The variable that shows the oscillation, for a model that oscillates by
    /// itself. Its fundamental then has the phase of a cosine.
    pub oscillation: Option<String>,
    /// How exact the equations are solved, relative to the size of their terms.
    pub tolerance: f64,
    /// Most iterations of Newton's method in one attempt.
    pub iterations: u32,
    /// Least number of moments in each period at which the equations are
    /// evaluated. Usually about four for each harmonic, and at least 16.
    pub points: Option<u32>,
}

/// Harmonics with one tone, unless somebody asks for others.
const HARMONICS: u32 = 20;
/// The same for each of two tones.
const HARMONICS_OF_TWO: u32 = 7;

impl Request {
    fn new(tones: Vec<Tone>, order: u32, oscillation: Option<String>) -> Self {
        Self {
            tones,
            order,
            drives: Vec::new(),
            oscillation,
            tolerance: 1e-9,
            iterations: 100,
            points: None,
        }
    }

    /// Everything repeats with one frequency. 20 harmonics are kept.
    #[must_use]
    pub fn one_tone(frequency: f64) -> Self {
        Self::new(vec![Tone { frequency, harmonics: HARMONICS }], HARMONICS, None)
    }

    /// Two frequencies whose ratio need not be a simple one. Products up to the
    /// seventh order are kept.
    #[must_use]
    pub fn two_tones(first: f64, second: f64) -> Self {
        let tone = |frequency| Tone { frequency, harmonics: HARMONICS_OF_TWO };
        Self::new(vec![tone(first), tone(second)], HARMONICS_OF_TWO, None)
    }

    /// A model that oscillates by itself, near a frequency. The variable has to
    /// show the oscillation.
    #[must_use]
    pub fn oscillator(near: f64, variable: &str) -> Self {
        let tones = vec![Tone { frequency: near, harmonics: HARMONICS }];
        Self::new(tones, HARMONICS, Some(variable.to_owned()))
    }

    /// Keeps other harmonics of all tones, and products up to the same order.
    #[must_use]
    pub fn with_harmonics(mut self, harmonics: u32) -> Self {
        for tone in &mut self.tones {
            tone.harmonics = harmonics;
        }
        self.order = harmonics;
        self
    }

    /// Lets an input follow a wave. Several waves for one input are added.
    #[must_use]
    pub fn with_drive(mut self, drive: Drive) -> Self {
        self.drives.push(drive);
        self
    }

    /// Asks for another tolerance.
    #[must_use]
    pub fn with_tolerance(mut self, tolerance: f64) -> Self {
        self.tolerance = tolerance;
        self
    }

    pub(crate) fn check(&self) -> Result<(), Diagnostic> {
        let wrong = |text: String| Err(Diagnostic::error("invalid-setting", text));
        if !(1..=2).contains(&self.tones.len()) {
            return wrong(format!("one tone or two are possible, not {}", self.tones.len()));
        }
        for tone in &self.tones {
            if !(tone.frequency.is_finite() && tone.frequency > 0.0) {
                return wrong(format!("the frequency of a tone cannot be {} Hz", tone.frequency));
            }
            if tone.harmonics == 0 {
                return wrong("a tone needs at least one harmonic".to_owned());
            }
        }
        if self.tones.len() == 2 && self.order == 0 {
            return wrong("the order of the products must be at least one".to_owned());
        }
        if self.oscillation.is_some() && (self.tones.len() > 1 || !self.drives.is_empty()) {
            let text = "a model that oscillates by itself has one tone and no waves at its inputs";
            return wrong(text.to_owned());
        }
        if !(1e-13..=1e-2).contains(&self.tolerance) {
            return wrong(format!(
                "the tolerance must be from 1e-13 to 0.01, not {}",
                self.tolerance
            ));
        }
        if self.iterations == 0 {
            return wrong("at least one iteration is necessary".to_owned());
        }
        for drive in &self.drives {
            let numbers = [drive.mean, drive.amplitude, drive.frequency, drive.phase];
            if numbers.iter().any(|number| !number.is_finite()) || drive.frequency <= 0.0 {
                return wrong(format!("the wave for `{}` makes no sense", drive.input));
            }
        }
        Ok(())
    }
}
