//! Checked statements of the analog block.

use std::sync::Arc;

use super::expression::{Access, Argument, ExpressionId, Target};
use super::system::SystemTask;
use crate::syntax::Place;

/// Identifies a named block within one body, for `disable`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct BlockId(pub u32);

/// Identifies a named event of a module.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct EventId(pub u32);

/// A statement.
#[derive(Debug, Clone, PartialEq)]
pub struct Statement {
    /// What it does.
    pub kind: StatementKind,
    /// Where it is written.
    pub place: Place,
}

/// What a statement does. Loops over a genvar are unrolled.
#[derive(Debug, Clone, PartialEq)]
pub enum StatementKind {
    /// Statements in a block that `disable` can leave.
    Block(BlockId, Vec<Statement>),
    /// Gives a variable a value of its type.
    Assign(Target, ExpressionId),
    /// Gives several elements values. All values are calculated first.
    AssignArray(Vec<Target>, Vec<ExpressionId>),
    /// Adds a real value to a potential or flow.
    Contribute(Access, ExpressionId),
    /// The potential or flow of `target` is such that `left` equals `right`.
    /// `left` is a probe, perhaps within `ddt`, `idt` or `idtmod`; its nature
    /// gives the tolerance.
    Indirect {
        /// What is driven.
        target: Access,
        /// The left side of the equation.
        left: ExpressionId,
        /// The right side.
        right: ExpressionId,
    },
    /// The first branch whose condition is not zero, or else the second list.
    If(Vec<(ExpressionId, Vec<Statement>)>, Vec<Statement>),
    /// The first branch with a value equal to the first operand, or else the
    /// second list. The values have the type of the operand.
    Case(ExpressionId, Vec<(Vec<ExpressionId>, Vec<Statement>)>, Vec<Statement>),
    /// Repeats the body as often as the value says at the beginning.
    Repeat(ExpressionId, Vec<Statement>),
    /// Repeats the body while the condition is not zero.
    While(ExpressionId, Vec<Statement>),
    /// An assignment, a condition, an assignment after each pass, and the
    /// body.
    For(Box<Statement>, ExpressionId, Box<Statement>, Vec<Statement>),
    /// Runs the body when one of the events happens.
    Event(Vec<Event>, Vec<Statement>),
    /// A task of the simulator.
    Task(SystemTask, Vec<Argument>),
    /// `->`: makes a named event happen.
    Trigger(EventId),
    /// Leaves the block.
    Disable(BlockId),
    /// Leaves the innermost loop.
    Break,
    /// Goes to the next pass of the innermost loop.
    Continue,
    /// Leaves the function, perhaps with its value.
    Return(Option<ExpressionId>),
}

/// An event to which a statement reacts. The arguments are those of the
/// language in the same order.
#[derive(Debug, Clone, PartialEq)]
pub enum Event {
    /// The first point of an analysis, or of those with these names.
    InitialStep(Vec<Arc<str>>),
    /// The last point of an analysis, or of those with these names.
    FinalStep(Vec<Arc<str>>),
    /// An expression becomes zero: the expression, the direction, the
    /// tolerances of time and expression, and whether it is enabled.
    Cross(Vec<Argument>),
    /// An expression becomes positive: the expression, both tolerances, and
    /// whether it is enabled.
    Above(Vec<Argument>),
    /// A time is reached: the first time, the period, the tolerance, and
    /// whether it is enabled.
    Timer(Vec<Argument>),
    /// `->` was executed.
    Named(EventId),
    /// An event of the digital part, by its number in the design.
    Digital(u32),
}
