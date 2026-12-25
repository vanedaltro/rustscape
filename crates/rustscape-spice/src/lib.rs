//! Reading SPICE netlists.
//!
//! A [`Netlist`] is read from a file or a text. [`Netlist::circuit`] turns it
//! into a component of the equation model, in which each subcircuit is a
//! component whose pins are nodes. Running it is the job of others:
//! `rustscape::session::Netlist` does that.
//!
//! The syntax is that of ngspice. Where other programs give the same text
//! another meaning, a [`Dialect`] chooses. `docs/spice.md` lists what is read. What
//! is not supported is never dropped silently: if it could change the circuit,
//! it is an error, otherwise a warning, with its name and line.
//!
//! ```
//! use rustscape_ir::Library;
//! use rustscape_spice::{Analysis, Netlist, Options, electrical};
//!
//! let text = "A divider
//! v1 in 0 10
//! x1 in out divider ratio=0.25
//! .subckt divider a b ratio=0.5
//! r1 a b {1k*(1 - ratio)}
//! r2 b 0 {1k*ratio}
//! .ends
//! .op
//! .end";
//! let netlist = Netlist::parse("divider.cir", text, &Options::default())?;
//! assert_eq!(netlist.analyses(), [Analysis::OperatingPoint]);
//!
//! let mut library = Library::new();
//! let domain = electrical(&mut library);
//! let circuit = netlist.circuit(&mut library, domain, &Analysis::OperatingPoint)?;
//! assert_eq!(circuit.nodes["out"], "out.v");
//! let model = library.flatten(circuit.component)?;
//! assert!(model.parameters.iter().any(|own| own.name == "x1.ratio"));
//! # Ok::<(), Vec<rustscape_ir::Diagnostic>>(())
//! ```
//!
//! Netlists can come from anywhere. Files are read only from the directory of
//! the netlist and from directories that the user names, and their size, number
//! and nesting have limits.

mod analysis;
mod deck;
mod devices;
mod elements;
mod evaluate;
mod expression;
mod number;
mod parts;
mod scope;
mod semiconductors;
mod text;
mod token;
mod translate;
mod waveform;

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use rustscape_ir::{ComponentId, Diagnostic, DomainBuilder, DomainId, Library, Origin, Severity};
use rustscape_ir::{Domain, Shape};

pub use analysis::{Analysis, Settings, Spread, Sweep};
pub use parts::{primitive, primitives};

use deck::{Assignment, Deck, Parsed};
use elements::Mode;
use evaluate::Effort;
use expression::Tree;
use scope::Env;
use text::{Reader, Texts};
pub use translate::Hold;
use translate::{Outside, Translator, Wanted};

/// The program whose rules count where programs differ.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
#[non_exhaustive]
pub enum Dialect {
    /// ngspice.
    #[default]
    Ngspice,
    /// `LTspice`: `^` is an exclusive or, `4k7` is a number, `.tran` may have only
    /// an end, `temp` is the temperature, `$` and `//` begin no comments, and
    /// `.lib` with one name reads a file.
    Ltspice,
    /// `PSpice`: as `LTspice` in the last three points.
    Pspice,
}

impl Dialect {
    /// The dialect with a name such as `ngspice`, in any case.
    #[must_use]
    pub fn from_name(name: &str) -> Option<Self> {
        match name.to_ascii_lowercase().as_str() {
            "ngspice" => Some(Self::Ngspice),
            "ltspice" => Some(Self::Ltspice),
            "pspice" => Some(Self::Pspice),
            _ => None,
        }
    }
}

/// How a netlist is read.
#[derive(Debug, Clone, Default)]
pub struct Options {
    /// The program that the netlist was written for.
    pub dialect: Dialect,
    /// Directories from which files may be included, besides that of the
    /// netlist.
    pub libraries: Vec<PathBuf>,
    /// Other values for parameters of the circuit, as expressions. `temp` is
    /// the temperature in degrees Celsius.
    pub parameters: Vec<(String, String)>,
}

