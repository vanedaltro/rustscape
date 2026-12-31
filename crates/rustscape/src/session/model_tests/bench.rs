//! The tests of one file with the project that they share.

use std::collections::BTreeSet;
use std::ffi::OsStr;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use super::super::{
    Channel, CompileOptions, CompiledModel, DesignCase, Error, Model, Outcome, Project,
    find_package,
};
use super::file::{ModelTest, ModelTests, TestCase, TestText, plain};
use super::report::TestRun;
use super::run::{Job, about, wrong};
use super::shown::TestCurve;
use super::source::{Shortened, TestFiles};
use crate::Diagnostic;
use crate::analysis::Stop;
use crate::packages::Project as Package;

/// The tests of one file, to run one at a time.
///
/// [`run_tests`](super::run_tests) runs all tests of files and directories. This is for
/// programs that show tests while somebody writes them: they can take texts that nobody
/// has saved, run a single test, and look at its curve.
#[derive(Debug)]
pub struct TestBench {
    file: ModelTests,
    files: TestFiles,
    project: OnceLock<Outcome<(Project, Shortened)>>,
    /// The root of the names if it is not the file with the model.
    root: PathBuf,
    /// What stands in front of the name of a component beside the file.
    inside: Vec<String>,
}

/// Where a run puts curves that are to be stored.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Keep {
    Nowhere,
    /// In their file.
    Disk,
    /// In [`Job::written`], for the program that asked.
    Job,
}

impl TestBench {
    /// Reads a file with tests. Its models are read when the first test needs them.
    ///
    /// # Errors
    ///
    /// Fails if the file cannot be read, and with all its mistakes like
    /// [`ModelTests::from_text`].
    pub fn open(path: impl Into<PathBuf>, files: TestFiles) -> Outcome<Self> {
        let path = path.into();
        let file = match files.read(&path) {
            Ok(text) => ModelTests::from_text(path, &text)?,
            Err(problem) => {
                let text = format!("cannot open `{}`: {problem}", path.display());
                return Err(Diagnostic::error("unreadable", text).into());
            }
        };
        let root = file.directory().to_owned();
        let mut own = Self { root, file, files, project: OnceLock::new(), inside: Vec::new() };
        if let Some(models) = &own.file.models {
            own.root = own.file.directory().join(&models.text);
        } else if let Some(models) = own.models_of_package() {
            own.root = models;
        }
        let whole = |path: &Path| own.files.whole(path);
        if let (Some(root), Some(here)) = (whole(&own.root), whole(own.file.directory()))
            && let Ok(rest) = here.strip_prefix(&root)
        {
            let parts = rest.iter().map(OsStr::to_string_lossy);
            own.inside = parts.map(|part| part.trim_start_matches('+').to_owned()).collect();
        }
        Ok(own)
    }

    /// What the file says.
    #[must_use]
    pub fn tests(&self) -> &ModelTests {
        &self.file
    }

    /// Runs a test, in one of its cases if it has some, and compares it as
    /// [`run_tests`](super::run_tests) does. There is nothing if somebody stopped it.
    ///
    /// # Panics
    ///
    /// Panics if there is no test or no case with this position.
    #[must_use]
    pub fn run(&self, test: usize, case: Option<usize>, stop: &Stop) -> Option<TestRun> {
        self.work(test, case, stop, Keep::Nowhere).map(|(run, _)| run)
    }

    /// Runs a test and gives the new content of the file with its stored curves,
    /// together with the path of that file. Nothing is written. There is no content
    /// if the test has no curves, if the run could not end, and if the stored curves
    /// are the same already.
    ///
    /// # Panics
    ///
    /// Panics if there is no test or no case with this position.
    #[must_use]
    pub fn update(
        &self,
        test: usize,
        case: Option<usize>,
        stop: &Stop,
    ) -> Option<(TestRun, Option<(PathBuf, String)>)> {
        self.work(test, case, stop, Keep::Job)
    }

