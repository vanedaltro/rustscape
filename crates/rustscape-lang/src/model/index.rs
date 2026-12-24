//! Finding files and the names they define.
//!
//! A file `motors/dc/brushed.scape` below a root defines `motors.dc.brushed`.
//! Directories may start with `+`, as they do in MATLAB; `+motors` and
//! `motors` are the same namespace.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;

use rustscape_ir::{Diagnostic, Origin, Severity};

use super::foundation;
use super::supply::{Supplied, Supplier};
use crate::spelling::closest;
use crate::syntax::ast::{self, Definition, Name};
use crate::syntax::{Parse, Profile, Span, decode, parse};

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
    /// The definition in another language, if the text is only its outline.
    pub supplied: Option<Supplied>,
}

impl SourceFile {
    /// The part of the qualified name before the last point.
    pub fn namespace(&self) -> Option<&str> {
        self.name.rsplit_once('.').map(|(namespace, _)| namespace)
    }

    /// The last part of the qualified name.
    pub fn short_name(&self) -> &str {
        self.name.rsplit('.').next().unwrap_or(&self.name)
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

/// All files of a project.
#[derive(Debug, Default)]
pub(super) struct Index {
    pub files: Vec<SourceFile>,
    names: BTreeMap<String, Vec<usize>>,
    namespaces: BTreeSet<String>,
    /// Files of other tools that cannot be used here, by qualified name.
    foreign: BTreeMap<String, String>,
    /// The files that were read, each with its qualified name. Roots can
    /// overlap; a file that is reached twice defines its name only once.
    read: BTreeSet<(PathBuf, Vec<String>)>,
    /// Files in other languages with mistakes, by qualified name.
    unread: BTreeMap<String, String>,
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
    /// Reads all roots, then the given texts, then the built-in library.
    pub fn new(
        roots: &[PathBuf],
        texts: &[(String, String)],
        supplier: Option<Arc<dyn Supplier>>,
    ) -> Self {
        let mut index = Self { supplier, ..Self::default() };
        for root in roots {
            index.root(root);
        }
        for (name, text) in texts {
            index.text(name, text, false);
        }
        for (name, text) in foundation::FILES {
            index.text(name, text, true);
        }
        index.namespaces.insert(foundation::ROOT.to_owned());
        index
    }

    /// One text without a library around it.
    pub fn single(path: &str, text: &str) -> Self {
        let mut index = Self::default();
        index.add(path, &["override".to_owned()], text, Profile::Native, false);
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
                self.foreign(&name, path.display().to_string());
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
                Ok(text) => self.add(&shown, &name, text, profile, false),
            },
        }
    }

    /// Adds a text with the path that it would have below a root.
    fn text(&mut self, path: &str, text: &str, builtin: bool) {
        let mut parts: Vec<String> = path
            .split(['/', '\\'])
            .filter(|part| !matches!(*part, "" | "." | ".."))
            .map(|part| part.trim_start_matches('+').to_owned())
            .collect();
        let last = parts.pop().unwrap_or_default();
        let (stem, _) = last.rsplit_once('.').unwrap_or((&last, ""));
        parts.push(stem.to_owned());
        if let Some(supplier) = self.supplier_of(Path::new(&last)) {
            self.supply(path, &parts, supplier.parse(path, text));
            return;
        }
        self.add(path, &parts, text, Profile::of_file(&last).unwrap_or(Profile::Native), builtin);
    }

    fn add(&mut self, path: &str, name: &[String], text: &str, profile: Profile, builtin: bool) {
        let qualified = name.join(".");
        let path_of = Path::new(path);
        let function = path_of.extension().is_some_and(|ending| ending == "m") && !is_class(text);
        if function || is_foreign(path_of) {
            self.foreign(name, path.to_owned());
            return;
        }
        self.namespaces_of(name);
        let parse = parse(path, text, profile);
        let ast = parse.ast();
        self.names.entry(qualified.clone()).or_default().push(self.files.len());
        let (path, supplied) = (path.to_owned(), None);
        self.files.push(SourceFile { parse, ast, name: qualified, path, builtin, supplied });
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
            let ast = parse.ast();
            self.names.entry(name.clone()).or_default().push(self.files.len());
            let (path, supplied) = (path.to_owned(), Some(supplied));
            self.files.push(SourceFile { parse, ast, name, path, builtin: false, supplied });
        }
    }

    /// Remembers a file that cannot be used. Its directories count as
    /// namespaces, so that a message can name the file.
    fn foreign(&mut self, name: &[impl AsRef<str>], path: String) {
        let name: Vec<String> = name.iter().map(|part| part.as_ref().to_owned()).collect();
        self.namespaces_of(&name);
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

    /// Whether a definition or namespace has this qualified name.
    pub fn exists(&self, name: &str) -> bool {
        self.names.contains_key(name) || self.namespaces.contains(name)
    }

    /// The last parts of all names directly in a namespace.
    fn children<'s>(&'s self, namespace: &'s str) -> impl Iterator<Item = &'s str> {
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
                    let file = &self.files[*file];
                    let span =
                        file.ast.definition.as_ref().map_or(file.ast.span, |d| d.name().span);
                    error = error.at(&file.parse.origin(span), "defined here");
                }
                Err(error.help("rename one of them, or remove one of the roots"))
            }
        }
    }

    /// What the imports of a file make a name stand for: different qualified
    /// names, each with the first import that supplies it.
    fn imported<'s>(&self, source: &'s SourceFile, name: &str) -> Vec<(String, &'s ast::Import)> {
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
            return error.help(format!("did you mean `{near}`?"));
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
