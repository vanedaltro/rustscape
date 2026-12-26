//! Finding files and the names they define.
//!
//! A file `motors/dc/brushed.scape` below a root defines `motors.dc.brushed`.
//! Directories may start with `+`, as they do in MATLAB; `+motors` and
//! `motors` are the same namespace.

use std::collections::{BTreeMap, BTreeSet, HashSet};
use std::path::{Path, PathBuf};
use std::sync::{Arc, LazyLock, OnceLock};

use rustscape_ir::{Diagnostic, Guest, Interface, Mechanics, Origin, Severity};

use super::external::{External, ExternalFunction};
use super::hosts::Signature;
use super::supply::{Supplied, Supplier};
use super::{foreign, foundation};
use crate::spelling::closest;
use crate::syntax::ast::{self, Definition, Name};
use crate::syntax::{Parse, Profile, Span, SyntaxKind, decode, parse, parse_generated};

/// Directories below a root that are searched at most.
const DEPTH_LIMIT: usize = 64;

/// A file with a definition.
#[derive(Debug)]
pub(super) struct SourceFile {
    pub parse: Parse,
    pub ast: ast::File,
    /// The qualified name that its place gives it.
    pub name: String,
    /// The name used in messages.
    pub path: String,
    /// Whether it belongs to the built-in library.
    pub builtin: bool,
    /// Which component from outside it stands for.
    pub outer: Option<Outer>,
    /// The functions of an external component.
    pub functions: Arc<[ExternalFunction]>,
    /// The definition in another language, if the text is only its outline.
    pub supplied: Option<Supplied>,
    words: OnceLock<HashSet<Box<str>>>,
}

/// A component that is written in another language.
#[derive(Debug)]
pub(super) struct Outer {
    /// Its front end in [`Index::guests`].
    pub guest: usize,
    /// What it looks like with default values.
    pub interface: Interface,
}

impl SourceFile {
    fn new(path: &str, name: String, text: &str, profile: Profile) -> Self {
        Self::parsed(path, name, parse(path, text, profile))
    }

    fn parsed(path: &str, name: String, parse: Parse) -> Self {
        let (ast, path) = (parse.ast(), path.to_owned());
        let (functions, words) = (Arc::default(), OnceLock::new());
        let (outer, supplied) = (None, None);
        Self { parse, ast, name, path, builtin: false, outer, functions, supplied, words }
    }

    /// All names in the text, whatever they stand for.
    pub fn words(&self) -> &HashSet<Box<str>> {
        self.words.get_or_init(|| {
            let tokens = self.parse.tree().root().tokens();
            let names = tokens.filter(|token| token.kind() == SyntaxKind::Ident);
            names.map(|token| token.text().into()).collect()
        })
    }

    /// The part of the qualified name before the last point.
    pub fn namespace(&self) -> Option<&str> {
        self.name.rsplit_once('.').map(|(namespace, _)| namespace)
    }

    /// The last part of the qualified name.
    pub fn short_name(&self) -> &str {
        self.name.rsplit('.').next().unwrap_or(&self.name)
    }

    /// Where its definition is.
    pub fn defined_at(&self) -> Origin {
        if let Some(outer) = &self.outer {
            return outer.interface.origin.clone();
        }
        let span = self.ast.definition.as_ref().map_or(self.ast.span, |d| d.name().span);
        self.parse.origin(span)
    }

    /// An error that points at a part of this file.
    pub fn error(
        &self,
        code: &'static str,
        span: Span,
        message: impl Into<String>,
        label: impl Into<String>,
    ) -> Diagnostic {
        Diagnostic::error(code, message)
            .at(&self.parse.origin(span), label)
            .with_excerpt(self.parse.line(span))
    }
}

/// What a name stands for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Target {
    /// The main definition of a file.
    File(usize),
    /// A function or an enumeration that only its own file can use.
    Local,
    /// A namespace.
    Namespace,
}

/// A name that was found.
#[derive(Debug, Clone, Copy)]
pub(super) struct Found {
    pub target: Target,
    /// How many parts of the path name it. The others are for whoever asked,
    /// such as the member of an enumeration.
    pub used: usize,
}

/// A file that was looked at.
#[derive(Debug, Clone)]
pub(super) enum Entry {
    /// The parts of its qualified name, and what is in it.
    Model(Vec<String>, Arc<SourceFile>),
    /// A file of another tool, with the parts of its qualified name.
    Foreign(Vec<String>),
}

