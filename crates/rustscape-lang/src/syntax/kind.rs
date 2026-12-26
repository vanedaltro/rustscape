//! The kinds of tokens and tree nodes.

/// What a token or a node of the syntax tree is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum SyntaxKind {
    // Tokens that carry no meaning of their own.
    /// Spaces and tabs.
    Whitespace,
    /// The end of a line.
    Newline,
    /// `% ...` to the end of the line.
    LineComment,
    /// `%{` to `%}`, each alone on its line.
    BlockComment,
    /// `...` and the rest of its line, including the line end.
    Continuation,
    /// Text that belongs to no token.
    Unknown,

    // Words and literals.
    /// A name, or a word that is a keyword only in some places.
    Ident,
    /// A number.
    Number,
    /// Text in single quotes.
    SingleString,
    /// Text in double quotes.
    DoubleString,

    // Reserved words.
    /// `if`
    IfKeyword,
    /// `elseif`
    ElseifKeyword,
    /// `else`
    ElseKeyword,
    /// `end`
    EndKeyword,
    /// `for`
    ForKeyword,
    /// `function`
    FunctionKeyword,
    /// `let`
    LetKeyword,
    /// A reserved word of MATLAB that has no meaning here, such as `while`.
    ForeignKeyword,
    /// `.if`
    DotIf,
    /// `.elseif`
    DotElseif,
    /// `.else`
    DotElse,
    /// `.end`
    DotEnd,

    // Punctuation.
    /// `(`
    LeftParen,
    /// `)`
    RightParen,
    /// `[`
    LeftBracket,
    /// `]`
    RightBracket,
    /// `{`
    LeftBrace,
    /// `}`
    RightBrace,
    /// `,`
    Comma,
    /// `;`
    Semicolon,
    /// `:`
    Colon,
    /// `.` before a field name
    Dot,
    /// `=`
    Assign,
    /// `->`
    Arrow,
    /// `@`
    At,

    // Operators.
    /// `+`
    Plus,
    /// `-`
    Minus,
    /// `*`
    Star,
    /// `/`
    Slash,
    /// `\`
    Backslash,
    /// `^`
    Caret,
    /// `.*`
    DotStar,
    /// `./`
    DotSlash,
    /// `.\`
    DotBackslash,
    /// `.^`
    DotCaret,
    /// `==`
    EqualEqual,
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
    And,
    /// `&&`
    AndAnd,
    /// `|`
    Or,
    /// `||`
    OrOr,
    /// `~`
    Not,
    /// `'` after a value
    Transpose,
    /// `.'`
    DotTranspose,
    /// The end of the file; it has no text.
    EndOfFile,

    // Nodes: the file and its definitions.
    /// A whole file.
    File,
    /// `edition 2026`
    Edition,
    /// `import a.b.*`
    Import,
    /// Names separated by dots.
    Path,
    /// A component definition.
    Component,
    /// The base of a component and the values it overrides.
    Extends,
    /// A domain definition.
    Domain,
    /// A function definition.
    Function,
    /// The outputs in a function header.
    Outputs,
    /// The inputs in a function header.
    Inputs,
    /// The `definitions` block of a function.
    Definitions,
    /// An enumeration in Scape form.
    Enumeration,
    /// An enumeration in the form of a MATLAB class.
    EnumerationClass,
    /// The `enumeration` block of a MATLAB class.
    EnumerationBlock,
    /// The `methods` block of a MATLAB class.
    Methods,
    /// One member of an enumeration.
    EnumerationMember,

    // Nodes: sections and what they contain.
    /// Everything between the header of a block and its `end`.
    Body,
    /// `(Name = value, ...)` after a section keyword.
    Attributes,
    /// One attribute, argument, field or annotation of the form `name = value`.
    Named,
    /// A section that declares members.
    MemberSection,
    /// One declared member.
    Member,
    /// A `branches` section.
    BranchSection,
    /// `variable : from -> to`
    Branch,
    /// A `connections` section.
    ConnectionSection,
    /// An `equations` section.
    EquationSection,
    /// An `events` section.
    EventSection,
    /// `when ... elsewhen ... end`
    When,
    /// A `modecharts` section.
    ModeChartSection,
    /// `name = modechart ... end`
    ModeChart,
    /// A `modes` section.
    ModeSection,
    /// `mode NAME ... end`
    Mode,
    /// An `entry` section.
    EntrySection,
    /// A `transitions` section.
    TransitionSection,
    /// `a -> b : condition`
    Transition,
    /// An `initial` section.
    InitialSection,
    /// `mode : condition`
    InitialMode,
    /// A `faults` section.
    FaultSection,
    /// `fault NAME ... end`
    Fault,
    /// The `changes` section of a fault.
    ChangeSection,
    /// An `annotations` section.
    AnnotationSection,
    /// `members : name = value`, or `name = value`.
    Annotation,
    /// A conditional section.
    IfSection,
    /// A repeated section.
    ForSection,

    // Nodes: statements.
    /// One branch of a conditional or of `when`: keyword, condition, body.
    Clause,
    /// A conditional group of statements.
    IfStatement,
    /// `let ... in ... end` around statements.
    LetStatement,
    /// A loop around statements; only in obsolete functions.
    ForStatement,
    /// `left == right`
    Equation,
    /// `name : statement`, which a fault can replace.
    NamedStatement,
    /// `assert(...)`
    Assert,
    /// `target = value`
    Assignment,
    /// An expression used as a statement.
    ExpressionStatement,

    // Nodes: expressions.
    /// A number or a string.
    Literal,
    /// A name.
    Name,
    /// `(expression)`
    Paren,
    /// `[...]`
    Matrix,
    /// `{...}`
    Braces,
    /// One row of a matrix or of braces.
    Row,
    /// A prefix operator and its operand.
    Unary,
    /// Two operands and the operator between them.
    Binary,
    /// An operand and a transpose operator.
    TransposeExpression,
    /// `start:stop` or `start:step:stop`
    Range,
    /// `callee(arguments)`: a call, or an index into an array.
    Call,
    /// The arguments of a call, with their parentheses.
    Arguments,
    /// `object.name`
    Field,
    /// `if ... else ... end` used as a value.
    IfExpression,
    /// `let ... in ... end` used as a value.
    LetExpression,
    /// `:` alone, which selects a whole dimension.
    All,
    /// `end` inside an index.
    Last,
    /// `~` in place of an output that is not wanted.
    Placeholder,
    /// `*` in place of a node: the reference.
    Reference,
    /// The place of an expression that is not there.
    Missing,
    /// Text that could not be understood.
    Error,
}

