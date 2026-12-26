//! The content of a file as plain data.
//!
//! This is what later passes work on. Every item has the span of its text;
//! `Parse::origin` turns a span into a file, line and column. White space and
//! comments are left out, except comments that describe a definition or a
//! member, because tools show them to users.
//!
//! The parser guarantees the shape of a file without errors: for example every
//! equation has two sides and every conditional value has an `else` branch. It
//! does not check meaning, such as whether names exist or attributes apply.

use super::kind::SyntaxKind;
use super::span::Span;

/// A name and where it was written. The text is empty where a name is missing,
/// which happens only in files with syntax errors.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Name {
    /// The name.
    pub text: String,
    /// Where it is.
    pub span: Span,
}

/// Names separated by dots.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Path {
    /// The names, outermost first.
    pub names: Vec<Name>,
    /// Where it is.
    pub span: Span,
}

impl Path {
    /// The names joined by dots.
    #[must_use]
    pub fn text(&self) -> String {
        self.names.iter().map(|name| name.text.as_str()).collect::<Vec<_>>().join(".")
    }
}

/// The text of a comment, without `%` and the white space around it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Comment {
    /// The text; it may be empty.
    pub text: String,
    /// Where the comment is, with its `%`.
    pub span: Span,
}

/// A whole file.
#[derive(Debug, Clone, PartialEq)]
pub struct File {
    /// The edition of the language, if it is given.
    pub edition: Option<Edition>,
    /// The names that are imported.
    pub imports: Vec<Import>,
    /// The main definition.
    pub definition: Option<Definition>,
    /// Functions that only this file can use.
    pub functions: Vec<Function>,
    /// Enumerations that only this file can use.
    pub enumerations: Vec<Enumeration>,
    /// The whole text.
    pub span: Span,
}

/// `edition 2026`
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Edition {
    /// The year.
    pub year: u32,
    /// Where it is.
    pub span: Span,
}

/// `import a.b`, `import a.b as c` or `import a.b.*`
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Import {
    /// The namespace, component, domain or function.
    pub path: Path,
    /// Whether it ends in `.*`, which imports everything in a namespace.
    pub wildcard: bool,
    /// The name to use in this file, if it is not the last one of the path.
    pub alias: Option<Name>,
    /// Where it is.
    pub span: Span,
}

/// The main definition of a file.
#[derive(Debug, Clone, PartialEq)]
pub enum Definition {
    /// A component.
    Component(Component),
    /// A domain.
    Domain(Domain),
    /// A function.
    Function(Function),
    /// An enumeration.
    Enumeration(Enumeration),
}

impl Definition {
    /// The name that is defined.
    #[must_use]
    pub fn name(&self) -> &Name {
        match self {
            Self::Component(component) => &component.name,
            Self::Domain(domain) => &domain.name,
            Self::Function(function) => &function.name,
            Self::Enumeration(enumeration) => &enumeration.name,
        }
    }
}

/// A component definition, or a mechanism, which is a component with bodies.
#[derive(Debug, Clone, PartialEq)]
pub struct Component {
    /// Whether it starts with `mechanism`.
    pub mechanism: bool,
    /// Attributes such as `Hidden`.
    pub attributes: Vec<Attribute>,
    /// Its name.
    pub name: Name,
    /// The component it extends.
    pub base: Option<Base>,
    /// The comment lines right after the header.
    pub description: Vec<Comment>,
    /// Its sections in source order.
    pub sections: Vec<Section>,
    /// Where it is.
    pub span: Span,
}

/// `< path(name = value, ...)` in the header of a component.
#[derive(Debug, Clone, PartialEq)]
pub struct Base {
    /// The component that is extended.
    pub path: Path,
    /// The members that are overridden.
    pub overrides: Vec<Argument>,
    /// Where it is.
    pub span: Span,
}

/// A domain definition.
#[derive(Debug, Clone, PartialEq)]
pub struct Domain {
    /// Its attributes.
    pub attributes: Vec<Attribute>,
    /// Its name.
    pub name: Name,
    /// The comment lines right after the header.
    pub description: Vec<Comment>,
    /// Its sections in source order.
    pub sections: Vec<Section>,
    /// Where it is.
    pub span: Span,
}

/// A function definition.
#[derive(Debug, Clone, PartialEq)]
pub struct Function {
    /// The names of its results.
    pub outputs: Vec<Name>,
    /// Its name.
    pub name: Name,
    /// The names of its arguments.
    pub inputs: Vec<Name>,
    /// The comment lines right after the header.
    pub description: Vec<Comment>,
    /// The assignments in its `definitions` block. For `setup` and for
    /// methods of a class, all its statements.
    pub body: Vec<Statement>,
    /// Where it is.
    pub span: Span,
}

