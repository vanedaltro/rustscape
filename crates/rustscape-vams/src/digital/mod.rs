//! From a program in digital Verilog to a design for `rustscape-digital`.
//!
//! First, the hierarchy is built from the top down: instances, generated
//! blocks, parameters and declarations. A `defparam` can change what was built
//! before it was known, so this is repeated until nothing changes. Then nets
//! that ports connect become one, and at last all assignments, gates and
//! procedures become code for the machine of `rustscape-digital`. Constant
//! expressions run on the same machine, so both follow the same rules.

mod connect;
mod convert;
mod cross;
mod declare;
mod discipline;
mod emit;
mod expression;
mod gate;
mod hierarchy;
mod literal;
mod lookup;
mod module;
mod primitive;
mod routine;
mod select;
mod statement;
mod system;
mod target;
mod task;
mod timing;
mod wiring;

use std::collections::{BTreeMap, HashMap, HashSet};

use rustscape_digital::{Declared, NetKind, ScopeKind, Value};
use rustscape_ir::Diagnostic;

use crate::mixed::Choice;
use crate::model::session::Session;
use crate::model::{Program, with_stack};
use crate::preprocess::is_digital;
use crate::report::{Outcome, Reported, closest};
use crate::syntax::{Kind, Leaf, Node, Place};
use emit::Output;
pub(crate) use literal::sized_number;

/// A digital design, ready to run.
#[derive(Debug, Clone)]
pub struct DigitalDesign {
    /// What `rustscape-digital` runs.
    pub program: rustscape_digital::Program,
    /// What was found besides.
    pub warnings: Vec<Diagnostic>,
}

/// How often `defparam` may change the hierarchy.
const MOST_ROUNDS: usize = 16;

/// Instances and blocks within each other.
const MOST_LEVELS: usize = 400;

/// The value of a constant expression.
#[derive(Debug, Clone, PartialEq)]
struct Constant {
    value: Value,
    signed: bool,
}

/// The type of an expression.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Type {
    Real,
    Bits { width: u32, signed: bool },
}

impl Type {
    /// The type for both operands of an operator.
    fn with(self, other: Self) -> Self {
        match (self, other) {
            (Self::Bits { width: a, signed: x }, Self::Bits { width: b, signed: y }) => {
                Self::Bits { width: a.max(b), signed: x && y }
            }
            _ => Self::Real,
        }
    }

    fn is_signed(self) -> bool {
        matches!(self, Self::Real | Self::Bits { signed: true, .. })
    }

    /// The number of bits; a real number has 64.
    fn width(self) -> u32 {
        match self {
            Self::Real => 64,
            Self::Bits { width, .. } => width,
        }
    }
}

/// The numbers of the first and last bit or element.
type Limits = (i64, i64);

/// What a name stands for.
#[derive(Debug, Clone)]
enum Symbol<'t> {
    /// Also the range in its declaration.
    Parameter(Constant, Option<Limits>),
    Genvar,
    Net(usize),
    Variable(usize),
    /// A task or function, whose scope may not exist yet.
    Routine(Node<'t>),
    /// Instances, blocks and what is no value.
    Scope,
    /// Something of the analog part.
    Analog(cross::Analog),
}

/// Something with names of its own.
struct Scope<'t> {
    name: String,
    /// The names from the uppermost module on.
    path: String,
    parent: Option<usize>,
    /// The scope of the module that contains it.
    module: usize,
    kind: ScopeKind,
    definition: &'t str,
    names: HashMap<&'t str, (Symbol<'t>, Place)>,
    children: HashMap<String, usize>,
    /// The unit and precision of times as powers of ten.
    timescale: (i32, i32),
    /// The task or function that contains it, and whether each call has its
    /// own variables.
    routine: Option<usize>,
    automatic: bool,
    /// The ports of a module or routine, in order.
    ports: Vec<Port<'t>>,
    /// How many variables of a routine have a place in its frame.
    locals: Vec<usize>,
    node: Node<'t>,
    /// The number of scopes around it.
    level: usize,
}

