//! Where tests find their files.

use std::collections::BTreeMap;
use std::io;
use std::path::{Component, Path, PathBuf};

use super::super::{Outcome, Project};
use super::file::{ModelTests, TestText};
use crate::language::syntax::Profile;
use crate::{Diagnostic, Origin};

/// Whether there is a disk at all. In the engine for the pages there is none, and without
/// this the compiler would keep the code that reads packages.
const HAS_DISK: bool = !cfg!(all(target_family = "wasm", target_os = "unknown"));

/// The files that tests need: those on the disk, or texts that a program has. An
/// editor gives them the texts that nobody has saved yet.
///
/// ```
/// use rustscape::session::{Project, TestBench, TestFiles, TestStatus};
///
/// let mut files = TestFiles::in_memory(Project::new());
/// files.insert(
///     "tank.scape",
///     "component tank
///   variables
///     level = {value = {1, 'm'}, priority = priority.high};
///   end
///   equations
///     der(level) == {-1, 'mm/s'};
///   end
/// end",
/// );
/// files.insert(
///     "tank.test.toml",
///     "[[test]]\nname = 'does not run dry'\nstop = '1 min'\nlimits = ['level >= 0.95 m']\n",
/// );
/// let bench = TestBench::open("tank.test.toml", files)?;
/// let run = bench.run(0, None, &Default::default()).expect("nobody stopped it");
/// assert_eq!(run.status, TestStatus::Failed);
/// assert_eq!(run.checks[0].message, "wanted at least 0.95 m, but got 0.94 m");
/// # Ok::<(), rustscape::session::Error>(())
/// ```
#[derive(Debug, Clone, Default)]
pub struct TestFiles {
    texts: BTreeMap<PathBuf, String>,
    /// What each project begins with, if nothing is read from the disk.
    base: Option<Project>,
}

/// A path without `.` and `..`, as far as this is possible without the disk.
fn tidy(path: &Path) -> PathBuf {
    let mut found = PathBuf::new();
    for part in path.components() {
        match part {
            Component::CurDir => {}
            Component::ParentDir if found.file_name().is_some() => drop(found.pop()),
            other => found.push(other),
        }
    }
    found
}

/// A path with `/`, which is how texts are named.
fn name_of(path: &Path) -> String {
    let parts: Vec<_> = path.iter().map(|part| part.to_string_lossy()).collect();
    parts.join("/")
}

fn is_model(path: &Path) -> bool {
    Profile::of_file(path).is_some()
}

/// Models for a project from memory, and the paths of those that have a shorter one
/// there, since names begin in the directory of the models.
#[derive(Debug, Clone, Default)]
pub(super) struct Shortened(BTreeMap<String, String>);

impl Shortened {
    /// Gives the files in messages their paths back.
    pub fn restore(&self, messages: &mut [Diagnostic]) {
        if self.0.is_empty() {
            return;
        }
        for (origin, _) in messages.iter_mut().flat_map(|own| &mut own.labels) {
            if let Origin::Source { file, .. } = origin
                && let Some(whole) = self.0.get(&**file)
            {
                *file = whole.as_str().into();
            }
        }
    }
}

impl TestFiles {
    /// The files on the disk. Texts that are [added](Self::insert) count more than
    /// what is stored there. This is so for tests, models in Scape and stored curves;
    /// programs in Verilog-A and netlists are read as they are stored.
    #[must_use]
    pub fn on_disk() -> Self {
        Self::default()
    }

    /// Only the texts that are [added](Self::insert). Nothing is read from a disk.
    /// `base` has what models can use besides, such as the models of packages.
    #[must_use]
    pub fn in_memory(base: Project) -> Self {
        Self { base: Some(base), ..Self::default() }
    }

    /// Adds the text of a file. In memory, all paths begin in one directory; for the
    /// disk, they are written like that of the test.
    pub fn insert(&mut self, path: impl Into<PathBuf>, text: impl Into<String>) {
        self.texts.insert(tidy(&path.into()), text.into());
    }

    /// Whether nothing is read from the disk.
    pub(super) fn is_in_memory(&self) -> bool {
        !HAS_DISK || self.base.is_some()
    }

    /// A path that can be compared with others.
    pub(super) fn whole(&self, path: &Path) -> Option<PathBuf> {
        if self.is_in_memory() { Some(tidy(path)) } else { path.canonicalize().ok() }
    }

    pub(super) fn read(&self, path: &Path) -> io::Result<String> {
        match self.texts.get(&tidy(path)) {
            Some(text) => Ok(text.clone()),
            None if self.is_in_memory() => Err(io::ErrorKind::NotFound.into()),
            None => std::fs::read_to_string(path),
        }
    }

    /// The files in a directory.
    pub(super) fn inside(&self, directory: &Path) -> Vec<PathBuf> {
        if self.is_in_memory() {
            let is_inside = |path: &&PathBuf| path.parent() == Some(directory);
            return self.texts.keys().filter(is_inside).cloned().collect();
        }
        let entries = std::fs::read_dir(directory).into_iter().flatten().flatten();
        entries.map(|entry| entry.path()).collect()
    }

    /// Gives a project from the disk the texts that nobody has saved.
    pub(super) fn cover(&self, project: &mut Project) {
        for (path, text) in self.texts.iter().filter(|own| is_model(own.0)) {
            project.change_text(path, text);
        }
    }

    /// The project of a file with tests from memory. Names begin in `root`.
    pub(super) fn project<'t>(
        &self,
        root: &Path,
        tests: &'t ModelTests,
    ) -> Outcome<(Project, Shortened)> {
        let mut project = self.base.clone().unwrap_or_default();
        let mut short = Shortened::default();
        if let Some(place) = tests.verilog.first() {
            let text = "this program reads only models in Scape and `.ssc` for tests";
            let error = Diagnostic::error("not-in-this-build", text)
                .help("`rustscape test` also reads files in Verilog-A");
            return Err(tests.placed(place, error).into());
        }
        let library =
            |place: &'t TestText| (tidy(&tests.directory().join(&place.text)), Some(place));
        let places = tests.libraries.iter().map(library);
        let places = std::iter::once((tidy(root), tests.models.as_ref())).chain(places);
        for (directory, place) in places {
            self.add(&directory, place, tests, &mut project, &mut short)?;
        }
        Ok((project, short))
    }

    /// Adds the models in a directory, or one file.
    fn add(
        &self,
        directory: &Path,
        place: Option<&TestText>,
        tests: &ModelTests,
        project: &mut Project,
        short: &mut Shortened,
    ) -> Outcome<()> {
        let mut is_there = false;
        for (path, text) in &self.texts {
            let Ok(rest) = path.strip_prefix(directory) else { continue };
            is_there = true;
            if !is_model(path) {
                continue;
            }
            let own = if rest.as_os_str().is_empty() {
                name_of(Path::new(path.file_name().unwrap_or_default()))
            } else {
                name_of(rest)
            };
            let whole = name_of(path);
            // A file that is reached twice defines its name once.
            if short.0.get(&own) == Some(&whole) {
                continue;
            }
            project.add_text(own.clone(), text);
            short.0.insert(own, whole);
        }
        match place {
            Some(place) if !is_there => {
                let text = format!("cannot open `{}`: there is no such file", directory.display());
                Err(tests.placed(place, Diagnostic::error("unreadable", text)).into())
            }
            _ => Ok(()),
        }
    }
}