/// A circuit as a component of the equation model.
#[derive(Debug, Clone)]
#[non_exhaustive]
pub struct Circuit {
    /// The component. It has no free pins.
    pub component: ComponentId,
    /// The variable with the voltage of each node, such as `x1.out` for a node
    /// inside a subcircuit. Several nodes can have the same.
    pub nodes: BTreeMap<String, String>,
    /// The component of each element. Its current is the variable `i`.
    pub elements: BTreeMap<String, String>,
    /// The inputs of the sources that have a signal for `.ac`, its size, and its
    /// phase in degrees.
    pub signals: Vec<(String, f64, f64)>,
    /// The values of variables at the begin of a run that skips the operating
    /// point: voltages of capacitors and junctions, and currents of inductors. The
    /// last part tells whether the value must be met; that of a junction without
    /// a value of its own is only where to begin.
    pub starts: Vec<(String, f64, bool)>,
    /// First guesses for the search of an operating point, from `.nodeset`.
    pub guesses: Vec<(String, f64)>,
    /// The components of the switches with two thresholds. In each, `closed` is
    /// the parameter for the state at the start (0 or 1), and the variable
    /// `state` is the present one.
    pub switches: Vec<String>,
    /// The parameters that the quantities of a `.dc` analysis have become.
    pub swept: Vec<String>,
    /// What is probably wrong.
    pub warnings: Vec<Diagnostic>,
}

/// What a subcircuit needs from whoever uses it.
#[derive(Debug, Clone, PartialEq)]
#[non_exhaustive]
pub struct Interface {
    /// Its name in the netlist, in small letters.
    pub name: String,
    /// The same with only letters, digits and `_`, beginning with a letter. This
    /// and the names below are valid and distinct names in Scape.
    pub ident: String,
    /// Its pins, then the global nodes of the netlist. In all names, `_` stands
    /// for what is no letter or digit, and `n` comes before a digit.
    pub pins: Vec<String>,
    /// Its parameters and `temper`, the temperature in degrees Celsius, with their
    /// defaults if these have a value.
    pub parameters: Vec<(String, Option<f64>)>,
    /// Where it is defined.
    pub origin: Origin,
}

/// A subcircuit as a component of the equation model.
#[derive(Debug, Clone)]
#[non_exhaustive]
pub struct Subcircuit {
    /// The component. The first nodes are those of [`Interface::pins`].
    pub component: ComponentId,
    /// What is probably wrong.
    pub warnings: Vec<Diagnostic>,
}

/// A netlist that was read.
#[derive(Debug, Clone)]
pub struct Netlist {
    deck: Deck,
    texts: Texts,
    warnings: Vec<Diagnostic>,
    analyses: Vec<Analysis>,
    settings: Settings,
}

/// How many errors and how many warnings are shown.
const MESSAGES: usize = 100;

/// The parameters that hold the temperature of the circuit and that of models.
const TEMPERATURES: [&str; 2] = ["temper", "tnom"];

/// Adds an electrical domain to a library, for circuits that have nothing else.
///
/// # Panics
///
/// Never, because the definition is fixed.
pub fn electrical(library: &mut Library) -> DomainId {
    let domain = network(library).expect("the definition of the domain is valid");
    library.add_domain(domain)
}

fn network(library: &Library) -> Parsed<Domain> {
    let mut domain = DomainBuilder::new(library, "electrical");
    domain.across("v", "V", Shape::SCALAR)?;
    domain.through("i", "A", Shape::SCALAR)?;
    domain.require_reference("connect a node to node 0, directly or through elements");
    domain.finish()
}

fn failed(messages: &[Diagnostic]) -> bool {
    messages.iter().any(|own| own.severity == Severity::Error)
}

impl Netlist {
    /// Reads a file with everything it includes.
    ///
    /// # Errors
    ///
    /// Fails with all mistakes that were found.
    pub fn open(path: impl AsRef<Path>, options: &Options) -> Result<Self, Vec<Diagnostic>> {
        Self::read(options, |reader| reader.open(path.as_ref()))
    }

    /// Reads a text. `name` stands for its file in messages. It can include only
    /// files of the libraries.
    ///
    /// # Errors
    ///
    /// Fails with all mistakes that were found.
    pub fn parse(name: &str, text: &str, options: &Options) -> Result<Self, Vec<Diagnostic>> {
        Self::read(options, |reader| reader.given(name, text))
    }

