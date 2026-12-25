//! Rewrites a model around one nominal frequency.
//!
//! Each quantity that alternates becomes a slowly changing complex amplitude,
//! as a pair of real variables, so that steps can be longer than a period.
//! All others, such as speeds and control signals, stay as they are. The page
//! `docs/phasors.md` has the mathematics, what is neglected and what is refused.
//!
//! With `w = 2 pi frequency`, a variable of the model is
//! `x(t) = mean + re sin(w t) + im cos(w t)`, of which only the parts that the
//! model needs exist.

mod build;
mod decay;
mod operators;
mod pace;
mod pulsation;
mod source;
mod support;
mod switching;
mod turning;
mod value;

use std::collections::BTreeSet;
use std::f64::consts::TAU;

use rustscape_ir::{Diagnostic, Model, Origin, Severity, VariableId, VariableKind};

use crate::compiled::Options;
use source::Source;

/// How to rewrite a model around one frequency.
#[derive(Debug, Clone, PartialEq)]
pub struct Phasor {
    /// The nominal frequency in hertz.
    pub frequency: f64,
    /// Variables that hold an angle which turns with the network, such as that
    /// of a synchronous rotor. In the rewritten model, `x.offset` is what the
    /// angle is ahead of an even rotation.
    pub rotating: Vec<String>,
}

impl Phasor {
    /// Amplitudes around a nominal frequency in hertz.
    #[must_use]
    pub fn new(frequency: f64) -> Self {
        Self { frequency, rotating: Vec::new() }
    }
}

/// Which part of a variable of the original model another variable is.
#[derive(Debug, Clone, Copy, PartialEq)]
#[non_exhaustive]
pub enum PhasorKind {
    /// What does not alternate, called `x.mean`.
    Mean,
    /// The factor of the sine, called `x.re`.
    Real,
    /// The factor of the cosine, called `x.im`.
    Imaginary,
    /// An angle without its even rotation, called `x.offset`. The rate of this
    /// rotation is given in radians per second.
    Offset(f64),
}

impl PhasorKind {
    /// What follows the name of the variable, such as `re`.
    #[must_use]
    pub fn ending(&self) -> &'static str {
        match self {
            Self::Mean => "mean",
            Self::Real => "re",
            Self::Imaginary => "im",
            Self::Offset(_) => "offset",
        }
    }
}

/// A variable that stands for a part of one in the original model.
#[derive(Debug, Clone, PartialEq)]
#[non_exhaustive]
pub struct PhasorPart {
    /// The name of the variable in the original model.
    pub name: String,
    /// Which part it is.
    pub kind: PhasorKind,
}

/// How the variables of a rewritten model relate to those of the original.
#[derive(Debug, Clone, PartialEq)]
pub struct Phasors {
    frequency: f64,
    parts: Vec<Option<PhasorPart>>,
}

impl Phasors {
    /// The nominal frequency in hertz.
    #[must_use]
    pub fn frequency(&self) -> f64 {
        self.frequency
    }

    /// What a variable stands for, or `None` if it is an ordinary one.
    #[must_use]
    pub fn part(&self, variable: VariableId) -> Option<&PhasorPart> {
        self.parts.get(variable.index())?.as_ref()
    }

    /// The name in the original model of something with a name in this one,
    /// such as `load.i` for `load.i.re` and `der(load.i)` for
    /// `der(load.i.re)`. `None` if both are the same.
    #[must_use]
    pub fn original_name(&self, variable: VariableId, name: &str) -> Option<String> {
        let part = self.part(variable)?;
        let own = format!("{}.{}", part.name, part.kind.ending());
        Some(name.replacen(&own, &part.name, 1))
    }

    /// The parts of the variables that were divided.
    pub fn parts(&self) -> impl Iterator<Item = &PhasorPart> {
        self.parts.iter().flatten()
    }
}

/// Who wrote an expression and where.
#[derive(Debug, Clone)]
struct Place {
    owner: String,
    origin: Origin,
}

impl Place {
    /// The component for messages.
    fn name(&self, model: &Model) -> String {
        if self.owner.is_empty() { model.name.clone() } else { self.owner.clone() }
    }
}

/// How a variable of the original model is represented.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
struct Parts {
    /// Whether it has a part that does not alternate.
    steady: bool,
    /// Whether it has an amplitude.
    wave: bool,
    /// The rate at which it grows on top of that, for an angle that turns.
    rate: f64,
}