/// An enumeration, written either as `enumeration` or as a MATLAB class.
#[derive(Debug, Clone, PartialEq)]
pub struct Enumeration {
    /// Its name.
    pub name: Name,
    /// The base class, if it is written as a class.
    pub base: Option<Path>,
    /// The comment lines right after the header.
    pub description: Vec<Comment>,
    /// Its members in source order.
    pub members: Vec<EnumerationMember>,
    /// The methods of the class, such as `displayText`.
    pub methods: Vec<Function>,
    /// Where it is.
    pub span: Span,
}

/// One member of an enumeration.
#[derive(Debug, Clone, PartialEq)]
pub struct EnumerationMember {
    /// Its name.
    pub name: Name,
    /// Its number, if it is given.
    pub value: Option<Expr>,
    /// The comment after it on the same line.
    pub comment: Option<Comment>,
    /// Where it is.
    pub span: Span,
}

/// `name = value` in the header of a section or definition, or in an
/// annotation.
#[derive(Debug, Clone, PartialEq)]
pub struct Attribute {
    /// The name of the attribute.
    pub name: Name,
    /// Its value.
    pub value: Expr,
    /// Where it is.
    pub span: Span,
}

/// A section of a component or domain.
#[derive(Debug, Clone, PartialEq)]
pub enum Section {
    /// Declared members.
    Members(MemberSection),
    /// Parts of a mechanism.
    Mechanism(MechanismSection),
    /// How through variables flow between nodes.
    Branches(Block<Branch>),
    /// How members are connected.
    Connections(Block<Connect>),
    /// Equations.
    Equations(Block<Statement>),
    /// What happens at events.
    Events(Block<When>),
    /// Mode charts.
    ModeCharts(Block<ModeChart>),
    /// How the component can fail.
    Faults(Block<Fault>),
    /// Hints for tools.
    Annotations(Block<Annotation>),
    /// Sections that exist only under a condition.
    If(Conditional<Section>),
    /// Sections that are repeated.
    For(ForSection),
    /// The obsolete function `setup`, or another function that is wrongly
    /// placed.
    Function(Function),
}

/// The items of a section and its attributes.
#[derive(Debug, Clone, PartialEq)]
pub struct Block<T> {
    /// The attributes in its header.
    pub attributes: Vec<Attribute>,
    /// What it contains, in source order.
    pub items: Vec<T>,
    /// Where it is.
    pub span: Span,
}

/// What kind of members a section declares.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum MemberClass {
    /// Values that stay constant during a run.
    Parameters,
    /// Values that change during a run.
    Variables,
    /// Signals into the component.
    Inputs,
    /// Signals out of the component.
    Outputs,
    /// Connection points.
    Nodes,
    /// Names for expressions.
    Intermediates,
    /// Parts of the component.
    Components,
}

/// A section that declares members.
#[derive(Debug, Clone, PartialEq)]
pub struct MemberSection {
    /// What it declares.
    pub class: MemberClass,
    /// The attributes in its header, which hold for all members.
    pub attributes: Vec<Attribute>,
    /// The members in source order.
    pub members: Vec<Member>,
    /// Where it is.
    pub span: Span,
}

/// What the items in a section of a mechanism are.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum PartClass {
    /// Rigid bodies.
    Bodies,
    /// Joints that hang a body on another one.
    Joints,
    /// What closes loops or ties motions together.
    Constraints,
    /// Pairs of bodies that can touch.
    Contacts,
    /// Where nodes act.
    Ports,
    /// What is recorded.
    Sensors,
}

/// A section of a mechanism, with items such as
/// `elbow = revolute(upper, lower)`.
#[derive(Debug, Clone, PartialEq)]
pub struct MechanismSection {
    /// What it lists.
    pub class: PartClass,
    /// The items in source order.
    pub members: Vec<Member>,
    /// Where it is.
    pub span: Span,
}

/// The declaration of a member, or of several with one value.
#[derive(Debug, Clone, PartialEq)]
pub struct Member {
    /// What is declared.
    pub target: Target,
    /// Its value. Inputs and outputs may have none; their type then follows
    /// from what is connected.
    pub value: Option<Expr>,
    /// The comment after it on the same line, which tools show as its name.
    pub comment: Option<Comment>,
    /// Where it is.
    pub span: Span,
}

