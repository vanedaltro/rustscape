//! Model files that change while somebody looks at them.
//!
//! An editor asks for the mistakes in a project after each key that is pressed.
//! A [`Workspace`] therefore remembers what was found in each file and which
//! other files that depends on, and only looks again where it has to.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::path::{Component as PathPart, Path, PathBuf};
use std::sync::{Arc, OnceLock};

use rustscape_ir::{Diagnostic, Guest, Interface, Mechanics, Model, NodeRef, Origin, Port};
use rustscape_units::Unit;

use super::elaborate;
use super::external::{External, ExternalFunction};
use super::index::{self, Entry, Index, SourceFile, Target};
use super::project::{self, flat, sorted, with_stack};
use super::scope::{Binding, DomainMember};
use super::session::{Given, Session};
use super::term::Term;
use crate::syntax::ast::{self, Definition, ExprKind, MemberClass};
use crate::syntax::{Parse, Profile, Span};
use crate::value::Value;

/// A message with what makes it different from others.
type Keyed = (String, Diagnostic);

/// Model files that belong together and change.
///
/// It finds the same mistakes as [`Project::check`](super::Project::check), one
/// file at a time: [`Workspace::pending`] tells what has to be looked at after
/// a change, [`Workspace::check`] does so, possibly on another thread, and
/// [`Workspace::accept`] takes the result.
///
/// ```
/// use rustscape_lang::model::Workspace;
///
/// let mut files = Workspace::new();
/// files.set("a.scape", "component a\n variables\n x = 0;\n end\n equations\n x == y;\n end\nend\n");
/// for file in files.pending() {
///     let found = files.check(&file).unwrap().run();
///     files.accept(found);
/// }
/// assert_eq!(files.messages()[0].code.as_deref(), Some("unknown-name"));
/// ```
#[derive(Debug, Clone, Default)]
pub struct Workspace {
    roots: Vec<PathBuf>,
    entries: BTreeMap<String, Entry>,
    /// Files that cannot be read.
    unreadable: BTreeMap<String, Diagnostic>,
    /// Components that a program describes.
    externals: Vec<External>,
    guests: Vec<Supplied>,
    mechanics: Option<Arc<dyn Mechanics>>,
    /// Made from the above when it is needed.
    index: OnceLock<Arc<Index>>,
    results: BTreeMap<Subject, Arc<Checked>>,
    /// What has to be looked at, with the number of the change that asks for it.
    pending: BTreeMap<Subject, u64>,
    /// The number of the last change of each file.
    changed: HashMap<String, u64>,
    revision: u64,
}

/// Components in another language.
#[derive(Debug, Clone)]
struct Supplied {
    guest: Arc<dyn Guest>,
    files: Vec<Arc<SourceFile>>,
    problems: Vec<Diagnostic>,
}

/// What is checked by itself.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
enum Subject {
    File(String),
    /// All components in other languages.
    Guests,
}

/// A look at one file that has still to be done.
#[derive(Debug, Clone)]
pub struct Check {
    index: Arc<Index>,
    subject: Subject,
    revision: u64,
}

/// What was found in one file.
#[derive(Debug)]
pub struct Checked {
    subject: Subject,
    revision: u64,
    messages: Vec<Keyed>,
    /// What is wrong with functions that this file does not call itself, by
    /// their position.
    functions: Vec<(Option<usize>, Vec<Keyed>)>,
    enumerations: Vec<Keyed>,
    /// Functions of other files that were called.
    called: HashSet<(String, Option<usize>)>,
    /// The files that all this depends on.
    touched: HashSet<String>,
    /// Whether components in other languages take part.
    foreign: bool,
    shape: Shape,
    balance: Option<isize>,
}

/// What a file gives for whole models.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum Shape {
    /// A component that can run by itself.
    Complete,
    /// A component with nodes, which needs others around it.
    Open,
    /// Something else, or something with mistakes.
    Other,
}

/// A file of a [`Workspace`].
#[derive(Debug, Clone, Copy)]
pub struct File<'w>(&'w SourceFile);