impl Entry {
    /// Reads a text that defines the name `name`.
    pub fn new(path: &str, name: &[String], text: &str, profile: Profile) -> Self {
        let path_of = Path::new(path);
        let function = path_of.extension().is_some_and(|ending| ending == "m") && !is_class(text);
        if function || is_foreign(path_of) {
            return Self::Foreign(name.to_vec());
        }
        let file = SourceFile::new(path, name.join("."), text, profile);
        Self::Model(name.to_vec(), Arc::new(file))
    }
}

/// The files of the built-in library, which never change.
static BUILTIN: LazyLock<Vec<(Vec<String>, Arc<SourceFile>)>> = LazyLock::new(|| {
    let read = |(path, text): &(&str, &str)| {
        let (name, profile) = place(path);
        let file = SourceFile::new(path, name.join("."), text, profile);
        (name, Arc::new(SourceFile { builtin: true, ..file }))
    };
    foundation::FILES.iter().map(read).collect()
});

/// The qualified name and the profile of a file with this path below a root.
pub(super) fn place(path: &str) -> (Vec<String>, Profile) {
    let mut parts: Vec<String> = path
        .split(['/', '\\'])
        .filter(|part| !matches!(*part, "" | "." | ".."))
        .map(|part| part.trim_start_matches('+').to_owned())
        .collect();
    let last = parts.pop().unwrap_or_default();
    let (stem, _) = last.rsplit_once('.').unwrap_or((&last, ""));
    parts.push(stem.to_owned());
    (parts, Profile::of_file(&last).unwrap_or(Profile::Native))
}

/// The part of the path of a text that names it. Below a directory of the
/// project it counts from there. Elsewhere all of a relative path counts, but only
/// the file of an absolute one.
fn below<'a>(roots: &[PathBuf], path: &'a str) -> &'a str {
    // `./robots` and `robots` are one directory.
    let own = Path::new(path);
    let own = own.strip_prefix(".").unwrap_or(own);
    let inner = roots.iter().filter_map(|root| {
        let root = root.strip_prefix(".").unwrap_or(root);
        own.strip_prefix(root).ok()
    });
    let inner = inner.filter(|inner| !inner.as_os_str().is_empty());
    let name = own.file_name().filter(|_| own.is_absolute()).map(Path::new);
    inner.chain(name).find_map(Path::to_str).unwrap_or(path)
}

/// All files of a project.
#[derive(Debug, Clone, Default)]
pub(super) struct Index {
    pub files: Vec<Arc<SourceFile>>,
    /// The front ends for other languages.
    pub guests: Vec<Arc<dyn Guest>>,
    /// Functions of the program.
    pub hosts: Vec<Signature>,
    /// Entries of a workspace that come first in `files`, in the order of paths.
    own: usize,
    circles: OnceLock<Vec<Diagnostic>>,
    /// While a directory is only searched: what was found.
    scanned: Option<BTreeMap<String, Entry>>,
    names: BTreeMap<String, Vec<usize>>,
    namespaces: BTreeSet<String>,
    /// Files of other tools that cannot be used here, by qualified name.
    foreign: BTreeMap<String, String>,
    /// The files that were read, each with its qualified name. Roots can
    /// overlap; a file that is reached twice defines its name only once.
    read: BTreeSet<(PathBuf, Vec<String>)>,
    /// Files in other languages with mistakes, by qualified name.
    unread: BTreeMap<String, String>,
    /// What knows the words for mechanisms.
    pub mechanics: Option<Arc<dyn Mechanics>>,
    /// Reads files in other languages.
    supplier: Option<Arc<dyn Supplier>>,
    /// What went wrong while reading.
    pub problems: Vec<Diagnostic>,
}

/// Whether a file is a block diagram or protected, by its ending.
fn is_foreign(path: &Path) -> bool {
    let ending = path.extension().and_then(|ending| ending.to_str()).unwrap_or_default();
    ["mdl", "mdlp", "p", "slx", "slxp", "sscp"].contains(&ending)
}

fn unreadable(path: &str, error: &std::io::Error) -> Diagnostic {
    let origin = Origin::Source { file: path.into(), line: 1, column: 1 };
    Diagnostic::error("unreadable", format!("cannot read `{path}`: {error}"))
        .at(&origin, "this file or directory")
}

