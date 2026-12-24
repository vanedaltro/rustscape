//! Checked modules with the values of their parameters.

use std::sync::Arc;

use super::expression::{Body, ExpressionId};
use super::nature::DisciplineId;
use super::statement::Statement;
use super::value::{Range, Type, Value};
use crate::syntax::Place;

macro_rules! ids {
    ($($(#[$text:meta])* $name:ident)*) => {
        $(
            $(#[$text])*
            #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
            pub struct $name(pub u32);

            impl $name {
                pub(crate) fn new(index: usize) -> Self {
                    Self(crate::source::to_u32(index))
                }

                /// The position in the list.
                #[must_use]
                pub const fn index(self) -> usize {
                    self.0 as usize
                }
            }
        )*
    };
}
ids! {
    /// The position of a parameter in [`Module::parameters`].
    ParameterId
    /// The position of a variable in the [`Body`] that uses it.
    VariableId
    /// The position of a net in [`Module::nets`].
    NetId
    /// The position of a node in [`Module::nodes`].
    NodeId
    /// The position of a branch in [`Module::branches`].
    BranchId
    /// The position of a function in [`Module::functions`].
    FunctionId
    /// The position of an instance in [`super::Design::instances`].
    InstanceId
}

/// A module with values for all parameters. Instances with the same values
/// share one.
#[derive(Debug, Clone, PartialEq)]
pub struct Module {
    /// Its name in the program.
    pub name: Arc<str>,
    /// Its parameters, those of generate blocks included.
    pub parameters: Vec<Parameter>,
    /// The nets that it declares.
    pub nets: Vec<Net>,
    /// The nodes of these nets, then those of other modules that it uses.
    pub nodes: Vec<ModuleNode>,
    /// Its ports in the order of its head.
    pub ports: Vec<Port>,
    /// The branches that it declares and those without a name that it uses.
    pub branches: Vec<Branch>,
    /// The functions that it declares.
    pub functions: Vec<Function>,
    /// The names of its events.
    pub events: Vec<Arc<str>>,
    /// The digital values that it reads, in a program with both parts.
    pub digital: Vec<DigitalValue>,
    /// The statements of all analog blocks after each other, with the
    /// expressions of the whole module.
    pub body: Body,
    /// The statements after `analog initial`, which run once before each
    /// analysis. They use the same expressions and variables.
    pub initial: Vec<Statement>,
    /// The rise and fall time in seconds of `transition` operators that give
    /// none, if the program sets it.
    pub default_transition: Option<f64>,
    /// The unit and precision of time in seconds, from the directive.
    pub timescale: Option<(f64, f64)>,
    /// A description, from the attribute `desc`.
    pub description: Option<Arc<str>>,
    /// Where it is declared.
    pub place: Place,
}

/// A value of the digital part of a program that an analog block reads.
#[derive(Debug, Clone, PartialEq)]
pub struct DigitalValue {
    /// Its path, for messages.
    pub name: Arc<str>,
    /// The position in `rustscape_digital::Program::items`.
    pub item: u32,
    /// The element of an array, counted from the first index.
    pub element: u32,
    /// The lowest bit.
    pub offset: u32,
    /// How many bits there are, 32 at most.
    pub width: u32,
    /// Whether the highest bit is a sign.
    pub signed: bool,
    /// Whether it is a real number.
    pub real: bool,
    /// Where it is read.
    pub place: Place,
}

/// A parameter with its value in an instance.
#[derive(Debug, Clone, PartialEq)]
pub struct Parameter {
    /// Its name; within a generate block after the names of the blocks.
    pub name: Arc<str>,
    /// Its type.
    pub ty: Type,
    /// The dimensions, if it is an array.
    pub dimensions: Vec<Range>,
    /// The value, or those of all elements. The last index runs fastest.
    pub values: Vec<Value>,
    /// The expressions of the declaration, in the body of the module. They
    /// are needed only to change other parameters later.
    pub default: Vec<ExpressionId>,
    /// Whether the instance or a `defparam` gives the value.
    pub given: bool,
    /// Whether it is a `localparam`, which only its declaration can set.
    pub local: bool,
    /// Which values are permitted.
    pub ranges: Vec<ValueRange>,
    /// A description, from the attribute `desc`.
    pub description: Option<Arc<str>>,
    /// The unit, from the attribute `units`.
    pub units: Option<Arc<str>>,
    /// Where it is declared.
    pub place: Place,
}

/// One range after the declaration of a parameter.
#[derive(Debug, Clone, PartialEq)]
pub struct ValueRange {
    /// Whether these values are forbidden and not permitted.
    pub exclude: bool,
    /// The values.
    pub values: RangeValues,
}

/// The values of a range.
#[derive(Debug, Clone, PartialEq)]
pub enum RangeValues {
    /// Numbers between two limits.
    Between {
        /// The lower limit, which may be infinite.
        low: f64,
        /// Whether the lower limit belongs to the range.
        with_low: bool,
        /// The upper limit, which may be infinite.
        high: f64,
        /// Whether the upper limit belongs to the range.
        with_high: bool,
    },
    /// A list of values.
    List(Vec<Value>),
}

impl ValueRange {
    /// Whether a value is one of those of the range.
    #[must_use]
    pub fn contains(&self, value: &Value) -> bool {
        match &self.values {
            RangeValues::Between { low, with_low, high, with_high } => {
                value.real().is_some_and(|value| {
                    (value > *low || *with_low && value == *low)
                        && (value < *high || *with_high && value == *high)
                })
            }
            RangeValues::List(list) => list.iter().any(|other| match (value, other) {
                (Value::String(a), Value::String(b)) => a == b,
                _ => value.real().is_some() && value.real() == other.real(),
            }),
        }
    }
}

impl Parameter {
    /// Whether the declaration permits a value.
    #[must_use]
    pub fn permits(&self, value: &Value) -> bool {
        let mut permitted = self.ranges.iter().filter(|range| !range.exclude).peekable();
        let inside = permitted.peek().is_none() || permitted.any(|range| range.contains(value));
        inside && !self.ranges.iter().any(|range| range.exclude && range.contains(value))
    }
}

/// A variable.
#[derive(Debug, Clone, PartialEq)]
pub struct Variable {
    /// Its name; within blocks after their names.
    pub name: Arc<str>,
    /// Its type.
    pub ty: Type,
    /// The dimensions, if it is an array. The last index runs fastest.
    pub dimensions: Vec<Range>,
    /// The values it begins with.
    pub initial: Vec<Value>,
    /// Whether results show it: a variable of the module with a description
    /// or unit.
    pub output: bool,
    /// A description, from the attribute `desc`.
    pub description: Option<Arc<str>>,
    /// The unit, from the attribute `units`.
    pub units: Option<Arc<str>>,
    /// Where it is declared.
    pub place: Place,
}

impl Variable {
    /// The number of elements.
    #[must_use]
    pub fn len(&self) -> usize {
        self.dimensions.iter().map(|range| range.len()).product()
    }

    /// Always false, since a variable has at least one element.
    #[must_use]
    pub const fn is_empty(&self) -> bool {
        false
    }
}

/// A net: one node or, for a bus, several.
#[derive(Debug, Clone, PartialEq)]
pub struct Net {
    /// Its name; within a generate block after the names of the blocks.
    pub name: Arc<str>,
    /// The indices of a bus.
    pub range: Option<Range>,
    /// Its first node. Those of a bus follow each other.
    pub first: NodeId,
    /// Its declared discipline.
    pub discipline: Option<DisciplineId>,
    /// Whether it is the reference node.
    pub ground: bool,
    /// The potential from which the search for a solution begins, for each
    /// node of the net that has one.
    pub start: Vec<Option<f64>>,
    /// Only used in the connections of instances, not declared.
    pub implicit: bool,
    /// A description, from the attribute `desc`.
    pub description: Option<Arc<str>>,
    /// Where it is declared.
    pub place: Place,
}

/// What a node of a module is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ModuleNode {
    /// A node of a net: the net and the position in it.
    Net(NetId, u32),
    /// A node of another instance, which the module names by its path.
    Remote(InstanceId, NodeId),
}

/// The direction of a port or argument.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[expect(missing_docs, reason = "the names say it")]
pub enum Direction {
    Input,
    Output,
    InOut,
}

/// A port.
#[derive(Debug, Clone, PartialEq)]
pub struct Port {
    /// The name for connections; empty if there is none.
    pub name: Arc<str>,
    /// Its direction.
    pub direction: Direction,
    /// The nodes behind it, the first index first.
    pub nodes: Vec<NodeId>,
    /// Whether it can be connected to a bus only.
    pub bus: bool,
    /// Where it stands in the head.
    pub place: Place,
}

/// A path between two nodes with a potential and a flow.
#[derive(Debug, Clone, PartialEq)]
pub struct Branch {
    /// Its name, with an index for one of several.
    pub name: Option<Arc<str>>,
    /// What it is.
    pub kind: BranchKind,
    /// Where a positive flow enters.
    pub positive: NodeId,
    /// Where it leaves; nothing stands for the reference node.
    pub negative: Option<NodeId>,
    /// The discipline that gives potential and flow their meaning.
    pub discipline: DisciplineId,
    /// Where it is declared or first used.
    pub place: Place,
}

/// What a branch is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum BranchKind {
    /// A branch of the module itself.
    Own,
    /// The flow into the module through the port at this position. It can
    /// only be probed.
    Port(u32),
    /// The branch of another instance.
    Remote(InstanceId, RemoteBranch),
}

/// How another module names a branch. The numbers are those of that module.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum RemoteBranch {
    /// A branch with a name.
    Named(BranchId),
    /// The branch without a name between two nodes.
    Unnamed(NodeId, Option<NodeId>),
    /// The flow into a port.
    Port(u32),
}

/// A function that a module declares.
#[derive(Debug, Clone, PartialEq)]
pub struct Function {
    /// Its name.
    pub name: Arc<str>,
    /// The type of its value.
    pub ty: Type,
    /// Its arguments in order.
    pub arguments: Vec<FunctionArgument>,
    /// The variable that has the value at the end.
    pub result: VariableId,
    /// Its variables, which begin with their initial values in every call,
    /// and its statements.
    pub body: Body,
    /// Where it is declared.
    pub place: Place,
}

/// An argument of a function.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FunctionArgument {
    /// Whether it gives or receives a value.
    pub direction: Direction,
    /// The variable for it in the body of the function.
    pub variable: VariableId,
}

impl Module {
    /// The position of the parameter with a name.
    #[must_use]
    pub fn parameter(&self, name: &str) -> Option<ParameterId> {
        self.parameters.iter().position(|other| &*other.name == name).map(ParameterId::new)
    }

    /// The position of the net with a name.
    #[must_use]
    pub fn net(&self, name: &str) -> Option<NetId> {
        self.nets.iter().position(|other| &*other.name == name).map(NetId::new)
    }
}