    fn read(
        options: &Options,
        load: impl FnOnce(&mut Reader) -> Parsed<()>,
    ) -> Result<Self, Vec<Diagnostic>> {
        let mut reader = Reader::new(options.dialect, &options.libraries);
        load(&mut reader).map_err(|error| vec![error])?;
        let Reader { name, title, statements, texts, errors, .. } = reader;
        let (deck, found) = deck::read(statements, (&name, title), options.dialect);
        let (analyses, settings) = (Vec::new(), Settings::default());
        let mut netlist = Self { deck, texts, warnings: Vec::new(), analyses, settings };
        let mut messages: Vec<Diagnostic> = errors.into_iter().chain(found).collect();
        if let Err(error) = netlist.set(&options.parameters) {
            messages.push(error);
        }
        if !failed(&messages) {
            netlist.commands(&mut messages);
        }
        netlist.temperatures(&options.parameters);
        let messages = netlist.report(messages);
        if failed(&messages) {
            return Err(messages);
        }
        netlist.warnings = messages;
        Ok(netlist)
    }

    /// Changes parameters of the circuit.
    fn set(&mut self, given: &[(String, String)]) -> Parsed<()> {
        let circuit = &mut self.deck.scopes[0];
        let place = circuit.origin.clone();
        // Parameters of the netlist come later, so they win.
        let nominal = TEMPERATURES.map(|name| Assignment {
            name: name.to_owned(),
            value: Tree::number(27.0, &place),
            origin: place.clone(),
        });
        let least = Assignment {
            name: semiconductors::LEAST.to_owned(),
            value: Tree::number(1e-12, &place),
            origin: place.clone(),
        };
        circuit.parameters.splice(0..0, nominal.into_iter().chain([least]));
        for (name, text) in given {
            let mut own = name.to_ascii_lowercase();
            if own == "temp" && !circuit.parameters.iter().any(|other| other.name == own) {
                TEMPERATURES[0].clone_into(&mut own);
            }
            let value = deck::given(name, text, self.deck.dialect)?;
            if !circuit.parameters.iter().any(|other| other.name == own) {
                let text = format!("the netlist has no parameter `{name}`");
                return Err(Diagnostic::error("unknown-name", text)
                    .help("only parameters of `.param` outside of subcircuits can be set"));
            }
            let origin = value.origin().clone();
            circuit.parameters.push(Assignment { name: own, value, origin });
        }
        Ok(())
    }

    /// Reads the analyses and settings.
    fn commands(&mut self, messages: &mut Vec<Diagnostic>) {
        let effort = Effort::default();
        let env = Env::new(&self.deck, 0, None, BTreeMap::new(), &effort);
        for command in &self.deck.commands {
            match analysis::read(command, &env, &mut self.settings, messages) {
                Ok(analysis) => self.analyses.extend(analysis),
                Err(error) => messages.push(error),
            }
        }
    }

    /// Gives the parameters for temperatures the values of the settings.
    fn temperatures(&mut self, given: &[(String, String)]) {
        let settings = [
            (TEMPERATURES[0], self.settings.temperature),
            (TEMPERATURES[1], self.settings.nominal_temperature),
            (semiconductors::LEAST, self.settings.least_conductance),
        ];
        for (name, value) in settings {
            // The first of this name is the one that was added here.
            let first = self.deck.scopes[0].parameters.iter_mut().find(|own| own.name == name);
            if let (Some(own), Some(value)) = (first, value) {
                own.value = Tree::number(value, &own.origin);
            }
        }
        if given.iter().any(|(name, _)| name.eq_ignore_ascii_case("temp")) {
            self.settings.temperature = None;
        }
    }

    /// The first line, or the text of `.title`.
    #[must_use]
    pub fn title(&self) -> &str {
        &self.deck.title
    }

    /// What was ignored or is probably wrong.
    #[must_use]
    pub fn warnings(&self) -> &[Diagnostic] {
        &self.warnings
    }

    /// What the netlist asks to compute, in its order.
    #[must_use]
    pub fn analyses(&self) -> &[Analysis] {
        &self.analyses
    }

    /// Settings for the whole circuit.
    #[must_use]
    pub fn settings(&self) -> &Settings {
        &self.settings
    }

    /// The names of the subcircuits that are defined outside of others.
    #[must_use]
    pub fn subcircuits(&self) -> Vec<&str> {
        self.deck.scopes[0].inner.keys().map(String::as_str).collect()
    }

    /// Whether `.ic` holds voltages at the begin of a run.
    #[must_use]
    pub fn has_conditions(&self) -> bool {
        self.deck.conditions.iter().any(|own| own.held)
    }

    /// Whether `.nodeset` gives voltages that are close to the operating point.
    #[must_use]
    pub fn has_guesses(&self) -> bool {
        self.deck.conditions.iter().any(|own| !own.held)
    }

