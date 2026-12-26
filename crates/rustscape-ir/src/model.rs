//! Domains, components and the flat model made from them.

use std::sync::Arc;

use rustscape_units::{Registry, Unit};
use serde::{Deserialize, Serialize};

use crate::analog::Analog;
use crate::chart::ModeChart;
use crate::diagnostic::{Diagnostic, Origin};
use crate::fault::{Change, PartFaults, StatedFault};
use crate::graph::{
    ChildId, ComponentId, DomainId, ExprId, Graph, HostId, NodeId, NodeRef, ParameterId, Shape,
    VariableId,
};
use crate::message::Message;
use crate::scene::Scene;
use crate::table::{Extrapolation, Interpolation, Table};

/// Stores bounds. Formats such as JSON have no infinity, so a side without a
/// limit is stored as nothing.
mod limits {
    use serde::{Deserialize, Deserializer, Serialize, Serializer};

    type Bounds = Option<(f64, f64)>;

    #[allow(clippy::ref_option)]
    pub fn serialize<S: Serializer>(bounds: &Bounds, to: S) -> Result<S::Ok, S::Error> {
        let finite = |limit: f64| limit.is_finite().then_some(limit);
        bounds.map(|(low, high)| (finite(low), finite(high))).serialize(to)
    }

    pub fn deserialize<'a, D: Deserializer<'a>>(from: D) -> Result<Bounds, D::Error> {
        let stored = Option::<(Option<f64>, Option<f64>)>::deserialize(from)?;
        let limits = |(low, high): (Option<f64>, Option<f64>)| {
            (low.unwrap_or(f64::NEG_INFINITY), high.unwrap_or(f64::INFINITY))
        };
        Ok(stored.map(limits))
    }
}

/// How the flow of a through variable carries energy.
///
/// Energy accounts find this out from the units where they leave no doubt: a
/// flow in watts is a power, and so is a flow times an across variable if this
/// gives watts. A domain states what they do not tell; see
/// [`DomainBuilder::carries`](crate::DomainBuilder::carries).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[non_exhaustive]
pub enum FlowEnergy {
    /// The flow is itself a power, such as a flow of heat.
    Power,
    /// The flow times an across variable is the power, as current times voltage.
    Product,
    /// The rate of change of the flow times an across variable is the power, as
    /// for magnetic flux and magnetomotive force.
    Rate,
    /// It carries no energy, or another flow of the domain has it already.
    Nothing,
}

/// An across or through variable of a domain.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DomainVariable {
    /// Name.
    pub name: String,
    /// Declared unit.
    pub unit: Unit,
    /// Shape of the value.
    pub shape: Shape,
    /// Typical size in SI units, used for scaling, if one was declared.
    #[serde(default)]
    pub nominal: Option<f64>,
    /// Lowest and highest value allowed at the start, in SI units.
    #[serde(default, with = "limits")]
    pub bounds: Option<(f64, f64)>,
    /// Value in SI units from which the search for a start begins.
    #[serde(default)]
    pub start: Option<f64>,
    /// How this flow carries energy, if the domain says so. Always `None` for an
    /// across variable.
    #[serde(default)]
    pub energy: Option<FlowEnergy>,
}

/// A value shared by everything on one network.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DomainParameter {
    /// Name.
    pub name: String,
    /// Declared unit.
    pub unit: Unit,
    /// Value in SI units if no component sets it.
    pub default: f64,
    /// Whether the domain was built for this value, so that it cannot be
    /// adjusted in a finished model.
    #[serde(default)]
    pub structural: bool,
}

/// An array of numbers, such as the breakpoints or values of a table.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct NumberArray {
    /// The size of each dimension; at least two.
    pub dims: Vec<usize>,
    /// The numbers in SI units, with the first dimension changing fastest.
    pub data: Vec<f64>,
}

/// An array of data shared by everything on one network.
///
/// Unlike a [`DomainParameter`] it is fixed when the model is built, and the
/// component that sets it may choose another size.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DomainData {
    /// Name.
    pub name: String,
    /// Declared unit.
    pub unit: Unit,
    /// The numbers if no component sets them.
    pub default: NumberArray,
}