impl Index {
    /// Reads all roots, then the given texts and external components, then the
    /// built-in library, then what other languages supply.
    pub fn new(
        roots: &[PathBuf],
        texts: &[(String, String)],
        externals: &[External],
        guests: &[Arc<dyn Guest>],
        supplier: Option<Arc<dyn Supplier>>,
    ) -> Self {
        let mut index = Self { supplier, ..Self::default() };
        for root in roots {
            index.root(root);
        }
        for (name, text) in texts {
            let (parts, profile) = place(below(roots, name));
            if let Some(supplier) = index.supplier_of(Path::new(name)) {
                index.supply(name, &parts, supplier.parse(name, text));
            } else {
                index.add(name, &parts, text, profile);
            }
        }
        for external in externals {
            index.external(external);
        }
        index.builtin();
        for guest in guests {
            let (files, problems) = guest_files(index.guests.len(), &**guest);
            index.guest(Arc::clone(guest), files);
            index.problems.extend(problems);
        }
        index
    }

    /// An index of files that were read before, in the order of their paths,
    /// and of the built-in library. Guests are still to be added.
    pub fn assemble(entries: &BTreeMap<String, Entry>) -> Self {
        let mut index = Self::default();
        for (path, entry) in entries {
            index.enter(path, entry.clone());
        }
        index.own = index.files.len();
        index.builtin();
        index
    }

    /// The same files with another text in one that the user wrote.
    pub fn with_text(&self, path: &str, text: &str) -> Option<Self> {
        let is_it = |file: &Arc<SourceFile>| {
            file.path == path && !file.builtin && file.outer.is_none() && file.supplied.is_none()
        };
        let position = self.files.iter().position(is_it)?;
        let old = &self.files[position];
        let file = SourceFile::new(path, old.name.clone(), text, old.parse.profile());
        let mut index = Self { circles: OnceLock::new(), ..self.clone() };
        index.files[position] = Arc::new(file);
        Some(index)
    }

    fn builtin(&mut self) {
        for (name, file) in &*BUILTIN {
            self.push(name, Arc::clone(file));
        }
        self.namespaces.insert(foundation::ROOT.to_owned());
    }

    /// Adds a component that a program describes.
    pub fn external(&mut self, External { name, path, text, functions }: &External) {
        let parts: Vec<String> = name.split('.').map(str::to_owned).collect();
        let file = SourceFile::parsed(path, name.clone(), parse_generated(path, text));
        self.push(&parts, Arc::new(SourceFile { functions: Arc::clone(functions), ..file }));
    }

    /// Adds the components of another language, whose names are at the root.
    pub fn guest(&mut self, guest: Arc<dyn Guest>, files: Vec<Arc<SourceFile>>) {
        self.guests.push(guest);
        for file in files {
            self.names.entry(file.name.clone()).or_default().push(self.files.len());
            self.files.push(file);
        }
    }

    /// One text without a library around it.
    pub fn single(path: &str, text: &str) -> Self {
        let mut index = Self::default();
        index.add(path, &["override".to_owned()], text, Profile::Native);
        index
    }

    fn root(&mut self, root: &Path) {
        if root.is_file() {
            self.file(root, &[]);
        } else {
            let mut open = Vec::new();
            self.directory(root, &mut Vec::new(), &mut open);
        }
    }

    /// Reads a directory in alphabetical order. `open` holds the directories
    /// around it, so that links cannot lead in circles.
    fn directory(&mut self, path: &Path, namespace: &mut Vec<String>, open: &mut Vec<PathBuf>) {
        let entries = std::fs::canonicalize(path).and_then(|real| {
            let circle = open.contains(&real) || open.len() >= DEPTH_LIMIT;
            open.push(real);
            if circle { Ok(Vec::new()) } else { std::fs::read_dir(path)?.collect() }
        });
        let mut entries: Vec<std::fs::DirEntry> = match entries {
            Ok(entries) => entries,
            Err(error) => {
                self.problems.push(unreadable(&path.display().to_string(), &error));
                return;
            }
        };
        entries.sort_by_key(std::fs::DirEntry::file_name);
        for entry in entries {
            let (path, name) = (entry.path(), entry.file_name());
            let name = name.to_string_lossy();
            if name.starts_with('.') {
                continue;
            }
            if path.is_dir() {
                namespace.push(name.trim_start_matches('+').to_owned());
                self.directory(&path, namespace, open);
                namespace.pop();
            } else if Profile::of_file(&path).is_some() || self.supplier_of(&path).is_some() {
                self.file(&path, namespace);
            } else if is_foreign(&path) {
                let stem = path.file_stem().unwrap_or_default().to_string_lossy();
                let parts = namespace.iter().map(String::as_str).chain([&*stem]);
                let name = parts.collect::<Vec<_>>();
                let name: Vec<String> = name.into_iter().map(ToOwned::to_owned).collect();
                self.enter(&path.display().to_string(), Entry::Foreign(name));
            }
        }
        open.pop();
    }