/// The left side of `=`.
#[derive(Debug, Clone, PartialEq)]
pub enum Target {
    /// `name`
    Name(Name),
    /// `name(i, j)`, an element of an array.
    Element(Name, Vec<Argument>),
    /// `[a, ~, b]`: one name for each result, `None` for `~`.
    List(Vec<Option<Name>>),
    /// Anything else. It occurs in obsolete functions and after errors.
    Other(Expr),
}

/// `variable : from -> to`
#[derive(Debug, Clone, PartialEq)]
pub struct Branch {
    /// The variable of the component that flows.
    pub variable: Expr,
    /// Where it flows from: a through variable of a node, or
    /// `ExprKind::Reference`.
    pub from: Expr,
    /// Where it flows to.
    pub to: Expr,
    /// Where it is.
    pub span: Span,
}

/// `connect(a, b, ...)`
#[derive(Debug, Clone, PartialEq)]
pub struct Connect {
    /// What is connected: nodes, signals, or `ExprKind::Reference`.
    pub ports: Vec<Argument>,
    /// Where it is.
    pub span: Span,
}

/// `when event ... elsewhen event ... end`
#[derive(Debug, Clone, PartialEq)]
pub struct When {
    /// The branches; the first one whose event happens is used.
    pub clauses: Vec<WhenClause>,
    /// Where it is.
    pub span: Span,
}

/// One branch of `when`.
#[derive(Debug, Clone, PartialEq)]
pub struct WhenClause {
    /// The event.
    pub event: Expr,
    /// The new values of event variables.
    pub updates: Vec<Assignment>,
    /// Where it is.
    pub span: Span,
}

/// `name = modechart ... end`
#[derive(Debug, Clone, PartialEq)]
pub struct ModeChart {
    /// Its name.
    pub name: Name,
    /// The modes in source order. The first one is the default initial mode.
    pub modes: Vec<Mode>,
    /// The transitions in source order, which is their priority.
    pub transitions: Vec<Transition>,
    /// The conditions for other initial modes, in order of priority.
    pub initial: Vec<InitialMode>,
    /// Where it is.
    pub span: Span,
}

/// `mode NAME ... end`
#[derive(Debug, Clone, PartialEq)]
pub struct Mode {
    /// Its name.
    pub name: Name,
    /// What happens on entry.
    pub entry: Vec<Assignment>,
    /// Its `equations` sections.
    pub equations: Vec<Block<Statement>>,
    /// Where it is.
    pub span: Span,
}

/// `fault NAME ... end`
#[derive(Debug, Clone, PartialEq)]
pub struct Fault {
    /// Its name.
    pub name: Name,
    /// The comment lines right after the header.
    pub description: Vec<Comment>,
    /// Its parameters.
    pub parameters: Vec<Member>,
    /// New values of parameters of the component.
    pub changes: Vec<Assignment>,
    /// Its `equations` sections, with statements that replace those of the
    /// component with the same names.
    pub equations: Vec<Block<Statement>>,
    /// Where it is.
    pub span: Span,
}

/// `from -> to : condition` or `from -> through -> to : condition`
#[derive(Debug, Clone, PartialEq)]
pub struct Transition {
    /// The mode that is left.
    pub from: Name,
    /// The mode that is active only for one step.
    pub through: Option<Name>,
    /// The mode that is entered.
    pub to: Name,
    /// When it happens.
    pub condition: Expr,
    /// Where it is.
    pub span: Span,
}

/// `mode : condition` in an `initial` section
#[derive(Debug, Clone, PartialEq)]
pub struct InitialMode {
    /// The mode.
    pub mode: Name,
    /// When a run starts in it.
    pub condition: Expr,
    /// Where it is.
    pub span: Span,
}

/// `[a, b] : name = value` or `name = value`
#[derive(Debug, Clone, PartialEq)]
pub struct Annotation {
    /// The members it applies to; none if it applies to the component.
    pub members: Vec<Name>,
    /// What it sets.
    pub settings: Vec<Attribute>,
    /// Where it is.
    pub span: Span,
}

/// `for i = range ... end` around sections
#[derive(Debug, Clone, PartialEq)]
pub struct ForSection {
    /// The index.
    pub index: Name,
    /// Its values.
    pub range: Expr,
    /// What is repeated.
    pub sections: Vec<Section>,
    /// Where it is.
    pub span: Span,
}

