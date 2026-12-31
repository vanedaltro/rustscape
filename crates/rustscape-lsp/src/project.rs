//! The project that is open in the editor: what is written in it now, what is
//! known about it, and what still has to be found out.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Component, Path, PathBuf};
use std::sync::Arc;

use rustscape::language::model::{Shape, Workspace};
use rustscape::language::syntax::decode;
use rustscape::osdi::Devices;
use rustscape::session::Netlist;
use rustscape::step::Vocabulary;
use rustscape::{Diagnostic, Guest, Origin, Severity};
use serde_json::Value;

use crate::bench::{is_stored, is_test};
use crate::jobs::{Done, Job, LARGEST, Read, Reading, WHOLE};
use crate::parts::{Parts, Unit};
use crate::report::Reporter;
use crate::snapshot::{JOINED, Snapshot, is_file, is_part, is_program, is_scape, path_in};
use crate::text::Text;
use crate::verilog::Verilog;

/// How deep directories are searched for programs.
const DEPTH: usize = 64;

/// Where the files of a project are.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Settings {
    /// Directories whose files define the names of the project.
    pub roots: Vec<PathBuf>,
    /// Directories with definitions that it uses, and with files that programs
    /// include.
    pub libraries: Vec<PathBuf>,
    /// Programs in Verilog-A whose modules components in Scape use.
    pub verilog: Vec<PathBuf>,
    /// Domains for nets of disciplines.
    pub disciplines: Vec<(String, String)>,
    /// Descriptions of robots.
    pub robots: Vec<PathBuf>,
    /// The folder with the files of their meshes, which are left out without it.
    pub meshes: Option<PathBuf>,
    /// Simulation units.
    pub units: Vec<Unit>,
}

impl Settings {
    /// The files of robots, units and netlists.
    fn others(&self) -> impl Iterator<Item = &Path> {
        let units = self.units.iter().map(|unit| &unit.path);
        let netlists = self.libraries.iter().filter(|path| Netlist::is_netlist(path));
        self.robots.iter().chain(units).chain(netlists).map(PathBuf::as_path)
    }

    /// Reads the settings of an editor, where paths can begin at the first
    /// folder. Without roots, all folders are roots.
    #[must_use]
    pub fn read(value: &Value, folders: &[PathBuf]) -> Self {
        let base = folders.first().cloned().unwrap_or_default();
        let texts = |name: &str| {
            let list = value.get(name).and_then(Value::as_array).into_iter().flatten();
            list.filter_map(Value::as_str)
        };
        // The settings can come with a folder. Reading a device or a pipe could
        // take for ever.
        let has_end = |path: &PathBuf| {
            std::fs::metadata(path).map_or(true, |own| own.is_file() || own.is_dir())
        };
        let paths = |name: &str| -> Vec<PathBuf> {
            texts(name).map(|path| tidy(&base.join(path))).filter(has_end).collect()
        };
        let meshes = value.get("meshes").and_then(Value::as_str).filter(|path| !path.is_empty());
        let unit = |text: &str| {
            let unit = Unit::read(text, &base);
            Unit { path: tidy(&unit.path), ..unit }
        };
        let roots = paths("roots");
        let pairs = value.get("disciplines").and_then(Value::as_object).into_iter().flatten();
        let pairs = pairs.filter_map(|(name, domain)| Some((name.clone(), domain.as_str()?)));
        Self {
            roots: if roots.is_empty() { folders.to_vec() } else { roots },
            libraries: paths("libraries"),
            verilog: paths("verilog"),
            disciplines: pairs.map(|(name, domain)| (name, domain.to_owned())).collect(),
            robots: paths("robots"),
            meshes: meshes.map(|path| tidy(&base.join(path))),
            units: texts("units").map(unit).filter(|unit| has_end(&unit.path)).collect(),
        }
    }
}

/// A path without `.` and `..`, which editors do not write either.
fn tidy(path: &Path) -> PathBuf {
    let mut result = PathBuf::new();
    for part in path.components() {
        match part {
            Component::CurDir => {}
            Component::ParentDir if result.file_name().is_some() => drop(result.pop()),
            other => result.push(other),
        }
    }
    result
}