    fn file(&mut self, path: &Path, namespace: &[String]) {
        let shown = path.display().to_string();
        let stem = path.file_stem().unwrap_or_default().to_string_lossy();
        let mut name = namespace.to_vec();
        name.push(stem.into_owned());
        let real = std::fs::canonicalize(path).unwrap_or_else(|_| path.to_owned());
        if !self.read.insert((real, name.clone())) {
            return;
        }
        if let Some(supplier) = self.supplier_of(path) {
            self.supply(&shown, &name, supplier.open(path));
            return;
        }
        let Some(profile) = Profile::of_file(path) else {
            self.problems.push(
                Diagnostic::error("unreadable", format!("`{shown}` is not a model file"))
                    .help("model files end in `.scape` or `.ssc`"),
            );
            return;
        };
        match std::fs::read(path) {
            Err(error) => self.problems.push(unreadable(&shown, &error)),
            Ok(bytes) => match decode(&shown, &bytes) {
                Err(problem) => self.problems.push(problem),
                Ok(text) => self.add(&shown, &name, text, profile),
            },
        }
    }

    fn add(&mut self, path: &str, name: &[String], text: &str, profile: Profile) {
        self.enter(path, Entry::new(path, name, text, profile));
    }

    fn enter(&mut self, path: &str, entry: Entry) {
        if let Some(scanned) = &mut self.scanned {
            scanned.insert(path.to_owned(), entry);
            return;
        }
        match entry {
            Entry::Foreign(name) => self.foreign(&name, path.to_owned()),
            Entry::Model(name, file) => self.push(&name, file),
        }
    }

    fn push(&mut self, name: &[String], file: Arc<SourceFile>) {
        self.namespaces_of(name);
        self.names.entry(file.name.clone()).or_default().push(self.files.len());
        self.files.push(file);
    }

    fn supplier_of(&self, path: &Path) -> Option<Arc<dyn Supplier>> {
        self.supplier.as_ref().filter(|supplier| supplier.reads(path)).cloned()
    }

    /// Adds what a file in another language defines. The file is a namespace.
    fn supply(
        &mut self,
        path: &str,
        name: &[String],
        found: Result<Vec<Supplied>, Vec<Diagnostic>>,
    ) {
        let list = found.unwrap_or_else(|mut problems| {
            self.problems.append(&mut problems);
            // It may have been needed, so its name must not be unknown.
            self.namespaces.insert(name.join("."));
            self.unread.insert(name.join("."), path.to_owned());
            Vec::new()
        });
        for supplied in list {
            let mut name = name.to_vec();
            name.push(supplied.name.clone());
            self.namespaces_of(&name);
            let name = name.join(".");
            let line = Diagnostic::error("", "").at(&supplied.origin, "");
            let line = supplied.source.explain(line).excerpt.unwrap_or_default().to_string();
            let parse = parse(path, &supplied.outline(), Profile::Native);
            let parse = parse.instead_of(supplied.origin.clone(), line);
            let file = SourceFile::parsed(path, name.clone(), parse);
            self.names.entry(name).or_default().push(self.files.len());
            self.files.push(Arc::new(SourceFile { supplied: Some(supplied), ..file }));
        }
    }

    /// Remembers a file that cannot be used. Its directories count as
    /// namespaces, so that a message can name the file.
    fn foreign(&mut self, name: &[String], path: String) {
        self.namespaces_of(name);
        self.foreign.insert(name.join("."), path);
    }

    fn namespaces_of(&mut self, name: &[String]) {
        for end in 1..name.len() {
            self.namespaces.insert(name[..end].join("."));
        }
    }

    /// All qualified names with their files.
    pub fn names(&self) -> impl Iterator<Item = (&str, &[usize])> {
        self.names.iter().map(|(name, files)| (name.as_str(), files.as_slice()))
    }

    /// The files that define a qualified name.
    pub fn named(&self, name: &str) -> &[usize] {
        self.names.get(name).map_or(&[], Vec::as_slice)
    }

    /// The position of a file, if this index was made by [`Index::assemble`].
    pub fn position(&self, path: &str) -> Option<usize> {
        let own = self.files[..self.own].binary_search_by(|file| file.path.as_str().cmp(path));
        own.ok().or_else(|| {
            let others = self.files[self.own..].iter().position(|file| file.path == path);
            others.map(|position| position + self.own)
        })
    }

    pub fn namespaces(&self) -> impl Iterator<Item = &str> {
        self.namespaces.iter().map(String::as_str)
    }

