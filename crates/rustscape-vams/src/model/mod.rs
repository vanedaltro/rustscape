//! From source texts to a checked design.
//!
//! A [`Project`] collects source texts and settings. [`Project::parse`] makes
//! a [`Program`] of them, which can be checked as a whole and from which
//! [`Design`]s are built. A design has all instances with the values of their
//! parameters, and the statements of their analog blocks with resolved names
//! and explicit types.

mod call;
pub(crate) mod circuit;
mod declare;
mod design;
mod elaborate;
mod evaluate;
mod expression;
mod instance;
mod interface;
mod limits;
mod lower;
mod mixed;
mod module;
mod name;
mod nature;
mod net;
mod paramset;
mod procedure;
pub(crate) mod session;
mod statement;
mod structure;
mod system;
mod unit;
mod value;

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::Arc;

use rustscape_ir::{Diagnostic, Origin};

pub use crate::mixed::Plane;
pub use design::{Design, DesignNode, Instance, Paramset};
pub use expression::{
    Access, AnalogOperator, Argument, ArrayId, BinaryOperator, Body, CallArgument, Expression,
    ExpressionId, ExpressionKind, MathFunction, NoiseFunction, Target, UnaryOperator, Variability,
};
pub use module::{
    Branch, BranchId, BranchKind, DigitalValue, Direction, Function, FunctionArgument, FunctionId,
    InstanceId, Module, ModuleNode, Net, NetId, NodeId, Parameter, ParameterId, Port, RangeValues,
    RemoteBranch, ValueRange, Variable, VariableId,
};
pub use nature::{Discipline, DisciplineId, Domain, Nature, NatureId, Natures};
pub use statement::{BlockId, Event, EventId, Statement, StatementKind};
pub use system::{SystemFunction, SystemParameter, SystemTask, SystemValues};
pub use value::{Range, Type, Value};

pub(crate) use interface::{constant, interface, unit};
pub(crate) use name::simple_name;
pub(crate) use value::round as whole;

use crate::preprocess::{Input, Settings, preprocess};
use crate::report::{Outcome, Reports, closest};
use crate::syntax::{Kind, Leaf, Place, SyntaxTree, parse};
use elaborate::{Top, elaborate};
use instance::{Given, Target as Instantiated};
use session::Session;

/// Memory for the thread that reads a program. Blocks and brackets may be
/// nested [`crate::syntax::MAX_NESTING`] deep.
const STACK: usize = 256 << 20;

/// The source texts of a program and the settings for reading them.
#[derive(Debug, Clone, Default)]
pub struct Project {
    input: Input,
}

/// A parsed program.
#[derive(Debug, Clone)]
pub struct Program {
    tree: Arc<SyntaxTree>,
    /// What it uses of circuit simulators.
    parts: Arc<circuit::Parts>,
    settings: Vec<(usize, Settings)>,
    input: Arc<Input>,
    reports: Reports,
}

impl Project {
    /// An empty project. The standard files such as `disciplines.vams` can
    /// always be included.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Adds a text. All texts are read in the order in which they were added,
    /// before all files.
    #[must_use]
    pub fn source(mut self, name: impl Into<String>, text: impl Into<String>) -> Self {
        self.input.texts.push((name.into(), text.into()));
        self
    }

    /// Adds a text before all others.
    pub(crate) fn source_first(mut self, name: &str, text: String) -> Self {
        self.input.texts.insert(0, (name.to_owned(), text));
        self
    }

    /// Adds a file, which is read when the program is parsed.
    #[must_use]
    pub fn file(mut self, path: impl Into<PathBuf>) -> Self {
        self.input.files.push(path.into());
        self
    }

    /// Gives a file another text than the stored one, as an editor needs it for
    /// changes that are not saved. The file does not become part of the program
    /// by this.
    #[must_use]
    pub fn unsaved(mut self, path: impl Into<PathBuf>, text: impl Into<String>) -> Self {
        self.input.unsaved.push((path.into(), text.into()));
        self
    }

    /// Adds a directory in which included files are searched.
    #[must_use]
    pub fn include_directory(mut self, path: impl Into<PathBuf>) -> Self {
        self.input.directories.push(path.into());
        self
    }

    /// Adds a text that can be included by a name. It comes before files with
    /// this name.
    #[must_use]
    pub fn include(mut self, name: impl Into<String>, text: impl Into<String>) -> Self {
        self.input.includes.push((name.into(), text.into()));
        self
    }