/// What a name in a file stands for.
#[derive(Debug, Clone, Copy)]
pub enum Reference<'w> {
    /// The main definition of a file.
    File(File<'w>),
    /// A function or enumeration that only this file can use.
    Local,
    /// A namespace.
    Namespace,
}

/// What is known about a value: its size and unit, and its value if that is
/// fixed before a run.
#[derive(Debug, Clone, PartialEq)]
#[non_exhaustive]
pub struct Fact {
    /// The unit, or `None` for texts, truth values and members of enumerations.
    pub unit: Option<Unit>,
    /// The size of each dimension.
    pub size: Vec<usize>,
    /// The value that follows from the defaults of all parameters, as text.
    pub value: Option<String>,
}

/// What is known about the values in a file.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Facts {
    members: BTreeMap<String, Fact>,
    names: Vec<(Span, Fact)>,
}

impl Facts {
    /// A member of the component or domain, also one that it inherits.
    #[must_use]
    pub fn member(&self, name: &str) -> Option<&Fact> {
        self.members.get(name)
    }

    /// A name from `let`, by the place of its definition. In functions, this
    /// is only known for calls in the file itself.
    #[must_use]
    pub fn name(&self, definition: Span) -> Option<&Fact> {
        self.names.iter().find(|(span, _)| *span == definition).map(|(_, fact)| fact)
    }
}

impl<'w> File<'w> {
    /// The path by which it was added.
    #[must_use]
    pub fn path(self) -> &'w str {
        &self.0.path
    }

    /// The qualified name that it defines.
    #[must_use]
    pub fn name(self) -> &'w str {
        &self.0.name
    }

    /// Whether it belongs to the built-in library.
    #[must_use]
    pub fn is_builtin(self) -> bool {
        self.0.builtin
    }

    /// Its text and the syntax tree.
    #[must_use]
    pub fn parse(self) -> &'w Parse {
        &self.0.parse
    }

    /// Its content.
    #[must_use]
    pub fn ast(self) -> &'w ast::File {
        &self.0.ast
    }

    /// The component in another language that it stands for.
    #[must_use]
    pub fn interface(self) -> Option<&'w Interface> {
        self.0.outer.as_ref().map(|outer| &outer.interface)
    }

    /// Whether a name occurs in its text, whatever it stands for.
    #[must_use]
    pub fn mentions(self, name: &str) -> bool {
        self.0.words().contains(name)
    }
}

impl Checked {
    /// The number of the change that asked for this look at the file, which
    /// tells results of the same file apart; see [`Workspace::revision`].
    #[must_use]
    pub fn revision(&self) -> u64 {
        self.revision
    }

    /// What the file gives for whole models.
    #[must_use]
    pub fn shape(&self) -> Shape {
        self.shape
    }

    /// The number of equations minus the number of unknowns when each node of
    /// the component is held at zero, if it has nodes and no mistakes and is not
    /// very large. Then a component that does its part has zero.
    #[must_use]
    pub fn balance(&self) -> Option<isize> {
        self.balance
    }
}

impl Workspace {
    /// Only the built-in library.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Reads all model files below some directories, which are the roots of the
    /// names, as [`Project::root`](super::Project::root) does.
    #[must_use]
    pub fn open(roots: &[PathBuf]) -> Self {
        let (entries, unreadable) = index::scan(roots);
        let mut workspace = Self { roots: roots.to_vec(), entries, unreadable, ..Self::default() };
        workspace.look_everywhere();
        workspace
    }

    fn look_everywhere(&mut self) {
        self.revision += 1;
        let models = self.entries.iter().filter(|(_, entry)| matches!(entry, Entry::Model(..)));
        let subjects = models.map(|(path, _)| Subject::File(path.clone()));
        let guests = (!self.guests.is_empty()).then_some(Subject::Guests);
        self.pending = subjects.chain(guests).map(|subject| (subject, self.revision)).collect();
    }