    /// Adds the line of the netlist to a message about it.
    #[must_use]
    pub fn explain(&self, message: Diagnostic) -> Diagnostic {
        self.texts.explain(message)
    }

    /// Messages with their lines. Of very many, only some are kept.
    fn report(&self, list: Vec<Diagnostic>) -> Vec<Diagnostic> {
        let mut counts = [0; 2];
        let mut kept = Vec::new();
        for own in list {
            let count = &mut counts[usize::from(own.severity != Severity::Error)];
            *count += 1;
            if *count <= MESSAGES {
                kept.push(self.explain(own));
            }
        }
        for (count, what) in counts.into_iter().zip(["errors", "warnings"]) {
            if count > MESSAGES {
                let text = format!("only {MESSAGES} of {count} {what} are shown");
                kept.push(Diagnostic::note("more-messages", text));
            }
        }
        kept
    }

    /// Makes the circuit as a component, for one analysis.
    ///
    /// The analysis decides which value of a source counts: `.tran` uses its
    /// waveform, others its constant value if it has one. Its quantities become
    /// parameters for `.dc`.
    ///
    /// # Errors
    ///
    /// Fails with all mistakes that were found.
    pub fn circuit(
        &self,
        library: &mut Library,
        electrical: DomainId,
        analysis: &Analysis,
    ) -> Result<Circuit, Vec<Diagnostic>> {
        self.build(library, electrical, analysis, Hold::default())
    }

    /// Makes the circuit with sources that hold voltages. With those of `.ic`,
    /// its operating point is where a run of the other circuit begins. With
    /// those of `.nodeset`, the search of the operating point begins there.
    ///
    /// # Errors
    ///
    /// Fails with all mistakes that were found.
    pub fn held_circuit(
        &self,
        library: &mut Library,
        electrical: DomainId,
        analysis: &Analysis,
        hold: Hold,
    ) -> Result<Circuit, Vec<Diagnostic>> {
        self.build(library, electrical, analysis, hold)
    }

    fn build(
        &self,
        library: &mut Library,
        electrical: DomainId,
        analysis: &Analysis,
        hold: Hold,
    ) -> Result<Circuit, Vec<Diagnostic>> {
        let explained = |list: Vec<Diagnostic>| self.report(list);
        let mode = match analysis {
            Analysis::Transient { step, stop, given, .. } => {
                Mode::Run { step: *step, stop: *stop, given: *given }
            }
            Analysis::Frequency { .. } => Mode::Signals,
            _ => Mode::Rest,
        };
        let mut deck = self.deck.clone();
        let mut swept = BTreeMap::new();
        let mut names = Vec::new();
        if let Analysis::Sweep(sweeps) = analysis {
            for sweep in sweeps {
                let name = quantity(&mut deck, sweep, &mut swept);
                let name = name.map_err(|error| explained(vec![error]))?;
                names.push(name);
            }
        }
        if deck.scopes[0].elements.is_empty() {
            let error = Diagnostic::error("empty-netlist", "the netlist has no elements");
            return Err(explained(vec![error.at(&deck.scopes[0].origin, "begins here")]));
        }
        let effort = Effort::default();
        let wanted = Wanted { mode, hold, alone: false, swept };
        let mut translator = Translator::new(&deck, library, electrical, wanted, &effort);
        let result = translator.circuit();
        let mut messages = translator.messages;
        let Some((component, found)) = result else { return Err(explained(messages)) };
        let env = Env::new(&deck, 0, None, BTreeMap::new(), &effort);
        let mut guesses = Vec::new();
        for own in &deck.conditions {
            if own.node == "0" {
                continue;
            }
            match (found.nodes.get(&own.node), env.number(&own.value)) {
                (Some(variable), Ok(value)) if !own.held => guesses.push((variable.clone(), value)),
                (Some(_), Ok(_)) => {}
                (_, Err(error)) => messages.push(error),
                (None, Ok(_)) => {
                    let text = format!("there is no node `{}`", own.node);
                    let error = Diagnostic::error("unknown-name", text);
                    messages.push(error.at(own.value.origin(), "is for this node"));
                }
            }
        }
        if failed(&messages) {
            return Err(explained(messages));
        }
        let swept = names.iter().filter_map(|name| found.parameters.get(name).cloned()).collect();
        Ok(Circuit {
            component,
            nodes: found.nodes,
            elements: found.elements,
            signals: found.signals,
            starts: found.starts,
            guesses,
            switches: found.switches,
            swept,
            warnings: explained(messages),
        })
    }