    /// Defines a macro without arguments before the first text.
    #[must_use]
    pub fn define(mut self, name: impl Into<String>, text: impl Into<String>) -> Self {
        self.input.defines.push((name.into(), text.into()));
        self
    }

    /// Gives a parameter of the simulator, such as `gmin`, a value, which
    /// `$simparam` returns. A name without a value here is unknown to the
    /// simulator, and `$simparam` gives its second argument. Whoever runs the
    /// design has to use the same values: see [`Program::simulator_values`].
    #[must_use]
    pub fn simulator_value(mut self, name: impl Into<String>, value: f64) -> Self {
        self.input.simulator.insert(name.into(), value);
        self
    }

    /// Reads all texts. This always succeeds; [`Program::check`] has the
    /// mistakes.
    #[must_use]
    pub fn parse(&self) -> Program {
        with_stack(|| {
            let program = Program::read(self.input.clone(), circuit::Parts::default());
            self.completed(program)
        })
    }
}

impl Program {
    fn read(input: Input, mut parts: circuit::Parts) -> Self {
        let mut preprocessed = preprocess(&input);
        let sources = &preprocessed.sources;
        parts.hidden = input
            .parts
            .as_ref()
            .and_then(|own| sources.ids().find(|id| *sources.name(*id) == own.0));
        let settings = std::mem::take(&mut preprocessed.settings);
        let (tree, reports) = parse(preprocessed);
        let (tree, parts) = (Arc::new(tree), Arc::new(parts));
        Self { tree, parts, settings, input: Arc::new(input), reports }
    }

    /// The parts of netlists that the program uses, by their names.
    pub(crate) fn circuits(&self) -> &std::collections::HashMap<String, rustscape_ir::Interface> {
        &self.parts.circuits
    }

    /// What the model is built from besides the design.
    pub(crate) fn sources_of(&self) -> (&SyntaxTree, &Input) {
        (&self.tree, &self.input)
    }

    /// What the steps after the parser share.
    pub(crate) fn session(&self) -> Session<'_> {
        Session::new(&self.tree, &self.settings, &self.input.simulator, &self.parts)
    }

    /// Whether the text itself has mistakes.
    pub(crate) fn has_syntax_errors(&self) -> bool {
        self.reports.has_errors()
    }

    /// The syntax tree, which also turns a [`crate::Place`] into a file and
    /// line.
    #[must_use]
    pub const fn syntax(&self) -> &Arc<SyntaxTree> {
        &self.tree
    }

    /// Adds the source line to a message about this program, if it has none.
    /// Messages of the compiler and the solver come without it.
    #[must_use]
    pub fn with_line(&self, message: Diagnostic) -> Diagnostic {
        let Some((Origin::Source { file, line, .. }, _)) = message.labels.first() else {
            return message;
        };
        if message.excerpt.is_some() {
            return message;
        }
        let sources = self.tree.sources();
        let index = (*line as usize).saturating_sub(1);
        let mut named = sources.ids().filter(|id| sources.name(*id) == &**file);
        let text = named.find_map(|id| sources.text_of(id).lines().nth(index));
        match text.map(|text| text.trim_end().to_owned()) {
            Some(text) => message.with_excerpt(text),
            // It can be about a part of a netlist.
            None => self.input.circuits.iter().fold(message, |own, parts| parts.with_line(own)),
        }
    }

    /// The values from [`Project::simulator_value`]. Constant expressions
    /// already contain them.
    #[must_use]
    pub fn simulator_values(&self) -> &BTreeMap<String, f64> {
        &self.input.simulator
    }

    /// The names of all modules in the order of the program.
    #[must_use]
    pub fn modules(&self) -> Vec<&str> {
        let own = |node: &crate::syntax::Node<'_>| !self.parts.has(&self.tree, *node);
        let nodes = self.tree.root().nodes().filter(|node| node.kind() == Kind::Module).filter(own);
        nodes.filter_map(|node| node.name().map(Leaf::text)).collect()
    }

    /// The messages of the preprocessor and the parser alone.
    #[must_use]
    pub fn syntax_messages(&self) -> Vec<Diagnostic> {
        self.reports.clone().into_list()
    }

    /// Finds the mistakes in the whole program: those of the grammar, or if
    /// there are none, those in the meaning of all modules and paramsets. A
    /// module without an instance is checked with the default values of its
    /// parameters, which may then be out of range.
    #[must_use]
    pub fn check(&self) -> Vec<Diagnostic> {
        if self.reports.has_errors() {
            return self.reports.clone().into_list();
        }
        with_stack(|| {
            let session = self.session();
            if self.is_digital() {
                crate::digital::check(&session);
            } else if self.is_mixed() {
                crate::mixed::check(&session);
            } else {
                check(&session);
            }
            let mut reports = self.reports.clone();
            reports.extend(session.into_reports().into_list());
            reports.into_list()
        })
    }

    /// Builds the design below the given uppermost modules, which is usually
    /// one. `overrides` gives parameters of the first of them new values; an
    /// array needs all of its elements, the last index fastest.
    ///
    /// # Errors
    ///
    /// All mistakes that were found.
    pub fn design(
        &self,
        tops: &[&str],
        overrides: &[(&str, Vec<Value>)],
    ) -> Result<Design, Vec<Diagnostic>> {
        self.design_with(tops, overrides, &[])
    }

    /// Like [`Program::design`], with values for parameters below the first of
    /// the uppermost modules, by their path from there.
    pub(crate) fn design_with(
        &self,
        tops: &[&str],
        overrides: &[(&str, Vec<Value>)],
        inside: &[(&str, Vec<Value>)],
    ) -> Result<Design, Vec<Diagnostic>> {
        if self.reports.has_errors() {
            return Err(self.reports.clone().into_list());
        }
        with_stack(|| {
            let session = self.session();
            for rules in session.tree.root().all(Kind::ConnectRules) {
                session.digital(rules.place(), "`connectrules`");
            }
            let design = tops_of(&session, tops, overrides).and_then(|list| {
                let given = given_values(inside, list[0].place);
                let named = |given: Given| (format!("{}.{}", tops[0], given.name), given);
                elaborate(&session, &list, &given.map(named).collect())
            });
            let failed = session.has_errors();
            let mut reports = self.reports.clone();
            reports.extend(session.into_reports().into_list());
            match design {
                Ok(mut design) if !failed => {
                    design.warnings = reports.into_list();
                    Ok(design)
                }
                _ => Err(reports.into_list()),
            }
        })
    }
}