    fn index(&self) -> &Arc<Index> {
        self.index.get_or_init(|| {
            let mut index = Index::assemble(&self.entries);
            for external in &self.externals {
                index.external(external);
            }
            for Supplied { guest, files, .. } in &self.guests {
                index.guest(Arc::clone(guest), files.clone());
            }
            index.mechanics.clone_from(&self.mechanics);
            Arc::new(index)
        })
    }

    /// The parts of the qualified name of a file: its path below a root, or its
    /// own name if it is outside of them. Hidden files have none.
    fn name_of(&self, path: &str) -> Option<Vec<String>> {
        let whole = Path::new(path);
        let below = self.roots.iter().filter_map(|root| whole.strip_prefix(root).ok());
        let below = below.min_by_key(|rest| rest.components().count());
        let below = below.filter(|rest| rest.components().next().is_some());
        let Some(below) = below else {
            let mut name = index::place(path).0;
            if whole.is_absolute() || self.roots.iter().any(|root| root == whole) {
                name.drain(..name.len() - 1);
            }
            return Some(name);
        };
        let hidden = |part: PathPart<'_>| part.as_os_str().to_string_lossy().starts_with('.');
        (!below.components().any(hidden)).then(|| index::place(&below.to_string_lossy()).0)
    }

    /// Adds a file or changes its text. A path below a root gives the name that
    /// it has there. Another absolute path defines a name without a namespace,
    /// and any other is read as a path below a root.
    ///
    /// Returns whether it is a model file.
    pub fn set(&mut self, path: &str, text: &str) -> bool {
        let Some(profile) = Profile::of_file(path) else { return false };
        let Some(name) = self.name_of(path) else { return false };
        let same = |entry: &Entry| match entry {
            Entry::Model(_, file) => file.parse.tree().source() == text,
            Entry::Foreign(_) => false,
        };
        if self.entries.get(path).is_some_and(same) {
            return true;
        }
        self.unreadable.remove(path);
        self.replace(path, Some(Entry::new(path, &name, text, profile)));
        true
    }

    /// Removes a file.
    pub fn remove(&mut self, path: &str) {
        self.unreadable.remove(path);
        if self.entries.contains_key(path) {
            self.replace(path, None);
        }
    }

    /// Adds a component that a program describes, as
    /// [`Project::external`](super::Project::external) does. Nobody looks for
    /// mistakes in its text.
    pub fn add_external(
        &mut self,
        name: impl Into<String>,
        path: impl Into<String>,
        text: impl Into<String>,
        functions: Vec<ExternalFunction>,
    ) {
        let old = Arc::clone(self.index());
        let (name, path, text) = (name.into(), path.into(), text.into());
        self.externals.push(External { name, path, text, functions: functions.into() });
        self.index = OnceLock::new();
        self.revision += 1;
        self.spread(&old, None);
    }

    /// Lets files describe mechanisms, as
    /// [`Project::mechanics`](super::Project::mechanics) does. All files are
    /// looked at again.
    pub fn set_mechanics(&mut self, mechanics: Arc<dyn Mechanics>) {
        self.mechanics = Some(mechanics);
        self.index = OnceLock::new();
        self.look_everywhere();
    }

    /// Exchanges the components in other languages.
    pub fn set_foreign(&mut self, guests: Vec<Arc<dyn Guest>>) {
        let old = Arc::clone(self.index());
        let supplied = guests.into_iter().enumerate().map(|(position, guest)| {
            let (files, problems) = index::guest_files(position, &*guest);
            Supplied { guest, files, problems }
        });
        self.guests = supplied.collect();
        self.index = OnceLock::new();
        self.revision += 1;
        self.ask_for(Subject::Guests);
        if self.guests.is_empty() {
            self.results.remove(&Subject::Guests);
            self.pending.remove(&Subject::Guests);
        }
        self.spread(&old, None);
        let foreign = self.results.iter().filter(|(_, result)| result.foreign);
        let foreign: Vec<Subject> = foreign.map(|(subject, _)| subject.clone()).collect();
        for subject in foreign {
            self.ask_for(subject);
        }
    }