/// A port of a module or routine.
#[derive(Clone)]
struct Port<'t> {
    /// The name for connections, if there is one.
    name: Option<&'t str>,
    /// What is behind it.
    inner: Inner<'t>,
    place: Place,
}

#[derive(Clone, Copy)]
enum Inner<'t> {
    Name(&'t str),
    Expression(Node<'t>),
    /// Nothing is connected.
    None,
}

/// The direction of a port.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Direction {
    Input,
    Output,
    Both,
}

/// What a declaration says about each of its names.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Shape {
    declared: Declared,
    signed: bool,
    range: Option<Limits>,
    width: u32,
}

impl Shape {
    fn is_real(self) -> bool {
        matches!(self.declared, Declared::Real | Declared::RealTime | Declared::RealNet)
    }

    fn kind(self) -> Type {
        if self.is_real() {
            Type::Real
        } else {
            Type::Bits { width: self.width, signed: self.signed }
        }
    }
}

/// A net, or an array of nets.
struct Net<'t> {
    name: &'t str,
    scope: usize,
    shape: Shape,
    dimensions: Vec<Limits>,
    /// The delays of the net itself, and for `trireg` that of its charge.
    delay: Option<Node<'t>>,
    /// The number of its first bit among those of all nets.
    first: u32,
    direction: Option<Direction>,
    /// The aliases of its elements, once they are used.
    aliases: Option<u32>,
}

/// A variable or a named event.
struct Variable<'t> {
    name: &'t str,
    scope: usize,
    shape: Shape,
    dimensions: Vec<Limits>,
    /// Its place in the frame of its routine.
    slot: Option<u32>,
    /// Its signal, once they have numbers.
    signal: u32,
    direction: Option<Direction>,
}

/// The number of elements, or nothing for something that is no array.
fn elements(dimensions: &[Limits]) -> Option<u64> {
    let size = |limits: &Limits| limits.0.abs_diff(limits.1).saturating_add(1);
    let sizes = dimensions.iter().map(size);
    (!dimensions.is_empty()).then(|| sizes.fold(1, u64::saturating_mul))
}

