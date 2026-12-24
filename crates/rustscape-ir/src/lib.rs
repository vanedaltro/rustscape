//! The language-neutral equation model.
//!
//! Every front end produces the same thing: a [`Library`] of domains and
//! components. [`Library::flatten`] turns one component into a [`Model`], a
//! list of variables and equations in the residual form `F(t, y, y', p) = 0`,
//! together with events and operators that carry their own state.

mod builder;
mod chart;
mod diagnostic;
mod differentiate;
mod dump;
mod evaluate;
mod expr;
mod flatten;
mod graph;
mod lower;
mod model;
mod special;
mod table;

pub use builder::{Case, ComponentBuilder, DomainBuilder, UnfinishedComponent};
pub use chart::{ChartBuilder, ChartMode, ChartTransition, ModeChart};
pub use diagnostic::{Diagnostic, HostError, HostFailure, Origin, Severity};
pub use differentiate::{DEFAULT_SIZE_LIMIT, Derivative};
pub use evaluate::{Environment, Number, compare};
pub use expr::{Expr, ExprKind};
pub use graph::{
    BinaryOp, ChildId, ComponentId, DomainId, ExprId, Graph, HostId, ModeId, NodeId, NodeRef, Op,
    ParameterId, Shape, TableId, UnaryOp, VariableId,
};
pub use model::{
    Action, Assertion, Branch, Child, Component, Connection, Direction, Domain, DomainParameter,
    DomainVariable, Equation, Event, FlowEnd, HostFunction, Initial, Library, Model, Node,
    Operator, OperatorInstance, Parameter, ParameterSource, Port, Priority, Query, ReferenceFlow,
    START_AID, Target, Trigger, Variable, VariableKind,
};
pub use special::{erf, erfc, modulo, remainder};
pub use table::{
    Extrapolation, Interpolation, Layout, MAX_AXES, Partial, RANGE_SLACK, Samples, Table,
};
