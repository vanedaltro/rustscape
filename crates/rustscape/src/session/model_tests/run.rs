//! Running tests.

use std::collections::BTreeSet;
use std::ffi::OsStr;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;
use std::time::Instant;

use super::super::question::{Names, Scale, in_case, quantity, short};
use super::super::{
    CompileOptions, CompiledModel, DesignCase, Error, Limit, Measure, MeasureKind, Model, Options,
    Outcome, Project, Reading, Simulation, find_package, seconds,
};
use super::curve::{Curve, Difference, Stored, compare};
use super::file::{ModelTest, ModelTests, TestCase, TestText, find_tests, plain};
use super::report::{CheckKind, FileReport, TestCheck, TestReport, TestRun, TestStatus, slashes};
use crate::analysis::{Observer, Progress, Stop, SweepOptions, in_parallel};
use crate::packages::Project as Package;
use crate::{Diagnostic, Origin, Severity, VariableKind};

/// How many values a stored curve has if the test does not say it.
const VALUES: f64 = 200.0;

/// Which tests run and how.
#[derive(Clone, Default)]
pub struct TestOptions {
    /// Only tests of which one of these texts is a part of the name
    /// `FILE: TEST / CASE`, or all if there is none.
    pub names: Vec<String>,
    /// Write stored curves that are missing or that the run has left.
    pub update: bool,
    /// Finds the tests without running them.
    pub list: bool,
    /// How many tests run at the same time, or zero for one on each processor. The
    /// report does not depend on it.
    pub threads: usize,
    /// Is told how many tests have ended, and how many there are.
    pub progress: Option<Progress>,
    /// Stops the tests early, also from another thread.
    pub stop: Stop,
}

/// Runs the tests in files and directories, several at the same time. One that
/// fails does not keep the others from running. See `docs/model-tests.md`.
///
/// ```no_run
/// use rustscape::session::{TestOptions, run_tests};
///
/// let report = run_tests(&["models"], &TestOptions::default())?;
/// for run in report.runs().filter(|run| !run.status.is_good()) {
///     for check in &run.checks {
///         println!("{}: {} came at {:?}", check.text, check.message, check.time);
///     }
/// }
/// assert!(report.passed(), "{}", report.to_text());
/// # Ok::<(), rustscape::session::Error>(())
/// ```
///
/// # Errors
///
/// Fails if a path cannot be read, and with the code `no-tests` if there is no
/// test, or none with such a name. Tests that fail or cannot run are in the
/// report.
pub fn run_tests(paths: &[impl AsRef<Path>], options: &TestOptions) -> Outcome<TestReport> {
    let (mut files, mut known) = (Vec::new(), BTreeSet::new());
    for path in paths {
        for file in find_tests(path)? {
            if known.insert(file.canonicalize().unwrap_or_else(|_| file.clone())) {
                files.push(file);
            }
        }
    }
    if files.is_empty() {
        let places: Vec<String> =
            paths.iter().map(|path| path.as_ref().display().to_string()).collect();
        let text = format!("there are no tests in `{}`", places.join("`, `"));
        let help = "their files have names such as `motor.test.toml`";
        return Err(Diagnostic::error("no-tests", text).help(help).into());
    }
    let opened: Vec<_> = files.into_iter().map(|path| (path.clone(), Bench::open(path))).collect();
    let mut jobs = Vec::new();
    let mut report = TestReport::default();
    for (position, (path, bench)) in opened.iter().enumerate() {
        let mut own = FileReport { path: path.clone(), ..FileReport::default() };
        match bench {
            Err(error) => own.messages = error.messages().to_vec(),
            Ok(bench) => {
                for test in &bench.file.tests {
                    let cases = test.cases.iter().map(Some);
                    let one = test.cases.is_empty().then_some(None);
                    for case in cases.chain(one) {
                        if is_chosen(path, test, case, &options.names) {
                            jobs.push((position, bench, test, case));
                        }
                    }
                }
            }
        }
        report.files.push(own);
    }
    if jobs.is_empty() && report.files.iter().all(|own| own.messages.is_empty()) {
        let text = format!("no test has `{}` in its name", options.names.join("` or `"));
        return Err(Diagnostic::error("no-tests", text).help("`--list` shows the names").into());
    }
    let how = SweepOptions {
        threads: options.threads,
        progress: options.progress.clone(),
        stop: options.stop.clone(),
    };
    let mut runs = in_parallel(jobs.len(), &how, |index, thread| {
        let (position, bench, test, case) = jobs[index];
        if options.stop.is_stopped() {
            return None;
        }
        let began = Instant::now();
        let mut run = TestRun::new(test, case.map(|case| &*case.name));
        if !options.list {
            let mut job = Job { bench, test, case, options, thread, run: &mut run };
            job.work();
            run.seconds = began.elapsed().as_secs_f64();
        }
        Some((index, position, run))
    });
    report.stopped = options.stop.is_stopped();
    runs.sort_by_key(|(index, ..)| *index);
    for (_, position, run) in runs {
        report.files[position].runs.push(run);
    }
    for (own, (_, bench)) in report.files.iter_mut().zip(&opened) {
        if let Ok(bench) = bench {
            own.unused = bench.unused();
        }
    }
    Ok(report)
}