    pub fn foreign_names(&self) -> impl Iterator<Item = &str> {
        self.foreign.keys().map(String::as_str)
    }

    /// Like [`Index::cyclic_imports`], but only searched for once.
    pub fn circles(&self) -> &[Diagnostic] {
        self.circles.get_or_init(|| self.cyclic_imports())
    }

    pub fn is_namespace(&self, name: &str) -> bool {
        self.namespaces.contains(name)
    }

    /// Whether a definition or namespace has this qualified name.
    pub fn exists(&self, name: &str) -> bool {
        self.names.contains_key(name) || self.namespaces.contains(name)
    }

    /// The last parts of all names directly in a namespace.
    pub fn children<'s>(&'s self, namespace: &'s str) -> impl Iterator<Item = &'s str> {
        let names = self.names.keys().chain(&self.namespaces);
        names.filter_map(move |name| match name.rsplit_once('.') {
            Some((parent, last)) => (parent == namespace).then_some(last),
            None => namespace.is_empty().then_some(name.as_str()),
        })
    }

    /// Adds the source line to a message that has a place in one of the files.
    pub fn with_line(&self, diagnostic: Diagnostic) -> Diagnostic {
        let Some((Origin::Source { file, line, .. }, _)) = diagnostic.labels.first() else {
            return diagnostic;
        };
        if diagnostic.excerpt.is_some() {
            return diagnostic;
        }
        let mut own = self.files.iter().filter(|source| source.supplied.is_none());
        if let Some(source) = own.find(|source| *source.path == **file) {
            let text = source.parse.line_number(*line).to_owned();
            return diagnostic.with_excerpt(text);
        }
        let diagnostic =
            self.guests.iter().fold(diagnostic, |message, guest| guest.with_line(message));
        if diagnostic.excerpt.is_some() {
            return diagnostic;
        }
        // Files in other languages can include others.
        self.files.iter().filter_map(|source| source.supplied.as_ref()).fold(
            diagnostic,
            |message, supplied| {
                if message.excerpt.is_some() { message } else { supplied.source.explain(message) }
            },
        )
    }

    /// Finds what a path means in a file.
    ///
    /// The first name is looked up among what the file defines for itself,
    /// then among its imports, then among the names at the root. The others
    /// follow from there.
    pub fn resolve(&self, file: usize, path: &ast::Path) -> Result<Found, Diagnostic> {
        let source = &self.files[file];
        let Some(first) = path.names.first() else {
            return Err(source.error("unknown-name", path.span, "a name is missing", "here"));
        };
        if locals(&source.ast).any(|name| name.text == first.text) {
            return Ok(Found { target: Target::Local, used: 1 });
        }
        let imported = self.imported(source, &first.text);
        let start = match imported.as_slice() {
            [] if self.exists(&first.text) => first.text.clone(),
            [] => return Err(self.unknown(source, first)),
            // A library that grows must not quietly replace a file of the user.
            [(name, import)] if import.wildcard && self.other_root(file, &first.text, name) => {
                let message = format!("`{}` is ambiguous", first.text);
                return Err(source
                    .error("ambiguous-name", first.span, message, "used here")
                    .at(&source.parse.origin(import.span), format!("may be `{name}`"))
                    .help(format!(
                        "`{0}` is also defined at the root of the names; for `{name}`, write the \
                         full name, and for the other one rename it or do not import `*`",
                        first.text
                    )));
            }
            [(name, _)] => name.clone(),
            [(a, a_at), (b, b_at), ..] => {
                let message = format!("`{}` is ambiguous", first.text);
                return Err(source
                    .error("ambiguous-name", first.span, message, "used here")
                    .at(&source.parse.origin(a_at.span), format!("may be `{a}`"))
                    .at(&source.parse.origin(b_at.span), format!("may be `{b}`"))
                    .help("write the full name"));
            }
        };
        self.descend(source, start, path)
    }

    /// Whether a name at the root means something else than what an import of
    /// `file` supplies. A definition does not mean itself.
    fn other_root(&self, file: usize, name: &str, imported: &str) -> bool {
        let itself = self.names.get(name).is_some_and(|files| files.as_slice() == [file]);
        name != imported && !itself && self.exists(name)
    }