/// A kind of physical connection.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Domain {
    /// Name.
    pub name: String,
    /// Variables that are equal at connected nodes.
    pub across: Vec<DomainVariable>,
    /// Variables that sum to zero at connected nodes.
    pub through: Vec<DomainVariable>,
    /// Shared parameters.
    pub parameters: Vec<DomainParameter>,
    /// Shared arrays of data.
    #[serde(default)]
    pub data: Vec<DomainData>,
    /// Expressions of the domain equations. `Variable` and `Parameter` entries
    /// index `across` and `parameters`.
    pub graph: Graph,
    /// Relations that hold at every connection point.
    pub equations: Vec<Equation>,
    /// Conditions that must hold at every connection point.
    #[serde(default)]
    pub assertions: Vec<Assertion>,
    /// Queries in the expressions that must stay within their table.
    #[serde(default)]
    pub queries: Vec<Query>,
    /// If a network needs a path to a reference, advice on how to provide one.
    pub reference: Option<String>,
    /// If a network needs a place that can store what flows, such as a volume
    /// of fluid.
    #[serde(default)]
    pub storage: Option<Storage>,
    /// Named domains that one connection joins together. A bundle has no
    /// variables of its own.
    pub members: Vec<(String, DomainId)>,
    /// Where it was declared.
    pub origin: Origin,
}

/// A function implemented by the host program.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct HostFunction {
    /// Name.
    pub name: String,
    /// Unit of each argument. Values are passed in SI.
    pub arguments: Vec<Unit>,
    /// Unit of the result, which is returned in SI.
    pub result: Unit,
    /// Host functions giving the derivative by each argument, if supplied.
    pub partials: Vec<Option<HostId>>,
}

/// How a variable changes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum VariableKind {
    /// Determined by equations at every moment.
    Continuous,
    /// Changes only at events.
    Discrete,
    /// Supplied from outside.
    Input,
}

/// How the names of factors begin that
/// [`start_aid`](crate::ComponentBuilder::start_aid) adds.
pub const START_AID: &str = "aid#";

/// How strongly an initial value is wanted.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[allow(missing_docs)]
pub enum Priority {
    High,
    Low,
    /// Not wanted at all; only where the search for a start begins.
    None,
}

/// A wanted initial value.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Initial {
    /// The value; depends only on parameters.
    pub value: ExprId,
    /// How strongly it is wanted.
    pub priority: Priority,
}

/// An unknown.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Variable {
    /// Name; in a [`Model`], the full hierarchical name.
    pub name: String,
    /// Declared unit. Values are in SI.
    pub unit: Unit,
    /// Shape of the value.
    pub shape: Shape,
    /// How it changes.
    pub kind: VariableKind,
    /// Typical size in SI units, used for scaling, if one was declared.
    pub nominal: Option<f64>,
    /// Lowest and highest value allowed at the start, in SI units.
    #[serde(with = "limits")]
    pub bounds: Option<(f64, f64)>,
    /// Wanted initial value.
    pub initial: Option<Initial>,
    /// Where it was declared.
    pub origin: Origin,
}

/// A value fixed during a simulation.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Parameter {
    /// Name; in a [`Model`], the full hierarchical name.
    pub name: String,
    /// Declared unit. Values are in SI.
    pub unit: Unit,
    /// Value in terms of other parameters, or `None` if one must be given.
    pub value: Option<ExprId>,
    /// Whether it decides the shape of the model, such as an array size, so
    /// that it cannot change after compilation.
    pub structural: bool,
    /// Where it was declared.
    pub origin: Origin,
}

/// A connection point of a component.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Node {
    /// Name.
    pub name: String,
    /// Kind of connection.
    pub domain: DomainId,
    /// Where it was declared.
    pub origin: Origin,
}

/// One end of a [`Branch`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct FlowEnd {
    /// The node.
    pub node: NodeRef,
    /// Which through variable of its domain flows.
    pub through: u32,
}

/// A flow through a component between two nodes.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Branch {
    /// The component variable holding the flow.
    pub variable: VariableId,
    /// Where the flow enters the component, or `None` for the reference.
    pub from: Option<FlowEnd>,
    /// Where the flow leaves the component, or `None` for the reference.
    pub to: Option<FlowEnd>,
    /// Where it was declared.
    pub origin: Origin,
}

/// An equation `residual = 0`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Equation {
    /// Hierarchical name of the component or connection point it belongs to.
    /// Empty inside a component definition.
    pub owner: String,
    /// The expression that must be zero.
    pub residual: ExprId,
    /// Where it was written, or what it was generated from.
    pub origin: Origin,
}

