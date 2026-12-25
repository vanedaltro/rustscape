//! What all steps of the check share.

use std::cell::{Cell, OnceCell, RefCell};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::rc::Rc;

use rustscape_ir::Diagnostic;

use super::circuit::{Parts, Uses};
use super::module::ParameterId;
use super::nature::Natures;
use super::structure::StaticModule;
use crate::preprocess::Settings;
use crate::report::{Outcome, Reported, Reports, locate};
use crate::syntax::{Kind, Node, Place, SyntaxTree};

/// How a program gets a digital part.
pub(crate) const MIXED_SIGNAL: &str = "a program can have a digital part if the name of its file \
    ends in `.vams`";

/// Steps for calculating all constants and unrolling all loops of a program.
const BUDGET: u32 = 50_000_000;

/// Elements that all arrays, buses and lists of one design can have together.
pub(crate) const MAX_ELEMENTS: usize = 1 << 23;

pub(crate) struct Session<'t> {
    pub tree: &'t SyntaxTree,
    /// Settings of directives from a token on.
    settings: &'t [(usize, Settings)],
    /// What `$simparam` gives, by name.
    pub simulator: &'t BTreeMap<String, f64>,
    pub library: Library<'t>,
    /// What the program uses of circuit simulators.
    pub parts: &'t Parts,
    /// The module for each place that names a primitive of these.
    pub uses: OnceCell<Uses>,
    natures: OnceCell<Natures>,
    reports: RefCell<Reports>,
    /// Modules outside the design whose parameters are used, by their place.
    pub statics: RefCell<HashMap<Place, Static<'t>>>,
    /// Which of these parameters were used, and where.
    pub static_uses: RefCell<HashSet<StaticUse>>,
    /// What may still be done, against programs that would run for ever.
    pub budget: Cell<u32>,
    /// Elements that the present design may still have.
    pub elements: Cell<usize>,
    /// Whether a loop or the budget had no end, so that going on would only
    /// take more time.
    pub aborted: Cell<bool>,
    /// The modules that had an instance in some design.
    pub reached: RefCell<HashSet<Place>>,
    /// Whether the program has both parts.
    pub both: Cell<bool>,
    /// In a program with both parts: what the digital side has found.
    pub mixed: RefCell<Option<Rc<crate::mixed::Info<'t>>>>,
}

/// The parameters of a module, or nothing while they are calculated and after
/// an error.
pub(crate) type Static<'t> = Option<Rc<StaticModule<'t>>>;

/// A module, one of its parameters, and where its value was used.
pub(crate) type StaticUse = (Place, ParameterId, Place);

/// The named parts of the program.
#[derive(Default)]
pub(crate) struct Library<'t> {
    /// All modules in the order of the program.
    pub modules: Vec<Node<'t>>,
    pub by_name: HashMap<&'t str, Node<'t>>,
    /// Paramsets with the same name are alternatives.
    pub paramsets: HashMap<&'t str, Vec<Node<'t>>>,
    pub primitives: HashMap<&'t str, Node<'t>>,
    /// The modules for parts of circuit simulators.
    pub parts: HashMap<&'t str, Node<'t>>,
}

impl<'t> Session<'t> {
    /// Finds the parts of the program, and calculates natures and disciplines.
    pub fn new(
        tree: &'t SyntaxTree,
        settings: &'t [(usize, Settings)],
        simulator: &'t BTreeMap<String, f64>,
        parts: &'t Parts,
    ) -> Self {
        let mut session = Self {
            tree,
            settings,
            simulator,
            library: Library::default(),
            parts,
            uses: OnceCell::new(),
            natures: OnceCell::new(),
            reports: RefCell::default(),
            statics: RefCell::default(),
            static_uses: RefCell::default(),
            budget: Cell::new(BUDGET),
            elements: Cell::new(MAX_ELEMENTS),
            aborted: Cell::new(false),
            reached: RefCell::default(),
            both: Cell::new(false),
            mixed: RefCell::default(),
        };
        session.index();
        let natures = Natures::new(&session);
        let _ = session.natures.set(natures);
        session
    }

    fn index(&mut self) {
        let mut used: HashMap<&str, Node<'t>> = HashMap::new();
        for node in self.tree.root().nodes() {
            let Some(name) = node.name() else { continue };
            let text = name.text();
            if self.parts.has(self.tree, node) {
                self.library.parts.insert(text, node);
                continue;
            }
            let first = used.get(text).copied();
            match node.kind() {
                Kind::Paramset => {
                    self.library.paramsets.entry(text).or_default().push(node);
                    if first.is_none_or(|first| first.kind() == Kind::Paramset) {
                        used.insert(text, node);
                        continue;
                    }
                }
                Kind::Module if first.is_none() => {
                    self.library.modules.push(node);
                    self.library.by_name.insert(text, node);
                }
                Kind::Primitive if first.is_none() => {
                    self.library.primitives.insert(text, node);
                }
                Kind::Module | Kind::Primitive => {}
                Kind::Config => {
                    let message = "configurations are not supported";
                    let help = "clause 13 of IEEE Std 1364-2005 describes them; without one, a \
                        module is found by its name";
                    self.error_help(node.place(), "unsupported", message, help);
                    continue;
                }
                _ => continue,
            }
            if let Some(first) = first {
                self.duplicate(name.place(), text, first.name().unwrap_or(name).place());
            } else {
                used.insert(text, node);
            }
        }
    }

