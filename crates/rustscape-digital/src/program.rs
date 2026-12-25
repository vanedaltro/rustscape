//! What a front end hands over: signals, drivers and code.
//!
//! All names, sizes and signs are resolved. Code is one list of operations
//! for a machine with a stack; whatever runs has an entry in it and ends with
//! [`Op::End`], a routine with [`Op::Return`].

use rustscape_ir::Origin;

use crate::arithmetic::{Binary, Unary};
use crate::bits::Bits;
use crate::strength::{NetKind, Resolution, Strength};
use crate::table::Table;

/// The number of a signal in [`Program::signals`].
pub type SignalId = u32;

/// A position in [`Program::code`].
pub type Address = u32;

/// A complete digital design.
#[derive(Debug, Clone, Default)]
pub struct Program {
    /// The unit of all times: this power of ten, in seconds.
    pub tick: i32,
    /// Nets, variables and events of all instances.
    pub signals: Vec<Signal>,
    /// Nets that consist of parts of signals, the highest bits first.
    pub aliases: Vec<Vec<Part>>,
    /// What gives nets their values.
    pub drivers: Vec<Driver>,
    /// Truth tables of primitives.
    pub tables: Vec<Table>,
    /// `initial`, `always` and the first values of variables.
    pub processes: Vec<Process>,
    /// All operations.
    pub code: Vec<Op>,
    /// Vectors for [`Op::Constant`].
    pub constants: Vec<Bits>,
    /// What [`Op::WaitEvent`] waits for.
    pub watches: Vec<Vec<Term>>,
    /// Tasks and functions.
    pub routines: Vec<Routine>,
    /// The branches of [`Op::Fork`].
    pub forks: Vec<Vec<Address>>,
    /// Procedural continuous assignments.
    pub bindings: Vec<Binding>,
    /// What tasks such as `$display` show.
    pub shows: Vec<Show>,
    /// What [`Op::ReadMemory`] reads.
    pub memories: Vec<Memory>,
    /// What `$dumpvars` selects, as positions in [`Program::items`].
    pub selections: Vec<Vec<u32>>,
    /// Instances, blocks and routines in the order of the hierarchy: each one
    /// follows the one that contains it.
    pub scopes: Vec<Scope>,
    /// The named nets and variables, sorted by scope.
    pub items: Vec<Item>,
    /// Where the operations come from, from an address on, in rising order.
    pub origins: Vec<(Address, Origin)>,
}

/// A net, variable or event.
#[derive(Debug, Clone, PartialEq)]
pub struct Signal {
    /// Its complete name, for messages.
    pub name: String,
    /// What it holds.
    pub kind: SignalKind,
}

/// What a signal holds.
#[derive(Debug, Clone, PartialEq)]
pub enum SignalKind {
    /// A net. The parts cover all of its bits.
    Net {
        /// Its bits.
        width: u32,
        /// Bits of the same kind: the first one, how many, and their kind.
        kinds: Vec<(u32, u32, NetKind)>,
        /// How late changes of its drivers arrive.
        delay: Delay,
        /// How long a charge lasts.
        decay: Option<u64>,
    },
    /// A net with a real number. A driver gives it all 64 bits of the number,
    /// or `z` for each of them if it is off.
    RealNet {
        /// What several drivers make together.
        resolution: Resolution,
        /// How late changes of its drivers arrive.
        delay: Delay,
    },
    /// A variable with bits.
    Bits(u32),
    /// A real variable.
    Real,
    /// An array of vectors.
    Array {
        /// The bits of one element.
        width: u32,
        /// The number of elements.
        length: u32,
    },
    /// An array of real variables.
    RealArray(u32),
    /// A named event.
    Event,
}

/// Some bits of a signal.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Part {
    /// The signal.
    pub signal: SignalId,
    /// Its lowest bit that belongs to the part.
    pub offset: u32,
    /// The number of bits.
    pub width: u32,
}

/// Delays in ticks for a change to one, to zero, and to `z`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Delay {
    /// To one, and to other values of a vector.
    pub rise: u64,
    /// To zero.
    pub fall: u64,
    /// To `z`.
    pub off: u64,
}