    fn work(
        &self,
        test: usize,
        case: Option<usize>,
        stop: &Stop,
        keep: Keep,
    ) -> Option<(TestRun, Option<(PathBuf, String)>)> {
        let test = &self.file.tests[test];
        let case = case.map(|case| &test.cases[case]);
        let mut run = TestRun::new(test, case.map(|case| &*case.name));
        let mut job = Job::new(self, test, case, stop, &mut run);
        job.keep = keep;
        job.work();
        let written = job.written;
        (!stop.is_stopped()).then_some((run, written))
    }

    /// Runs a test once more to show the curve of one of its checks, such as one that
    /// failed. `place` is the line and the column of that [check](super::TestCheck). There is
    /// nothing if somebody stopped it.
    ///
    /// # Errors
    ///
    /// Fails like the test itself if it cannot run, and if the check has no curve: it
    /// is about an error or a parameter, or the curve is not stored.
    ///
    /// # Panics
    ///
    /// Panics if there is no test or no case with this position.
    pub fn curve(
        &self,
        test: usize,
        case: Option<usize>,
        place: (u32, u32),
        stop: &Stop,
    ) -> Outcome<Option<TestCurve>> {
        let test = &self.file.tests[test];
        let case = case.map(|case| &test.cases[case]);
        let mut run = TestRun::new(test, case.map(|case| &*case.name));
        let mut job = Job::new(self, test, case, stop, &mut run);
        job.wanted = Some(place);
        job.work();
        let curve = job.curve.take();
        if stop.is_stopped() {
            return Ok(None);
        }
        match curve {
            Some(own) => Ok(Some(own)),
            None if !run.messages.is_empty() => Err(run.messages.into()),
            None => Err(wrong(format!("there is no curve for line {}", place.0))),
        }
    }

    /// Looks for mistakes in a test without running it: in the model, in values, in limits
    /// and in curves, with the messages of [`run`](Self::run). There are none for a test
    /// that wants an error, since its mistakes can be what it wants. What only a run can
    /// find, such as a missing stored curve, is not said.
    ///
    /// # Panics
    ///
    /// Panics if there is no test or no case with this position.
    #[must_use]
    pub fn check(&self, test: usize, case: Option<usize>) -> Vec<Diagnostic> {
        let test = &self.file.tests[test];
        if test.error.is_some() {
            return Vec::new();
        }
        let case = case.map(|case| &test.cases[case]);
        let mut run = TestRun::new(test, case.map(|case| &*case.name));
        let stop = Stop::default();
        let mut job = Job::new(self, test, case, &stop, &mut run);
        job.dry = true;
        job.work();
        run.messages
    }

    /// What the limits and curves of a test can be about: the variables, inputs and
    /// parameters of its component with their units.
    ///
    /// # Errors
    ///
    /// Fails if the model has mistakes.
    ///
    /// # Panics
    ///
    /// Panics if there is no test with this position.
    pub fn names(&self, test: usize) -> Outcome<Vec<Channel>> {
        let (model, compiled) = self.built(test)?;
        let mut all = compiled.variables();
        all.extend(compiled.inputs());
        all.extend(model.parameters());
        all.sort_by(|a, b| a.name.cmp(&b.name));
        all.dedup_by(|a, b| a.name == b.name);
        Ok(all)
    }

    /// The variables of the component of a test, which are what a run can show.
    ///
    /// # Errors
    ///
    /// Fails if the model has mistakes.
    ///
    /// # Panics
    ///
    /// Panics if there is no test with this position.
    pub fn variables(&self, test: usize) -> Outcome<Vec<Channel>> {
        self.built(test).map(|(_, compiled)| compiled.variables())
    }

    fn built(&self, test: usize) -> Outcome<(Model, CompiledModel)> {
        let test = &self.file.tests[test];
        let model = self.project()?.model(Some(&self.component(test)), &[])?;
        let compiled = model.compile(&CompileOptions::default())?;
        Ok((model, compiled))
    }

    /// The directory with the models of the package, if the file is in it.
    fn models_of_package(&self) -> Option<PathBuf> {
        if self.files.is_in_memory() {
            return None;
        }
        let models = Package::open(find_package(&self.file.path)?).ok()?.models();
        let inside = self.file.path.canonicalize().ok()?.starts_with(models.canonicalize().ok()?);
        inside.then_some(models)
    }