    fn replace(&mut self, path: &str, entry: Option<Entry>) {
        let old = Arc::clone(self.index());
        self.revision += 1;
        self.changed.insert(path.to_owned(), self.revision);
        let subject = Subject::File(path.to_owned());
        self.results.remove(&subject);
        self.pending.remove(&subject);
        if matches!(entry, Some(Entry::Model(..))) {
            self.ask_for(subject);
        }
        match entry {
            Some(entry) => self.entries.insert(path.to_owned(), entry),
            None => self.entries.remove(path),
        };
        self.index = OnceLock::new();
        self.spread(&old, Some(path));
    }

    fn ask_for(&mut self, subject: Subject) {
        self.pending.insert(subject, self.revision);
    }

    /// Asks for all results that a change of a file or of the names can alter.
    fn spread(&mut self, old: &Index, path: Option<&str>) {
        let new = Arc::clone(self.index());
        let names = match path {
            Some(path) if same_name(old, &new, path) => HashSet::new(),
            _ => changed_names(old, &new, path),
        };
        let mentions = |file: &str| {
            let Some(Entry::Model(_, file)) = self.entries.get(file) else { return false };
            names.iter().any(|name| file.words().contains(name.as_str()))
        };
        let concerned = |(subject, result): (&Subject, &Arc<Checked>)| {
            let touched = path.is_some_and(|path| result.touched.contains(path));
            let renamed = !names.is_empty()
                && (*subject == Subject::Guests
                    || result.misses_a_name()
                    || result.touched.iter().any(|file| mentions(file)));
            (touched || renamed).then(|| subject.clone())
        };
        let found: Vec<Subject> = self.results.iter().filter_map(concerned).collect();
        for subject in found {
            self.ask_for(subject);
        }
        // What a look that has not ended yet depends on is not known, so its
        // result must not count.
        self.pending.values_mut().for_each(|revision| *revision = self.revision);
    }

    /// What has to be looked at, for [`Workspace::check`]: first the files that
    /// changed last. Components in other languages come last and have the name
    /// `<foreign>`.
    #[must_use]
    pub fn pending(&self) -> Vec<String> {
        let newest = |(subject, _): &(&Subject, &u64)| {
            let Subject::File(path) = subject else { return u64::MAX };
            u64::MAX - 1 - self.changed.get(path).copied().unwrap_or(0)
        };
        let mut list: Vec<_> = self.pending.iter().collect();
        list.sort_by_key(newest);
        let path = |(subject, _): (&Subject, &u64)| match subject {
            Subject::File(path) => path.clone(),
            Subject::Guests => FOREIGN.to_owned(),
        };
        list.into_iter().map(path).collect()
    }

    /// Prepares a look at one of the files of [`Workspace::pending`]. It works
    /// with the files as they are now, whatever happens to them meanwhile.
    #[must_use]
    pub fn check(&self, file: &str) -> Option<Check> {
        let subject =
            if file == FOREIGN { Subject::Guests } else { Subject::File(file.to_owned()) };
        let revision = *self.pending.get(&subject)?;
        Some(Check { index: Arc::clone(self.index()), subject, revision })
    }

    /// Takes what was found. Returns `false` if it is out of date, so that the
    /// file has to be looked at again.
    pub fn accept(&mut self, found: Checked) -> bool {
        if self.pending.get(&found.subject) != Some(&found.revision) {
            return false;
        }
        self.pending.remove(&found.subject);
        self.results.insert(found.subject.clone(), Arc::new(found));
        true
    }

    /// The last accepted result for a file, if it is still true.
    #[must_use]
    pub fn result(&self, file: &str) -> Option<&Checked> {
        let subject = Subject::File(file.to_owned());
        let result = self.results.get(&subject)?;
        (!self.pending.contains_key(&subject)).then_some(result)
    }

