//! Checked expressions.
//!
//! The expressions of a module or function stand in one list, in which every
//! operand comes before the expression that uses it. A calculation from the
//! front to the back therefore needs no recursion, however long a sum is.

use std::sync::Arc;

use super::module::{BranchId, FunctionId, NodeId, ParameterId, VariableId};
use super::statement::Statement;
use super::system::{SystemFunction, SystemParameter};
use super::value::{Type, Value};
use crate::syntax::Place;

/// The position of an expression in [`Body::expressions`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct ExpressionId(pub u32);

/// When the value of an expression can change.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Variability {
    /// Never, unless a parameter is changed.
    Constant,
    /// Between two analyses, as `analysis("ac")` and `$temperature` do.
    Analysis,
    /// Between the parts of an analysis, as `analysis("ic")` does.
    Phase,
    /// At any time.
    Varying,
}

/// An expression with its type.
#[derive(Debug, Clone, PartialEq)]
pub struct Expression {
    /// What it is.
    pub kind: ExpressionKind,
    /// The type of its value.
    pub ty: Type,
    /// When it changes.
    pub variability: Variability,
    /// Where it is written.
    pub place: Place,
}

/// What an expression is. All conversions between types are explicit.
#[derive(Debug, Clone, PartialEq)]
pub enum ExpressionKind {
    /// A known value.
    Literal(Value),
    /// The value of a parameter.
    Parameter(ParameterId),
    /// An element of a parameter, one index for each dimension.
    ParameterElement(ParameterId, Vec<ExpressionId>),
    /// A parameter that every instance has.
    SystemParameter(SystemParameter),
    /// The value of a variable.
    Variable(VariableId),
    /// An element of a variable, one index for each dimension.
    VariableElement(VariableId, Vec<ExpressionId>),
    /// In the statements of a paramset: a variable of the module.
    ModuleVariable(VariableId),
    /// A value of the digital part: the position in
    /// [`super::Module::digital`], and what of it is meant.
    Digital(u32, crate::mixed::Plane),
    /// The operand in the type of this expression.
    Convert(ExpressionId),
    /// A sign and its operand.
    Unary(UnaryOperator, ExpressionId),
    /// An operator and its operands, which have one type.
    Binary(BinaryOperator, ExpressionId, ExpressionId),
    /// The second operand if the first is not zero, otherwise the third.
    Conditional(ExpressionId, ExpressionId, ExpressionId),
    /// A mathematical function.
    Math(MathFunction, Vec<ExpressionId>),
    /// A function that the module declares.
    Call(FunctionId, Vec<CallArgument>),
    /// The potential or flow of a branch.
    Probe(Access),
    /// An operator with a memory. Each one stands at one place and needs one
    /// memory in each instance.
    Operator(AnalogOperator, Vec<Argument>),
    /// `ddx`: the derivative of an expression with respect to a probe.
    Derivative(ExpressionId, Access),
    /// A source of noise.
    Noise(NoiseFunction, Vec<Argument>),
    /// `ac_stim`: the analysis, the magnitude and the phase in radians.
    Stimulus(Vec<Argument>),
    /// `analysis`: whether the present analysis has one of the names.
    Analysis(Vec<Arc<str>>),
    /// A function of the simulator.
    System(SystemFunction, Vec<Argument>),
    /// Texts after each other.
    Concat(Vec<ExpressionId>),
    /// Texts after each other, as often as the first operand says.
    Replicate(ExpressionId, Vec<ExpressionId>),
}

/// The potential or flow of a branch.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Access {
    /// Whether it is the flow and not the potential.
    pub flow: bool,
    /// The branch.
    pub branch: BranchId,
    /// The terminals are named in the opposite order, so the value has the
    /// opposite sign.
    pub reversed: bool,
}

/// An argument of an operator, task or function of the simulator.
#[derive(Debug, Clone, PartialEq)]
pub enum Argument {
    /// Nothing stands between the commas.
    Missing,
    /// A value.
    Value(ExpressionId),
    /// A list of values.
    List(Vec<ExpressionId>),
    /// A variable that receives a value.
    Target(Target),
    /// A whole array.
    Array(ArrayId),
    /// A potential or flow that is meant itself and not its value.
    Access(Access),
    /// A parameter that is meant itself.
    Parameter(ParameterId),
    /// The nodes of a net or port.
    Nodes(Vec<NodeId>),
    /// The position of a port in the head of the module.
    Port(usize),
    /// A function of the module.
    Function(FunctionId),
}

/// An array that is meant as a whole.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ArrayId {
    /// A parameter.
    Parameter(ParameterId),
    /// A variable.
    Variable(VariableId),
}

/// An argument of a function of the module, with all elements of an array.
#[derive(Debug, Clone, PartialEq)]
pub enum CallArgument {
    /// Values.
    Input(Vec<ExpressionId>),
    /// Receive the value of an `output` argument.
    Output(Vec<Target>),
    /// Give and receive the value of an `inout` argument.
    InOut(Vec<Target>),
}