/// A conditional: of sections, of statements or of values.
#[derive(Debug, Clone, PartialEq)]
pub struct Conditional<T> {
    /// The branches with a condition: `if`, then each `elseif`.
    pub clauses: Vec<Clause<T>>,
    /// The `else` branch. Values and equations always have one.
    pub otherwise: Option<Vec<T>>,
    /// Whether it is `.if`, which selects separately for each element.
    pub elementwise: bool,
    /// Where it is.
    pub span: Span,
}

/// One branch of a conditional.
#[derive(Debug, Clone, PartialEq)]
pub struct Clause<T> {
    /// When it is used.
    pub condition: Expr,
    /// What it contains.
    pub items: Vec<T>,
    /// Where it is.
    pub span: Span,
}

/// `target = value`
#[derive(Debug, Clone, PartialEq)]
pub struct Assignment {
    /// What gets the value.
    pub target: Target,
    /// The value.
    pub value: Expr,
    /// Where it is.
    pub span: Span,
}

/// A statement in `equations`, `let` or a function.
#[derive(Debug, Clone, PartialEq)]
pub enum Statement {
    /// `left == right`
    Equation(Equation),
    /// `name : statement`
    Named(Box<NamedStatement>),
    /// `assert(...)`
    Assert(Assert),
    /// `if ... else ... end` around statements.
    If(Conditional<Statement>),
    /// `let ... in ... end` around statements.
    Let(Let<Statement>),
    /// `target = value`
    Assignment(Assignment),
    /// A loop; only in obsolete functions.
    For(ForStatement),
    /// An expression without effect here, or a call in an obsolete function.
    Expression(Expr),
}

/// `left == right`
#[derive(Debug, Clone, PartialEq)]
pub struct Equation {
    /// The left side.
    pub left: Expr,
    /// The right side.
    pub right: Expr,
    /// Where it is.
    pub span: Span,
}

/// `name : statement`: a statement that a fault can replace.
#[derive(Debug, Clone, PartialEq)]
pub struct NamedStatement {
    /// Its name.
    pub name: Name,
    /// What it states.
    pub statement: Statement,
    /// Where it is.
    pub span: Span,
}

/// `assert(condition, message, Action = value)`
#[derive(Debug, Clone, PartialEq)]
pub struct Assert {
    /// All arguments in source order.
    pub arguments: Vec<Argument>,
    /// Where it is.
    pub span: Span,
}

impl Assert {
    /// The condition that must hold.
    #[must_use]
    pub fn condition(&self) -> Option<&Expr> {
        self.positional(0)
    }

    /// The message for when it does not hold.
    #[must_use]
    pub fn message(&self) -> Option<&Expr> {
        self.positional(1)
    }

    /// The value of a named argument, such as `Action`.
    #[must_use]
    pub fn option(&self, name: &str) -> Option<&Expr> {
        let has_name = |path: &Path| path.names.len() == 1 && path.names[0].text == name;
        self.arguments
            .iter()
            .find(|argument| argument.name.as_ref().is_some_and(has_name))
            .map(|argument| &argument.value)
    }

    fn positional(&self, index: usize) -> Option<&Expr> {
        self.arguments.iter().filter(|a| a.name.is_none()).nth(index).map(|a| &a.value)
    }
}

/// `let definitions in items end`
#[derive(Debug, Clone, PartialEq)]
pub struct Let<T> {
    /// The names it defines: assignments and conditionals of assignments.
    pub definitions: Vec<Statement>,
    /// Where the names can be used.
    pub items: Vec<T>,
    /// Where it is.
    pub span: Span,
}

/// `for i = range ... end` around statements
#[derive(Debug, Clone, PartialEq)]
pub struct ForStatement {
    /// The index.
    pub index: Name,
    /// Its values.
    pub range: Expr,
    /// What is repeated.
    pub statements: Vec<Statement>,
    /// Where it is.
    pub span: Span,
}

/// An argument of a call, an index, or a field in braces.
#[derive(Debug, Clone, PartialEq)]
pub struct Argument {
    /// The name in `name = value`. It can have several parts, as in
    /// `i.priority = priority.high`.
    pub name: Option<Path>,
    /// The value.
    pub value: Expr,
    /// Where it is.
    pub span: Span,
}

/// An expression.
#[derive(Debug, Clone, PartialEq)]
pub struct Expr {
    /// What it is.
    pub kind: ExprKind,
    /// Where it is.
    pub span: Span,
}

impl Expr {
    /// The names, if the expression consists only of names and dots.
    #[must_use]
    pub fn as_path(&self) -> Option<Path> {
        let mut names = Vec::new();
        let mut current = self;
        while let ExprKind::Field(object, name) = &current.kind {
            names.push(name.clone());
            current = object;
        }
        let ExprKind::Name(first) = &current.kind else { return None };
        names.push(Name { text: first.clone(), span: current.span });
        names.reverse();
        Some(Path { names, span: self.span })
    }
}