fn is_chosen(path: &Path, test: &ModelTest, case: Option<&TestCase>, names: &[String]) -> bool {
    let case = case.map_or_else(String::new, |case| format!(" / {}", case.name));
    let title = format!("{}: {}{case}", path.display(), test.name);
    names.is_empty() || names.iter().any(|name| title.contains(name.as_str()))
}

/// The names of the cases, to find them at the ends of texts.
fn case_names(test: &ModelTest) -> Vec<DesignCase> {
    test.cases.iter().map(|case| DesignCase::new(&case.name, &[])).collect()
}

/// Whether a text such as `T within 1 K in heavy` is about a case, and the text
/// without it.
fn about<'t>(place: &'t TestText, test: &ModelTest, case: Option<&TestCase>) -> Option<&'t str> {
    let (rest, own) = in_case(&place.text, &case_names(test));
    own.is_none_or(|own| case.is_some_and(|case| case.name == own)).then_some(rest)
}

/// A file with tests and the project that they share.
struct Bench {
    file: ModelTests,
    project: OnceLock<Outcome<Project>>,
    /// The root of the names if it is not the file with the model.
    root: PathBuf,
    /// What stands in front of the name of a component beside the file.
    inside: Vec<String>,
}

impl Bench {
    fn open(path: PathBuf) -> Outcome<Self> {
        let file = ModelTests::open(path)?;
        let mut own = Self {
            root: file.directory().to_owned(),
            file,
            project: OnceLock::new(),
            inside: Vec::new(),
        };
        if let Some(models) = &own.file.models {
            own.root = own.file.directory().join(&models.text);
        } else if let Some(models) = own.models_of_package() {
            own.root = models;
        }
        let whole = |path: &Path| path.canonicalize().ok();
        if let (Some(root), Some(here)) = (whole(&own.root), whole(own.file.directory()))
            && let Ok(rest) = here.strip_prefix(&root)
        {
            let parts = rest.iter().map(OsStr::to_string_lossy);
            own.inside = parts.map(|part| part.trim_start_matches('+').to_owned()).collect();
        }
        Ok(own)
    }

    /// The directory with the models of the package, if the file is in it.
    fn models_of_package(&self) -> Option<PathBuf> {
        let models = Package::open(find_package(&self.file.path)?).ok()?.models();
        let inside = self.file.path.canonicalize().ok()?.starts_with(models.canonicalize().ok()?);
        inside.then_some(models)
    }

    fn project(&self) -> Outcome<&Project> {
        self.project.get_or_init(|| self.make()).as_ref().map_err(Clone::clone)
    }

    /// The program in Verilog-A beside the file that has its name.
    fn program(&self) -> Option<PathBuf> {
        let path = self.file.directory().join(format!("{}.va", self.file.stem()));
        path.is_file().then_some(path)
    }

    fn make(&self) -> Outcome<Project> {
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
        Ok(project)
    }

    /// The component of a test.
    fn component(&self, test: &ModelTest) -> String {
        if let Some(own) = &test.settings.component {
            return own.text.clone();
        }
        let mut parts = self.inside.clone();
        parts.push(self.file.stem().to_owned());
        parts.join(".")
    }

    fn placed(&self, place: &TestText, error: &Error) -> Error {
        let messages = error.messages().iter().cloned();
        messages.map(|own| self.file.placed(place, own)).collect::<Vec<_>>().into()
    }