/// What receives a value.
#[derive(Debug, Clone, PartialEq)]
pub struct Target {
    /// The variable.
    pub variable: VariableId,
    /// One index for each dimension.
    pub indices: Vec<ExpressionId>,
}

/// An operator with one operand.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UnaryOperator {
    /// `-`
    Negate,
    /// `!`
    Not,
    /// `~`
    BitNot,
}

/// An operator with two operands.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[expect(missing_docs, reason = "the names say it")]
pub enum BinaryOperator {
    Add,
    Subtract,
    Multiply,
    Divide,
    Remainder,
    Power,
    Equal,
    NotEqual,
    Less,
    LessEqual,
    Greater,
    GreaterEqual,
    And,
    Or,
    BitAnd,
    BitOr,
    BitXor,
    BitXnor,
    ShiftLeft,
    ShiftRight,
}

/// A mathematical function.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[expect(missing_docs, reason = "the names are those of the language")]
pub enum MathFunction {
    /// The natural logarithm.
    Ln,
    Ln1p,
    /// The logarithm to base ten.
    Log,
    Exp,
    Expm1,
    Sqrt,
    Min,
    Max,
    Abs,
    Pow,
    Floor,
    Ceil,
    Sin,
    Cos,
    Tan,
    Asin,
    Acos,
    Atan,
    Atan2,
    Hypot,
    Sinh,
    Cosh,
    Tanh,
    Asinh,
    Acosh,
    Atanh,
}

/// An operator with a memory. The arguments are those of the language in the
/// same order; those that can be omitted at the end may be absent.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[expect(missing_docs, reason = "the names are those of the language")]
pub enum AnalogOperator {
    /// The expression and an absolute tolerance.
    Ddt,
    /// The expression, the initial value, the reset and a tolerance.
    Idt,
    /// The expression, the initial value, the modulus, the offset and a
    /// tolerance.
    Idtmod,
    AbsDelay,
    /// The time defaults to [`super::Module::default_transition`].
    Transition,
    Slew,
    LastCrossing,
    Limexp,
    LaplaceZp,
    LaplaceZd,
    LaplaceNp,
    LaplaceNd,
    ZiZp,
    ZiZd,
    ZiNp,
    ZiNd,
}

/// A source of noise.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[expect(missing_docs, reason = "the names are those of the language")]
pub enum NoiseFunction {
    White,
    Flicker,
    Table,
    TableLog,
}

/// Expressions, variables and statements that belong together.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Body {
    /// All expressions, operands first.
    pub expressions: Vec<Expression>,
    /// All variables, those of named blocks included.
    pub variables: Vec<super::module::Variable>,
    /// The statements, in the order of the program.
    pub statements: Vec<Statement>,
}

impl std::ops::Index<ExpressionId> for Body {
    type Output = Expression;

    fn index(&self, id: ExpressionId) -> &Expression {
        &self.expressions[id.0 as usize]
    }
}

impl ExpressionKind {
    /// The expressions directly below this one.
    #[must_use]
    pub fn operands(&self) -> Vec<ExpressionId> {
        match self {
            Self::Literal(_)
            | Self::Parameter(_)
            | Self::SystemParameter(_)
            | Self::Variable(_)
            | Self::ModuleVariable(_)
            | Self::Digital(..)
            | Self::Probe(_)
            | Self::Analysis(_) => Vec::new(),
            Self::ParameterElement(_, list)
            | Self::VariableElement(_, list)
            | Self::Math(_, list)
            | Self::Concat(list) => list.clone(),
            Self::Convert(one) | Self::Unary(_, one) | Self::Derivative(one, _) => vec![*one],
            Self::Binary(_, a, b) => vec![*a, *b],
            Self::Conditional(a, b, c) => vec![*a, *b, *c],
            Self::Replicate(count, list) => {
                std::iter::once(*count).chain(list.iter().copied()).collect()
            }
            Self::Call(_, arguments) => arguments
                .iter()
                .flat_map(|argument| match argument {
                    CallArgument::Input(values) => values.clone(),
                    CallArgument::Output(targets) | CallArgument::InOut(targets) => {
                        targets.iter().flat_map(|target| target.indices.clone()).collect()
                    }
                })
                .collect(),
            Self::Operator(_, arguments)
            | Self::Noise(_, arguments)
            | Self::Stimulus(arguments)
            | Self::System(_, arguments) => arguments.iter().flat_map(Argument::values).collect(),
        }
    }
}

impl Argument {
    /// The expressions of the argument.
    #[must_use]
    pub fn values(&self) -> Vec<ExpressionId> {
        match self {
            Self::Value(value) => vec![*value],
            Self::List(values) => values.clone(),
            Self::Target(target) => target.indices.clone(),
            _ => Vec::new(),
        }
    }
}