/// What happens when an assertion is violated.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Action {
    /// The simulation stops.
    Error,
    /// The simulation continues and reports a warning, once for each time the
    /// condition becomes false.
    Warn,
    /// Nothing. The condition is checked for units but never evaluated.
    Ignore,
}

/// A condition that must hold while a model runs.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Assertion {
    /// Hierarchical name of the component or connection point it belongs to.
    /// Empty inside a component definition.
    pub owner: String,
    /// What must be true.
    pub condition: ExprId,
    /// What to tell the user if it is not. May be empty.
    pub message: String,
    /// What happens then.
    pub action: Action,
    /// Whether it is checked only at the start.
    pub only_at_start: bool,
    /// Where it was written.
    pub origin: Origin,
}

/// What a component says about the energy that enters it at its ports.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum EnergyKind {
    /// Energy in joules that it holds and can give back.
    Stored,
    /// Power in watts that leaves it in another way than through ports that
    /// carry power, usually as heat. Negative if energy comes in that way.
    Lost,
}

/// A part of the energy that a component stores, or of the power it loses.
///
/// Together these say where the energy goes that enters at the ports: it is
/// the increase of all that is stored plus the integral of all that is lost.
/// They have no influence on a simulation. Energy accounts use them, and
/// compare them with the equations.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct EnergyTerm {
    /// Hierarchical name of the component it belongs to. Empty inside a
    /// component definition.
    pub owner: String,
    /// What it is.
    pub kind: EnergyKind,
    /// The energy or power.
    pub value: ExprId,
    /// In a model with amplitudes, where `value` is a mean: what oscillates of a
    /// stored energy, as the factors of the sine and the cosine with the nominal
    /// frequency, and then with twice that. Otherwise empty.
    pub waves: Vec<ExprId>,
    /// Where it was written.
    pub origin: Origin,
}

/// A query of a table with [`Extrapolation::Error`].
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Query {
    /// Hierarchical name of the component or connection point it belongs to.
    /// Empty inside a component definition.
    pub owner: String,
    /// The [`Lookup`](crate::Op::Lookup) entry.
    pub lookup: ExprId,
    /// Where it was written.
    pub origin: Origin,
}

/// What causes an event.
///
/// `E` is [`Expr`](crate::Expr) while a component is being built and
/// [`ExprId`] afterwards.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum Trigger<E = ExprId> {
    /// The start of the simulation, once all variables have their initial
    /// values.
    Start,
    /// The moment a condition changes from false to true. The moment is
    /// searched for even if the condition is marked quiet.
    BecomesTrue(E),
    /// At least one of several triggers.
    Any(Vec<Self>),
    /// All of several triggers at the same moment.
    All(Vec<Self>),
    /// A trigger, provided that a condition holds just before the event.
    While(Box<Self>, E),
    /// The first trigger without the second at the same moment.
    Unless(Box<Self>, Box<Self>),
    /// The moment a value passes through zero.
    Crosses(Box<Crossing<E>>),
    /// Points in time, which steps meet exactly: the first and, if a period
    /// is given, all later multiples of it. A period that is not positive counts as none.
    /// If the times change, the next event follows from the latest ones.
    Timer(E, Option<E>),
    /// The end of the simulation, or of the analysis that the values are for.
    End,
    /// Every point in time for which the simulation finds a solution: the
    /// start, the end of each step, and events, but only once at each moment.
    /// How many points there are depends on the settings of the simulation.
    Point,
}

/// How a value passes through zero.
///
/// A value of exactly zero belongs to the side it came from. A value that is
/// zero at the start has not come from anywhere, so that leaving zero is no
/// crossing.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Crossing<E = ExprId> {
    /// Whether the watched value is above zero.
    pub above: E,
    /// Whether it is below zero.
    pub below: E,
    /// Whether a change from below to above counts now.
    pub rising: E,
    /// Whether a change from above to below counts now.
    pub falling: E,
    /// The size of the watched value, for `value_tolerance`.
    pub size: E,
    /// How late the event may be found, in seconds, if this should be closer
    /// than the settings of the simulation ask for.
    pub time_tolerance: Option<E>,
    /// How large the watched value may be when the event is found.
    pub value_tolerance: Option<E>,
    /// Whether leaving zero after the start counts, too.
    pub from_zero: bool,
}