/// Everything about the open project.
#[derive(Debug, Default)]
pub struct Project {
    settings: Settings,
    /// How often all files were read. The numbers of results begin anew with it,
    /// so the result of a job counts only if this is still the same.
    pub loads: u64,
    /// How often a model, a stored curve or a package has changed. What tests found
    /// before is old then.
    pub edits: u64,
    /// The files with all changes.
    pub files: Snapshot,
    /// The texts in the editor, which count more than the stored ones.
    open: BTreeMap<String, Text>,
    /// Programs that have to be read again, with the number of the change.
    stale: BTreeMap<String, u64>,
    changes: u64,
    /// The mistakes in each program.
    programs: BTreeMap<String, Vec<Diagnostic>>,
    /// The mistakes that show only in complete models, with the number of the
    /// result to which they belong.
    wholes: BTreeMap<String, (u64, Vec<Diagnostic>)>,
    /// Compiled models that somebody named when the server started.
    compiled: Devices,
    /// The parts that no text defines.
    parts: Parts,
    /// Files that cannot be read as text.
    unreadable: BTreeMap<String, Diagnostic>,
    /// Jobs that the engine itself could not do. They wait for a change.
    failed: BTreeSet<String>,
}

/// Whether a path is that of a file that directories are searched for.
fn is_model(path: &str) -> bool {
    is_scape(path) || is_program(path)
}

/// Whether the results of tests can depend on a file.
fn matters(path: &str) -> bool {
    let name = Path::new(path).file_name().map(std::ffi::OsStr::to_string_lossy);
    is_model(path)
        || is_included(path)
        || is_stored(path)
        || Netlist::is_netlist(path)
        || name.is_some_and(|name| name == "rustscape.toml" || name == "rustscape.lock")
}

/// Whether a path is that of a program or of a file that programs usually
/// include.
fn is_included(path: &str) -> bool {
    let ending = Path::new(path).extension().and_then(|ending| ending.to_str());
    ending.is_some_and(|ending| ["va", "vams", "vh", "inc"].contains(&ending))
}

fn spell(path: &Path) -> String {
    path.to_string_lossy().into_owned()
}

/// The files below a directory that `wanted` accepts, in the order of their
/// names.
fn files_below(
    path: &Path,
    wanted: fn(&str) -> bool,
    open: &mut Vec<PathBuf>,
    found: &mut Vec<String>,
) {
    let real = std::fs::canonicalize(path).unwrap_or_else(|_| path.to_owned());
    if open.contains(&real) || open.len() >= DEPTH {
        return;
    }
    open.push(real);
    let entries = std::fs::read_dir(path).into_iter().flatten().flatten();
    let mut entries: Vec<PathBuf> = entries.map(|entry| entry.path()).collect();
    entries.sort();
    for entry in entries {
        let hidden = entry.file_name().is_some_and(|n| n.to_string_lossy().starts_with('.'));
        if hidden {
            continue;
        }
        if entry.is_dir() {
            files_below(&entry, wanted, open, found);
        } else if wanted(&spell(&entry)) {
            found.push(spell(&entry));
        }
    }
    open.pop();
}

impl Project {
    /// An empty project, whose components can use compiled models.
    #[must_use]
    pub fn new(compiled: Devices) -> Self {
        Self { compiled, ..Self::default() }
    }

    /// Reads all files below the roots.
    pub fn load(&mut self, settings: Settings) {
        let all = settings.roots.iter().chain(&settings.libraries);
        let all: Vec<PathBuf> = all.filter(|path| !Netlist::is_netlist(path)).cloned().collect();
        let mut files = Workspace::open(&all);
        files.set_mechanics(Arc::new(Vocabulary::default()));
        self.parts = Parts::new(&settings, &self.compiled, &mut files);
        self.files = Snapshot {
            files,
            directories: settings.libraries.clone(),
            disciplines: settings.disciplines.clone(),
            ..Snapshot::default()
        };
        self.changes += 1;
        self.loads += 1;
        self.edits += 1;
        (self.stale, self.programs, self.wholes) = Default::default();
        (self.unreadable, self.failed) = Default::default();
        let mut programs = Vec::new();
        for root in &settings.roots {
            files_below(root, is_program, &mut Vec::new(), &mut programs);
        }
        self.settings = settings;
        programs.retain(|path| !self.is_joined(path));
        for program in programs {
            self.stale.insert(program, self.changes);
        }
        if !self.settings.verilog.is_empty() {
            self.stale.insert(JOINED.to_owned(), self.changes);
        }
        self.join(None);
        for (path, text) in self.open.clone() {
            self.enter(&path, text);
        }
    }