impl Delay {
    /// Whether changes arrive at once.
    #[must_use]
    pub fn is_zero(self) -> bool {
        self == Self::default()
    }
}

/// Something that drives nets all the time.
#[derive(Debug, Clone, PartialEq)]
pub struct Driver {
    /// How its value is found.
    pub source: Source,
    /// The parts of signals on which the value depends. Of arrays and real
    /// numbers, everything counts.
    pub inputs: Vec<Part>,
    /// What it drives, the highest bits first.
    pub targets: Vec<Part>,
    /// The strengths of zeros and ones.
    pub strength: (Strength, Strength),
    /// How late changes arrive. A change that is replaced before it arrives
    /// is lost.
    pub delay: Delay,
}

/// How the value of a driver is found.
#[derive(Debug, Clone, PartialEq)]
pub enum Source {
    /// The code leaves the value.
    Code(Address),
    /// The code leaves the data and then the control. The output is off if the
    /// control is not active, and may be off if it is unknown.
    Switch {
        /// The code.
        entry: Address,
        /// The control that lets the data through.
        active: bool,
        /// Whether the data is inverted.
        inverted: bool,
    },
    /// The code leaves the inputs as one vector, the first one highest.
    Table {
        /// The code.
        entry: Address,
        /// The position in [`Program::tables`].
        table: u32,
    },
}

impl Source {
    /// Where the code begins.
    #[must_use]
    pub fn entry(&self) -> Address {
        match *self {
            Self::Code(entry) | Self::Switch { entry, .. } | Self::Table { entry, .. } => entry,
        }
    }
}

/// Something that runs from the beginning.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Process {
    /// When it starts within the first moment.
    pub kind: ProcessKind,
    /// Its code, which goes on at [`Op::End`] never, also for `always`.
    pub entry: Address,
}

/// The kinds of processes, in the order in which they start.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum ProcessKind {
    /// Gives variables their first values.
    Setup,
    /// `always`
    Always,
    /// `initial`
    Initial,
}

/// A place for a value.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Variable {
    /// A signal.
    Signal(SignalId),
    /// A variable of the present activation of an automatic routine.
    Local(u32),
}

/// A task or function.
#[derive(Debug, Clone, PartialEq)]
pub struct Routine {
    /// Its name, for messages.
    pub name: String,
    /// Its code.
    pub entry: Address,
    /// The variables that each activation has for itself.
    pub locals: Vec<SignalKind>,
    /// Takes the arguments from the stack.
    pub inputs: Vec<Variable>,
    /// Their values are on the stack after the end.
    pub outputs: Vec<Variable>,
}

/// One of several events for which a process waits.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Term {
    /// Which changes count.
    pub edge: Edge,
    /// The signals of the expression.
    pub inputs: Vec<SignalId>,
    /// What is watched.
    pub watched: Watched,
}

/// What a process watches.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Watched {
    /// One bit of the only input.
    Bit(u32),
    /// The whole only input.
    Signal,
    /// The value that the code leaves.
    Code(Address),
}

/// Which changes of a value count as an event.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Edge {
    /// Every change, and every trigger of a named event.
    Any,
    /// Of the lowest bit from zero, or to one.
    Rising,
    /// Of the lowest bit from one, or to zero.
    Falling,
}

/// `assign` or `force` within a process.
#[derive(Debug, Clone, PartialEq)]
pub struct Binding {
    /// The code that leaves the value.
    pub entry: Address,
    /// The signals on which it depends.
    pub inputs: Vec<SignalId>,
    /// What gets the value, the highest bits first.
    pub targets: Vec<Part>,
    /// `force`, which also wins against drivers and `assign`.
    pub force: bool,
}

/// The arguments of a task that shows something.
#[derive(Debug, Clone, PartialEq)]
pub struct Show {
    /// When it is shown.
    pub kind: ShowKind,
    /// Whether a line ends after it.
    pub line: bool,
    /// How values without a format are written.
    pub radix: Radix,
    /// The path of the scope, for `%m`.
    pub scope: String,
    /// Ticks of the unit of the module, for `%t`.
    pub unit: u64,
    /// The arguments.
    pub arguments: Vec<Argument>,
}