impl<E> Crossing<E> {
    fn operands(&self) -> Vec<&E> {
        [&self.above, &self.below, &self.rising, &self.falling, &self.size]
            .into_iter()
            .chain(self.time_tolerance.as_ref())
            .chain(self.value_tolerance.as_ref())
            .collect()
    }

    fn try_map<T, F>(&self, map: &mut impl FnMut(&E) -> Result<T, F>) -> Result<Crossing<T>, F> {
        Ok(Crossing {
            above: map(&self.above)?,
            below: map(&self.below)?,
            rising: map(&self.rising)?,
            falling: map(&self.falling)?,
            size: map(&self.size)?,
            time_tolerance: self.time_tolerance.as_ref().map(&mut *map).transpose()?,
            value_tolerance: self.value_tolerance.as_ref().map(map).transpose()?,
            from_zero: self.from_zero,
        })
    }
}

impl<E> Trigger<E> {
    /// Every expression in the trigger, in order.
    pub fn operands(&self) -> Vec<&E> {
        match self {
            Self::Start | Self::End | Self::Point => Vec::new(),
            Self::Crosses(crossing) => crossing.operands(),
            Self::Timer(first, period) => std::iter::once(first).chain(period).collect(),
            Self::BecomesTrue(condition) => vec![condition],
            Self::Any(list) | Self::All(list) => list.iter().flat_map(Self::operands).collect(),
            Self::While(trigger, condition) => {
                trigger.operands().into_iter().chain([condition]).collect()
            }
            Self::Unless(yes, no) => yes.operands().into_iter().chain(no.operands()).collect(),
        }
    }

    /// Replaces every expression, in the order of [`Trigger::operands`].
    ///
    /// # Errors
    ///
    /// Fails with the first error of `map`.
    pub fn try_map<T, F>(&self, map: &mut impl FnMut(&E) -> Result<T, F>) -> Result<Trigger<T>, F> {
        let list = |items: &[Self], map: &mut _| -> Result<Vec<Trigger<T>>, F> {
            items.iter().map(|item| item.try_map(map)).collect()
        };
        Ok(match self {
            Self::Start => Trigger::Start,
            Self::End => Trigger::End,
            Self::Point => Trigger::Point,
            Self::Crosses(crossing) => Trigger::Crosses(Box::new(crossing.try_map(map)?)),
            Self::Timer(first, period) => {
                Trigger::Timer(map(first)?, period.as_ref().map(map).transpose()?)
            }
            Self::BecomesTrue(condition) => Trigger::BecomesTrue(map(condition)?),
            Self::Any(items) => Trigger::Any(list(items, map)?),
            Self::All(items) => Trigger::All(list(items, map)?),
            Self::While(trigger, condition) => {
                Trigger::While(Box::new(trigger.try_map(map)?), map(condition)?)
            }
            Self::Unless(yes, no) => {
                Trigger::Unless(Box::new(yes.try_map(map)?), Box::new(no.try_map(map)?))
            }
        })
    }

    /// Whether it can happen at the start of a simulation.
    #[must_use]
    pub fn includes_start(&self) -> bool {
        match self {
            Self::Start | Self::Point => true,
            Self::BecomesTrue(_) | Self::Crosses(_) | Self::Timer(..) | Self::End => false,
            Self::Any(items) | Self::All(items) => items.iter().any(Self::includes_start),
            Self::While(trigger, _) | Self::Unless(trigger, _) => trigger.includes_start(),
        }
    }
}

/// Assignments made at one moment. All new values are computed from the
/// values before the event.
///
/// Events of different clauses are independent and may not assign the same
/// variable. Events of one clause exclude each other: of those that are
/// triggered together, only the first happens. In a sequence, all of them
/// happen one after another.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Event {
    /// What causes it.
    pub trigger: Trigger,
    /// Whether it belongs to the same clause as the event before it.
    pub otherwise: bool,
    /// Whether it follows the event before it in a sequence: it happens even if
    /// that one does, and finds the values that the earlier ones assigned.
    #[serde(default)]
    pub then: bool,
    /// Whether the simulation stops after the event.
    #[serde(default)]
    pub stop: Option<Stop>,
    /// Whether it gives values that belong to the initial equations. It happens
    /// before the start event, and a condition that it makes true was true from
    /// the start and did not become true.
    #[serde(default)]
    pub initial: bool,
    /// Discrete variables and their new values.
    pub updates: Vec<(VariableId, ExprId)>,
    /// What the model writes at the event.
    #[serde(default)]
    pub messages: Vec<Message>,
    /// Where it was written.
    pub origin: Origin,
}

