//! What a simulation needs besides the equations.

use std::collections::BTreeMap;

use rustscape_ir::{
    EnergyKind, ExprId, Message, ModeId, NoiseKind, Origin, Priority, Stop, Table, Trigger,
};

use crate::scalar::SymbolId;

/// Where the typical size of a variable comes from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NominalSource {
    /// It was declared for the variable.
    Variable,
    /// The table in the compiler options has an entry for its unit.
    Table,
    /// It is one of the variable's unit, expressed in SI base units.
    Unit,
}

/// A wanted initial value.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Target {
    /// The variable, which can be of any kind.
    pub symbol: SymbolId,
    /// The value.
    pub value: ExprId,
    /// How strongly it is wanted.
    pub priority: Priority,
}

/// Assignments made together at one moment.
#[derive(Debug, Clone, PartialEq)]
pub struct EventPlan {
    /// What causes it.
    pub trigger: Trigger,
    /// Whether it happens only if no earlier event of the same clause does.
    pub otherwise: bool,
    /// Whether it happens after the event before it and with the values that one leaves.
    pub then: bool,
    /// Whether the simulation stops after it.
    pub stop: Option<Stop>,
    /// Whether it belongs to the initial equations and happens before the start
    /// event.
    pub initial: bool,
    /// Discrete symbols and their new values.
    pub updates: Vec<(SymbolId, ExprId)>,
    /// What the model writes, computed before the updates.
    pub messages: Vec<Message>,
    /// Where the event was written.
    pub origin: Origin,
}

/// An integral with its value at the start and after a reset.
#[derive(Debug, Clone, PartialEq)]
pub struct IntegralPlan {
    /// The value of the integral.
    pub output: SymbolId,
    /// The value it starts from.
    pub initial: ExprId,
    /// It starts again when this becomes true.
    pub reset: Option<ExprId>,
    /// Whether it belongs to an integral over a moving window, which starts
    /// from zero however the simulation starts.
    pub moving: bool,
    /// Whether it starts from `initial` even if everything else starts from
    /// rest.
    pub anchored: bool,
    /// The value after a reset, if it is not `initial`.
    pub restart: Option<ExprId>,
    /// Where the integral was written.
    pub origin: Origin,
}

/// When a condition must hold.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Stage {
    /// At the start and during the whole run.
    Always,
    /// Only for the values a run starts from.
    Start,
    /// When the event at this position makes its assignments.
    Event(usize),
    /// When the chart at the first position enters the mode with this number.
    Entry(usize, usize),
    /// When the integral at this position starts again.
    Reset(usize),
}

/// What a condition is about.
#[derive(Debug, Clone, PartialEq)]
pub enum Subject {
    /// The assertion at this position in the model.
    Assertion(usize),
    /// A query must stay within its table.
    Query {
        /// Position in the queries of the model.
        index: usize,
        /// The table.
        table: Table,
        /// The coordinates that are looked up.
        point: Vec<ExprId>,
    },
}

/// A condition that must hold.
#[derive(Debug, Clone, PartialEq)]
pub struct Check {
    /// What must be true.
    pub condition: ExprId,
    /// When it must be true.
    pub stage: Stage,
    /// Whether it depends only on parameters.
    pub fixed: bool,
    /// What it is about.
    pub subject: Subject,
}

/// How a mode chart runs. It has the same position as the chart in the model.
#[derive(Debug, Clone, PartialEq)]
pub struct ChartPlan {
    /// Holds the number of the active mode.
    pub active: SymbolId,
    /// The first of these modes whose condition holds is active at the start,
    /// or else the first mode.
    pub initial: Vec<(ModeId, ExprId)>,
    /// For each mode, what is assigned when it is entered.
    pub entry: Vec<Vec<(SymbolId, ExprId)>>,
    /// The first of those enabled is taken.
    pub transitions: Vec<TransitionPlan>,
}

/// A change of the mode of a chart.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TransitionPlan {
    /// The mode it leaves.
    pub from: ModeId,
    /// A mode that is active for one micro-step on the way.
    pub through: Option<ModeId>,
    /// The mode it leads to.
    pub to: ModeId,
    /// Enables the transition while `from` is active.
    pub condition: ExprId,
}