/// Rewrites a model with the phasors in the options.
///
/// # Errors
///
/// Fails with a code that begins with `phasor-` if the model has other
/// frequencies, switches with the alternating quantities, or uses them in a way
/// that amplitudes cannot describe.
pub(crate) fn transform(
    model: &Model,
    phasor: &Phasor,
    options: &Options,
) -> Result<(Model, Phasors), Vec<Diagnostic>> {
    let frequency = phasor.frequency;
    if !(frequency.is_finite() && frequency > 0.0 && (TAU * frequency).is_finite()) {
        let text = format!(
            "the nominal frequency must be a finite number greater than 0 Hz, not {frequency:?} Hz"
        );
        return Err(vec![Diagnostic::error("invalid-setting", text)]);
    }
    refuse_analog(model)?;
    let mut source = Source::new(model, &options.adjustable, Some(frequency))?;
    let switching = switching::converters(&source, 1.0 / frequency);
    if !switching.is_empty() {
        return Err(switching);
    }
    let mut turning = turning::analyse(&source, phasor)?;
    if turning.drifts() {
        // Whole periods of the nominal frequency are not those of the sources,
        // so something is left of an oscillation in an average over them.
        source = Source::new(model, &options.adjustable, None)?;
        turning = turning::analyse(&source, phasor)?;
    }
    let supports = support::divide(&source, &turning)
        .map_err(|errors| with_angles(errors, &source, &turning.doubtful(&source, |_| true)))?;
    let doubtful = turning.doubtful(&source, |id| supports.variables[id.index()].wave);
    let result = build::build(&source, &turning, &supports, frequency);
    let (mut model, phasors) = result.map_err(|errors| with_angles(errors, &source, &doubtful))?;
    let warnings = doubtful.iter().map(|id| slow_angle(&source.model, *id, Severity::Warning));
    model.warnings.extend(warnings);
    model.warnings.extend(pace::warnings(&source, &turning, phasor));
    Ok((model, phasors))
}

/// An angle that was meant to turn with the network is a likely cause of errors.
fn with_angles(
    errors: Vec<Diagnostic>,
    source: &Source,
    angles: &BTreeSet<VariableId>,
) -> Vec<Diagnostic> {
    let hints = angles.iter().take(5).map(|id| slow_angle(&source.model, *id, Severity::Error));
    hints.chain(errors).collect()
}

fn slow_angle(model: &Model, id: VariableId, severity: Severity) -> Diagnostic {
    let own = &model.variables[id.index()];
    let text = format!("`{}` is taken for an angle that turns slowly", own.name);
    let message = Diagnostic::error("phasor-angle", text)
        .at(&own.origin, "declared here")
        .help("if it turns with the network, name it as rotating");
    Diagnostic { severity, ..message }
}

/// Refuses what only makes sense for the quantities themselves.
fn refuse_analog(model: &Model) -> Result<(), Vec<Diagnostic>> {
    let analog = &model.analog;
    let noises = analog.noises.iter().map(|own| (&own.origin, "a source of noise"));
    let stimuli = analog.stimuli.iter().map(|own| (&own.origin, "a source for one frequency"));
    let limits = analog.limits.iter().map(|own| (&own.origin, "a limited argument"));
    let samplers = analog.samplers.iter().map(|own| (&own.origin, "a sampled filter"));
    let found = noises.chain(stimuli).chain(limits).chain(samplers);
    let mut errors: Vec<Diagnostic> = found
        .take(10)
        .map(|(origin, what)| {
            Diagnostic::error("phasor-unsupported", format!("{what} has no amplitude"))
                .at(origin, "used here")
                .help("simulate this model without phasors, or use a simpler part")
        })
        .collect();
    if let Some(id) = analog.phases.first() {
        let variable = &model.variables[id.index()];
        let text = format!("`{}` starts again after each turn, which is not smooth", variable.name);
        errors.push(
            Diagnostic::error("phasor-unsupported", text)
                .at(&variable.origin, "integrated here")
                .help("integrate the angle without a modulus and name it as rotating"),
        );
    }
    if errors.is_empty() { Ok(()) } else { Err(errors) }
}

/// Whether the equations determine a variable.
fn is_unknown(model: &Model, id: VariableId) -> bool {
    model.variables[id.index()].kind == VariableKind::Continuous
}