    pub(super) fn project(&self) -> Outcome<&Project> {
        let own = self.project.get_or_init(|| self.make());
        own.as_ref().map(|(project, _)| project).map_err(Clone::clone)
    }

    /// Gives the files in messages their whole paths.
    pub(super) fn restore(&self, messages: &mut [Diagnostic]) {
        if let Some(Ok((_, short))) = self.project.get() {
            short.restore(messages);
        }
    }

    /// The program in Verilog-A beside the file that has its name.
    fn program(&self) -> Option<PathBuf> {
        let path = self.file.directory().join(format!("{}.va", self.file.stem()));
        path.is_file().then_some(path)
    }

    fn make(&self) -> Outcome<(Project, Shortened)> {
        if self.files.is_in_memory() {
            return self.files.project(&self.root, &self.file);
        }
        let here = self.file.directory();
        let mut project = match self.program() {
            Some(program) if self.file.models.is_none() => Project::open(program)?,
            _ => Project::open(&self.root).map_err(|error| match &self.file.models {
                Some(place) => self.placed(place, &error),
                None => error,
            })?,
        };
        project.add_packages_around(&self.file.path)?;
        for own in &self.file.libraries {
            let added = project.add_library(here.join(&own.text));
            added.map_err(|error| self.placed(own, &error))?;
        }
        for own in &self.file.verilog {
            let added = project.add_verilog(here.join(&own.text));
            added.map_err(|error| self.placed(own, &error))?;
        }
        self.files.cover(&mut project);
        Ok((project, Shortened::default()))
    }

    /// The component of a test.
    pub(super) fn component(&self, test: &ModelTest) -> String {
        if let Some(own) = &test.settings.component {
            return own.text.clone();
        }
        let mut parts = self.inside.clone();
        parts.push(self.file.stem().to_owned());
        parts.join(".")
    }

    /// Adds the place of a text to an error.
    pub(super) fn placed(&self, place: &TestText, error: &Error) -> Error {
        let messages = error.messages().iter().cloned();
        messages.map(|own| self.file.placed(place, own)).collect::<Vec<_>>().into()
    }

    /// The file with the stored curves of a run.
    pub(super) fn stored(&self, test: &ModelTest, case: Option<&TestCase>) -> PathBuf {
        let case = case.map_or_else(String::new, |case| format!(".{}", plain(&case.name)));
        self.file.curves().join(format!("{}{case}.csv", plain(&test.name)))
    }

    pub(super) fn read(&self, path: &Path) -> std::io::Result<String> {
        self.files.read(path)
    }

    /// Stored curves that no test uses, for example since it has another name.
    #[must_use]
    pub fn unused(&self) -> Vec<PathBuf> {
        let mut used = BTreeSet::new();
        for test in &self.file.tests {
            let cases = test.cases.iter().map(Some);
            for case in cases.chain(test.cases.is_empty().then_some(None)) {
                if test.curves.iter().any(|text| about(text, test, case).is_some()) {
                    used.insert(self.stored(test, case));
                }
            }
        }
        let files = self.files.inside(&self.file.curves()).into_iter();
        let mut found: Vec<PathBuf> = files
            .filter(|path| path.extension().is_some_and(|own| own == "csv"))
            .filter(|path| !used.contains(path))
            .collect();
        found.sort();
        found
    }

    /// The file with the stored curves of a test, if it has curves.
    ///
    /// # Panics
    ///
    /// Panics if there is no test or no case with this position.
    #[must_use]
    pub fn stored_in(&self, test: usize, case: Option<usize>) -> Option<PathBuf> {
        let test = &self.file.tests[test];
        let case = case.map(|case| &test.cases[case]);
        let is_about = |text: &TestText| about(text, test, case).is_some();
        test.curves.iter().any(is_about).then(|| self.stored(test, case))
    }
}

/// The names of the cases, to find them at the ends of texts.
pub(super) fn case_names(test: &ModelTest) -> Vec<DesignCase> {
    test.cases.iter().map(|case| DesignCase::new(&case.name, &[])).collect()
}
