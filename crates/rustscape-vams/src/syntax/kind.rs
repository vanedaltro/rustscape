//! The kinds of nodes in a syntax tree.

/// What a node of the syntax tree is. The children named here are nodes;
/// words and signs of the source are children as well.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Kind {
    /// All source texts together.
    Root,
    /// Text that could not be parsed.
    Error,
    /// `(* name = value, ... *)`: [`Kind::Attribute`] each.
    Attributes,
    /// The name and perhaps an expression.
    Attribute,

    /// A nature: perhaps [`Kind::Name`] of its parent, then
    /// [`Kind::NatureItem`] each.
    Nature,
    /// `name = value;`
    NatureItem,
    /// A discipline with [`Kind::DisciplineItem`] each.
    Discipline,
    /// `potential`, `flow` or `domain` with a name, or an attribute with a
    /// [`Kind::NatureItem`].
    DisciplineItem,
    /// Rules for connecting analog and digital nets.
    ConnectRules,
    /// One of these rules.
    ConnectItem,
    /// The table of a digital primitive and its ports.
    Primitive,
    /// The rows of the table.
    Table,
    /// Which cells of a library to use.
    Config,
    /// One rule of a configuration.
    ConfigRule,
    /// A set of values for the parameters of a module.
    Paramset,
    /// `.name = value;` in it.
    ParamsetAssignment,

    /// A module of any sort.
    Module,
    /// `#(...)` in the head of a module: [`Kind::Parameter`] each.
    ModuleParameters,
    /// The ports in the head: [`Kind::Port`] or [`Kind::PortDeclaration`].
    Ports,
    /// One port without a declaration: an expression, or a name with one.
    Port,
    /// `input`, `output` or `inout` with [`Kind::Declarator`] each.
    PortDeclaration,
    /// `parameter` or `localparam` with [`Kind::Declarator`] each.
    Parameter,
    /// Another name of a parameter.
    AliasParameter,
    /// `specparam`
    SpecParameter,
    /// `defparam` with [`Kind::DefparamAssignment`] each.
    Defparam,
    /// A name and an expression.
    DefparamAssignment,
    /// Nets, by discipline, type of net or `ground`.
    NetDeclaration,
    /// `integer`, `real`, `string`, `reg`, `time` or `realtime`.
    VariableDeclaration,
    /// `genvar`
    GenvarDeclaration,
    /// `event`
    EventDeclaration,
    /// `branch` with one or two terminals in [`Kind::Terminals`].
    BranchDeclaration,
    /// The names in parentheses after `branch`.
    Terminals,
    /// One declared name: [`Kind::Dimension`] each, then an expression for
    /// the value, then [`Kind::ValueRange`] each.
    Declarator,
    /// The name of a discipline in a declaration.
    TypeName,
    /// `[first:last]` in a declaration.
    Dimension,
    /// `from` or `exclude`: two expressions between brackets, or one.
    ValueRange,
    /// The strength of a digital driver.
    Strength,
    /// `#` and a delay.
    Delay,

    /// The name of a module, [`Kind::ParameterValues`] and
    /// [`Kind::Instance`] each.
    Instantiation,
    /// `#(...)` after the name of a module: [`Kind::Connection`] each.
    ParameterValues,
    /// A name, [`Kind::Dimension`] and [`Kind::Connection`] each.
    Instance,
    /// `.name(expression)`, an expression, or nothing.
    Connection,
    /// A digital gate.
    GateInstantiation,
    /// `assign` outside a procedure.
    ContinuousAssign,
    /// `initial`
    Initial,
    /// `always`
    Always,
    /// `analog` and a statement.
    Analog,
    /// `analog function`
    AnalogFunction,
    /// A digital function.
    Function,
    /// `task`
    Task,
    /// The digital delays of a module.
    Specify,
    /// One item of these.
    SpecifyItem,
    /// `generate` with module items.
    Generate,

    /// `begin` and `end` with statements or module items.
    Block,
    /// `fork` and `join`.
    Fork,
    /// `;` alone.
    Empty,
    /// The target, `=` or `<=`, and the value.
    Assignment,
    /// `V(a) <+ value;`
    Contribution,
    /// `V(a) : V(b) == value;`
    Indirect,
    /// A chain: for each `if` a condition and a statement or item, then
    /// perhaps the one after `else`.
    If,
    /// `case`, `casex` or `casez`: a value and [`Kind::CaseItem`] each.
    Case,
    /// The values, or `default`, and a statement or item.
    CaseItem,
    /// An [`Kind::Assignment`], a condition, another assignment and the body.
    For,
    /// A condition and the body.
    While,
    /// A count and the body.
    Repeat,
    /// The body.
    Forever,
    /// `@`, [`Kind::Events`] and perhaps the body.
    AtEvent,
    /// The events, separated by `or` or commas.
    Events,
    /// `posedge`, `negedge` or `driver_update` and an expression.
    EdgeEvent,
    /// `initial_step` or `final_step`, perhaps with [`Kind::Arguments`].
    StepEvent,
    /// `#` and a delay before a statement.
    AfterDelay,
    /// `wait`
    Wait,
    /// `->` and the name of an event.
    Trigger,
    /// `disable` and a name.
    Disable,
    /// `return` and perhaps an expression.
    Return,
    /// `break`
    Break,
    /// `continue`
    Continue,
    /// `assign`, `deassign`, `force` or `release` within a procedure.
    Force,
    /// A call as a statement: [`Kind::Call`] or [`Kind::Name`].
    CallStatement,

    /// A name with parts separated by points, and [`Kind::Index`] each.
    Name,
    /// `[expression]`, or a part of an array.
    Index,
    /// What is called and [`Kind::Arguments`].
    Call,
    /// Expressions, and [`Kind::Empty`] where one is missing.
    Arguments,
    /// `<port>`
    PortAccess,
    /// A number.
    Number,
    /// A text in quotes.
    Text,
    /// `inf`
    Infinity,
    /// Signs and the operand.
    Unary,
    /// Operands with operators of one rank between them, from left to right.
    Binary,
    /// A condition and a value each, then the value for all other cases.
    Conditional,
    /// An expression in parentheses.
    Paren,
    /// Least, typical and greatest value.
    MinTypMax,
    /// `{a, b}`
    Concat,
    /// `{count{a, b}}`
    Replicate,
    /// `'{a, b}`
    Pattern,
    /// `'{count{a, b}}`
    PatternReplicate,
}

impl Kind {
    /// Whether the node is an expression.
    #[must_use]
    pub const fn is_expression(self) -> bool {
        self as u8 >= Self::Name as u8 && !matches!(self, Self::Index | Self::Arguments)
    }
}