/// How a model stops a simulation.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Stop {
    /// The simulation is over.
    Finish,
    /// The simulation waits and can be continued.
    Pause,
}

/// Which way a value passes through zero.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[allow(missing_docs)]
pub enum Direction {
    Rising,
    Falling,
    Either,
}

/// An operation that remembers something about the past.
///
/// `E` is [`Expr`](crate::Expr) while a component is being built and
/// [`ExprId`] afterwards.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum Operator<E> {
    /// The time integral of `input`, set to `initial` at the start and
    /// whenever `reset` becomes true.
    Integral {
        /// The integrand.
        input: E,
        /// Value at the start and after a reset.
        initial: E,
        /// Condition that restarts the integral.
        reset: Option<E>,
    },
    /// The value of `input` a time `delay` ago.
    Delay {
        /// The value to delay.
        input: E,
        /// How long ago.
        delay: E,
        /// Upper limit on `delay`, in terms of parameters; needed if it
        /// varies.
        maximum: Option<E>,
        /// The result until the delay has passed since the start, in terms of
        /// parameters and the present time. Without it, `input` has always had its value at the start.
        history: Option<E>,
    },
    /// The integral of `input` over the last `window` seconds. Before the
    /// start, `input` counts as zero.
    MovingIntegral {
        /// The integrand.
        input: E,
        /// How far back the integral reaches, in terms of parameters.
        window: E,
    },
    /// Turns steps of `input` into ramps.
    Transition {
        /// A value that changes in steps.
        input: E,
        /// Time before a ramp starts.
        delay: E,
        /// Duration of a rising ramp.
        rise: E,
        /// Duration of a falling ramp.
        fall: E,
    },
    /// Follows `input` with a limited rate of change.
    Slew {
        /// The value to follow.
        input: E,
        /// Largest rate of increase.
        rise: E,
        /// Largest rate of decrease, as a positive number.
        fall: E,
    },
    /// The time at which `input` last passed through zero, or -1 s if it has
    /// not done so yet.
    LastCrossing {
        /// The watched value.
        input: E,
        /// Which crossings count.
        direction: Direction,
    },
    /// A transfer function with polynomial coefficients in ascending powers.
    Laplace {
        /// The filtered value.
        input: E,
        /// Numerator coefficients.
        numerator: Vec<E>,
        /// Denominator coefficients.
        denominator: Vec<E>,
    },
}

impl<E> Operator<E> {
    /// Every expression in the operator, in declaration order.
    pub fn operands(&self) -> Vec<&E> {
        match self {
            Self::Integral { input, initial, reset } => {
                [Some(input), Some(initial), reset.as_ref()].into_iter().flatten().collect()
            }
            Self::Delay { input, delay, maximum, history } => {
                let optional = [maximum.as_ref(), history.as_ref()];
                [input, delay].into_iter().chain(optional.into_iter().flatten()).collect()
            }
            Self::MovingIntegral { input, window } => vec![input, window],
            Self::Transition { input, delay, rise, fall } => vec![input, delay, rise, fall],
            Self::Slew { input, rise, fall } => vec![input, rise, fall],
            Self::LastCrossing { input, .. } => vec![input],
            Self::Laplace { input, numerator, denominator } => {
                std::iter::once(input).chain(numerator).chain(denominator).collect()
            }
        }
    }

    /// Replaces every expression, in the order of [`Operator::operands`].
    pub(crate) fn try_map<T, F>(
        &self,
        mut map: impl FnMut(&E) -> Result<T, F>,
    ) -> Result<Operator<T>, F> {
        Ok(match self {
            Self::Integral { input, initial, reset } => Operator::Integral {
                input: map(input)?,
                initial: map(initial)?,
                reset: reset.as_ref().map(map).transpose()?,
            },
            Self::Delay { input, delay, maximum, history } => Operator::Delay {
                input: map(input)?,
                delay: map(delay)?,
                maximum: maximum.as_ref().map(&mut map).transpose()?,
                history: history.as_ref().map(map).transpose()?,
            },
            Self::MovingIntegral { input, window } => {
                Operator::MovingIntegral { input: map(input)?, window: map(window)? }
            }
            Self::Transition { input, delay, rise, fall } => Operator::Transition {
                input: map(input)?,
                delay: map(delay)?,
                rise: map(rise)?,
                fall: map(fall)?,
            },
            Self::Slew { input, rise, fall } => {
                Operator::Slew { input: map(input)?, rise: map(rise)?, fall: map(fall)? }
            }
            Self::LastCrossing { input, direction } => {
                Operator::LastCrossing { input: map(input)?, direction: *direction }
            }
            Self::Laplace { input, numerator, denominator } => Operator::Laplace {
                input: map(input)?,
                numerator: numerator.iter().map(&mut map).collect::<Result<_, _>>()?,
                denominator: denominator.iter().map(&mut map).collect::<Result<_, _>>()?,
            },
        })
    }
}