    /// Gives components in Scape what other files define.
    fn join(&mut self, modules: Option<Arc<dyn Guest>>) {
        let guests: Vec<_> = self.parts.guests.iter().cloned().chain(modules).collect();
        if !guests.is_empty() {
            self.files.files.set_foreign(guests);
        }
    }

    /// Whether another program includes a file that can be one itself.
    fn is_included_by_another(&self, path: &str) -> bool {
        let others = self.files.programs.iter().filter(|(key, _)| *key != path);
        is_part(path) && others.into_iter().any(|(_, program)| program.texts.contains_key(path))
    }

    /// Follows which files are programs after a program was read again or has
    /// disappeared. `old` are the files that it had.
    fn divide(&mut self, key: &str, old: Option<&Arc<Verilog>>) {
        let new = self.files.programs.get(key).cloned();
        let parts = |program: Option<&Arc<Verilog>>| -> BTreeSet<String> {
            let texts = program.into_iter().flat_map(|program| program.texts.keys());
            texts.filter(|path| is_part(path) && *path != key).cloned().collect()
        };
        let (old, new) = (parts(old), parts(new.as_ref()));
        for path in &new {
            self.stale.remove(path);
            self.programs.remove(path);
            self.files.programs.remove(path);
        }
        for path in old.difference(&new) {
            let is_wanted =
                self.open.contains_key(path) || self.belongs(path) && Path::new(path).is_file();
            if is_wanted && !self.is_joined(path) && !self.is_included_by_another(path) {
                self.stale.insert(path.clone(), self.changes);
            }
        }
    }

    fn is_joined(&self, path: &str) -> bool {
        self.settings.verilog.iter().any(|own| own == Path::new(path))
    }

