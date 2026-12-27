//! Model files that belong together.

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::{Arc, OnceLock};

use rustscape_ir::{
    ComponentId, Diagnostic, Guest, Mechanics, Model, Order, Origin, Severity, Word,
};

use super::choice::{Choice, ChosenFault};
use super::elaborate::DEPTH_LIMIT;
use super::external::{External, ExternalFunction};
use super::hosts::Signature;
use super::index::{self, Index};
use super::report::{Outcome, Reported};
use super::scope::Compiled;
use super::session::{Given, Session};
use super::supply::Supplier;
use crate::spelling::closest;
use crate::syntax::ast::Definition;

/// Stack for one nested step of the compiler.
const STEP_SIZE: usize = 128 * 1024;

/// Files that belong together, and what can be built from them.
///
/// A file defines the name that its path below a root gives it: with the root
/// `models`, the file `models/pumps/gear.scape` defines `pumps.gear`. A
/// directory may start with `+`, which is not part of the name. The names
/// under `foundation` belong to the built-in library.
///
/// Files are read when they are first needed, and only once.
#[derive(Debug, Default)]
pub struct Project {
    roots: Vec<PathBuf>,
    texts: Vec<(String, String)>,
    externals: Vec<External>,
    guests: Vec<Arc<dyn Guest>>,
    supplier: Option<Arc<dyn Supplier>>,
    mechanics: Option<Arc<dyn Mechanics>>,
    hosts: Vec<Signature>,
    /// Other texts for files, by the names of the files in messages.
    changed: BTreeMap<String, String>,
    index: OnceLock<Index>,
}

impl Project {
    /// A project that contains only the built-in library.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Adds all model files in a directory and the directories in it, or a
    /// single file, which defines a name without a namespace.
    #[must_use]
    pub fn root(mut self, path: impl Into<PathBuf>) -> Self {
        self.roots.push(path.into());
        self.index = OnceLock::new();
        self
    }

    /// Adds a text as if it stood in a file with this path below a root, such
    /// as `pumps/gear.scape`.
    #[must_use]
    pub fn source(mut self, path: impl Into<String>, text: impl Into<String>) -> Self {
        self.texts.push((path.into(), text.into()));
        self.index = OnceLock::new();
        self
    }

    /// The same project with another text in one of its files, for programs that
    /// change files step by step. `path` is the name of the file in messages, as
    /// [`Listing::path`](super::Listing::path) gives it. All other files are
    /// shared and not read again.
    ///
    /// The result is `None` if no file in Scape has this name.
    #[must_use]
    pub fn with_text(&self, path: &str, text: &str) -> Option<Self> {
        let index = self.index().with_text(path, text)?;
        let mut changed = self.changed.clone();
        changed.insert(path.to_owned(), text.to_owned());
        Some(Self {
            roots: self.roots.clone(),
            texts: self.texts.clone(),
            externals: self.externals.clone(),
            guests: self.guests.clone(),
            supplier: self.supplier.clone(),
            mechanics: self.mechanics.clone(),
            hosts: self.hosts.clone(),
            changed,
            index: OnceLock::from(index),
        })
    }

    /// Adds components that are written in another language, such as the
    /// `Modules` of `rustscape_vams`. Their names are at the root. Components
    /// of both languages can contain each other.
    #[must_use]
    pub fn foreign(mut self, components: impl Guest + 'static) -> Self {
        self.guests.push(Arc::new(components));
        self.index = OnceLock::new();
        self
    }

    /// Also uses files in another language. Such a file is a namespace with the
    /// name that its path gives it, and holds the components that it defines.
    #[must_use]
    pub fn supplier(mut self, supplier: Arc<dyn Supplier>) -> Self {
        self.supplier = Some(supplier);
        self.index = OnceLock::new();
        self
    }

    /// Lets files describe mechanisms, with the words that `mechanics` knows,
    /// such as the `Vocabulary` of `rustscape_multibody`.
    #[must_use]
    pub fn mechanics(mut self, mechanics: Arc<dyn Mechanics>) -> Self {
        self.mechanics = Some(mechanics);
        self.index = OnceLock::new();
        self
    }

    /// The words that files can use for mechanisms, see [`Project::mechanics`].
    #[must_use]
    pub fn words(&self) -> &[Word] {
        self.mechanics.as_deref().map_or(&[], Mechanics::words)
    }