/// An operator and the variable holding its result.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct OperatorInstance {
    /// What it does.
    pub operator: Operator<ExprId>,
    /// The variable it determines.
    pub output: VariableId,
    /// Where it was written.
    pub origin: Origin,
}

/// An initial value that a parent wants for a variable of a child.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Target {
    /// The variable.
    pub variable: VariableId,
    /// The value in terms of the parent's parameters, or `None` to keep that
    /// of the child.
    pub value: Option<ExprId>,
    /// How strongly it is wanted, or `None` to keep that of the child.
    pub priority: Option<Priority>,
    /// The typical size in SI units, or `None` to keep that of the child.
    #[serde(default)]
    pub nominal: Option<f64>,
    /// The lower limit of the start in SI units, if it is changed.
    #[serde(default)]
    pub lower: Option<f64>,
    /// The upper limit of the start in SI units, if it is changed.
    #[serde(default)]
    pub upper: Option<f64>,
}

impl Target {
    /// A target that changes nothing about a variable.
    pub(crate) fn new(variable: VariableId) -> Self {
        let (value, priority) = (None, None);
        Self { variable, value, priority, nominal: None, lower: None, upper: None }
    }
}

/// A component used inside another.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Child {
    /// Name.
    pub name: String,
    /// Its definition.
    pub component: ComponentId,
    /// Values for its parameters, in terms of the parent's parameters.
    pub bindings: Vec<(ParameterId, ExprId)>,
    /// Initial values for its variables, in place of its own.
    #[serde(default)]
    pub targets: Vec<Target>,
    /// Where it was declared.
    pub origin: Origin,
}

/// A node of a component or of one of its children.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Port {
    /// The child, or `None` for the component itself.
    pub child: Option<ChildId>,
    /// The node.
    pub node: NodeRef,
}

/// A node of the component itself.
impl From<NodeRef> for Port {
    fn from(node: NodeRef) -> Self {
        Self { child: None, node }
    }
}

/// Two connected ports.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Connection {
    /// The connected ports.
    pub ports: [Port; 2],
    /// Where it was written.
    pub origin: Origin,
}

/// A component setting a parameter of the networks it is connected to.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ParameterSource {
    /// Node on the network.
    pub node: NodeRef,
    /// Which parameter of the domain.
    pub parameter: u32,
    /// The value, in terms of the component's parameters.
    pub value: ExprId,
    /// Where it was written.
    pub origin: Origin,
}

/// A component giving data to the networks it is connected to.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DataSource {
    /// Node on the network.
    pub node: NodeRef,
    /// Which array of the domain.
    pub data: u32,
    /// The numbers.
    pub value: NumberArray,
    /// Where it was written.
    pub origin: Origin,
}

/// What the networks of a domain need so that the amount of something, such as
/// the mass of a fluid, can change somewhere.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Storage {
    /// The through variable that must be able to reach a store.
    pub through: u32,
    /// Advice on how to provide one.
    pub advice: String,
}