/// The value of an expression some time ago.
#[derive(Debug, Clone, PartialEq)]
pub struct DelayPlan {
    /// The delayed value.
    pub output: SymbolId,
    /// The value to delay.
    pub input: ExprId,
    /// How long ago.
    pub delay: ExprId,
    /// The longest delay allowed.
    pub maximum: ExprId,
    /// The value before the start, or `None` for the value at the start.
    pub history: Option<ExprId>,
    /// The integral that `input` is, if this delay belongs to an integral over
    /// a moving window. Only differences between the two matter, so both may be
    /// shifted together.
    pub integral: Option<SymbolId>,
    /// The variable that messages name.
    pub of: SymbolId,
    /// Where the delay was written.
    pub origin: Origin,
}

/// A value that follows steps of another in ramps.
#[derive(Debug, Clone, PartialEq)]
pub struct RampPlan {
    /// The value with ramps.
    pub output: SymbolId,
    /// The value with steps.
    pub input: ExprId,
    /// Time before a ramp starts.
    pub delay: ExprId,
    /// Duration of a rising ramp.
    pub rise: ExprId,
    /// Duration of a falling ramp.
    pub fall: ExprId,
    /// Whether a ramp that turns back takes only a part of its time.
    pub proportional: bool,
    /// Where the operator was written.
    pub origin: Origin,
}

/// A value computed from samples, for small-signal analyses. Events compute it
/// during a simulation.
#[derive(Debug, Clone, PartialEq)]
pub struct SamplerPlan {
    /// The computed value.
    pub output: SymbolId,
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

/// A source of noise.
#[derive(Debug, Clone, PartialEq)]
pub struct NoisePlan {
    /// The input that it drives.
    pub symbol: SymbolId,
    /// Name of the component it belongs to. Empty for the model itself.
    pub owner: String,
    /// What reports call it. May be empty.
    pub label: String,
    /// Its density.
    pub kind: NoiseKind,
    /// Where it was written.
    pub origin: Origin,
}

/// A sine wave for small-signal analyses.
#[derive(Debug, Clone, PartialEq)]
pub struct StimulusPlan {
    /// The input that it drives.
    pub symbol: SymbolId,
    /// The analysis in which it acts, such as `ac`.
    pub analysis: String,
    /// Its size.
    pub magnitude: ExprId,
    /// Its phase in radians.
    pub phase: ExprId,
}

/// A hint on how far a value should move in one iteration.
#[derive(Debug, Clone, PartialEq)]
pub struct LimitPlan {
    /// The value.
    pub argument: ExprId,
    /// Stands for the proposed value in `limited`.
    pub proposed: SymbolId,
    /// Stands for the value before in `limited`.
    pub before: SymbolId,
    /// The value to go to instead.
    pub limited: ExprId,
}

/// A value that follows another with a limited rate. The equations make
/// `output` equal to `input` while `limited` is zero, and to `level` otherwise.
#[derive(Debug, Clone, PartialEq)]
pub struct SlewPlan {
    /// The limited value.
    pub output: SymbolId,
    /// Zero, or the sign of the direction in which the limit applies.
    pub limited: SymbolId,
    /// The value while the limit applies.
    pub level: SymbolId,
    /// The value to follow.
    pub input: ExprId,
    /// Largest rate of increase.
    pub rise: ExprId,
    /// Largest rate of decrease, as a positive number.
    pub fall: ExprId,
    /// Where the operator was written.
    pub origin: Origin,
}

/// A part of what a component stores or loses, for energy accounts. A
/// simulation does not need it.
#[derive(Debug, Clone, PartialEq)]
pub struct EnergyPlan {
    /// Hierarchical name of the component; empty for the outermost.
    pub owner: String,
    /// What it is.
    pub kind: EnergyKind,
    /// The energy in joules or the power in watts. With phasors, its mean.
    pub value: ExprId,
    /// With phasors, what oscillates of a stored energy: the factors of the sine
    /// and the cosine with the nominal frequency, and then with twice that. Empty
    /// if nothing does.
    pub waves: Vec<ExprId>,
    /// Symbols of which these need the rate of change. The simulation does
    /// not know these rates; whoever evaluates them supplies them behind the
    /// [symbols of the model](crate::CompiledModel::symbol_count), in this order.
    pub rates: Vec<SymbolId>,
    /// Where it was written.
    pub origin: Origin,
}

impl Runtime {
    fn analog_expressions(&self) -> Vec<ExprId> {
        let mut list: Vec<ExprId> = self.step_bounds.iter().map(|(bound, _)| *bound).collect();
        for sampler in &self.samplers {
            list.extend([sampler.input, sampler.period]);
            list.extend(sampler.numerator.iter().chain(&sampler.denominator));
        }
        list.extend(self.noises.iter().flat_map(|noise| noise.kind.operands()));
        list.extend(self.stimuli.iter().flat_map(|s| [s.magnitude, s.phase]));
        list.extend(self.limits.iter().flat_map(|limit| [limit.argument, limit.limited]));
        list
    }