    /// Follows the names after the first one.
    fn descend(
        &self,
        source: &SourceFile,
        start: String,
        path: &ast::Path,
    ) -> Result<Found, Diagnostic> {
        let mut name = start;
        let mut used = 1;
        while let Some(next) = path.names.get(used) {
            let longer = format!("{name}.{}", next.text);
            if self.exists(&longer) {
                (name, used) = (longer, used + 1);
            } else if self.names.contains_key(&name) {
                break;
            } else {
                return Err(self.missing(source, &name, next));
            }
        }
        match self.names.get(&name).map(Vec::as_slice) {
            None if self.exists(&name) => Ok(Found { target: Target::Namespace, used }),
            // An import that leads nowhere.
            None => Err(self.unknown(source, &path.names[0])),
            Some([one]) => Ok(Found { target: Target::File(*one), used }),
            Some(several) => {
                let message = format!("`{name}` is defined in several files");
                let mut error = source.error("ambiguous-name", path.span, message, "used here");
                for file in several {
                    error = error.at(&self.files[*file].defined_at(), "defined here");
                }
                Err(error.help("rename one of them, or remove one of the roots"))
            }
        }
    }

    /// What the imports of a file make a name stand for: different qualified
    /// names, each with the first import that supplies it.
    pub fn imported<'s>(
        &self,
        source: &'s SourceFile,
        name: &str,
    ) -> Vec<(String, &'s ast::Import)> {
        let mut found: Vec<(String, &ast::Import)> = Vec::new();
        for import in &source.ast.imports {
            let qualified = if import.wildcard {
                let member = format!("{}.{name}", import.path.text());
                if !self.exists(&member) {
                    continue;
                }
                member
            } else if import
                .alias
                .as_ref()
                .or(import.path.names.last())
                .is_some_and(|n| n.text == name)
            {
                import.path.text()
            } else {
                continue;
            };
            if !found.iter().any(|(other, _)| *other == qualified) {
                found.push((qualified, import));
            }
        }
        found
    }

    /// A first name that means nothing.
    fn unknown(&self, source: &SourceFile, name: &Name) -> Diagnostic {
        let text = &name.text;
        let error = source.error(
            "unknown-name",
            name.span,
            format!("nothing is called `{text}` here"),
            "is not known",
        );
        // Files next to each other do not see each other without a full name.
        if let Some(near) = source.namespace().map(|namespace| format!("{namespace}.{text}"))
            && self.exists(&near)
        {
            return error.help(format!("write `{near}`, or import it"));
        }
        let places = source.ast.imports.iter().filter_map(|import| {
            let last = import.alias.as_ref().or(import.path.names.last());
            if import.wildcard {
                Some(format!("{}.{text}", import.path.text()))
            } else {
                last.is_some_and(|last| last.text == *text).then(|| import.path.text())
            }
        });
        let near = source.namespace().map(|namespace| format!("{namespace}.{text}"));
        let mut places = places.chain([text.clone()]).chain(near);
        if let Some(help) = places.find_map(|name| self.about_foreign(&name)) {
            return error.help(help);
        }
        let imported = source.ast.imports.iter().filter(|import| !import.wildcard);
        let imported = imported.filter_map(|i| i.alias.as_ref().or(i.path.names.last()));
        let candidates = imported.map(|name| name.text.as_str()).chain(self.children(""));
        if let Some(near) = closest(text, candidates) {
            return error.help(if self.is_unusable(near) {
                format!(
                    "the part `{near}` cannot be used by this name, which has another meaning; \
                     give it another one in its own file"
                )
            } else {
                format!("did you mean `{near}`?")
            });
        }
        // It may be something that the library should supply.
        let library = source.ast.imports.iter().filter(|import| import.wildcard).find(|import| {
            import.path.names.first().is_some_and(|name| name.text == foundation::ROOT)
        });
        match library {
            Some(import) => {
                let path = import.path.text();
                error.help(format!("if it is `{path}.{text}`, that is not available yet"))
            }
            None => error,
        }
    }

    /// Why a name does not work if a file of another tool has it.
    pub fn about_foreign(&self, name: &str) -> Option<String> {
        let file = self.foreign.get(name)?;
        let kind = if is_foreign(Path::new(file)) {
            "is a block diagram or a protected file"
        } else {
            "is a MATLAB function"
        };
        Some(format!("`{file}` {kind}, which cannot be used; see `docs/compatibility.md`"))
    }

    /// A name that a namespace does not have.
    fn missing(&self, source: &SourceFile, namespace: &str, name: &Name) -> Diagnostic {
        let full = format!("{namespace}.{}", name.text);
        let near = closest(&name.text, self.children(namespace));
        let error = if matches!(
            namespace.split('.').next(),
            Some(foundation::ROOT | foundation::OPTIONS)
        ) {
            source.error(
                "not-available",
                name.span,
                format!("`{full}` is not available yet"),
                "is not in the built-in library",
            )
        } else {
            let message = format!("`{namespace}` has no `{}`", name.text);
            source.error("unknown-name", name.span, message, "is not known")
        };
        if let Some(file) = self.unread.get(namespace) {
            return error.help(format!("`{file}` has mistakes; correct them first"));
        }
        match (self.about_foreign(&full), near) {
            (Some(help), _) => error.help(help),
            (None, Some(near)) => error.help(format!("did you mean `{near}`?")),
            (None, None) => error,
        }
    }

    /// Checks what can be said about a file without looking at others: its
    /// syntax, its name and its place.
    pub fn check_file(&self, file: usize) -> Vec<Diagnostic> {
        let source = &self.files[file];
        let mut found = source.parse.diagnostics();
        if !source.parse.is_valid() {
            found.extend(self.reserved_parts(source));
        }
        if let Some(definition) = &source.ast.definition {
            let name = definition.name();
            let expected = source.short_name();
            if name.text != expected && !name.text.is_empty() {
                let message = format!("`{}` is defined in a file named `{expected}`", name.text);
                found.push(
                    source
                        .error("file-name", name.span, message, "differs from the file name")
                        .help(format!("rename the file or the definition to `{expected}`")),
                );
            }
        }
        for import in &source.ast.imports {
            found.extend(self.check_import(source, import));
        }
        found
    }

    /// Uses of parts of other languages whose names are words of this one, such
    /// as a robot with the name `end`. The mistakes in the syntax to which they
    /// lead do not show the reason.
    fn reserved_parts(&self, source: &SourceFile) -> Vec<Diagnostic> {
        let text = source.parse.tree().source();
        let word = |c: char| c.is_alphanumeric() || c == '_';
        let mut found = Vec::new();
        for (line, start) in text.split_inclusive('\n').scan(0, |next, line| {
            let start = *next;
            *next += line.len();
            Some((line, start))
        }) {
            let code = line.split('%').next().unwrap_or_default();
            let Some((left, right)) = code.split_once('=') else { continue };
            // Only a declaration has nothing but a name on its left.
            let left = left.trim();
            let name = right.trim_start();
            let place = start + code.len() - name.len();
            let name = &name[..name.find(|c| !word(c)).unwrap_or(name.len())];
            if left.is_empty() || !left.chars().all(word) || !self.is_unusable(name) {
                continue;
            }
            let span = Span::new(place, place + name.len());
            let message = format!("the part `{name}` cannot be used by this name");
            let label = "has another meaning in this language";
            let mut error = source.error("reserved-name", span, message, label);
            for own in self.names.get(name).into_iter().flatten() {
                if let Some(outer) = &self.files[*own].outer {
                    error = error.at(&outer.interface.origin, "is declared here");
                }
            }
            found.push(error.help("give the part another name in its own file"));
        }
        found
    }

    /// Whether only parts of other languages have a name, which cannot be
    /// written in this one.
    fn is_unusable(&self, name: &str) -> bool {
        let files = self.names.get(name).map_or(&[][..], Vec::as_slice);
        let outside = |file: &usize| {
            let file = &self.files[*file];
            file.outer.is_some() && file.ast.definition.is_none()
        };
        !files.is_empty() && files.iter().all(outside)
    }

    fn check_import(&self, source: &SourceFile, import: &ast::Import) -> Option<Diagnostic> {
        let mut name = String::new();
        for part in &import.path.names {
            let longer =
                if name.is_empty() { part.text.clone() } else { format!("{name}.{}", part.text) };
            if part.text.is_empty() {
                return None;
            }
            if !self.exists(&longer) {
                return Some(if name.is_empty() {
                    let error = self.unknown(source, part);
                    if error.help.is_some() {
                        error
                    } else {
                        error.help("an import starts at a root")
                    }
                } else {
                    self.missing(source, &name, part)
                });
            }
            name = longer;
        }
        if import.wildcard && !self.namespaces.contains(&name) {
            let message = format!("`{name}` is not a namespace");
            return Some(
                source
                    .error("unknown-name", import.path.span, message, "has nothing to import")
                    .help(format!("write `import {name}`")),
            );
        }
        None
    }

    /// Finds files that import each other. That works, but is worth knowing,
    /// because neither can be used without the other.
    pub fn cyclic_imports(&self) -> Vec<Diagnostic> {
        let targets = |file: usize| {
            let imports = self.files[file].ast.imports.iter().filter(|import| !import.wildcard);
            imports.filter_map(|import| match self.names.get(&import.path.text())?.as_slice() {
                [one] => Some((*one, import)),
                _ => None,
            })
        };
        let mut notes = Vec::new();
        for start in 0..self.files.len() {
            // Shortest way back, by breadth-first search.
            let mut from: BTreeMap<usize, usize> = BTreeMap::new();
            let mut queue = std::collections::VecDeque::from([start]);
            'search: while let Some(file) = queue.pop_front() {
                for (next, _) in targets(file) {
                    if let std::collections::btree_map::Entry::Vacant(entry) = from.entry(next) {
                        entry.insert(file);
                        queue.push_back(next);
                    }
                    if next == start {
                        break 'search;
                    }
                }
            }
            if !from.contains_key(&start) {
                continue;
            }
            let mut circle = vec![start];
            let mut file = from[&start];
            while file != start {
                circle.push(file);
                file = from[&file];
            }
            // Each circle is reported at its first file only.
            if circle.iter().any(|file| *file < start) {
                continue;
            }
            circle.reverse();
            circle.rotate_right(1);
            notes.push(self.circle_note(&circle, targets));
        }
        notes
    }

    fn circle_note<'s, I>(&'s self, circle: &[usize], targets: impl Fn(usize) -> I) -> Diagnostic
    where
        I: Iterator<Item = (usize, &'s ast::Import)>,
    {
        let mut names: Vec<&str> =
            circle.iter().map(|file| self.files[*file].name.as_str()).collect();
        names.push(names[0]);
        let message = format!("these files import each other: `{}`", names.join("` -> `"));
        let mut note = Diagnostic::new(Severity::Note, message).with_code("cyclic-import");
        for (position, file) in circle.iter().enumerate() {
            let next = circle[(position + 1) % circle.len()];
            let import =
                targets(*file).find(|(target, _)| *target == next).map(|(_, import)| import);
            if let Some(import) = import {
                let origin = self.files[*file].parse.origin(import.span);
                note = note.at(&origin, format!("imports `{}`", self.files[next].name));
            }
        }
        self.with_line(note)
    }
}