    /// The file with the stored curves of a run.
    fn stored(&self, test: &ModelTest, case: Option<&TestCase>) -> PathBuf {
        let case = case.map_or_else(String::new, |case| format!(".{}", plain(&case.name)));
        self.file.curves().join(format!("{}{case}.csv", plain(&test.name)))
    }

    /// Stored curves that no test uses, for example since it has another name.
    fn unused(&self) -> Vec<PathBuf> {
        let mut used = BTreeSet::new();
        for test in &self.file.tests {
            let cases = test.cases.iter().map(Some);
            for case in cases.chain(test.cases.is_empty().then_some(None)) {
                if test.curves.iter().any(|text| about(text, test, case).is_some()) {
                    used.insert(self.stored(test, case));
                }
            }
        }
        let entries = std::fs::read_dir(self.file.curves()).into_iter().flatten().flatten();
        let files = entries.map(|entry| entry.path());
        let mut found: Vec<PathBuf> = files
            .filter(|path| path.extension().is_some_and(|own| own == "csv"))
            .filter(|path| !used.contains(path))
            .collect();
        found.sort();
        found
    }
}

/// A limit with what is needed to show it.
struct OwnLimit<'t> {
    place: &'t TestText,
    limit: Limit,
    scale: Scale,
}

/// A curve that must stay near a stored one.
struct OwnCurve<'t> {
    place: &'t TestText,
    name: String,
    scale: Scale,
    /// How far values may be away, in SI units, and times in seconds.
    value: f64,
    time: f64,
}

/// One run of a test.
struct Job<'a> {
    bench: &'a Bench,
    test: &'a ModelTest,
    case: Option<&'a TestCase>,
    options: &'a TestOptions,
    thread: usize,
    run: &'a mut TestRun,
}

/// What a run needs.
struct Built {
    model: Model,
    /// Values of inputs with their texts.
    inputs: Vec<(String, String)>,
}

fn wrong(text: impl Into<String>) -> Error {
    Diagnostic::error("invalid-test", text).into()
}

/// Whether an error is about a value that the test gives, and not about the model.
fn is_about_values(error: &Error) -> bool {
    is_about(error, "override of `")
}

/// Whether a message points into a file whose name begins like this.
fn is_about(error: &Error, name: &str) -> bool {
    let mut labels = error.messages().iter().flat_map(|own| &own.labels);
    labels.any(|(origin, _)| match origin {
        Origin::Source { file, .. } => file.starts_with(name),
        Origin::Generated { .. } => false,
    })
}

/// Reads a text such as `x within 1 mm and 2 ms`.
fn own_curve<'t>(place: &'t TestText, text: &str, names: &Names) -> Outcome<OwnCurve<'t>> {
    let form = || {
        let text = format!(
            "`{}` is no curve such as `motor.w within 0.1 rad/s` or `x within 1 mm and 2 ms`",
            place.text
        );
        wrong(text)
    };
    let (name, near) = text.split_once(" within ").ok_or_else(form)?;
    let name = name.trim();
    let (value, time) = match near.split_once(" and ") {
        Some((value, time)) => (value, seconds(time)?),
        None => (near, 0.0),
    };
    let value = names.distance(name, value)?;
    let fits = |own: f64| own.is_finite() && own >= 0.0;
    if !fits(value) || !fits(time) {
        return Err(form());
    }
    Ok(OwnCurve { place, name: name.to_owned(), scale: names.scale(name)?, value, time })
}

