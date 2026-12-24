//! What analog hardware description languages ask for beyond equations, events
//! and operators.

use serde::{Deserialize, Serialize};

use crate::diagnostic::Origin;
use crate::graph::{ExprId, VariableId};

/// Requests of a component or model to the simulator.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Analog {
    /// Integrals that start from their initial value even if the simulation
    /// starts from rest.
    pub anchored: Vec<VariableId>,
    /// Integrals whose value after a reset is not the initial one.
    pub restarts: Vec<(VariableId, ExprId)>,
    /// Ramps that take only a part of their time if they turn back before they
    /// have reached their target.
    pub proportional: Vec<VariableId>,
    /// Values that are computed from samples.
    pub samplers: Vec<Sampler>,
    /// Discrete variables that hold the code of the present [`Phase`].
    pub phases: Vec<VariableId>,
    /// Upper limits of the next step in seconds.
    pub step_bounds: Vec<StepBound>,
    /// Sources of noise.
    pub noises: Vec<Noise>,
    /// Sources that act only in small-signal analyses.
    pub stimuli: Vec<Stimulus>,
    /// Hints for the search of a solution.
    pub limits: Vec<Limit>,
}

/// What values are computed for.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Phase {
    /// An operating point of its own.
    OperatingPoint,
    /// The start of a simulation in time.
    TransientStart,
    /// A simulation in time.
    Transient,
    /// The operating point of a small-signal analysis.
    FrequencyPoint,
    /// A small-signal analysis.
    Frequency,
    /// The operating point of a noise analysis.
    NoisePoint,
    /// A noise analysis.
    Noise,
}

impl Phase {
    /// All phases, in the order of their codes.
    pub const ALL: [Self; 7] = [
        Self::OperatingPoint,
        Self::TransientStart,
        Self::Transient,
        Self::FrequencyPoint,
        Self::Frequency,
        Self::NoisePoint,
        Self::Noise,
    ];

    /// The number that stands for it in a model.
    #[must_use]
    pub fn code(self) -> f64 {
        match self {
            Self::OperatingPoint => 0.0,
            Self::TransientStart => 1.0,
            Self::Transient => 2.0,
            Self::FrequencyPoint => 3.0,
            Self::Frequency => 4.0,
            Self::NoisePoint => 5.0,
            Self::Noise => 6.0,
        }
    }

    /// Whether it goes by a name that hardware description languages use for
    /// kinds of analysis. Other names never fit.
    #[must_use]
    pub fn is_called(self, name: &str) -> bool {
        match name {
            "dc" => self == Self::OperatingPoint,
            "ic" => self == Self::TransientStart,
            "tran" => matches!(self, Self::TransientStart | Self::Transient),
            "ac" => matches!(self, Self::FrequencyPoint | Self::Frequency),
            "noise" => matches!(self, Self::NoisePoint | Self::Noise),
            "static" => matches!(
                self,
                Self::OperatingPoint
                    | Self::TransientStart
                    | Self::FrequencyPoint
                    | Self::NoisePoint
            ),
            _ => false,
        }
    }
}

/// A value computed from samples of another by a rational function of the
/// delay by one period.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Sampler {
    /// The variable that holds the computed value between samples.
    pub output: VariableId,
    /// The sampled value.
    pub input: ExprId,
    /// The time between samples in seconds.
    pub period: ExprId,
    /// Factors of the input and its past samples, latest first.
    pub numerator: Vec<ExprId>,
    /// Factors of the output and its past values, latest first.
    pub denominator: Vec<ExprId>,
    /// Where it was written.
    pub origin: Origin,
}

/// An upper limit of the next step.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct StepBound {
    /// The longest step in seconds.
    pub longest: ExprId,
    /// Where it was written.
    pub origin: Origin,
}

/// How the power density of noise depends on the frequency. Densities are
/// those of positive frequencies only.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum NoiseKind<E = ExprId> {
    /// The same density at all frequencies.
    White(E),
    /// A density at 1 Hz, divided by a power of the frequency in hertz.
    Flicker(E, E),
    /// Frequencies with densities. Between them, the density lies on straight
    /// lines; beyond them, it is that of the nearest one.
    Table(Vec<(f64, f64)>),
    /// Like `Table`, but straight lines are drawn through the logarithms.
    LogTable(Vec<(f64, f64)>),
}

impl<E> NoiseKind<E> {
    /// Every expression, in order.
    pub fn operands(&self) -> Vec<&E> {
        match self {
            Self::White(power) => vec![power],
            Self::Flicker(power, exponent) => vec![power, exponent],
            Self::Table(_) | Self::LogTable(_) => Vec::new(),
        }
    }

    /// Replaces every expression, in the order of [`NoiseKind::operands`].
    ///
    /// # Errors
    ///
    /// Fails with the first error of `map`.
    pub fn try_map<T, F>(
        &self,
        mut map: impl FnMut(&E) -> Result<T, F>,
    ) -> Result<NoiseKind<T>, F> {
        Ok(match self {
            Self::White(power) => NoiseKind::White(map(power)?),
            Self::Flicker(power, exponent) => NoiseKind::Flicker(map(power)?, map(exponent)?),
            Self::Table(list) => NoiseKind::Table(list.clone()),
            Self::LogTable(list) => NoiseKind::LogTable(list.clone()),
        })
    }
}