/// What is left to do once all names are known.
#[derive(Clone)]
enum Work<'t> {
    /// `assign` with its assignments.
    Assign(usize, Node<'t>),
    /// A net with a value in its declaration, of which this is the whole and
    /// the part with the name.
    NetValue(usize, usize, Node<'t>, Node<'t>),
    /// A variable with a value in its declaration.
    First(usize, usize, Node<'t>),
    /// `initial` or `always`.
    Process(usize, Node<'t>),
    /// Gates, with the statement and one of its instances.
    Gate(usize, Node<'t>, Node<'t>),
    /// Primitives of the program: the definition, too.
    Primitive(usize, Node<'t>, Node<'t>, Node<'t>),
    /// The connections of an instance.
    Instance(Box<Joint<'t>>),
}

/// An instance and its connections.
#[derive(Clone)]
struct Joint<'t> {
    outer: usize,
    inner: usize,
    node: Node<'t>,
    /// Its place in an array of instances, counted from the lowest bits, and
    /// the size of the array.
    element: Option<(u32, u32)>,
}

struct Elaborator<'s, 't> {
    session: &'s Session<'t>,
    scopes: Vec<Scope<'t>>,
    nets: Vec<Net<'t>>,
    variables: Vec<Variable<'t>>,
    /// Nets and variables in the order of their declarations.
    named: Vec<Named>,
    /// The bits of all nets: the one with which each is joined.
    joined: Vec<u32>,
    /// The kind of each bit that joins others.
    kinds: Vec<NetKind>,
    /// The signal of each net or element, by its first bit.
    net_signals: BTreeMap<u32, u32>,
    work: Vec<Work<'t>>,
    /// The tables of primitives by their place.
    tables: HashMap<Place, u32>,
    /// Bits of unconnected inputs, and whether they are pulled up.
    pulled: Vec<(Vec<u32>, bool)>,
    defparams: Vec<(usize, Node<'t>)>,
    /// Values for parameters of converters, which come later.
    awaited: Vec<Awaited<'t>>,
    /// New values for parameters, by path.
    given: BTreeMap<String, Constant>,
    /// Values from `#(...)` of instances, by the path of the parameter.
    passed: BTreeMap<String, Constant>,
    /// Which values from outside were used.
    used: HashSet<String>,
    /// Names after `disable` anywhere in the program.
    disabled: HashSet<&'t str>,
    out: Output,
    /// Whether messages are thrown away.
    quiet: bool,
    /// The power of ten of the finest precision.
    tick: i32,
    /// Whether the present code belongs to a function.
    in_function: bool,
    /// The bits of nets with real numbers, which have only one, and what their
    /// drivers make together.
    reals: HashMap<u32, rustscape_digital::Resolution>,
    /// What only a program with an analog part needs.
    mixed: Option<cross::Mixed<'t>>,
}

/// A new value for a parameter of a converter: the path of the converter, the
/// name of the parameter, and where this is written.
struct Awaited<'t> {
    path: String,
    parameter: &'t str,
    name: Node<'t>,
}

#[derive(Debug, Clone, Copy)]
enum Named {
    Net(usize),
    Variable(usize),
}

impl<'s, 't> Elaborator<'s, 't> {
    fn new(
        session: &'s Session<'t>,
        given: BTreeMap<String, Constant>,
        mixed: Option<Choice<'t>>,
    ) -> Self {
        let mut disabled = HashSet::new();
        let mut waiting = vec![session.tree.root()];
        while let Some(node) = waiting.pop() {
            waiting.extend(node.nodes());
            if node.kind() == Kind::Disable
                && let Some(name) =
                    node.child(Kind::Name).and_then(|name| name.leaves().next_back())
            {
                disabled.insert(name.text());
            }
        }
        Self {
            session,
            scopes: Vec::new(),
            nets: Vec::new(),
            variables: Vec::new(),
            named: Vec::new(),
            joined: Vec::new(),
            kinds: Vec::new(),
            net_signals: BTreeMap::new(),
            work: Vec::new(),
            tables: HashMap::new(),
            pulled: Vec::new(),
            defparams: Vec::new(),
            awaited: Vec::new(),
            given,
            passed: BTreeMap::new(),
            used: HashSet::new(),
            disabled,
            out: Output::default(),
            quiet: false,
            tick: 0,
            in_function: false,
            reals: HashMap::new(),
            mixed: mixed.map(cross::Mixed::new),
        }
    }

    fn error(&self, place: Place, code: &'static str, message: impl Into<String>) -> Reported {
        if self.quiet { Reported } else { self.session.error(place, code, message) }
    }

    fn error_help(
        &self,
        place: Place,
        code: &'static str,
        message: impl Into<String>,
        help: impl Into<String>,
    ) -> Reported {
        if self.quiet { Reported } else { self.session.error_help(place, code, message, help) }
    }

    fn warning(&self, place: Place, code: &'static str, message: &str, help: &str) {
        if !self.quiet {
            self.session.warning(place, code, message, help);
        }
    }

    /// Rejects something that Verilog-AMS has, with its clause there.
    fn refuse_mixed(&self, place: Place, what: &str, clause: &str) -> Reported {
        let message = format!("rustscape does not support {what}");
        let help = format!(
            "clause {clause} of the Verilog-AMS manual describes it; \
             `docs/language/mixed-signal.md` lists what is supported"
        );
        self.error_help(place, "unsupported", message, help)
    }

    /// Rejects something that the standard has, with its clause there.
    fn refuse(&self, place: Place, what: &str, clause: &str) -> Reported {
        let message = format!("rustscape does not support {what}");
        let help = format!(
            "clause {clause} of IEEE Std 1364-2005 describes it; `docs/language/verilog.md` lists \
             what is supported"
        );
        self.error_help(place, "unsupported", message, help)
    }
}

/// Builds the hierarchy until every `defparam` has its effect.
fn hierarchy<'s, 't>(
    session: &'s Session<'t>,
    tops: &[Node<'t>],
    overrides: &[(String, Constant)],
    mixed: Option<Choice<'t>>,
) -> Option<Elaborator<'s, 't>> {
    let before = session.saved();
    let mut given: BTreeMap<String, Constant> = overrides.iter().cloned().collect();
    for _ in 0..MOST_ROUNDS {
        session.restore(before.clone());
        let mut elaborator = Elaborator::new(session, given.clone(), mixed);
        for top in tops {
            elaborator.top(*top);
        }
        let mut next = elaborator.changed_parameters();
        next.extend(overrides.iter().cloned());
        if next == given || session.aborted.get() {
            for (path, _) in overrides {
                if !elaborator.used.contains(path) {
                    let short = path.split_once('.').map_or("", |(_, short)| short);
                    let message = format!("there is no parameter `{short}` that can be set");
                    session.push(Diagnostic::error("unknown-parameter", message));
                }
            }
            return Some(elaborator);
        }
        given = next;
    }
    let message = format!(
        "after {MOST_ROUNDS} rounds, each `defparam` still changes the value of another one"
    );
    session.push(Diagnostic::error("endless-loop", message));
    None
}

/// Builds a design, or finds all mistakes.
fn build<'t>(
    session: &Session<'t>,
    tops: &[Node<'t>],
    overrides: &[(String, Constant)],
) -> Outcome<rustscape_digital::Program> {
    let Some(mut elaborator) = hierarchy(session, tops, overrides, None) else {
        return Err(Reported);
    };
    if session.aborted.get() {
        return Err(Reported);
    }
    let program = elaborator.finish();
    for scope in &elaborator.scopes {
        if scope.kind == ScopeKind::Module {
            session.reached.borrow_mut().insert(scope.node.place());
        }
    }
    if session.has_errors() { Err(Reported) } else { program }
}

/// Builds the digital part of a program with both. `analog` gets what the
/// analog part needs to know, and returns the events for which it waits. The
/// result has an item for each of them that counts it.
pub(crate) fn with_analog<'t>(
    session: &Session<'t>,
    tops: &[Node<'t>],
    overrides: &[(&str, &str)],
    choice: Choice<'t>,
    analog: impl FnOnce(crate::mixed::Info<'t>) -> Outcome<Vec<crate::mixed::Count<'t>>>,
) -> Outcome<(rustscape_digital::Program, Vec<u32>)> {
    let first = tops[0].name().map_or("", Leaf::text);
    let mut given = Vec::new();
    for (name, text) in overrides {
        let value = literal::given(name, text).map_err(|error| session.push(error))?;
        given.push((format!("{first}.{name}"), value));
    }
    let mut own = hierarchy(session, tops, &given, Some(choice)).ok_or(Reported)?;
    if session.aborted.get() {
        return Err(Reported);
    }
    own.finish()?;
    own.check_awaited();
    for scope in own.scopes.iter().filter(|scope| scope.kind == ScopeKind::Module) {
        session.reached.borrow_mut().insert(scope.node.place());
    }
    if session.has_errors() {
        return Err(Reported);
    }
    let info = own.info();
    let counts = analog(info)?;
    let counts = own.counters(&counts);
    if session.has_errors() { Err(Reported) } else { Ok((own.take_program(), counts)) }
}

/// The modules that no other one uses.
pub(crate) fn unused<'t>(session: &Session<'t>) -> Vec<Node<'t>> {
    let mut used = HashSet::new();
    let mut waiting: Vec<Node<'t>> = session.library.modules.clone();
    while let Some(node) = waiting.pop() {
        match node.kind() {
            Kind::Instantiation => used.extend(node.name().map(Leaf::text)),
            Kind::Module
            | Kind::Generate
            | Kind::Block
            | Kind::If
            | Kind::For
            | Kind::Case
            | Kind::CaseItem => waiting.extend(node.nodes()),
            _ => {}
        }
    }
    let modules = session.library.modules.iter().copied();
    // Only rules use these.
    let modules = modules.filter(|node| !node.has("connectmodule"));
    modules.filter(|node| node.name().is_some_and(|name| !used.contains(name.text()))).collect()
}

/// Finds mistakes in all modules: first in those that no other one uses, with
/// all below them, then in those that were not reached.
pub(crate) fn check(session: &Session<'_>) {
    for top in unused(session) {
        let _ = build(session, &[top], &[]);
    }
    for module in &session.library.modules {
        if !session.reached.borrow().contains(&module.place()) && !session.aborted.get() {
            let _ = build(session, &[*module], &[]);
        }
    }
    let empty = Elaborator::new(session, BTreeMap::new(), None);
    for node in session.tree.root().all(Kind::Primitive) {
        let _ = empty.table(node);
    }
    empty.other_parts();
}

impl Elaborator<'_, '_> {
    /// Rejects what only Verilog-AMS has outside of modules.
    fn other_parts(&self) {
        for node in self.session.tree.root().nodes() {
            let what = match node.kind() {
                Kind::ConnectRules => "`connectrules`",
                Kind::Paramset => "a paramset",
                _ => continue,
            };
            self.session.digital(node.place(), what);
        }
    }
}

impl Program {
    /// Whether the program is in the digital language alone: each of its texts
    /// has a name that ends in `.v`. [`Program::digital`] builds it, and not
    /// [`Program::design`].
    #[must_use]
    pub fn is_digital(&self) -> bool {
        let (_, input) = self.sources_of();
        let files = input.files.iter().map(|path| path.to_string_lossy());
        let mut names = input.texts.iter().map(|(name, _)| name.as_str().into()).chain(files);
        let first: Option<std::borrow::Cow<'_, str>> = names.next();
        first.is_some_and(|name| is_digital(&name)) && names.all(|name| is_digital(&name))
    }

    /// The modules that no other one uses.
    #[must_use]
    pub fn digital_tops(&self) -> Vec<String> {
        with_stack(|| {
            let session = self.session();
            let names = unused(&session).into_iter().filter_map(Node::name);
            names.map(|name| name.text().to_owned()).collect()
        })
    }

    /// Builds a digital design with some uppermost modules, or all that no
    /// other one uses. `overrides` gives parameters new values, by their path
    /// from the first of these modules, such as `WIDTH` or `stage.WIDTH`: a
    /// number, also one with a base, or a text in quotes.
    ///
    /// # Errors
    ///
    /// All mistakes that were found.
    pub fn digital(
        &self,
        tops: &[&str],
        overrides: &[(&str, &str)],
    ) -> Result<DigitalDesign, Vec<Diagnostic>> {
        if self.has_syntax_errors() {
            return Err(self.syntax_messages());
        }
        with_stack(|| {
            let session = self.session();
            let built = tops_of(&session, tops).and_then(|tops| {
                let first = tops[0].name().map_or("", Leaf::text);
                let given = overrides.iter().map(|(name, text)| {
                    let value = literal::given(name, text).map_err(|error| session.push(error))?;
                    Ok((format!("{first}.{name}"), value))
                });
                let given = given.collect::<Outcome<Vec<_>>>()?;
                build(&session, &tops, &given)
            });
            let mut messages = self.syntax_messages();
            messages.extend(session.into_reports().into_list());
            built
                .map(|program| DigitalDesign { program, warnings: messages.clone() })
                .map_err(|_| messages)
        })
    }
}

pub(crate) fn tops_of<'t>(session: &Session<'t>, names: &[&str]) -> Outcome<Vec<Node<'t>>> {
    if names.is_empty() {
        let tops = unused(session);
        if tops.is_empty() {
            let message = "there is no module that no other one uses";
            return Err(session.push(Diagnostic::error("unknown-module", message)));
        }
        return Ok(tops);
    }
    let find = |name: &&str| {
        session.library.by_name.get(name).copied().ok_or_else(|| {
            let error = Diagnostic::error("unknown-module", format!("there is no module `{name}`"));
            let near = closest(name, session.library.by_name.keys().copied());
            session.push(match near {
                Some(near) => error.help(format!("did you mean `{near}`?")),
                None => error,
            })
        })
    };
    names.iter().map(find).collect()
}