impl Job<'_> {
    fn work(&mut self) {
        if let Some(wanted) = &self.test.error {
            self.wanted_error(wanted);
        } else if let Err(error) = self.measured() {
            self.run.messages = error.messages().to_vec();
            self.run.status = TestStatus::Broken;
            return;
        }
        if self.run.checks.iter().any(|own| own.status == TestStatus::Failed) {
            self.run.status = TestStatus::Failed;
        } else if self.run.messages.iter().any(|own| own.severity == Severity::Error) {
            self.run.status = TestStatus::Broken;
        }
    }

    /// Adds the place of a text to an error.
    fn at(&self, place: &TestText) -> impl Fn(Error) -> Error {
        move |error| self.bench.placed(place, &error)
    }

    fn model(&self, values: &[(String, String)]) -> Outcome<Model> {
        let values: Vec<(&str, &str)> = values.iter().map(|(a, b)| (&**a, &**b)).collect();
        let name = self.bench.component(self.test);
        let project = self.bench.project()?;
        let model = project.model(Some(&name), &values);
        model.map_err(|error| match &self.test.settings.component {
            Some(place) if error.code() == "unknown-name" && !is_about_values(&error) => {
                self.bench.placed(place, &error)
            }
            _ => error,
        })
    }

    /// Builds the model with the values of the test and of the case.
    fn build(&self) -> Outcome<Built> {
        let mut values: Vec<(String, String)> = Vec::new();
        let mut add = |name: &str, value: &str| {
            values.retain(|(own, _)| own != name);
            values.push((name.to_owned(), value.to_owned()));
        };
        for own in &self.test.settings.set {
            let (name, value) = own.text.split_once('=').unwrap_or((&own.text, ""));
            add(name.trim(), value.trim());
        }
        let place = |error: Error| {
            let is_meant = |own: &&TestText| {
                let name = own.text.split_once('=').map_or("", |(name, _)| name.trim());
                is_about(&error, &format!("override of `{name}`"))
            };
            match self.test.settings.set.iter().rfind(is_meant) {
                Some(own) => self.bench.placed(own, &error),
                None => error,
            }
        };
        let base = self.model(&values).map_err(place)?;
        let Some(case) = self.case.filter(|case| !case.values.is_empty()) else {
            return Ok(Built { model: base, inputs: Vec::new() });
        };
        let variables = &base.equations().variables;
        let is_input = |name: &str| {
            variables.iter().any(|own| own.kind == VariableKind::Input && own.name == name)
        };
        let (inputs, others): (Vec<_>, Vec<_>) =
            case.values.iter().cloned().partition(|(name, _)| is_input(name));
        if others.is_empty() {
            return Ok(Built { model: base, inputs });
        }
        for (name, value) in &others {
            values.retain(|(own, _)| own != name);
            values.push((name.clone(), value.clone()));
        }
        let model = self.model(&values).map_err(|error| {
            if is_about_values(&error) { self.bench.placed(&case.place, &error) } else { error }
        })?;
        Ok(Built { model, inputs })
    }

    /// How the model runs. A run always records something, but without curves nobody
    /// looks at it.
    fn settings(&self, record: Vec<String>, compiled: &CompiledModel) -> Options {
        let own = &self.test.settings;
        let has_curves = !record.is_empty();
        let first = || compiled.variables().into_iter().next();
        let any = || vec![first().map_or_else(|| "**".to_owned(), |own| own.name)];
        let record = if has_curves { record } else { any() };
        let mut options = Options { record, ..Options::default() };
        options.stop = own.stop.unwrap_or(options.stop);
        options.rtol = own.rtol.unwrap_or(options.rtol);
        options.atol = own.atol.unwrap_or(options.atol);
        options.method = own.method.unwrap_or(options.method);
        options.max_step = own.max_step;
        if has_curves && options.stop > 0.0 {
            options.interval = Some(own.interval.unwrap_or(options.stop / VALUES));
            options.events = true;
        }
        options
    }

    fn limits(&self, names: &Names) -> Outcome<Vec<OwnLimit<'_>>> {
        let (cases, mut found) = (case_names(self.test), Vec::new());
        let mut errors = Vec::new();
        for place in &self.test.limits {
            if about(place, self.test, self.case).is_none() {
                continue;
            }
            let read = names.limit(&place.text, &cases);
            match read.and_then(|own| {
                Ok((names.scale_in(in_case(&place.text, &cases).0, &own.measure)?, own))
            }) {
                Ok((scale, limit)) => {
                    let mistakes = limit.mistakes().into_iter();
                    errors.extend(
                        mistakes.map(|own| {
                            self.bench.file.placed(place, own.with_code("invalid-test"))
                        }),
                    );
                    found.push(OwnLimit { place, limit, scale });
                }
                Err(error) => errors.push(self.bench.file.placed(place, error)),
            }
        }
        if errors.is_empty() { Ok(found) } else { Err(errors.into()) }
    }

    fn curves(&self, names: &Names, compiled: &CompiledModel) -> Outcome<Vec<OwnCurve<'_>>> {
        let (mut found, mut errors) = (Vec::new(), Vec::new());
        let variables = compiled.variables();
        for place in &self.test.curves {
            let Some(text) = about(place, self.test, self.case) else { continue };
            let own = own_curve(place, text, names).and_then(|own| {
                if variables.iter().any(|variable| variable.name == own.name) {
                    return Ok(own);
                }
                Err(wrong(format!("`{}` does not change in a run, so it has no curve", own.name)))
            });
            match own {
                Ok(own) => found.push(own),
                Err(error) => errors.extend(self.at(place)(error).messages().iter().cloned()),
            }
        }
        if errors.is_empty() { Ok(found) } else { Err(errors.into()) }
    }

    /// Runs the model and looks at limits and curves.
    fn measured(&mut self) -> Outcome<()> {
        let Built { model, inputs } = self.build()?;
        let mut compiled = model.compile(&CompileOptions::default())?;
        let names = Names::new(&model, &compiled, false);
        // Both have mistakes that people want to see at once.
        let (limits, curves) = match (self.limits(&names), self.curves(&names, &compiled)) {
            (Ok(limits), Ok(curves)) => (limits, curves),
            (limits, curves) => {
                let errors = [limits.err(), curves.err()].into_iter().flatten();
                let errors: Vec<_> = errors.flat_map(|own| own.messages().to_vec()).collect();
                return Err(errors.into());
            }
        };
        let measures: Vec<Measure> = limits.iter().map(|own| own.limit.measure.clone()).collect();
        let is_variable = |name: &str| compiled.variables().iter().any(|own| own.name == name);
        let mut constant: Vec<String> = measures.iter().map(|own| own.variable.clone()).collect();
        constant.retain(|name| !is_variable(name));
        constant.sort();
        constant.dedup();
        if !constant.is_empty() {
            for own in &limits {
                if matches!(own.limit.measure.kind, MeasureKind::Reaches { .. })
                    && constant.contains(&own.limit.measure.variable)
                {
                    let text = format!("{} is a parameter", own.limit.measure);
                    return Err(self.at(own.place)(wrong(text)));
                }
            }
            let options = CompileOptions { adjustable: constant, ..CompileOptions::default() };
            compiled = model.compile(&options)?;
        }
        let mut record: Vec<String> = curves.iter().map(|own| own.name.clone()).collect();
        record.sort();
        record.dedup();
        let options = self.settings(record, &compiled);
        let stop = options.stop;
        let mut run = compiled.simulate(&options)?;
        self.set_inputs(&mut run, &names, &inputs)?;
        let observer = Observer::new(&mut run.run, &measures)?;
        self.advance(&mut run)?;
        let readings = observer.readings(&run.run, stop)?;
        run.finish()?;
        let mut checks = Vec::new();
        for (own, reading) in limits.iter().zip(&readings) {
            let kept = own.limit.is_kept(compiled.inner(), reading.value, stop);
            checks.push(limit_check(own, *reading, kept));
        }
        let mut messages = Vec::new();
        if !curves.is_empty() {
            let results = run.results();
            let mut times = results.times()?.to_vec();
            // The end need not be a multiple of the interval.
            let end = Some(run.time()).filter(|end| times.last().is_none_or(|last| last < end));
            times.extend(end);
            let mut values = Vec::new();
            for own in &curves {
                let mut column = results.column(&own.name)?.to_vec();
                if end.is_some() {
                    column.push(run.value(&own.name, None)?);
                }
                values.push(column);
            }
            let columns: Vec<Curve<'_>> =
                values.iter().map(|values| Curve { times: &times, values }).collect();
            self.compare(&names, &curves, &columns, &mut checks, &mut messages);
        }
        self.run.checks = checks;
        self.run.messages = messages;
        Ok(())
    }

    /// Gives the inputs the values of the case.
    fn set_inputs(
        &self,
        run: &mut Simulation,
        names: &Names,
        inputs: &[(String, String)],
    ) -> Outcome<()> {
        for (name, text) in inputs {
            let value = names.value(name, text).map_err(Error::from);
            let value = value.map_err(|error| match self.case {
                Some(case) => self.at(&case.place)(error),
                None => error,
            })?;
            run.set(name, value, None)?;
        }
        Ok(())
    }

    fn advance(&self, run: &mut Simulation) -> Outcome<()> {
        let canceller = run.canceller();
        let stop = &self.options.stop;
        while stop.during(self.thread, canceller.clone(), || run.run())?
            == crate::solver::Progress::Paused
        {}
        Ok(())
    }

    /// Compares curves with the stored ones, or stores them.
    fn compare(
        &self,
        names: &Names,
        curves: &[OwnCurve<'_>],
        runs: &[Curve<'_>],
        checks: &mut Vec<TestCheck>,
        messages: &mut Vec<Diagnostic>,
    ) {
        let path = self.bench.stored(self.test, self.case);
        let shown = slashes(&path);
        let stored = match std::fs::read_to_string(&path) {
            Ok(text) => Stored::read(&text)
                .map_err(|problem| format!("`{shown}` cannot be read: {problem}")),
            Err(problem) if problem.kind() == std::io::ErrorKind::NotFound => {
                Err(format!("there are no stored curves in `{shown}`"))
            }
            Err(problem) => Err(format!("cannot open `{shown}`: {problem}")),
        };
        let mut differences = Vec::new();
        for (own, run) in curves.iter().zip(runs) {
            let found = stored.as_ref().map_err(Clone::clone).and_then(|stored| {
                let column = stored.columns.iter().find(|(name, ..)| *name == own.name);
                let (_, unit, values) =
                    column.ok_or_else(|| format!("`{}` is not stored in `{shown}`", own.name))?;
                let mut values = values.clone();
                names.values_in(&own.name, unit, &mut values).map_err(|error| error.message)?;
                let stored = Curve { times: &stored.times, values: &values };
                Ok(compare(stored, *run, own.value, own.time))
            });
            differences.push(found);
        }
        let is_same = |own: &Result<Difference, String>| *own == Ok(Difference::default());
        // Values that are no numbers are never equal to themselves.
        let more = stored.as_ref().is_ok_and(|stored| {
            stored.columns.iter().any(|(name, ..)| curves.iter().all(|own| own.name != *name))
        });
        let update = self.options.update && (more || !differences.iter().all(is_same));
        if update && let Err(problem) = store(&path, curves, runs) {
            let text = format!("cannot write `{shown}`: {problem}");
            messages.push(Diagnostic::error("unwritable", text));
            return;
        }
        for (own, found) in curves.iter().zip(differences) {
            if update {
                let mut check = TestCheck::new(CheckKind::Curve, own.place);
                check.variable.clone_from(&own.name);
                check.unit.clone_from(&own.scale.unit);
                check.updated = true;
                check.message = format!("stored in `{shown}`");
                checks.push(check);
                continue;
            }
            match found {
                Ok(found) => checks.push(curve_check(own, &found)),
                Err(problem) => {
                    let error = Diagnostic::error("no-stored-curve", problem)
                        .help("`rustscape test --update` stores the curves of this run");
                    messages.push(self.bench.file.placed(own.place, error));
                }
            }
        }
    }

    /// Runs a model that must not work.
    fn wanted_error(&mut self, wanted: &TestText) {
        let part = self.test.message.as_ref().map(|own| &*own.text);
        let came = self.try_all().err();
        let mut check = TestCheck::new(CheckKind::Error, wanted);
        let Some(error) = came else {
            check.status = TestStatus::Failed;
            check.message = format!("wanted the error `{}`, but the run had none", wanted.text);
            self.run.checks.push(check);
            return;
        };
        let errors: Vec<&Diagnostic> =
            error.messages().iter().filter(|own| own.severity == Severity::Error).collect();
        let has = |own: &&&Diagnostic| own.code.as_deref() == Some(&*wanted.text);
        let same: Vec<&Diagnostic> = errors.iter().filter(has).copied().collect();
        let said = |own: &&&Diagnostic| part.is_none_or(|part| own.message.contains(part));
        check.time = error.time();
        if let Some(found) = same.iter().find(said) {
            check.message.clone_from(&found.message);
            self.run.checks.push(check);
            return;
        }
        let file = self.bench.file.path.display().to_string();
        if same.is_empty() && (is_about_values(&error) || is_about(&error, &file)) {
            // The test is wrong, and not the model.
            self.run.messages = error.messages().to_vec();
            return;
        }
        check.status = TestStatus::Failed;
        let time = at(error.time());
        check.message = match part {
            Some(part) if !same.is_empty() => {
                format!("wanted an error that says `{part}`, but it says something else{time}")
            }
            _ => format!("wanted the error `{}`, but `{}` came{time}", wanted.text, error.code()),
        };
        self.run.checks.push(check);
        self.run.messages = error.messages().to_vec();
    }

    fn try_all(&self) -> Outcome<()> {
        let Built { model, inputs } = self.build()?;
        let compiled = model.compile(&CompileOptions::default())?;
        let names = Names::new(&model, &compiled, false);
        let mut run = compiled.simulate(&self.settings(Vec::new(), &compiled))?;
        self.set_inputs(&mut run, &names, &inputs)?;
        self.advance(&mut run)?;
        run.finish()
    }
}

fn store(path: &Path, curves: &[OwnCurve<'_>], runs: &[Curve<'_>]) -> std::io::Result<()> {
    let mut own = Stored::default();
    for (curve, run) in curves.iter().zip(runs) {
        if own.columns.iter().any(|(name, ..)| *name == curve.name) {
            continue;
        }
        own.times = run.times.to_vec();
        let values = run.values.iter().map(|value| curve.scale.show(*value)).collect();
        own.columns.push((curve.name.clone(), curve.scale.unit.clone(), values));
    }
    if let Some(directory) = path.parent() {
        std::fs::create_dir_all(directory)?;
    }
    std::fs::write(path, own.write())
}

/// `at 3.2 s`, if there is a time.
fn at(time: Option<f64>) -> String {
    time.map_or_else(String::new, |time| format!(" at {} s", short(time)))
}

fn limit_check(own: &OwnLimit<'_>, reading: Reading, kept: bool) -> TestCheck {
    let OwnLimit { place, limit, scale } = own;
    let mut check = TestCheck::new(CheckKind::Limit, place);
    check.variable.clone_from(&limit.measure.variable);
    check.unit.clone_from(&scale.unit);
    check.lower = limit.lower.map(|own| scale.show(own));
    check.upper = limit.upper.map(|own| scale.show(own));
    check.value = reading.value.map(|own| scale.show(own));
    // The time of a time is the same number again.
    let is_time = matches!(limit.measure.kind, MeasureKind::Reaches { .. });
    check.time = reading.time.filter(|_| !is_time);
    if !kept {
        check.status = TestStatus::Failed;
    }
    let show = |own: f64| quantity(Some(own), scale);
    let wanted = match (limit.lower, limit.upper) {
        (Some(lower), Some(upper)) if lower == upper => show(lower),
        (Some(lower), Some(upper)) => format!("{} to {}", show(lower), show(upper)),
        (Some(lower), None) => format!("at least {}", show(lower)),
        (None, Some(upper)) => format!("at most {}", show(upper)),
        (None, None) => "anything".to_owned(),
    };
    let came = quantity(reading.value, scale);
    let joined = if kept { "and" } else { "but" };
    check.message = format!("wanted {wanted}, {joined} got {came}{}", at(check.time));
    check
}

fn curve_check(own: &OwnCurve<'_>, found: &Difference) -> TestCheck {
    let mut check = TestCheck::new(CheckKind::Curve, own.place);
    check.variable.clone_from(&own.name);
    check.unit.clone_from(&own.scale.unit);
    let shown = |mut found: super::curve::Deviation| {
        found.stored = own.scale.show(found.stored);
        found.value = own.scale.show(found.value);
        found.difference = own.scale.difference(found.difference);
        found
    };
    check.first = found.first.map(shown);
    check.largest = found.largest.map(shown);
    check.ends = found.ends;
    let unit = if own.scale.unit == "1" { String::new() } else { format!(" {}", own.scale.unit) };
    let mut parts = Vec::new();
    if let (Some(first), Some(most)) = (check.first, check.largest) {
        check.value = Some(first.value);
        check.time = Some(first.time);
        parts.push(format!(
            "left the stored curve first at {} s: wanted {}{unit}, but got {}{unit}",
            short(first.time),
            short(first.stored),
            short(first.value)
        ));
        parts.push(format!(
            "the largest difference is {}{unit} at {} s",
            short(most.difference),
            short(most.time)
        ));
    }
    if let Some((stored, run)) = found.ends {
        let (stored, run) = (short(stored), short(run));
        parts.push(format!("the stored curve ends at {stored} s and the run at {run} s"));
    }
    if parts.is_empty() {
        "stayed near the stored curve".clone_into(&mut check.message);
    } else {
        check.status = TestStatus::Failed;
        check.message = parts.join("; ");
    }
    check
}