    /// Everything that was found, in the order of files and lines. When nothing
    /// is pending, this is what [`Project::check`](super::Project::check) finds,
    /// except that there is no limit for the number of messages, and that a
    /// circle of definitions is reported in each of its files.
    ///
    /// Before that, it contains older messages, except those about files that
    /// have changed since.
    #[must_use]
    pub fn messages(&self) -> Vec<Diagnostic> {
        sorted(self.found().into_iter().map(|(_, message)| message).collect())
    }

    /// The same messages with the file that was looked at when they were found,
    /// in no particular order. A message can be about another file.
    #[must_use]
    pub fn found(&self) -> Vec<(Option<&str>, Diagnostic)> {
        let mut list = Found { workspace: self, seen: HashSet::new(), list: Vec::new() };
        let problems = self.guests.iter().flat_map(|supplied| &supplied.problems);
        for problem in self.unreadable.values().chain(problems) {
            list.add(None, problem.to_string(), problem);
        }
        let guests = self.results.get(&Subject::Guests);
        let files = self.results.iter().filter_map(|(subject, result)| match subject {
            Subject::File(path) => Some((path.as_str(), result)),
            Subject::Guests => None,
        });
        let files: Vec<(&str, &Arc<Checked>)> = files.collect();
        for (path, result) in &files {
            list.extend(Some(path), result, &result.messages);
        }
        let called: HashSet<&(String, Option<usize>)> =
            files.iter().flat_map(|(_, result)| &result.called).collect();
        for (path, result) in &files {
            for (local, messages) in &result.functions {
                if !called.contains(&((*path).to_owned(), *local)) {
                    list.extend(Some(path), result, messages);
                }
            }
            list.extend(Some(path), result, &result.enumerations);
        }
        for note in self.index().circles() {
            list.add(None, note.to_string(), note);
        }
        if let Some(result) = guests {
            list.extend(None, result, &result.messages);
        }
        list.list
    }

    /// The number of the last change.
    #[must_use]
    pub fn revision(&self) -> u64 {
        self.revision
    }

    /// Whether a file has changed after the change with a number.
    #[must_use]
    pub fn has_changed_since(&self, file: &str, revision: u64) -> bool {
        self.changed.get(file).is_some_and(|changed| *changed > revision)
    }

    /// Whether another component extends the one in a file.
    #[must_use]
    pub fn is_extended(&self, file: &str) -> bool {
        let index = self.index();
        let Some(wanted) = index.position(file) else { return false };
        index.files.iter().enumerate().any(|(position, source)| {
            let Some(Definition::Component(component)) = &source.ast.definition else {
                return false;
            };
            component.base.as_ref().is_some_and(|base| {
                let found = index.resolve(position, &base.path);
                found.is_ok_and(|found| found.target == Target::File(wanted))
            })
        })
    }

    /// Builds the model of the component in a file with its default values, like
    /// [`Project::model`](super::Project::model).
    ///
    /// # Errors
    ///
    /// Returns all errors, and the warnings, in the order of files and lines.
    pub fn model(&self, file: &str) -> Result<Model, Vec<Diagnostic>> {
        self.modeller(file, usize::MAX)()
    }