    /// Every expression that a simulation needs. [`Runtime::energies`] are not
    /// among them.
    #[must_use]
    pub fn expressions(&self) -> Vec<ExprId> {
        let events = self.events.iter().flat_map(|event| {
            let trigger = event.trigger.operands().into_iter().copied();
            let messages = event.messages.iter().flat_map(Message::operands).copied();
            trigger.chain(event.updates.iter().map(|(_, value)| *value)).chain(messages)
        });
        let charts = self.charts.iter().flat_map(|chart| {
            let entry = chart.entry.iter().flatten().map(|(_, value)| *value);
            chart.transitions.iter().map(|t| t.condition).chain(entry)
        });
        let past = self
            .delays
            .iter()
            .flat_map(|d| vec![d.input, d.delay, d.maximum])
            .chain(self.ramps.iter().flat_map(|r| vec![r.input, r.delay, r.rise, r.fall]))
            .chain(self.slews.iter().flat_map(|s| vec![s.input, s.rise, s.fall]));
        let integrals = (self.integrals.iter())
            .flat_map(|i| i.reset.into_iter().chain([i.initial]).chain(i.restart));
        let analog = self.analog_expressions();
        let start = self.initial_equations.iter().map(|(residual, _)| *residual);
        let checks = self.checks.iter().flat_map(|check| {
            let point = match &check.subject {
                Subject::Query { point, .. } => point.as_slice(),
                Subject::Assertion(_) => &[],
            };
            point.iter().copied().chain([check.condition])
        });
        events
            .chain(charts)
            .chain(analog)
            .chain(integrals)
            .chain(past)
            .chain(start)
            .chain(checks)
            .collect()
    }
}

/// Everything a simulation needs besides the equations. All expressions are in
/// the graph of the [`CompiledModel`](crate::CompiledModel).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Runtime {
    /// Wanted initial values.
    pub targets: Vec<Target>,
    /// Expressions that are zero at the start, with their position in the
    /// initial equations of the model.
    pub initial_equations: Vec<(ExprId, usize)>,
    /// Events in the order of the model.
    pub events: Vec<EventPlan>,
    /// Integrals in the order of the model.
    pub integrals: Vec<IntegralPlan>,
    /// Conditions that must hold. Ignored assertions are left out.
    pub checks: Vec<Check>,
    /// Mode charts in the order of the model.
    pub charts: Vec<ChartPlan>,
    /// Delayed values.
    pub delays: Vec<DelayPlan>,
    /// Values with ramps instead of steps.
    pub ramps: Vec<RampPlan>,
    /// Values with a limited rate of change.
    pub slews: Vec<SlewPlan>,
    /// Values computed from samples.
    pub samplers: Vec<SamplerPlan>,
    /// Symbols that hold the code of the present [`Phase`](rustscape_ir::Phase).
    pub phases: Vec<SymbolId>,
    /// Upper limits of the next step in seconds.
    pub step_bounds: Vec<(ExprId, Origin)>,
    /// Sources of noise.
    pub noises: Vec<NoisePlan>,
    /// Sources that act only in small-signal analyses.
    pub stimuli: Vec<StimulusPlan>,
    /// Hints for the search of a solution.
    pub limits: Vec<LimitPlan>,
    /// What components say about the energy they store and lose.
    pub energies: Vec<EnergyPlan>,
    /// The symbol that receives the value of each input.
    pub inputs: BTreeMap<String, SymbolId>,
    /// Where the typical size of each model variable comes from.
    pub(crate) nominal_sources: Vec<NominalSource>,
}