/// The analog part of a program with both.
pub(crate) struct Elaborated<'t> {
    pub design: Design,
    pub counts: Vec<crate::mixed::Count<'t>>,
    pub outputs: Vec<crate::AnalogOutput>,
    pub converters: Vec<crate::InsertedConverter>,
}

impl<'t> Elaborated<'t> {
    /// Builds the instances in which the digital side has found something
    /// analog, and the converters.
    pub fn mixed(
        session: &Session<'t>,
        tops: &[crate::syntax::Node<'t>],
        outside: &BTreeMap<String, Given>,
        info: crate::mixed::Info<'t>,
    ) -> Outcome<Self> {
        let top = |name: String, module: crate::syntax::Node<'t>| Top {
            name,
            target: Instantiated::Module(module),
            given: Vec::new(),
            instantiated: true,
            place: module.name().map_or(module.place(), Leaf::place),
        };
        let named = tops.iter().filter_map(|node| Some((node.name()?.text().to_owned(), *node)));
        let mut list: Vec<Top<'t>> = named
            .filter(|(name, _)| info.analog.contains(name))
            .map(|(name, node)| top(name, node))
            .collect();
        list.extend(info.converters.iter().map(|own| top(own.path.clone(), own.module)));
        let info = std::rc::Rc::new(info);
        *session.mixed.borrow_mut() = Some(std::rc::Rc::clone(&info));
        let design = elaborate(session, &list, outside)?;
        let outputs = info.seen.iter().enumerate().map(|(index, seen)| crate::AnalogOutput {
            variable: crate::mixed::hidden_name(seen.event, index),
            item: seen.item,
            event: seen.event,
        });
        let converters = info.converters.iter().map(|own| inserted(session, &design, own));
        Ok(Self {
            outputs: outputs.collect(),
            converters: converters.collect(),
            counts: info.counts.borrow().clone(),
            design,
        })
    }
}