    /// Like [`Workspace::model`], for later or for another thread. A component
    /// that is larger than `largest`, as [`rustscape_ir::Library::size`] counts,
    /// is refused with the code `too-large` before it takes time and memory.
    pub fn modeller(
        &self,
        file: &str,
        largest: usize,
    ) -> impl Fn() -> Result<Model, Vec<Diagnostic>> + Send + 'static {
        let index = Arc::clone(self.index());
        let name = index.position(file).map(|position| index.files[position].name.clone());
        let name = name.unwrap_or_default();
        move || project::model(&index, &name, &[], largest)
    }

    /// What is known about the values in a file. Nothing is known while the
    /// file has syntax errors.
    #[must_use]
    pub fn facts(&self, file: &str) -> Facts {
        let index = self.index();
        let Some(position) = index.position(file) else { return Facts::default() };
        with_stack(|| facts(index, position))
    }

    /// All files in the order of their paths, then those of the built-in
    /// library, then the components in other languages.
    pub fn files(&self) -> impl Iterator<Item = File<'_>> {
        self.index().files.iter().map(|file| File(file))
    }

    /// The paths of all files that were added or found, also of those that
    /// cannot be read.
    pub fn paths(&self) -> impl Iterator<Item = &str> {
        self.entries.keys().chain(self.unreadable.keys()).map(String::as_str)
    }

    /// A file by its path.
    #[must_use]
    pub fn file(&self, path: &str) -> Option<File<'_>> {
        let index = self.index();
        index.position(path).map(|position| File(&index.files[position]))
    }

    /// The files that define a qualified name; usually one.
    pub fn defining(&self, name: &str) -> impl Iterator<Item = File<'_>> {
        let index = self.index();
        index.named(name).iter().map(|position| File(&index.files[*position]))
    }

    /// Finds what the beginning of a path means in a file, and how many of its
    /// names say so.
    #[must_use]
    pub fn resolve(&self, file: &str, path: &ast::Path) -> Option<(Reference<'_>, usize)> {
        let index = self.index();
        let found = index.resolve(index.position(file)?, path).ok()?;
        let target = match found.target {
            Target::File(position) => Reference::File(File(&index.files[position])),
            Target::Local => Reference::Local,
            Target::Namespace => Reference::Namespace,
        };
        Some((target, found.used))
    }

    /// The last parts of all names directly in a namespace; those at the roots
    /// for an empty name.
    #[must_use]
    pub fn children(&self, namespace: &str) -> BTreeSet<String> {
        let index = self.index();
        let names = index.children(namespace);
        names.map(ToOwned::to_owned).collect()
    }

    /// Whether something is a namespace.
    #[must_use]
    pub fn is_namespace(&self, name: &str) -> bool {
        self.index().is_namespace(name)
    }
}

/// Collects messages, each only once.
struct Found<'w> {
    workspace: &'w Workspace,
    seen: HashSet<String>,
    list: Vec<(Option<&'w str>, Diagnostic)>,
}

impl<'w> Found<'w> {
    fn add(&mut self, path: Option<&'w str>, key: String, message: &Diagnostic) {
        if self.seen.insert(key) {
            self.list.push((path, message.clone()));
        }
    }

    /// Adds what is still true of a result.
    fn extend(&mut self, path: Option<&'w str>, result: &Checked, messages: &[Keyed]) {
        for (key, message) in messages {
            let old = matches!(message.labels.first(), Some((Origin::Source { file, .. }, _))
                if self.workspace.has_changed_since(file, result.revision));
            if !old {
                self.add(path, key.clone(), message);
            }
        }
    }
}

/// How [`Workspace::pending`] calls the components in other languages.
const FOREIGN: &str = "<foreign>";

/// Whether a file defines the same name as before, and is the only one.
fn same_name(old: &Index, new: &Index, path: &str) -> bool {
    let name = |index: &Index| {
        let name = index.files[index.position(path)?].name.clone();
        (index.named(&name).len() == 1).then_some(name)
    };
    name(old).is_some_and(|before| Some(before) == name(new))
}

/// The last parts of all names that appeared, disappeared or lead to other
/// files. A name with several files counts if one of them is at `path`.
fn changed_names(old: &Index, new: &Index, path: Option<&str>) -> HashSet<String> {
    let mut found = HashSet::new();
    let mut note = |name: &str| {
        found.insert(name.rsplit('.').next().unwrap_or(name).to_owned());
    };
    let paths = |index: &Index, files: &[usize]| -> Vec<String> {
        files.iter().map(|file| index.files[*file].path.clone()).collect()
    };
    for (index, other) in [(old, new), (new, old)] {
        for (name, files) in index.names() {
            let others = other.named(name);
            let several = files.len() > 1
                && path.is_some_and(|path| files.iter().any(|f| index.files[*f].path == path));
            if several || paths(index, files) != paths(other, others) {
                note(name);
            }
        }
        index.namespaces().filter(|name| !other.is_namespace(name)).for_each(&mut note);
        index
            .foreign_names()
            .filter(|name| other.about_foreign(name).is_none())
            .for_each(&mut note);
    }
    found
}