/// When something is shown.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ShowKind {
    /// At once: `$display`, `$write`.
    Now,
    /// At the end of the present time: `$strobe`.
    Strobe,
    /// At the end of each time with a change: `$monitor`.
    Monitor,
}

/// The base in which a number is written.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Radix {
    /// Base 2.
    Binary,
    /// Base 8.
    Octal,
    /// Base 10.
    Decimal,
    /// Base 16.
    Hexadecimal,
}

/// An argument of a task that shows something.
#[derive(Debug, Clone, PartialEq)]
pub enum Argument {
    /// A text, which can have formats.
    Text(String),
    /// A missing one, which is a space.
    Empty,
    /// A value.
    Value {
        /// The code that leaves it.
        entry: Address,
        /// Whether a vector has a sign.
        signed: bool,
        /// Whether it is the time, whose changes do not count for `$monitor`.
        time: bool,
        /// The bit of a net, for `%v`.
        net: Option<(SignalId, u32)>,
    },
}

/// What `$readmemh` or `$readmemb` fills.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Memory {
    /// The array.
    pub signal: SignalId,
    /// Its indices, in the order of the elements.
    pub range: (i64, i64),
    /// Whether the numbers have base 16 instead of 2.
    pub hexadecimal: bool,
    /// How many limits are on the stack above the name of the file.
    pub limits: u32,
}

/// An instance, block or routine.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Scope {
    /// Its name in the scope around it.
    pub name: String,
    /// The scope around it.
    pub parent: Option<u32>,
    /// What it is.
    pub kind: ScopeKind,
    /// The name of the module, or nothing.
    pub definition: String,
}

/// What has names of its own.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ScopeKind {
    /// An instance of a module.
    Module,
    /// A task.
    Task,
    /// A function.
    Function,
    /// A named block with statements.
    Block,
    /// A named block with parallel statements.
    Fork,
    /// A generate block.
    Generate,
}

/// A named net or variable.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Item {
    /// Its name in its scope.
    pub name: String,
    /// The position in [`Program::scopes`].
    pub scope: u32,
    /// How it was declared.
    pub declared: Declared,
    /// The first and last index of a vector.
    pub range: Option<(i64, i64)>,
    /// The first and last index of an array.
    pub elements: Option<(i64, i64)>,
    /// Whether the number has a sign.
    pub signed: bool,
    /// Where its value is, the highest bits first. One whole signal for
    /// everything but nets.
    pub parts: Vec<Part>,
}

impl Item {
    /// How many bits a value has, one for a named event and a real number.
    #[must_use]
    pub fn width(&self) -> u32 {
        let width = self.range.map_or(1, |(first, last)| first.abs_diff(last).saturating_add(1));
        u32::try_from(width).unwrap_or(u32::MAX)
    }
}

impl Program {
    /// The path of an item, such as `top.counter.q`.
    #[must_use]
    pub fn path(&self, item: &Item) -> String {
        let mut names = vec![item.name.as_str()];
        let mut scope = Some(item.scope);
        while let Some(inner) = scope.and_then(|scope| self.scopes.get(scope as usize)) {
            names.push(&inner.name);
            scope = inner.parent;
        }
        names.reverse();
        names.join(".")
    }
}

/// The kind of a declaration.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Declared {
    /// A net of some kind.
    Net(NetKind),
    /// `wreal`: a net with a real number.
    RealNet,
    /// `reg`
    Register,
    /// `integer`
    Integer,
    /// `time`
    Time,
    /// `real`
    Real,
    /// `realtime`
    RealTime,
    /// `event`
    Event,
}