    /// Adds a component that a program describes by a text in Scape, whose
    /// equations call its functions. `name` is its qualified name, and `path`
    /// stands for the text in messages.
    ///
    /// Names in the text can contain `#`. They differ from all names in files,
    /// and variables with such names are not recorded.
    #[must_use]
    pub fn external(
        mut self,
        name: impl Into<String>,
        path: impl Into<String>,
        text: impl Into<String>,
        functions: Vec<ExternalFunction>,
    ) -> Self {
        let (name, path, text) = (name.into(), path.into(), text.into());
        self.externals.push(External { name, path, text, functions: functions.into() });
        self.index = OnceLock::new();
        self
    }

    /// Declares a function that the program supplies while a model runs, with the
    /// units of its arguments and of its result. Equations call it by this
    /// name. Files at the root with the same name are hidden, and a model
    /// needs the function only if it calls it.
    ///
    /// # Errors
    ///
    /// Fails if the name is not one, is taken or a unit is not known.
    pub fn supplied(
        mut self,
        name: &str,
        arguments: &[&str],
        result: &str,
    ) -> Result<Self, Diagnostic> {
        let own = Signature::new(name, arguments, result)?;
        if self.hosts.iter().any(|other| other.name == name) {
            let text = format!("the function `{name}` is declared twice");
            return Err(Diagnostic::error("duplicate-name", text));
        }
        self.hosts.push(own);
        self.index = OnceLock::new();
        Ok(self)
    }

    pub(super) fn index(&self) -> &Index {
        self.index.get_or_init(|| {
            let supplier = self.supplier.clone();
            let mut index =
                Index::new(&self.roots, &self.texts, &self.externals, &self.guests, supplier);
            index.hosts.clone_from(&self.hosts);
            index.mechanics.clone_from(&self.mechanics);
            for (path, text) in &self.changed {
                if let Some(changed) = index.with_text(path, text) {
                    index = changed;
                }
            }
            index
        })
    }

    /// The qualified names of all components that can be built, in
    /// alphabetical order, without those of the built-in library, those in other
    /// languages, which are parts for models, and those with the attribute
    /// `Hidden`.
    #[must_use]
    pub fn components(&self) -> Vec<String> {
        let index = self.index();
        let shown = |file: &usize| {
            let source = &index.files[*file];
            let Some(Definition::Component(component)) = &source.ast.definition else {
                return false;
            };
            let hidden = component.attributes.iter().any(|attribute| {
                attribute.name.text == "Hidden" && source.parse.text(attribute.value.span) == "true"
            });
            !source.builtin && source.supplied.is_none() && !hidden
        };
        let named = index.names().filter(|(_, files)| files.iter().any(shown));
        named.map(|(name, _)| name.to_owned()).collect()
    }

    /// Adds the source line to a message about a file of this project, if it has
    /// none. Messages of the compiler and the solver come without it.
    #[must_use]
    pub fn with_line(&self, message: Diagnostic) -> Diagnostic {
        self.index().with_line(message)
    }

    /// Looks for mistakes in all files and returns what it finds, in the order
    /// of files and lines.
    ///
    /// Every component is compiled with the default values of its parameters.
    /// Mistakes that show only in a complete model, such as a network without
    /// a reference, are found by [`Project::model`].
    #[must_use]
    pub fn check(&self) -> Vec<Diagnostic> {
        let index = self.index();
        let found = with_stack(|| {
            let mut session = Session::new(index);
            session.checking = true;
            session.reports.extend(index.problems.iter().cloned());
            for (file, source) in index.files.iter().enumerate() {
                if source.builtin || source.outer.is_some() {
                    continue;
                }
                let Ok((_, definition)) = session.definition(file) else { continue };
                match definition {
                    Definition::Component(_) => {
                        let made = session.component(file, &Given::default());
                        if let Ok(compiled) = made {
                            session.check_faults(file, &compiled);
                        }
                    }
                    Definition::Domain(_) => {
                        let _ = session.domain(file);
                    }
                    Definition::Function(_) | Definition::Enumeration(_) => {}
                }
            }
            // Now it is known which functions have been used.
            for (file, source) in index.files.iter().enumerate() {
                if !source.builtin && source.outer.is_none() {
                    session.check_items(file);
                }
            }
            session.reports.extend(index.cyclic_imports());
            for guest in &index.guests {
                for message in guest.check(&mut session) {
                    session.report(message);
                }
            }
            session.reports.into_list()
        });
        sorted(found)
    }

