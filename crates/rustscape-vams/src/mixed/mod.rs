//! Programs with a digital and an analog part.
//!
//! [`Program::mixed`] takes a program apart: into a digital design for
//! `rustscape-digital` and an analog model for `rustscape-solve`, with a list
//! of what goes from each to the other. Whoever runs both has to bring these
//! values across at the right moments; the facade `rustscape` does so.
//!
//! The digital side is built first, since it knows all names and decides
//! which nets are analog. It inserts the converters of the `connectrules`.
//! The analog side then takes the modules with an analog part.

use std::cell::RefCell;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::fmt;
use std::sync::Arc;

use rustscape_ir::{Diagnostic, Model, Origin};

use crate::build::Conditions;
use crate::model::session::Session;
use crate::model::{Design, DisciplineId, Elaborated, Program, Value, given_values, with_stack};
use crate::report::{Outcome, Reported, closest};
use crate::syntax::{Kind, Leaf, Node, Place};

/// How a program with both parts is built.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct MixedOptions {
    /// What the analog model is built for.
    pub conditions: Conditions,
    /// The name of the `connectrules` to use. A program with only one of them
    /// needs none.
    pub rules: Option<String>,
    /// Resolves disciplines in the detailed way instead of the basic one:
    /// analog disciplines reach all nets that are connected with an analog
    /// one, so converters stand as deep in the hierarchy as possible.
    pub detailed: bool,
}

/// The two parts of a program, and what connects them.
#[derive(Debug, Clone)]
pub struct MixedDesign {
    /// The digital part.
    pub program: rustscape_digital::Program,
    /// The analog part.
    pub model: Model,
    /// The inputs of the model that get their values from the digital part.
    pub inputs: Vec<DigitalInput>,
    /// The digital variables that get their values from the analog part.
    pub outputs: Vec<AnalogOutput>,
    /// The converters that were inserted.
    pub converters: Vec<InsertedConverter>,
    /// What was found besides.
    pub warnings: Vec<Diagnostic>,
}

/// An input of the analog model that follows the digital part.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DigitalInput {
    /// The name of the input.
    pub input: String,
    /// The position in [`rustscape_digital::Program::items`].
    pub item: u32,
    /// The element of an array, counted from the first index.
    pub element: u32,
    /// The lowest bit, and how many there are.
    pub offset: u32,
    /// The number of bits.
    pub width: u32,
    /// Whether the highest bit is a sign.
    pub signed: bool,
    /// What of the value the input gets.
    pub plane: Plane,
}

/// What an analog block sees of a digital value.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Plane {
    /// The value, which must have no unknown bits: the model stops if
    /// [`Plane::Unknown`] or [`Plane::Off`] are not zero.
    Known,
    /// The value with zeros for unknown bits.
    Value,
    /// Ones where bits are `x`.
    Unknown,
    /// Ones where bits are `z`.
    Off,
}

/// A digital variable that follows the analog part.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AnalogOutput {
    /// The variable of the analog model. For an event it counts how often
    /// this has happened.
    pub variable: String,
    /// The position in [`rustscape_digital::Program::items`]. A value goes
    /// there as a real number; for each event, the only bit there changes.
    pub item: u32,
    /// Whether it is an event.
    pub event: bool,
}

/// The direction of a converter.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Flow {
    /// From an analog net to a digital one.
    ToDigital,
    /// From a digital net to an analog one.
    ToAnalog,
    /// Both.
    Both,
}

/// A converter that was inserted between an analog and a digital net.
#[derive(Debug, Clone, PartialEq)]
pub struct InsertedConverter {
    /// Its path. Its nets and variables have names below it.
    pub path: String,
    /// The `connectmodule`.
    pub module: String,
    /// The rule that chose it, as it is written, and its place.
    pub rule: String,
    /// Where the rule stands.
    pub origin: Origin,
    /// Its direction.
    pub flow: Flow,
    /// The disciplines at its analog and at its digital side.
    pub disciplines: (String, String),
    /// The net in the upper module.
    pub above: String,
    /// The nets at the ports below, of which several can share it.
    pub below: Vec<String>,
    /// The values of its parameters.
    pub parameters: Vec<(String, String)>,
}