/// The definition of a component.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[allow(missing_docs)]
pub struct Component {
    pub name: String,
    pub graph: Graph,
    pub parameters: Vec<Parameter>,
    pub variables: Vec<Variable>,
    pub nodes: Vec<Node>,
    pub branches: Vec<Branch>,
    pub equations: Vec<Equation>,
    /// Equations that hold only at the start.
    pub initial_equations: Vec<Equation>,
    pub charts: Vec<ModeChart>,
    pub events: Vec<Event>,
    #[serde(default)]
    pub assertions: Vec<Assertion>,
    /// Queries that must stay within their table.
    #[serde(default)]
    pub queries: Vec<Query>,
    /// What it stores and loses, if it says so.
    #[serde(default)]
    pub energies: Vec<EnergyTerm>,
    pub operators: Vec<OperatorInstance>,
    /// What only analog hardware description languages ask for.
    #[serde(default)]
    pub analog: Analog,
    pub children: Vec<Child>,
    pub connections: Vec<Connection>,
    /// Ports connected to the reference of their domain.
    #[serde(default)]
    pub grounds: Vec<(Port, Origin)>,
    /// Inputs of children that get their value from an equation here.
    #[serde(default)]
    pub supplied: Vec<(ExprId, Origin)>,
    pub parameter_sources: Vec<ParameterSource>,
    /// Arrays of data that this component gives to its networks.
    #[serde(default)]
    pub data_sources: Vec<DataSource>,
    /// Whether networks on its nodes keep separate domain parameters.
    pub blocks_domain_parameters: bool,
    pub warnings: Vec<Diagnostic>,
    /// How it can be drawn, with paths that begin here.
    #[serde(skip)]
    pub scenes: Vec<Scene>,
    /// How it can fail, for tools.
    #[serde(skip)]
    pub faults: Arc<[StatedFault]>,
    /// Values that chosen faults give to its parameters.
    #[serde(skip)]
    pub changes: Vec<Change>,
    /// Where it was declared.
    pub origin: Origin,
}

impl Component {
    pub(crate) fn new(name: &str, origin: Origin) -> Self {
        Self {
            name: name.to_owned(),
            graph: Graph::default(),
            parameters: Vec::new(),
            variables: Vec::new(),
            nodes: Vec::new(),
            branches: Vec::new(),
            equations: Vec::new(),
            initial_equations: Vec::new(),
            charts: Vec::new(),
            events: Vec::new(),
            assertions: Vec::new(),
            queries: Vec::new(),
            energies: Vec::new(),
            operators: Vec::new(),
            analog: Analog::default(),
            children: Vec::new(),
            connections: Vec::new(),
            grounds: Vec::new(),
            supplied: Vec::new(),
            parameter_sources: Vec::new(),
            data_sources: Vec::new(),
            blocks_domain_parameters: false,
            warnings: Vec::new(),
            scenes: Vec::new(),
            faults: Arc::default(),
            changes: Vec::new(),
            origin,
        }
    }
}

/// Everything a model can refer to.
#[derive(Debug, Clone, Default)]
pub struct Library {
    /// Known units.
    pub units: Registry,
    domains: Vec<Domain>,
    components: Vec<Component>,
    hosts: Vec<HostFunction>,
}

impl Library {
    /// An empty library with the standard units.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Adds a domain.
    pub fn add_domain(&mut self, domain: Domain) -> DomainId {
        self.domains.push(domain);
        DomainId::new(self.domains.len() - 1)
    }

    /// Adds a component.
    pub fn add(&mut self, component: Component) -> ComponentId {
        self.components.push(component);
        ComponentId::new(self.components.len() - 1)
    }

    /// Declares a function that the host program will supply. `partials` gives
    /// the already declared derivative by each argument, where there is one.
    ///
    /// # Errors
    ///
    /// Fails if a unit is invalid or `partials` has the wrong length.
    pub fn add_host_function(
        &mut self,
        name: &str,
        arguments: &[&str],
        result: &str,
        partials: &[Option<HostId>],
    ) -> Result<HostId, Diagnostic> {
        let parse = |unit: &&str| {
            self.units.parse(unit).map_err(|e| {
                Diagnostic::error("invalid-unit", format!("host function `{name}`: {e}"))
            })
        };
        if partials.len() != arguments.len() {
            return Err(Diagnostic::error(
                "argument-count",
                format!(
                    "host function `{name}` has {} arguments but {} derivatives",
                    arguments.len(),
                    partials.len()
                ),
            ));
        }
        let function = HostFunction {
            name: name.to_owned(),
            arguments: arguments.iter().map(parse).collect::<Result<_, _>>()?,
            result: parse(&result)?,
            partials: partials.to_vec(),
        };
        self.hosts.push(function);
        Ok(HostId::new(self.hosts.len() - 1))
    }