impl SyntaxKind {
    /// Whether a token has no effect on meaning. White space still separates
    /// array elements, and line ends still end statements.
    #[must_use]
    pub const fn is_trivia(self) -> bool {
        matches!(
            self,
            Self::Whitespace
                | Self::Newline
                | Self::LineComment
                | Self::BlockComment
                | Self::Continuation
        )
    }

    /// Whether a token is a comment. Text after `...` is a comment too, but
    /// belongs to the continuation.
    #[must_use]
    pub const fn is_comment(self) -> bool {
        matches!(self, Self::LineComment | Self::BlockComment)
    }

    pub(crate) const fn is_closing(self) -> bool {
        matches!(self, Self::RightParen | Self::RightBracket | Self::RightBrace)
    }

    pub(crate) const fn is_relational(self) -> bool {
        matches!(
            self,
            Self::EqualEqual
                | Self::NotEqual
                | Self::Less
                | Self::LessEqual
                | Self::Greater
                | Self::GreaterEqual
        )
    }

    /// Whether an expression can begin with this token.
    pub(crate) const fn starts_expression(self) -> bool {
        matches!(
            self,
            Self::Ident
                | Self::Number
                | Self::SingleString
                | Self::DoubleString
                | Self::IfKeyword
                | Self::DotIf
                | Self::LetKeyword
                | Self::LeftParen
                | Self::LeftBracket
                | Self::LeftBrace
                | Self::Plus
                | Self::Minus
                | Self::Not
                | Self::At
        )
    }
}