/// Reads all model files below some roots, by their paths, and what is wrong
/// with those that cannot be read.
pub(super) fn scan(roots: &[PathBuf]) -> (BTreeMap<String, Entry>, BTreeMap<String, Diagnostic>) {
    let mut index = Index { scanned: Some(BTreeMap::new()), ..Index::default() };
    for root in roots {
        index.root(root);
    }
    let path = |problem: &Diagnostic| match problem.labels.first() {
        Some((Origin::Source { file, .. }, _)) => file.to_string(),
        _ => String::new(),
    };
    let problems = index.problems.into_iter().map(|problem| (path(&problem), problem));
    (index.scanned.unwrap_or_default(), problems.collect())
}

/// The files that stand for the components of another language.
pub(super) fn guest_files(
    position: usize,
    guest: &dyn Guest,
) -> (Vec<Arc<SourceFile>>, Vec<Diagnostic>) {
    let file = |interface: Interface| {
        // Others can still be the whole model.
        let text = foreign::stand_in(&interface).unwrap_or_default();
        // No file has this name, so no message is about this text.
        let path = format!("<{}>", interface.name);
        let file = SourceFile::new(&path, interface.name.clone(), &text, Profile::Native);
        Arc::new(SourceFile { outer: Some(Outer { guest: position, interface }), ..file })
    };
    match guest.interfaces() {
        Ok(interfaces) => (interfaces.into_iter().map(file).collect(), Vec::new()),
        Err(problems) => (Vec::new(), problems),
    }
}

/// The names that a file defines only for itself.
fn locals(file: &ast::File) -> impl Iterator<Item = &Name> {
    let functions = file.functions.iter().map(|function| &function.name);
    functions.chain(file.enumerations.iter().map(|enumeration| &enumeration.name))
}

/// Whether a MATLAB file defines a class, the only kind that is read.
fn is_class(text: &str) -> bool {
    let mut nesting = 0_usize;
    for line in text.trim_start_matches('\u{feff}').lines().map(str::trim) {
        match line {
            "%{" => nesting += 1,
            "%}" => nesting = nesting.saturating_sub(1),
            _ if nesting > 0 || line.is_empty() || line.starts_with('%') => {}
            _ => return line.starts_with("classdef"),
        }
    }
    false
}

/// What a definition is, for messages.
pub(super) fn kind(definition: &Definition) -> &'static str {
    match definition {
        Definition::Component(_) => "a component",
        Definition::Domain(_) => "a domain",
        Definition::Function(_) => "a function",
        Definition::Enumeration(_) => "an enumeration",
    }
}