    pub fn natures(&self) -> &Natures {
        self.natures.get_or_init(Natures::default)
    }

    /// The settings of directives at a place.
    pub fn settings(&self, place: Place) -> Settings {
        let after = self.settings.partition_point(|(start, _)| *start <= place.first as usize);
        after.checked_sub(1).map_or_else(Settings::default, |index| self.settings[index].1.clone())
    }

    /// Adds a place to a message.
    pub fn at(&self, diagnostic: Diagnostic, place: Place, label: &str) -> Diagnostic {
        match self.tree.tokens.get(place.first as usize) {
            Some(token) => {
                locate(diagnostic, &self.tree.sources, &self.tree.expansions, *token, label)
            }
            None => diagnostic,
        }
    }

    pub fn push(&self, diagnostic: Diagnostic) -> Reported {
        self.reports.borrow_mut().push(diagnostic)
    }

    pub fn error(&self, place: Place, code: &'static str, message: impl Into<String>) -> Reported {
        if self.reports.borrow().is_full() {
            // Finding the place takes time, and nobody sees it.
            return self.push(Diagnostic::error(code, message));
        }
        self.push(self.at(Diagnostic::error(code, message), place, ""))
    }

    pub fn error_help(
        &self,
        place: Place,
        code: &'static str,
        message: impl Into<String>,
        help: impl Into<String>,
    ) -> Reported {
        if self.reports.borrow().is_full() {
            return self.push(Diagnostic::error(code, message));
        }
        self.push(self.at(Diagnostic::error(code, message), place, "").help(help))
    }

    pub fn warning(&self, place: Place, code: &'static str, message: &str, help: &str) {
        let warning = self.at(Diagnostic::warning(code, message), place, "");
        self.push(if help.is_empty() { warning } else { warning.help(help) });
    }

    /// Reports something that only the digital part of the language has.
    pub fn digital(&self, place: Place, what: &str) -> Reported {
        if self.both.get() {
            let part = if self.mixed.borrow().is_some() { "analog" } else { "digital" };
            let message = format!("{what} is not possible in the {part} part");
            let help = "`docs/language/mixed-signal.md` lists what each part can use";
            return self.error_help(place, "unsupported", message, help);
        }
        let message = format!("{what} needs mixed-signal simulation");
        self.error_help(place, "needs-mixed-signal", message, MIXED_SIGNAL)
    }

    pub fn duplicate(&self, place: Place, name: &str, first: Place) -> Reported {
        // Some declarations are looked at before those above them.
        let (place, first) =
            if place.first < first.first { (first, place) } else { (place, first) };
        let error = Diagnostic::error("duplicate-name", format!("`{name}` is declared twice"));
        let error = self.at(error, place, "declared again here");
        self.push(self.at(error, first, "first declared here"))
    }

    /// Takes some steps from the budget.
    pub fn spend(&self, steps: u32, place: Place) -> Outcome {
        if let Some(left) = self.budget.get().checked_sub(steps) {
            self.budget.set(left);
            return Ok(());
        }
        self.budget.set(0);
        self.aborted.set(true);
        let message = "the constants and loops of the program take too many steps";
        Err(self.error(place, "endless-loop", message))
    }

    /// Makes sure that there is memory for more elements.
    pub fn reserve(&self, elements: usize, place: Place) -> Outcome {
        if let Some(left) = self.elements.get().checked_sub(elements) {
            self.elements.set(left);
            return Ok(());
        }
        self.aborted.set(true);
        let message = format!(
            "the arrays, buses and lists of the design have more than {MAX_ELEMENTS} elements"
        );
        Err(self.error(place, "too-large", message))
    }

    /// The messages so far, to return to them with [`Self::restore`].
    pub fn saved(&self) -> Reports {
        self.reports.borrow().clone()
    }

    pub fn restore(&self, reports: Reports) {
        *self.reports.borrow_mut() = reports;
    }

    pub fn error_count(&self) -> usize {
        self.reports.borrow().error_count()
    }

    pub fn has_errors(&self) -> bool {
        self.reports.borrow().has_errors()
    }

    pub fn into_reports(self) -> Reports {
        self.reports.into_inner()
    }
}