    /// Builds the model of a component with everything it contains.
    ///
    /// `overrides` changes parameters of the component: each has a name and a
    /// value such as `4.7 kOhm`, `12` or `{2*pi, 'rad/s'}`. The value must
    /// have a unit that fits the parameter. The start of a variable `x` is set
    /// by `x` or `x.value` and its importance by `x.priority`, which is
    /// `high`, `low` or `none`. Members of parts have the names of the parts in
    /// front, as in `gear.motor.R`; `cell(2).R` is about one element of an array
    /// and `cell.R` about all.
    ///
    /// Values for a component in another language, and for the parts of one,
    /// are written as in that language.
    ///
    /// Warnings are part of the result.
    ///
    /// # Errors
    ///
    /// Returns all errors, and the warnings, in the order of files and lines.
    pub fn model(&self, name: &str, overrides: &[(&str, &str)]) -> Result<Model, Vec<Diagnostic>> {
        model(self.index(), name, overrides, usize::MAX)
    }

    /// Like [`Project::model`], with faults that begin during a run.
    ///
    /// Each fault is a text such as `lamp.drift(factor = 3, from = 2 ms)`,
    /// `open(coil.p)` or `touch(a.p, b.n, from = lamp.i > {2, 'A'})`; see
    /// `docs/faults.md`. One text can have several, with ` + ` between them. The
    /// model has a mode chart for each fault, with its name. Without faults,
    /// the result is that of [`Project::model`].
    ///
    /// # Errors
    ///
    /// Also reports faults that the model does not have.
    pub fn model_with_faults(
        &self,
        name: &str,
        overrides: &[(&str, &str)],
        faults: &[&str],
    ) -> Result<(Model, Vec<ChosenFault>), Vec<Diagnostic>> {
        let chosen = std::sync::Mutex::new(Vec::new());
        let model = with_faults(self.index(), name, overrides, faults, usize::MAX, &chosen)?;
        let chosen = chosen.into_inner().unwrap_or_else(std::sync::PoisonError::into_inner);
        Ok((model, chosen))
    }

    /// The names of the declared outputs of a component, in alphabetical order.
    /// In its model, the variables with these names hold their values. A
    /// component that cannot be built has none.
    #[must_use]
    pub fn outputs(&self, name: &str, overrides: &[(&str, &str)]) -> Vec<String> {
        let index = self.index();
        with_stack(|| {
            let mut session = Session::new(index);
            let Ok(file) = find(&mut session, name) else { return Vec::new() };
            if index.files[file].outer.is_some() {
                return Vec::new();
            }
            let given = session.overrides(file, overrides).unwrap_or_default();
            super::elaborate::outputs(&mut session, file, &given).into_keys().collect()
        })
    }
}

/// Builds the model of a component; see [`Project::model`]. Refuses one that is
/// larger than `largest`, as [`Library::size`](rustscape_ir::Library::size) counts.
pub(super) fn model(
    index: &Index,
    name: &str,
    overrides: &[(&str, &str)],
    largest: usize,
) -> Result<Model, Vec<Diagnostic>> {
    with_faults(index, name, overrides, &[], largest, &std::sync::Mutex::new(Vec::new()))
}

/// Builds a model with faults, which are added to `chosen`.
fn with_faults(
    index: &Index,
    name: &str,
    overrides: &[(&str, &str)],
    faults: &[&str],
    largest: usize,
    chosen: &std::sync::Mutex<Vec<ChosenFault>>,
) -> Result<Model, Vec<Diagnostic>> {
    with_stack(|| {
        let mut session = Session::new(index);
        session.largest = largest;
        let built = build(&mut session, name, overrides, faults, chosen);
        let mut unread = index.problems.clone();
        match built {
            Ok(mut model) if !session.reports.has_errors() => {
                // Files that cannot be read were not needed.
                for problem in &mut unread {
                    problem.severity = Severity::Warning;
                }
                let mut warnings = session.reports.into_list();
                warnings.extend(unread);
                warnings.append(&mut model.warnings);
                warnings = warnings.into_iter().map(|w| index.with_line(w)).collect();
                model.warnings = sorted(warnings);
                Ok(model)
            }
            _ => {
                session.reports.extend(unread);
                if !session.reports.has_errors() {
                    let message = format!("`{name}` cannot be built");
                    let error = Diagnostic::error("internal", message);
                    session.report(error.help("this is a mistake in rustscape; please report it"));
                }
                Err(sorted(session.reports.into_list()))
            }
        }
    })
}

fn build(
    session: &mut Session<'_>,
    name: &str,
    overrides: &[(&str, &str)],
    faults: &[&str],
    chosen: &std::sync::Mutex<Vec<ChosenFault>>,
) -> Outcome<Model> {
    let file = find(session, name)?;
    let choices = session.choices(file, faults)?;
    let mut list = chosen.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    list.clone_from(&choices.all);
    drop(list);
    if session.index.files[file].outer.is_some() {
        let overrides = overrides.iter().map(|(name, text)| ((*name).into(), (*text).into()));
        let overrides = overrides.collect();
        let order = Order { name: name.to_owned(), overrides, whole: true, ..Order::default() };
        session.stack.push(file);
        let made = session.made(file, &order)?;
        if session.reports.has_errors() {
            return Err(Reported);
        }
        session.no_faults(file, &choices.parts)?;
        return session.flat_with(file, made.component, &choices);
    }
    let compiled = compiled_with(session, name, overrides, choices.parts.clone())?;
    session.flat_with(file, compiled.id, &choices)
}