impl fmt::Display for InsertedConverter {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let (analog, digital) = (&self.disciplines.0, &self.disciplines.1);
        let (from, sign, to) = match self.flow {
            Flow::ToDigital => (analog, "->", digital),
            Flow::ToAnalog => (digital, "->", analog),
            Flow::Both => (analog, "<->", digital),
        };
        write!(f, "{} ({from} {sign} {to}) between `{}` and ", self.module, self.above)?;
        for (index, net) in self.below.iter().enumerate() {
            write!(f, "{}`{net}`", if index > 0 { ", " } else { "" })?;
        }
        writeln!(f)?;
        writeln!(f, "    instance: {}", self.path)?;
        write!(f, "    rule: {}", self.rule)?;
        if let Origin::Source { file, line, .. } = &self.origin {
            write!(f, " ({file}:{line})")?;
        }
        if !self.parameters.is_empty() {
            write!(f, "\n    parameters:")?;
            for (index, (name, value)) in self.parameters.iter().enumerate() {
                write!(f, "{} {name} = {value}", if index > 0 { "," } else { "" })?;
            }
        }
        Ok(())
    }
}

/// The choices for one build.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Choice<'t> {
    pub rules: Option<Node<'t>>,
    pub detailed: bool,
}

/// One bit of an analog net: its module, its name there and its position from
/// the first index on.
#[derive(Debug, Clone)]
pub(crate) struct End {
    pub module: String,
    pub net: String,
    pub element: usize,
}

/// A converter while the design is built.
#[derive(Debug, Clone)]
pub(crate) struct Converter<'t> {
    pub path: String,
    pub module: Node<'t>,
    pub rule: Node<'t>,
    pub above: String,
    pub below: Vec<String>,
    pub flow: Flow,
    pub analog: Arc<str>,
    pub digital: Arc<str>,
}

/// An analog value or event that digital code uses.
#[derive(Debug, Clone)]
pub(crate) struct Seen<'t> {
    /// The path of the module, and the generated blocks around the place.
    pub module: String,
    pub prefix: String,
    pub node: Node<'t>,
    pub event: bool,
    pub signal: u32,
    pub item: u32,
}

/// A digital event for which an analog block waits.
#[derive(Debug, Clone)]
pub(crate) struct Count<'t> {
    pub module: String,
    pub prefix: String,
    pub node: Node<'t>,
    /// The variables of the loops around it.
    pub genvars: Vec<(&'t str, i64, Place)>,
}

/// What a name of the digital side is for the analog one.
#[derive(Debug, Clone)]
pub(crate) enum Known {
    /// A digital value: its item.
    Digital(u32),
    /// An array of nets, of which each has an item.
    Array,
    /// An analog net.
    Continuous(Option<DisciplineId>),
    Parameter(Value),
    /// A digital task or function.
    Routine,
    /// Something that only the analog side has.
    Analog,
}

/// What the analog side learns from the digital one.
#[derive(Debug, Default)]
pub(crate) struct Info<'t> {
    /// By the complete path.
    pub names: HashMap<String, Known>,
    pub items: Vec<rustscape_digital::Item>,
    /// The paths of all scopes of the items.
    pub scopes: Vec<String>,
    /// The paths of modules and generated blocks.
    pub blocks: HashSet<String>,
    /// The instances with something analog in them or below them.
    pub analog: HashSet<String>,
    pub converters: Vec<Converter<'t>>,
    /// Ports that the digital side has connected: the instance and the
    /// position of the port.
    pub converted: HashSet<(String, usize)>,
    pub joins: Vec<(End, End)>,
    pub seen: Vec<Seen<'t>>,
    pub counts: RefCell<Vec<Count<'t>>>,
}

/// The name of the analog variable for something that digital code uses.
pub(crate) fn hidden_name(event: bool, index: usize) -> String {
    format!("#{}{index}", if event { "event" } else { "value" })
}

/// The `connectrules` for a design.
fn choice<'t>(session: &Session<'t>, options: &MixedOptions) -> Outcome<Choice<'t>> {
    let all: Vec<Node<'t>> = session.tree.root().all(Kind::ConnectRules).collect();
    let name = |node: &Node<'t>| node.name().map_or("", Leaf::text);
    let rules = match (&options.rules, &all[..]) {
        (Some(wanted), _) => {
            let found = all.iter().find(|node| name(node) == wanted).copied();
            Some(found.ok_or_else(|| {
                let message = format!("there are no `connectrules {wanted}`");
                let error = Diagnostic::error("unknown-name", message);
                session.push(match closest(wanted, all.iter().map(name)) {
                    Some(near) => error.help(format!("did you mean `{near}`?")),
                    None => error,
                })
            })?)
        }
        (None, []) => None,
        (None, [one]) => Some(*one),
        (None, [first, second, ..]) => {
            let message = "the program has several `connectrules`";
            let error = Diagnostic::error("ambiguous-rule", message)
                .help("choose one by its name, such as with `--connect-rules`");
            let error = session.at(error, first.place(), "the first ones");
            let error = session.at(error, second.place(), "the second ones");
            return Err(session.push(error));
        }
    };
    Ok(Choice { rules, detailed: options.detailed })
}