impl Checked {
    /// Whether another file could supply something that was not found, or
    /// change the advice about it.
    fn misses_a_name(&self) -> bool {
        self.messages.iter().any(|(_, message)| {
            matches!(
                message.code.as_deref(),
                Some("unknown-name" | "not-available" | "ambiguous-name")
            )
        })
    }
}

impl Check {
    /// Does the work.
    #[must_use]
    pub fn run(&self) -> Checked {
        with_stack(|| match &self.subject {
            Subject::Guests => self.guests(),
            Subject::File(path) => match self.index.position(path) {
                Some(file) => self.file(file),
                None => self.nothing(),
            },
        })
    }

    fn nothing(&self) -> Checked {
        Checked {
            subject: self.subject.clone(),
            revision: self.revision,
            messages: Vec::new(),
            functions: Vec::new(),
            enumerations: Vec::new(),
            called: HashSet::new(),
            touched: HashSet::new(),
            foreign: false,
            shape: Shape::Other,
            balance: None,
        }
    }

    fn guests(&self) -> Checked {
        let mut session = Session::new(&self.index);
        session.checking = true;
        for guest in &self.index.guests {
            for message in guest.check(&mut session) {
                session.report(message);
            }
        }
        let messages = session.reports.take();
        Checked { messages, foreign: true, touched: self.touched(&session), ..self.nothing() }
    }

    fn touched(&self, session: &Session<'_>) -> HashSet<String> {
        session.touched.iter().map(|file| self.index.files[*file].path.clone()).collect()
    }

    fn file(&self, file: usize) -> Checked {
        let mut found = self.nothing();
        let mut session = Session::new(&self.index);
        session.checking = true;
        if let Ok((_, definition)) = session.definition(file) {
            match definition {
                Definition::Component(component) => {
                    let compiled = session.component(file, &Given::default());
                    if let (Ok(compiled), false) = (compiled, session.reports.has_errors()) {
                        let is_node = |binding: &Binding| {
                            matches!(binding, Binding::Node(_) | Binding::Nodes(_))
                        };
                        let nodes = compiled.members.values().any(|m| is_node(&m.binding));
                        let open = session
                            .outline(file)
                            .values()
                            .any(|member| member.open && member.class == MemberClass::Inputs);
                        found.shape = match (is_hidden(component), open, nodes) {
                            (true, ..) | (_, true, _) => Shape::Other,
                            (.., true) => Shape::Open,
                            _ => Shape::Complete,
                        };
                    }
                }
                Definition::Domain(_) => {
                    let _ = session.domain(file);
                }
                Definition::Function(_) | Definition::Enumeration(_) => {}
            }
        }
        found.messages = session.reports.take();
        for item in &session.called {
            if item.file != file {
                found.called.insert((self.index.files[item.file].path.clone(), item.local));
            }
        }
        for item in session.functions_in(file) {
            if !session.called.contains(&item) {
                session.check_function(item);
                found.functions.push((item.local, session.reports.take()));
            }
        }
        session.check_enumerations(file);
        found.enumerations = session.reports.take();
        found.touched = self.touched(&session);
        let outer = |file: &usize| self.index.files[*file].outer.is_some();
        found.foreign = session.touched.iter().any(outer);
        if found.shape == Shape::Open {
            found.balance = balance(&self.index, file);
        }
        found
    }
}

fn is_hidden(component: &ast::Component) -> bool {
    component.attributes.iter().any(|attribute| {
        attribute.name.text == "Hidden"
            && matches!(&attribute.value.kind, ExprKind::Name(name) if name == "true")
    })
}

/// The largest component whose equations are counted.
const COUNTED: usize = 1_000_000;