/// A function with real numbers.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RealFunction {
    /// The natural logarithm.
    Ln,
    /// The logarithm to base 10.
    Log10,
    /// The exponential.
    Exp,
    /// The square root.
    Sqrt,
    /// Rounds down.
    Floor,
    /// Rounds up.
    Ceil,
    /// Sine.
    Sin,
    /// Cosine.
    Cos,
    /// Tangent.
    Tan,
    /// Arc sine.
    Asin,
    /// Arc cosine.
    Acos,
    /// Arc tangent.
    Atan,
    /// Hyperbolic sine.
    Sinh,
    /// Hyperbolic cosine.
    Cosh,
    /// Hyperbolic tangent.
    Tanh,
    /// Inverse hyperbolic sine.
    Asinh,
    /// Inverse hyperbolic cosine.
    Acosh,
    /// Inverse hyperbolic tangent.
    Atanh,
    /// The opposite.
    Negate,
}

/// An operator between two real numbers.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RealOperator {
    /// `+`
    Add,
    /// `-`
    Subtract,
    /// `*`
    Multiply,
    /// `/`
    Divide,
    /// `**`, `$pow`
    Power,
    /// `$hypot`
    Hypotenuse,
    /// `$atan2`
    Atan2,
    /// `==`, which gives a bit.
    Equal,
    /// `!=`, which gives a bit.
    Unequal,
    /// `<`, which gives a bit.
    Less,
    /// `<=`, which gives a bit.
    LessOrEqual,
    /// `>`, which gives a bit.
    Greater,
    /// `>=`, which gives a bit.
    GreaterOrEqual,
}

/// How the present time is given.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Clock {
    /// Rounded, with 64 bits.
    Time,
    /// Rounded, with the lowest 32 bits.
    Short,
    /// With its fraction.
    Real,
}