/// The kinds of expressions.
#[derive(Debug, Clone, PartialEq)]
pub enum ExprKind {
    /// A number.
    Number(f64),
    /// Text in single or double quotes, with doubled quotes resolved.
    Text(String),
    /// A name, including constants such as `true` and `pi`.
    Name(String),
    /// `object.name`
    Field(Box<Expr>, Name),
    /// `callee(arguments)`. Whether it is a call or an index depends on what
    /// the callee is.
    Call(Box<Expr>, Vec<Argument>),
    /// An expression in parentheses.
    Paren(Box<Expr>),
    /// `[...]`, by rows. Rows may differ in length.
    Matrix(Vec<Vec<Expr>>),
    /// `{value, unit}`
    Quantity(Box<Expr>, Box<Expr>),
    /// `{name = value, ...}`
    Fields(Vec<Argument>),
    /// `{...}` with any other content, by rows.
    Cell(Vec<Vec<Argument>>),
    /// A prefix operator.
    Unary(UnaryOperator, Box<Expr>),
    /// An operator between two operands.
    Binary(BinaryOperator, Box<Expr>, Box<Expr>),
    /// `x'` or `x.'`, which are the same for real numbers.
    Transpose(Box<Expr>),
    /// `start:stop` or `start:step:stop`
    Range {
        /// The first value.
        start: Box<Expr>,
        /// The distance between values, if it is not one.
        step: Option<Box<Expr>>,
        /// The limit.
        stop: Box<Expr>,
    },
    /// `if ... else ... end` with a list of values in each branch.
    If(Box<Conditional<Expr>>),
    /// `let ... in ... end` with a list of values.
    Let(Box<Let<Expr>>),
    /// `:` alone as an index.
    All,
    /// `end` as an index.
    Last,
    /// `*` in place of a node: the reference.
    Reference,
    /// `~` in place of a name.
    Placeholder,
    /// An expression that is absent or has errors. It occurs only in files
    /// with syntax errors.
    Missing,
}

/// An operator before its operand.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum UnaryOperator {
    /// `+`
    Plus,
    /// `-`
    Minus,
    /// `~`
    Not,
}

/// An operator between two operands.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum BinaryOperator {
    /// `+`
    Add,
    /// `-`
    Subtract,
    /// `*`, the matrix product
    Multiply,
    /// `/`, the matrix right division
    Divide,
    /// `\`, the matrix left division
    LeftDivide,
    /// `^`, the matrix power
    Power,
    /// `.*`
    MultiplyElements,
    /// `./`
    DivideElements,
    /// `.\`
    LeftDivideElements,
    /// `.^`
    PowerElements,
    /// `==`
    Equal,
    /// `~=`
    NotEqual,
    /// `<`
    Less,
    /// `<=`
    LessEqual,
    /// `>`
    Greater,
    /// `>=`
    GreaterEqual,
    /// `&`
    AndElements,
    /// `&&`
    And,
    /// `|`
    OrElements,
    /// `||`
    Or,
}

impl BinaryOperator {
    /// The operator that a token stands for.
    #[must_use]
    pub const fn from_token(kind: SyntaxKind) -> Option<Self> {
        Some(match kind {
            SyntaxKind::Plus => Self::Add,
            SyntaxKind::Minus => Self::Subtract,
            SyntaxKind::Star => Self::Multiply,
            SyntaxKind::Slash => Self::Divide,
            SyntaxKind::Backslash => Self::LeftDivide,
            SyntaxKind::Caret => Self::Power,
            SyntaxKind::DotStar => Self::MultiplyElements,
            SyntaxKind::DotSlash => Self::DivideElements,
            SyntaxKind::DotBackslash => Self::LeftDivideElements,
            SyntaxKind::DotCaret => Self::PowerElements,
            SyntaxKind::EqualEqual => Self::Equal,
            SyntaxKind::NotEqual => Self::NotEqual,
            SyntaxKind::Less => Self::Less,
            SyntaxKind::LessEqual => Self::LessEqual,
            SyntaxKind::Greater => Self::Greater,
            SyntaxKind::GreaterEqual => Self::GreaterEqual,
            SyntaxKind::And => Self::AndElements,
            SyntaxKind::AndAnd => Self::And,
            SyntaxKind::Or => Self::OrElements,
            SyntaxKind::OrOr => Self::Or,
            _ => return None,
        })
    }
}