/// Compiles a component in Scape without joining what is inside it.
pub(super) fn compiled(
    session: &mut Session<'_>,
    name: &str,
    overrides: &[(&str, &str)],
) -> Outcome<Rc<Compiled>> {
    compiled_with(session, name, overrides, Vec::new())
}

fn compiled_with(
    session: &mut Session<'_>,
    name: &str,
    overrides: &[(&str, &str)],
    faults: Vec<Choice>,
) -> Outcome<Rc<Compiled>> {
    let file = find(session, name)?;
    let (source, definition) = session.definition(file)?;
    if !matches!(definition, Definition::Component(_)) {
        let message = format!("`{name}` is {}, not a component", index::kind(definition));
        let label = "only components can be simulated";
        return Err(session.report(source.error(
            "type-mismatch",
            definition.name().span,
            message,
            label,
        )));
    }
    let given = session.overrides(file, overrides).map(|given| Given { faults, ..given });
    // Mistakes in the files are worth knowing even if a value is wrong.
    let compiled = session.component(file, given.as_ref().unwrap_or(&Given::default()));
    given?;
    let compiled = compiled?;
    if session.reports.has_errors() {
        // Such as a wrong import, which may have further consequences.
        return Err(Reported);
    }
    Ok(compiled)
}

/// Refuses a model that is larger than the session allows.
pub(super) fn check_size(session: &mut Session<'_>, component: ComponentId) -> Outcome {
    let size = session.library.size(component);
    if size > session.largest {
        let origin = &session.library.component(component).origin;
        let text =
            format!("only {} parts, declarations and operations are allowed", session.largest);
        let error = Diagnostic::error("too-large", text).at(origin, format!("contains {size}"));
        return Err(session.report(error));
    }
    Ok(())
}

pub(super) fn flat(session: &mut Session<'_>, component: ComponentId) -> Outcome<Model> {
    check_size(session, component)?;
    let model = session.library.flatten(component);
    model.map_err(|errors| {
        for error in errors {
            session.report(error);
        }
        Reported
    })
}

/// The file that defines a qualified name.
fn find(session: &mut Session<'_>, name: &str) -> Outcome<usize> {
    let index = session.index;
    let files = index.names().find(|(other, _)| *other == name).map(|(_, files)| files);
    let error = match files {
        Some([file]) => return Ok(*file),
        Some(files) => {
            let message = format!("`{name}` is defined in several files");
            let error = Diagnostic::error("ambiguous-name", message);
            files.iter().fold(error, |error, file| {
                error.at(&index.files[*file].defined_at(), "defined here")
            })
        }
        None => {
            let library = name.split('.').next() == Some(super::foundation::ROOT);
            let error = if library {
                Diagnostic::error("not-available", format!("`{name}` is not available yet"))
            } else {
                Diagnostic::error("unknown-name", format!("there is no component `{name}`"))
            };
            let near = closest(name, index.names().map(|(name, _)| name));
            let near = near.map(|near| format!("did you mean `{near}`?"));
            match index.about_foreign(name).or(near) {
                Some(help) => error.help(help),
                None => error,
            }
        }
    };
    Err(session.report(error))
}

/// Runs `step` on a thread whose stack is large enough for the nesting that
/// the compiler allows, or directly if there is no such thread.
pub(super) fn with_stack<T: Send>(step: impl Fn() -> T + Sync) -> T {
    let size = STEP_SIZE * DEPTH_LIMIT as usize;
    std::thread::scope(|scope| {
        let builder = std::thread::Builder::new().name("compiler".to_owned()).stack_size(size);
        match builder.spawn_scoped(scope, &step) {
            Ok(thread) => match thread.join() {
                Ok(result) => result,
                Err(panic) => std::panic::resume_unwind(panic),
            },
            Err(_) => step(),
        }
    })
}

/// Sorts messages by place. Those without one come first.
pub(super) fn sorted(mut list: Vec<Diagnostic>) -> Vec<Diagnostic> {
    let place = |diagnostic: &Diagnostic| match diagnostic.labels.first() {
        Some((Origin::Source { file, line, column }, _)) => {
            Some((file.to_string(), *line, *column))
        }
        _ => None,
    };
    list.sort_by_cached_key(place);
    list
}