/// An operation. "Takes" means that a value leaves the stack.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Op {
    /// Puts a constant on the stack.
    Constant(u32),
    /// Puts a real number on the stack.
    Real(f64),
    /// Puts the value of a variable or net on the stack.
    Load(Variable),
    /// Puts parts of nets on the stack as one vector.
    LoadAlias(u32),
    /// Takes an index, and puts that element of an array on the stack.
    LoadElement(Variable),
    /// Takes an index, and puts one of several aliases on the stack.
    LoadAliasElement {
        /// The first alias.
        first: u32,
        /// How many there are.
        count: u32,
    },
    /// Gives the vector on top another width.
    Resize {
        /// The new width.
        width: u32,
        /// Whether the sign fills it.
        signed: bool,
    },
    /// Makes a real number of the vector on top.
    ToReal {
        /// Whether the vector has a sign.
        signed: bool,
    },
    /// Rounds the real number on top to a vector.
    FromReal(u32),
    /// Drops the fraction of the real number on top: `$rtoi`.
    Truncate,
    /// Makes 64 bits of the inside of a real number: `$realtobits`.
    RealBits,
    /// The reverse: `$bitstoreal`.
    BitsReal,
    /// Replaces the vector on top.
    Unary(Unary),
    /// Takes two vectors and puts the result on the stack.
    Binary(Binary),
    /// Replaces the real number on top.
    RealFunction(RealFunction),
    /// Takes two real numbers and puts the result on the stack.
    RealBinary(RealOperator),
    /// Makes one bit of whether the value on top is true.
    Truth,
    /// Goes on elsewhere, and keeps the value, if the bit on top is this one.
    /// Otherwise the bit stays too.
    ShortCut {
        /// The deciding value.
        value: bool,
        /// Where to go on.
        end: Address,
    },
    /// Takes a condition and begins the first of two choices, or goes to the
    /// second.
    First(Address),
    /// Ends the first choice: leaves both if the condition was true.
    Second(Address),
    /// Ends the second choice, and merges both if the condition was unknown.
    Merge,
    /// Takes vectors and joins them, the first one highest.
    Concat(u32),
    /// Repeats the vector on top.
    Replicate(u32),
    /// Puts some bits of the vector on top on the stack, which also stays.
    Slice {
        /// The lowest bit.
        offset: u32,
        /// The number of bits.
        width: u32,
    },
    /// Takes an index, and replaces the vector below by bits from there on.
    Extract(u32),
    /// Makes an index of a vector: `scale * value + add`. It is unknown if a
    /// bit is, or if it is not below `count`.
    Index {
        /// Whether the vector has a sign.
        signed: bool,
        /// 1 or -1.
        scale: i8,
        /// What is added.
        add: i64,
        /// The number of elements, or none for the bits of a vector.
        count: Option<u32>,
    },
    /// Takes an index within one dimension of an array, and adds it to the one
    /// for the dimensions before.
    Dimension(u32),
    /// Takes an index of a bit and one of an element, as far as there are, and
    /// a value. Stores it at once.
    Store {
        /// Where.
        variable: Variable,
        /// Whether there is an index of an element.
        element: bool,
        /// The number of bits, if there is an index of a bit.
        part: Option<u32>,
    },
    /// Like `Store`, but after everything else at this time, or later.
    Schedule {
        /// Where.
        signal: SignalId,
        /// Whether there is an index of an element.
        element: bool,
        /// The number of bits, if there is an index of a bit.
        part: Option<u32>,
        /// Whether to wait for the time from [`Op::Later`].
        delayed: bool,
    },
    /// Takes a delay, for the next [`Op::Schedule`] operations.
    Later,
    /// Copies the value on top.
    Copy,
    /// Drops values.
    Drop(u32),
    /// Goes on elsewhere.
    Jump(Address),
    /// Takes a value, and goes on elsewhere unless it is true.
    Unless(Address),
    /// Takes a value, and goes on elsewhere if it is true.
    If(Address),
    /// Makes a number of repetitions of the vector on top.
    Count(
        /// Whether it has a sign.
        bool,
    ),
    /// Counts down. At zero, takes the count and goes on elsewhere.
    Again(Address),
    /// Makes a delay in ticks of the value on top.
    Delay {
        /// Ticks of the unit of the module.
        unit: u64,
        /// Ticks of its precision, to which a real delay is rounded.
        precision: u64,
    },
    /// Takes a delay and waits.
    Wait,
    /// Waits for an event of [`Program::watches`].
    WaitEvent(u32),
    /// Lets all go on that wait for a named event.
    Trigger(SignalId),
    /// Runs a routine.
    Call(u32),
    /// Ends a routine.
    Return,
    /// Runs [`Program::forks`] at the same time and waits for all of them.
    Fork(u32),
    /// Ends a process or branch, or code that leaves a value.
    End,
    /// Begins something that can be ended from outside.
    Enter {
        /// Its number, one for each block of each instance.
        block: u32,
        /// Where to go on then.
        end: Address,
    },
    /// Ends it.
    Leave,
    /// Ends all activity in a block.
    Disable(u32),
    /// Takes some values to a process of its own, which starts elsewhere.
    Detach {
        /// Its code.
        entry: Address,
        /// The number of values.
        values: u32,
    },
    /// Begins a procedural continuous assignment.
    Bind(u32),
    /// Ends `force`, or else `assign`, for the parts of an alias.
    Release {
        /// The alias.
        alias: u32,
        /// Which of both.
        force: bool,
    },
    /// Puts the present time on the stack.
    Now {
        /// How.
        clock: Clock,
        /// Ticks of the unit.
        unit: u64,
    },
    /// Draws a random number with 32 bits. With a seed, takes it, and puts the
    /// next seed on the stack above the number.
    Random {
        /// Whether there is a seed.
        seed: bool,
    },
    /// Takes the arguments of a distribution and its seed below. Puts the
    /// number and then the next seed on the stack.
    Distribution(rustscape_ir::Law),
    /// The number of bits for so many states: `$clog2`.
    CountBits,
    /// Shows [`Program::shows`].
    Show(u32),
    /// Puts the text of [`Program::shows`] on the stack.
    Compose(u32),
    /// Turns `$monitor` on or off.
    Monitoring(bool),
    /// Takes the unit, the digits, the text behind and the width for `%t`.
    TimeFormat,
    /// Takes the limits and the name of a file, and fills
    /// [`Program::memories`].
    ReadMemory(u32),
    /// Takes the name of a file for waveforms.
    DumpFile,
    /// Begins to record [`Program::selections`].
    DumpVariables(u32),
    /// Stops recording or goes on.
    Dumping(bool),
    /// Records all values.
    DumpAll,
    /// Takes the largest size of the file.
    DumpLimit,
    /// Ends the run.
    Finish,
    /// Pauses the run.
    Stop,
}