    /// What the subcircuits that are defined outside of others need from whoever
    /// uses them, in alphabetical order.
    #[must_use]
    pub fn interfaces(&self) -> Vec<Interface> {
        let effort = Effort::default();
        let outer = Env::new(&self.deck, 0, None, BTreeMap::new(), &effort);
        let mut idents = translate::names();
        let interface = |(name, scope): (&String, &usize)| {
            let env = Env::new(&self.deck, *scope, Some(&outer), BTreeMap::new(), &effort);
            let at = &self.deck.scopes[*scope].origin;
            let Outside { parameters, pins, .. } = Outside::new(&self.deck, *scope);
            // A default with a mistake is reported when the subcircuit is made.
            let value = |name: &str| env.lookup(name, at).ok();
            Interface {
                name: name.clone(),
                ident: idents.make(name),
                pins: pins.into_iter().map(|(_, ident)| ident).collect(),
                parameters: parameters
                    .into_iter()
                    .map(|(name, ident)| (ident, value(&name)))
                    .collect(),
                origin: at.clone(),
            }
        };
        let scopes = &self.deck.scopes;
        scopes[0].inner.iter().map(interface).collect()
    }

    /// The temperature in degrees Celsius that parts have by default.
    fn interface_temperature(&self) -> Option<f64> {
        let effort = Effort::default();
        let env = Env::new(&self.deck, 0, None, BTreeMap::new(), &effort);
        env.lookup(TEMPERATURES[0], &self.deck.scopes[0].origin).ok()
    }

    /// Makes one subcircuit as a component, to use it among others. Its first
    /// nodes and its parameters have the names of its [`Interface`].
    ///
    /// `values` are for these parameters. Only those that decide which equations
    /// there are must be known now: in the result, these parameters are marked as
    /// structural.
    ///
    /// Initial values in the netlist do not count, because they are only for runs
    /// that ask for them.
    ///
    /// # Errors
    ///
    /// Fails if there is no such subcircuit, or with all mistakes in it.
    pub fn subcircuit(
        &self,
        library: &mut Library,
        electrical: DomainId,
        name: &str,
        values: &BTreeMap<String, f64>,
    ) -> Result<Subcircuit, Vec<Diagnostic>> {
        let Some(scope) = self.deck.scopes[0].inner.get(&name.to_ascii_lowercase()) else {
            let text = format!("there is no subcircuit `{name}`");
            return Err(vec![Diagnostic::error("unknown-name", text)]);
        };
        let effort = Effort::default();
        let (mode, hold) = (Mode::Part, Hold::default());
        let wanted = Wanted { mode, hold, alone: true, swept: BTreeMap::new() };
        let mut translator = Translator::new(&self.deck, library, electrical, wanted, &effort);
        let built = translator.alone(*scope, values);
        let messages = self.report(translator.messages);
        match built {
            Some(component) => Ok(Subcircuit { component, warnings: messages }),
            None => Err(messages),
        }
    }
}

/// Makes a quantity of a sweep a parameter, and returns its name.
fn quantity(
    deck: &mut Deck,
    sweep: &Sweep,
    swept: &mut BTreeMap<String, String>,
) -> Parsed<String> {
    let circuit = &mut deck.scopes[0];
    let name = &sweep.quantity;
    let element = circuit.elements.iter().find(|own| own.name == *name);
    let origin: Origin = circuit.origin.clone();
    if let Some(element) = element.filter(|own| "vir".contains(own.letter())) {
        // No name in a netlist has a blank.
        let parameter = format!("sweep {name}");
        let origin = element.origin();
        let value = Tree::number(sweep.start, &origin);
        circuit.parameters.push(Assignment { name: parameter.clone(), value, origin });
        swept.insert(name.clone(), parameter.clone());
        return Ok(parameter);
    }
    let known = |name: &str| circuit.parameters.iter().any(|own| own.name == name);
    if name == "temp" && !known(name) {
        return Ok(TEMPERATURES[0].to_owned());
    }
    if known(name) {
        return Ok(name.clone());
    }
    let text = format!("the circuit has no source, resistor or parameter `{name}`");
    Err(Diagnostic::error("unknown-name", text)
        .at(&origin, "in this netlist")
        .help("sources inside subcircuits cannot be changed by `.dc`; give them a parameter"))
}