/// A source of noise. It is an input of the model that is zero except in noise
/// analyses.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Noise {
    /// The input.
    pub variable: VariableId,
    /// Hierarchical name of the component it belongs to. Empty inside a
    /// component definition.
    pub owner: String,
    /// What reports call it. Sources of one component with the same label are
    /// reported together, although they are independent. May be empty.
    pub label: String,
    /// Its density.
    pub kind: NoiseKind,
    /// Where it was written.
    pub origin: Origin,
}

/// A sine wave for small-signal analyses. It is an input of the model that is
/// zero in all others.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Stimulus {
    /// The input.
    pub variable: VariableId,
    /// The analysis in which it acts, such as `ac`.
    pub analysis: String,
    /// Its size.
    pub magnitude: ExprId,
    /// Its phase in radians.
    pub phase: ExprId,
    /// Where it was written.
    pub origin: Origin,
}

/// How far a value should move in one iteration of the search for a solution.
/// This never changes the solution itself.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Limit {
    /// The value.
    pub argument: ExprId,
    /// Stands for the value that the search proposes.
    pub proposed: VariableId,
    /// Stands for the value before.
    pub before: VariableId,
    /// The value to go to instead.
    pub limited: ExprId,
    /// Where it was written.
    pub origin: Origin,
}

impl Analog {
    /// The same requests in a model, given what expressions and variables have
    /// become there.
    pub(crate) fn map(
        &self,
        path: &str,
        expr: &impl Fn(ExprId) -> ExprId,
        variable: &impl Fn(VariableId) -> VariableId,
    ) -> Self {
        let variables = |list: &[VariableId]| list.iter().map(|id| variable(*id)).collect();
        let exprs = |list: &[ExprId]| list.iter().map(|id| expr(*id)).collect();
        let noise = |noise: &Noise| {
            let Ok(kind) = noise.kind.try_map(|id| Ok::<_, std::convert::Infallible>(expr(*id)));
            let (owner, label) = (path.to_owned(), noise.label.clone());
            let (variable, origin) = (variable(noise.variable), noise.origin.clone());
            Noise { variable, owner, label, kind, origin }
        };
        Self {
            anchored: variables(&self.anchored),
            restarts: self.restarts.iter().map(|(v, e)| (variable(*v), expr(*e))).collect(),
            proportional: variables(&self.proportional),
            samplers: (self.samplers.iter())
                .map(|sampler| Sampler {
                    output: variable(sampler.output),
                    input: expr(sampler.input),
                    period: expr(sampler.period),
                    numerator: exprs(&sampler.numerator),
                    denominator: exprs(&sampler.denominator),
                    origin: sampler.origin.clone(),
                })
                .collect(),
            phases: variables(&self.phases),
            step_bounds: (self.step_bounds.iter())
                .map(|bound| StepBound {
                    longest: expr(bound.longest),
                    origin: bound.origin.clone(),
                })
                .collect(),
            noises: self.noises.iter().map(noise).collect(),
            stimuli: (self.stimuli.iter())
                .map(|stimulus| Stimulus {
                    variable: variable(stimulus.variable),
                    analysis: stimulus.analysis.clone(),
                    magnitude: expr(stimulus.magnitude),
                    phase: expr(stimulus.phase),
                    origin: stimulus.origin.clone(),
                })
                .collect(),
            limits: (self.limits.iter())
                .map(|limit| Limit {
                    argument: expr(limit.argument),
                    proposed: variable(limit.proposed),
                    before: variable(limit.before),
                    limited: expr(limit.limited),
                    origin: limit.origin.clone(),
                })
                .collect(),
        }
    }

    pub(crate) fn extend(&mut self, other: Self) {
        self.anchored.extend(other.anchored);
        self.restarts.extend(other.restarts);
        self.proportional.extend(other.proportional);
        self.samplers.extend(other.samplers);
        self.phases.extend(other.phases);
        self.step_bounds.extend(other.step_bounds);
        self.noises.extend(other.noises);
        self.stimuli.extend(other.stimuli);
        self.limits.extend(other.limits);
    }

    /// Every expression, in a fixed order.
    #[must_use]
    pub fn expressions(&self) -> Vec<ExprId> {
        let mut list: Vec<ExprId> = self.restarts.iter().map(|(_, value)| *value).collect();
        for sampler in &self.samplers {
            list.extend([sampler.input, sampler.period]);
            list.extend(sampler.numerator.iter().chain(&sampler.denominator));
        }
        list.extend(self.step_bounds.iter().map(|bound| bound.longest));
        list.extend(self.noises.iter().flat_map(|noise| noise.kind.operands()));
        list.extend(self.stimuli.iter().flat_map(|s| [s.magnitude, s.phase]));
        list.extend(self.limits.iter().flat_map(|limit| [limit.argument, limit.limited]));
        list
    }

    /// Whether nothing is asked for.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        *self == Self::default()
    }
}