    /// Checks and prepares data on a grid; see [`Table::gridded`].
    ///
    /// # Errors
    ///
    /// Fails like [`Table::gridded`].
    #[track_caller]
    pub fn gridded_table(
        &self,
        axes: &[(&[f64], &str)],
        values: (&[f64], &str),
        interpolation: Interpolation,
        extrapolation: Extrapolation,
    ) -> Result<Table, Diagnostic> {
        let origin = Origin::caller();
        Table::gridded(&self.units, axes, values, interpolation, extrapolation, &origin)
    }

    /// Checks and prepares data at irregular points; see [`Table::scattered`].
    ///
    /// # Errors
    ///
    /// Fails like [`Table::scattered`].
    #[track_caller]
    pub fn scattered_table(
        &self,
        coordinates: &[(&[f64], &str)],
        values: (&[f64], &str),
        extrapolation: Extrapolation,
    ) -> Result<Table, Diagnostic> {
        Table::scattered(&self.units, coordinates, values, extrapolation, &Origin::caller())
    }

    /// Looks up a domain.
    #[must_use]
    pub fn domain(&self, id: DomainId) -> &Domain {
        &self.domains[id.index()]
    }

    /// Looks up a component.
    #[must_use]
    pub fn component(&self, id: ComponentId) -> &Component {
        &self.components[id.index()]
    }

    /// All host functions.
    #[must_use]
    pub fn hosts(&self) -> &[HostFunction] {
        &self.hosts
    }

    /// The domain at a node, or of the member it names.
    pub(crate) fn domain_at(&self, nodes: &[Node], at: NodeRef) -> DomainId {
        let domain = nodes[at.node.index()].domain;
        at.member.map_or(domain, |member| self.domain(domain).members[member as usize].1)
    }

    /// The name of a node, or of the member it names.
    pub(crate) fn node_name(&self, nodes: &[Node], at: NodeRef) -> String {
        let node = &nodes[at.node.index()];
        at.member.map_or_else(
            || node.name.clone(),
            |member| {
                format!("{}.{}", node.name, self.domain(node.domain).members[member as usize].0)
            },
        )
    }
}

/// The flows that components send into a reference.
///
/// A reference takes any flow, so there is no conservation equation. The flows
/// are kept because they still pass the ports of components.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ReferenceFlow {
    /// Hierarchical name of the connection point.
    pub point: String,
    /// The through variable of its domain.
    pub through: String,
    /// Flow variables, and whether they count the flow out of a component.
    pub terms: Vec<(VariableId, bool)>,
    /// The component that connects this point to the reference; empty for the
    /// outermost.
    #[serde(default)]
    pub component: String,
}

/// What a domain says about the energy of a flow, at one connection point.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StatedFlow {
    /// Hierarchical name of the connection point.
    pub point: String,
    /// The through variable of its domain.
    pub through: String,
    /// How it carries energy.
    pub energy: FlowEnergy,
}

/// A complete system of equations without hierarchy.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[allow(missing_docs)]
pub struct Model {
    pub name: String,
    pub graph: Graph,
    pub parameters: Vec<Parameter>,
    pub variables: Vec<Variable>,
    pub equations: Vec<Equation>,
    /// Equations that hold only at the start.
    pub initial_equations: Vec<Equation>,
    /// Mode charts, whose equations depend on the active mode.
    pub charts: Vec<ModeChart>,
    pub events: Vec<Event>,
    #[serde(default)]
    pub assertions: Vec<Assertion>,
    /// Queries that must stay within their table.
    #[serde(default)]
    pub queries: Vec<Query>,
    /// What it stores and loses, if it says so.
    #[serde(default)]
    pub energies: Vec<EnergyTerm>,
    pub operators: Vec<OperatorInstance>,
    /// What only analog hardware description languages ask for.
    #[serde(default)]
    pub analog: Analog,
    pub hosts: Vec<HostFunction>,
    #[serde(default)]
    pub reference_flows: Vec<ReferenceFlow>,
    /// Where a domain says how a flow carries energy. Energy accounts use it; it
    /// has no influence on a simulation.
    #[serde(default)]
    pub stated_flows: Vec<StatedFlow>,
    pub warnings: Vec<Diagnostic>,
    /// How its parts can be drawn.
    #[serde(skip)]
    pub scenes: Vec<Scene>,
    /// How its parts can fail, for tools.
    #[serde(skip)]
    pub faults: Vec<PartFaults>,
}

impl Component {
    pub(crate) fn node(&self, name: &str) -> Option<NodeId> {
        self.nodes.iter().position(|node| node.name == name).map(NodeId::new)
    }
}