/// Both parts, before the analog one becomes a model.
struct Parts {
    program: rustscape_digital::Program,
    design: Design,
    /// The items with the counts of events, in their order.
    counts: Vec<u32>,
    outputs: Vec<AnalogOutput>,
    converters: Vec<InsertedConverter>,
}

fn parts<'t>(
    session: &Session<'t>,
    tops: &[&str],
    overrides: &[(&str, &str)],
    options: &MixedOptions,
) -> Outcome<Parts> {
    session.both.set(true);
    let tops = crate::digital::tops_of(session, tops)?;
    let choice = choice(session, options)?;
    let first = tops[0].name().map_or("", Leaf::text);
    let mut outside = BTreeMap::new();
    let mut digital = Vec::new();
    for (name, text) in overrides {
        // The analog part has arrays and texts, the digital one other bases.
        if let Ok(values) = crate::build::read_overrides(&[(name, text)]) {
            for given in given_values(&values, tops[0].place()) {
                outside.insert(format!("{first}.{}", given.name), given);
            }
        }
        let number = text.trim_start_matches(['+', '-', ' ']);
        if number.starts_with(|c: char| c.is_ascii_digit() || matches!(c, '.' | '\'')) {
            digital.push((*name, *text));
        } else if !outside.contains_key(&format!("{first}.{name}")) {
            let message = format!("`{text}` is no value for the parameter `{name}`");
            return Err(session.push(Diagnostic::error("invalid-value", message)));
        }
    }
    let mut design = None;
    let analog = |info: Info<'t>| {
        let built = Elaborated::mixed(session, &tops, &outside, info)?;
        let counts = built.counts;
        design = Some((built.design, built.outputs, built.converters));
        Ok(counts)
    };
    let (program, counts) = crate::digital::with_analog(session, &tops, &digital, choice, analog)?;
    let (design, outputs, converters) = design.ok_or(Reported)?;
    Ok(Parts { program, design, counts, outputs, converters })
}

impl Program {
    /// Whether the program can have a digital and an analog part: one of its
    /// texts has a name that ends in `.vams`. [`Program::mixed`] builds it.
    #[must_use]
    pub fn is_mixed(&self) -> bool {
        let (_, input) = self.sources_of();
        let ends = |name: &std::path::Path| {
            name.extension().is_some_and(|ending| ending.eq_ignore_ascii_case("vams"))
        };
        input.texts.iter().any(|(name, _)| ends(std::path::Path::new(name)))
            || input.files.iter().any(|file| ends(file))
    }

    /// Builds a design with both parts of the language. `tops` names the
    /// uppermost modules, or none for all that no other one uses. `overrides`
    /// gives parameters new values by their path from the first of them.
    ///
    /// # Errors
    ///
    /// All mistakes that were found.
    pub fn mixed(
        &self,
        tops: &[&str],
        overrides: &[(&str, &str)],
        options: &MixedOptions,
    ) -> Result<MixedDesign, Vec<Diagnostic>> {
        if self.has_syntax_errors() {
            return Err(self.syntax_messages());
        }
        let (parts, messages) = with_stack(|| {
            let session = self.session();
            let parts = parts(&session, tops, overrides, options);
            let failed = session.has_errors();
            let mut messages = self.syntax_messages();
            messages.extend(session.into_reports().into_list());
            (parts.ok().filter(|_| !failed), messages)
        });
        let Some(mut parts) = parts else { return Err(messages) };
        parts.design.warnings = messages;
        let (model, inputs) = self.mixed_model(&parts.design, options.conditions, &parts.counts)?;
        let warnings = model.warnings.clone();
        let Parts { program, outputs, converters, .. } = parts;
        Ok(MixedDesign { program, model, inputs, outputs, converters, warnings })
    }
}

/// Finds mistakes in all modules of a program with both parts.
pub(crate) fn check(session: &Session<'_>) {
    if session.library.modules.iter().all(|module| module.has("connectmodule")) {
        // A file with converters for other programs.
        return;
    }
    let all = session.tree.root().all(Kind::ConnectRules);
    let name = all.last().and_then(Node::name).map(|name| name.text().to_owned());
    // Without a choice, any of them finds the same mistakes elsewhere.
    let options = MixedOptions { rules: name, ..MixedOptions::default() };
    let _ = parts(session, &[], &[], &options);
}