/// The report about a converter.
fn inserted(
    session: &Session<'_>,
    design: &Design,
    own: &crate::mixed::Converter<'_>,
) -> crate::InsertedConverter {
    let parameters = design.instance(&own.path).map_or(Vec::new(), |instance| {
        let all = instance.module.parameters.iter().filter(|parameter| !parameter.local);
        all.map(|parameter| {
            let values: Vec<String> = parameter.values.iter().map(ToString::to_string).collect();
            let text = match &values[..] {
                [one] => one.clone(),
                _ => format!("{{{}}}", values.join(", ")),
            };
            (parameter.name.to_string(), text)
        })
        .collect()
    });
    let place = own.rule.place();
    let rule = own.rule.text();
    crate::InsertedConverter {
        path: own.path.clone(),
        module: own.module.name().map_or("", Leaf::text).to_owned(),
        rule: rule.trim_end_matches(';').split_whitespace().collect::<Vec<_>>().join(" "),
        origin: session.tree.sources().origin(session.tree.span(place)),
        flow: own.flow,
        disciplines: (own.analog.to_string(), own.digital.to_string()),
        above: own.above.clone(),
        below: own.below.clone(),
        parameters,
    }
}

/// Values from outside the program.
pub(crate) fn given_values(
    values: &[(&str, Vec<Value>)],
    place: Place,
) -> impl Iterator<Item = Given> {
    values.iter().map(move |(name, values)| Given {
        name: (*name).to_owned(),
        values: values.clone(),
        sizes: if values.len() == 1 { Vec::new() } else { vec![values.len()] },
        flat: true,
        fixed: true,
        place,
    })
}

/// The uppermost modules with their parameters.
fn tops_of<'t>(
    session: &Session<'t>,
    names: &[&str],
    overrides: &[(&str, Vec<Value>)],
) -> Outcome<Vec<Top<'t>>> {
    let mut tops = Vec::new();
    for (index, name) in names.iter().enumerate() {
        let Some(module) = session.library.by_name.get(name) else {
            let mut error =
                Diagnostic::error("unknown-module", format!("there is no module `{name}`"));
            if let Some(near) = closest(name, session.library.by_name.keys().copied()) {
                error = error.help(format!("did you mean `{near}`?"));
            }
            return Err(session.push(error));
        };
        let place = module.name().map_or(module.place(), Leaf::place);
        let given = given_values(if index == 0 { overrides } else { &[] }, place);
        tops.push(Top {
            name: (*name).to_owned(),
            target: Instantiated::Module(*module),
            given: given.filter(|given| !given.values.is_empty()).collect(),
            instantiated: true,
            place,
        });
    }
    if tops.is_empty() {
        let error = Diagnostic::error("unknown-module", "a design needs at least one module");
        return Err(session.push(error));
    }
    Ok(tops)
}

/// Checks every module and paramset at least once.
fn check(session: &Session<'_>) {
    let mut used = std::collections::HashSet::new();
    let outside = BTreeMap::new();
    let root = session.tree.root();
    let mut waiting: Vec<_> = root.nodes().collect();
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
            Kind::ConnectRules => {
                session.digital(node.place(), "`connectrules`");
            }
            _ => {}
        }
    }
    let top = |target, name: &str, place| Top {
        name: name.to_owned(),
        target,
        given: Vec::new(),
        instantiated: false,
        place,
    };
    // First the modules that no other one uses, with all below them. Then
    // those that a condition kept out, and paramsets.
    for unused in [true, false] {
        for module in &session.library.modules {
            let Some(name) = module.name() else { continue };
            let first = !used.contains(name.text());
            if first != unused || session.reached.borrow().contains(&module.place()) {
                continue;
            }
            let target = Instantiated::Module(*module);
            let _ = elaborate(session, &[top(target, name.text(), name.place())], &outside);
        }
    }
    for node in session.tree.root().all(Kind::Paramset) {
        if let Some(name) = node.name() {
            let target = Instantiated::Paramset(vec![node]);
            let _ = elaborate(session, &[top(target, name.text(), name.place())], &outside);
        }
    }
}

/// Runs a step on a thread with enough stack for programs that are nested as
/// deep as the parser permits.
pub(crate) fn with_stack<T: Send>(step: impl Fn() -> T + Sync) -> T {
    std::thread::scope(|scope| {
        let builder = std::thread::Builder::new().name("verilog".to_owned()).stack_size(STACK);
        match builder.spawn_scoped(scope, &step) {
            Ok(thread) => match thread.join() {
                Ok(result) => result,
                Err(panic) => std::panic::resume_unwind(panic),
            },
            // A system without threads has only this stack.
            Err(_) => step(),
        }
    })
}
