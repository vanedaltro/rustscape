//! The language-neutral equation model.
//!
//! Every front end produces the same thing: a [`Library`] of domains and
//! components. [`Library::flatten`] turns one component into a [`Model`], a
//! list of variables and equations in the residual form `F(t, y, y', p) = 0`,
//! together with events and operators that carry their own state.

mod analog;
mod builder;
mod chart;
mod diagnostic;
mod differentiate;
mod divide;
mod draw;
mod dump;
mod evaluate;
mod expr;
mod fault;
mod filter;
mod flatten;
mod foreign;
mod graph;
mod limit;
mod lower;
mod mechanics;
mod message;
mod model;
mod moment;
mod network;
mod noise;
mod places;
mod random;
mod scene;
mod special;
mod table;
mod words;

pub use analog::{Analog, Limit, Noise, NoiseKind, Phase, Sampler, StepBound, Stimulus};
pub use builder::{Case, ComponentBuilder, DomainBuilder, UnfinishedComponent};
pub use chart::{ChartBuilder, ChartMode, ChartTransition, ModeChart};
pub use diagnostic::{Diagnostic, HostError, HostFailure, Origin, Severity};
pub use differentiate::{DEFAULT_SIZE_LIMIT, Derivative};
pub use divide::{Division, Passage};
pub use draw::{Draw, Law};
pub use evaluate::{Environment, Number, compare};
pub use expr::{Expr, ExprKind, NetworkLookup};
pub use fault::{
    Change, FAULT_MODES, FaultEnd, FaultParameter, FaultStart, Gap, GapKind, NodeNames, PartFaults,
    StatedFault, fault_mode_count, fault_transitions,
};
pub use filter::Polynomial;
pub use foreign::{
    Assignment, Constant, ConstantKind, ForeignParameter, ForeignPort, Guest, Host, Interface,
    Made, Order,
};
pub use graph::{
    BinaryOp, ChildId, ComponentId, DomainId, ExprId, Graph, HostId, ModeId, NodeId, NodeRef, Op,
    ParameterId, Shape, TableId, UnaryOp, VariableId,
};
pub use mechanics::{
    Assembly, Count, Description, Given, Item, ItemClass, Mechanics, Setting, Wants, Word,
};
pub use message::{Fill, Format, Level, Message, Notation, Part};
pub use model::{
    Action, Assertion, Branch, Child, Component, Connection, Crossing, DataSource, Direction,
    Domain, DomainData, DomainParameter, DomainVariable, EnergyKind, EnergyTerm, Equation, Event,
    FlowEnd, FlowEnergy, HostFunction, Initial, Library, Model, Node, NumberArray, Operator,
    OperatorInstance, Parameter, ParameterSource, Port, Priority, Query, ReferenceFlow, START_AID,
    StatedFlow, Stop, Storage, Target, Trigger, Variable, VariableKind,
};
pub use places::Parts;
pub use random::Random;
pub use scene::{Facets, Figure, Pose, Scene, Scenery, Strand, SurfaceWave, WaterSurface};
pub use special::{erf, erfc, modulo, remainder};
pub use table::{
    Ending, Extrapolation, Interpolation, Layout, Line, MAX_AXES, Partial, RANGE_SLACK, Samples,
    Style, Table,
};