/// Counts equations and unknowns of a component whose nodes are all connected
/// to the reference, unless it is too large.
fn balance(index: &Index, file: usize) -> Option<isize> {
    let mut session = Session::new(index);
    session.largest = COUNTED;
    let compiled = session.component(file, &Given::default()).ok()?;
    let mut component = session.library.component(compiled.id).clone();
    let grounded = compiled.members.values().flat_map(|member| match &member.binding {
        Binding::Node(node) => std::slice::from_ref(node),
        Binding::Nodes(nodes) => &nodes.items,
        _ => &[],
    });
    let ports =
        grounded.map(|node| Port { child: None, node: NodeRef { node: node.node, member: None } });
    let origin = component.origin.clone();
    component.grounds.extend(ports.map(|port| (port, origin.clone())));
    let grounded = session.library.add(component);
    flat(&mut session, grounded).ok().map(|model| model.balance())
}

fn facts(index: &Index, file: usize) -> Facts {
    let mut session = Session::new(index);
    session.checking = true;
    session.noted = Some(Vec::new());
    let mut found = Facts::default();
    match session.definition(file).map(|(_, definition)| definition) {
        Ok(Definition::Component(_)) => {
            for (name, binding) in elaborate::members(&mut session, file) {
                if let Binding::Value(term) = binding {
                    found.members.insert(name, fact(&term));
                }
            }
        }
        Ok(Definition::Domain(_)) => {
            let domain = session.domain(file);
            for (name, member) in domain.iter().flat_map(|domain| &domain.members) {
                let fact = match member {
                    DomainMember::Value(_, term) => fact(term),
                    DomainMember::Through(_, run) => Fact {
                        unit: run.unit.clone(),
                        size: run.items.dims().to_vec(),
                        value: None,
                    },
                };
                found.members.insert(name.clone(), fact);
            }
        }
        Ok(_) => {
            for item in session.functions_in(file) {
                session.check_function(item);
            }
        }
        Err(_) => return found,
    }
    let noted = session.noted.take().unwrap_or_default();
    let own = noted.into_iter().filter(|(other, ..)| *other == file);
    found.names = own.map(|(_, span, term)| (span, fact(&term))).collect();
    found
}

fn fact(term: &Term) -> Fact {
    let measure = term.known.as_ref().and_then(Value::as_quantity).map(|q| q.measure.unit());
    let unit = match &term.run {
        Some(run) => run.unit.clone(),
        None => measure.cloned(),
    };
    // Expressions are in the unit of `run`, the known value may be in another.
    let known = term.known.as_ref().filter(|known| known.len() <= SHOWN);
    Fact { unit, size: term.dims().to_vec(), value: known.map(written) }
}

/// The most elements of an array that are written out.
const SHOWN: usize = 16;

/// A value as it could stand in a file.
fn written(value: &Value) -> String {
    fn rows<T>(array: &crate::value::Array<T>, item: impl Fn(&T) -> String) -> String {
        if let Some(single) = array.single() {
            return item(single);
        }
        let count = array.dims().first().copied().unwrap_or(0);
        let row = |row: usize| {
            let items = array.items().iter().skip(row).step_by(count.max(1));
            items.map(&item).collect::<Vec<_>>().join(", ")
        };
        let rows: Vec<String> = (0..count).map(row).collect();
        format!("[{}]", rows.join("; "))
    }
    match value {
        Value::Real(quantity) => {
            let numbers = rows(&quantity.values, ToString::to_string);
            match quantity.measure.to_string() {
                unit if unit == "1" => numbers,
                unit => format!("{{{numbers}, '{unit}'}}"),
            }
        }
        Value::Logical(array) => rows(array, ToString::to_string),
        Value::Characters(_) => {
            format!("'{}'", value.as_text().unwrap_or_default().replace('\'', "''"))
        }
        Value::Strings(array) => rows(array, |text| format!("\"{text}\"")),
        Value::Members(array) => {
            rows(array, |member| format!("{}.{}", member.enumeration, member.name))
        }
    }
}