    /// Whether a file is found below one of some directories. Hidden ones are
    /// left out.
    fn is_below<'p>(path: &str, mut roots: impl Iterator<Item = &'p PathBuf>) -> bool {
        let is_hidden = |part: Component<'_>| part.as_os_str().to_string_lossy().starts_with('.');
        roots.any(|root| {
            let rest = Path::new(path).strip_prefix(root);
            rest.is_ok_and(|rest| !rest.components().any(is_hidden))
        })
    }

    /// Whether a file belongs to the project when it is not open in the editor.
    fn belongs(&self, path: &str) -> bool {
        let libraries = self.settings.libraries.iter().filter(|_| is_scape(path));
        Self::is_below(path, self.settings.roots.iter().chain(libraries))
    }

    /// The text of a file as the editor shows it.
    #[must_use]
    pub fn text(&self, path: &str) -> Option<Text> {
        self.open.get(path).cloned().or_else(|| self.files.text(path))
    }

    /// Takes the text that the editor shows.
    pub fn write(&mut self, path: &str, text: Text) {
        let is_same = || self.text(path).is_some_and(|old| old.source() == text.source());
        if matters(path) && !is_same() {
            self.edits += 1;
        }
        self.open.insert(path.to_owned(), text.clone());
        self.enter(path, text);
    }

    /// The directories whose files make up the project.
    #[must_use]
    pub fn roots(&self) -> &[PathBuf] {
        &self.settings.roots
    }

    /// All texts in the editor on which tests can depend.
    pub fn open_texts(&self) -> impl Iterator<Item = (&String, &Text)> {
        self.open.iter().filter(|(path, _)| matters(path) || is_test(path))
    }

    /// Goes back to the stored text.
    pub fn close(&mut self, path: &str) {
        self.open.remove(path);
        self.files.unsaved.remove(path);
        self.reread(path);
    }

    /// Looks again at a file or directory that changed outside of the editor.
    /// Editors do not tell what was in a directory that appears or disappears.
    pub fn reread(&mut self, path: &str) {
        let directory = Path::new(path);
        let is_directory = directory.is_dir();
        if !is_model(path) && (is_directory || !directory.exists()) {
            let known = self.files.files.paths();
            let texts = self.files.programs.values().flat_map(|program| program.texts.keys());
            let known = known.chain(texts.map(String::as_str));
            let known = known.chain(self.stale.keys().map(String::as_str));
            let known = known.chain(self.unreadable.keys().map(String::as_str));
            let known = known.chain(self.settings.others().filter_map(Path::to_str));
            let below = |file: &&str| Path::new(file).starts_with(directory) && *file != path;
            let mut files: BTreeSet<String> = known.filter(below).map(ToOwned::to_owned).collect();
            if is_directory && self.belongs(path) {
                let mut found = Vec::new();
                files_below(directory, is_model, &mut Vec::new(), &mut found);
                files.extend(found);
            }
            for file in &files {
                self.reread_file(file);
            }
            // The curves of tests are in a folder such as `motor.test`.
            self.edits += u64::from(directory.extension().is_some_and(|own| own == "test"));
        }
        if !is_directory {
            self.reread_file(path);
        }
    }

    fn reread_file(&mut self, path: &str) {
        if self.open.contains_key(path) || !is_scape(path) {
            self.edits += u64::from(matters(path) && !self.open.contains_key(path));
            return self.reread_known(path);
        }
        let old = self.files.text(path);
        self.reread_known(path);
        let new = self.files.text(path);
        if old.as_ref().map(Text::source) != new.as_ref().map(Text::source) {
            self.edits += 1;
        }
    }

    fn reread_known(&mut self, path: &str) {
        if self.settings.others().any(|other| other == Path::new(path)) {
            self.load(self.settings.clone());
            return;
        }
        if self.open.contains_key(path) || is_test(path) || is_stored(path) {
            return;
        }
        self.unreadable.remove(path);
        // Files elsewhere count only while they are open. Those that a program
        // includes are read with it.
        let belongs = self.belongs(path);
        if !is_scape(path) {
            self.touch_programs(path);
            if !belongs || !Path::new(path).is_file() {
                self.stale.remove(path);
                self.programs.remove(path);
                let old = self.files.programs.remove(path);
                self.divide(path, old.as_ref());
            }
            return;
        }
        let bytes = belongs.then(|| std::fs::read(path).ok()).flatten();
        let Some(bytes) = bytes else {
            self.touch();
            self.files.files.remove(path);
            return;
        };
        match decode(path, &bytes) {
            Ok(text) => self.enter(path, Text::new(text)),
            Err(problem) => {
                self.files.files.remove(path);
                self.unreadable.insert(path.to_owned(), problem);
            }
        }
    }

    fn touch(&mut self) {
        self.changes += 1;
        self.failed.clear();
    }

    fn enter(&mut self, path: &str, text: Text) {
        self.unreadable.remove(path);
        if is_scape(path) {
            self.touch();
            self.files.files.set(path, text.source());
        } else {
            self.files.unsaved.insert(path.to_owned(), text);
            if !is_test(path) && !is_stored(path) {
                self.touch_programs(path);
            }
        }
    }

    /// Asks for all programs that a file belongs to or may belong to.
    fn touch_programs(&mut self, path: &str) {
        let mut programs = self.files.programs.values();
        let concerns = |p: &Arc<Verilog>| p.is_incomplete || p.texts.contains_key(path);
        if !is_included(path) && !programs.any(concerns) {
            return;
        }
        self.touch();
        let programs = self.files.programs.iter();
        let concerned = programs
            .filter(|(_, program)| program.is_incomplete || program.texts.contains_key(path));
        let concerned: Vec<String> = concerned.map(|(key, _)| key.clone()).collect();
        let is_wanted = self.open.contains_key(path) || self.belongs(path);
        let is_own = !self.is_joined(path) && !self.is_included_by_another(path);
        let own = is_program(path) && is_wanted && is_own;
        let own = own.then(|| path.to_owned());
        // Whether a program that is being read has the file is not known.
        let reading: Vec<String> = self.stale.keys().cloned().collect();
        for key in concerned.into_iter().chain(own).chain(reading) {
            self.stale.insert(key, self.changes);
        }
    }

    /// The next file or program to look at: first what changed last.
    #[must_use]
    pub fn next(&self) -> Option<Job> {
        let known = |key: &&String| !self.failed.contains(&Self::name_of(key));
        // Those that can be parts of others come last.
        let program = self.stale.keys().filter(known).min_by_key(|key| is_part(key));
        let file = self.files.files.pending().into_iter().find(|file| !self.failed.contains(file));
        // Without the modules, their users seem to have mistakes.
        if let Some(program) = program
            && (program == JOINED || file.is_none() || self.open.contains_key(program))
        {
            return Some(Job::Program(Box::new(self.reading(program))));
        }
        let file = file?;
        let check = self.files.files.check(&file)?;
        Some(Job::File(file, check))
    }

    /// How a job about a program is called if it fails.
    fn name_of(key: &str) -> String {
        format!("program {key}")
    }

    fn reading(&self, key: &str) -> Reading {
        let is_joined = key == JOINED;
        let own = self.settings.verilog.iter().map(|path| spell(path));
        Reading {
            key: key.to_owned(),
            name: Self::name_of(key),
            revision: self.stale.get(key).copied().unwrap_or_default(),
            files: if is_joined { own.collect() } else { vec![key.to_owned()] },
            snapshot: self.files.clone(),
            is_joined,
        }
    }

    /// Reads all programs at once whose names matter for an answer about a
    /// file.
    pub fn settle(&mut self, path: &str) {
        let keys = self.stale.keys().filter(|key| *key == JOINED || !is_scape(path));
        for key in keys.cloned().collect::<Vec<_>>() {
            let read = self.reading(&key).run();
            self.accept(read);
        }
    }

    /// The next component to solve for its start. This takes longest, so it is
    /// done when nothing else is to do, and first for files in the editor.
    #[must_use]
    pub fn next_whole(&self) -> Option<Job> {
        if !self.stale.is_empty() || !self.files.files.pending().is_empty() {
            return None;
        }
        let waits = |path: &str| {
            let result = self.files.files.result(path)?;
            let known = self.wholes.get(path).is_some_and(|(of, _)| *of == result.revision());
            let wanted = result.shape() == Shape::Complete && !known;
            let failed = self.failed.contains(&format!("{WHOLE}{path}"));
            (wanted && !failed && !self.is_library(path)).then_some(result)
        };
        let open = self.open.keys().map(String::as_str);
        let files = self.files.files.files().map(rustscape::language::model::File::path);
        let (path, result) = open
            .chain(files)
            .filter_map(|path| Some((path, waits(path)?)))
            .find(|(path, _)| !self.files.files.is_extended(path))?;
        let build = self.files.files.modeller(path, LARGEST);
        Some(Job::Whole(path.to_owned(), result.revision(), Box::new(build)))
    }

    /// Whether a file is only used by the project.
    fn is_library(&self, path: &str) -> bool {
        let below = |list: &[PathBuf]| list.iter().any(|root| Path::new(path).starts_with(root));
        !is_file(path) || below(&self.settings.libraries) && !below(&self.settings.roots)
    }

    fn accept(&mut self, read: Read) {
        let Read { key, revision, names, messages, modules } = read;
        if self.stale.get(&key) != Some(&revision) {
            return;
        }
        self.stale.remove(&key);
        let old = self.files.programs.insert(key.clone(), names);
        self.divide(&key, old.as_ref());
        if modules.is_some() {
            self.join(modules);
        } else {
            self.programs.insert(key, messages);
        }
    }

    /// Takes the result of a job. Returns what to tell the user if the engine
    /// failed.
    pub fn take(&mut self, done: Done) -> Option<String> {
        match done {
            Done::File(_, checked) => {
                self.files.files.accept(checked);
            }
            Done::Program(read) => self.accept(*read),
            Done::Whole(path, revision, messages) => {
                self.wholes.insert(path, (revision, messages));
            }
            Done::Failed(name) => {
                let text = format!("the analysis of `{name}` failed; please report this");
                self.failed.insert(name);
                return Some(text);
            }
        }
        None
    }

    /// Whether nothing more will be found without a change.
    #[must_use]
    pub fn is_settled(&self) -> bool {
        self.stale.is_empty() && self.files.files.pending().is_empty()
    }

    /// Whether the messages about a file are being looked for.
    #[must_use]
    pub fn is_pending(&self, path: &str) -> bool {
        if is_scape(path) {
            let files = &self.files.files;
            return files.file(path).is_some()
                && files.result(path).is_none()
                && !self.failed.contains(path);
        }
        if is_test(path) {
            return false;
        }
        let part_of = |key: &String| {
            key == path || self.files.programs.get(key).is_none_or(|p| p.texts.contains_key(path))
        };
        self.stale.keys().any(part_of)
    }

    /// All messages by the file in which they are shown.
    #[must_use]
    pub fn messages(&self) -> BTreeMap<String, Vec<Value>> {
        let mut reporter = Reporter::new(&self.files);
        for (looked_at, message) in self.files.files.found() {
            // Hints about a library are for its authors.
            let first = message.labels.first().and_then(|(origin, _)| path_in(origin));
            let own = first.is_none_or(|path| !self.is_library(&path));
            if own || message.severity == Severity::Error {
                reporter.add(looked_at.filter(|path| is_file(path)), &message);
            }
        }
        for (path, message) in &self.unreadable {
            reporter.add(Some(path), message);
        }
        for (path, message) in &self.parts.problems {
            reporter.add(Some(&spell(path)), message);
        }
        for (path, messages) in &self.programs {
            for message in messages {
                reporter.add(Some(path), message);
            }
        }
        for (path, (revision, messages)) in &self.wholes {
            let result = self.files.files.result(path);
            let is_current = result.is_some_and(|result| result.revision() == *revision);
            let Some(name) = name_in(&self.files.files, path).filter(|_| is_current) else {
                continue;
            };
            for message in messages.iter().filter(|message| self.is_about_project(message)) {
                reporter.add_whole(path, &name, message);
            }
        }
        for file in self.files.files.files().filter(|file| !self.is_library(file.path())) {
            if let Some(message) = unbalanced(&self.files.files, file.path()) {
                reporter.add(Some(file.path()), &message);
            }
        }
        reporter.found
    }

    /// Whether a message is an error, or a hint about a file of the project.
    fn is_about_project(&self, message: &Diagnostic) -> bool {
        let mut places = message.labels.iter().filter_map(|(origin, _)| path_in(origin));
        message.severity == Severity::Error || places.any(|path| !self.is_library(&path))
    }
}

/// Where a file names its definition.
fn name_in(files: &Workspace, path: &str) -> Option<Origin> {
    let file = files.file(path)?;
    Some(file.parse().origin(file.ast().definition.as_ref()?.name().span))
}

/// A part whose equations cannot fix its unknowns, whatever it is connected
/// to.
pub fn unbalanced(files: &Workspace, path: &str) -> Option<Diagnostic> {
    let balance = files.result(path)?.balance().filter(|balance| *balance != 0)?;
    if files.is_extended(path) {
        return None;
    }
    let file = files.file(path)?;
    let name = file.ast().definition.as_ref()?.name();
    let (code, what) = if balance < 0 {
        ("too-few-equations", "too few")
    } else {
        ("too-many-equations", "too many")
    };
    let count = balance.unsigned_abs();
    let message =
        format!("`{}` has {count} equation{} {what}", name.text, if count == 1 { "" } else { "s" });
    let label = "counted with each node connected to a reference";
    Some(Diagnostic::warning(code, message).at(&name_in(files, path)?, label))
}
