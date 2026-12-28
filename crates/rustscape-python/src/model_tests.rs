//! Tests that stand beside models.

use std::path::PathBuf;

use pyo3::prelude::*;
use rustscape::session;
use rustscape::session::TestOptions;

use crate::analysis::{Stop, Study};
use crate::data::make;
use crate::error::{messages, raise};
use crate::running::computed;

/// Paths, of which one can stand for itself.
#[derive(FromPyObject)]
pub enum Paths {
    One(PathBuf),
    Many(Vec<PathBuf>),
}

/// Runs the tests that stand beside models, in files such as `motor.test.toml`,
/// like the command `rustscape test`. A test that fails or cannot run raises
/// nothing; the report says it.
///
/// Args:
///     paths: A file or a directory, or a list of them.
///     names: Only tests with one of these texts in their name
///         `FILE: TEST / CASE`.
///     update: Whether to store curves that are missing or that a run has left.
///     threads: How many tests run at the same time, or 0 for one on each
///         processor. The report does not depend on it.
///     canceller: A `Stop` that ends the tests early.
///     progress: Is called with the numbers of finished tests and of all, from any
///         thread but only one at a time.
///
/// Raises:
///     Error: With the code `no-tests` if there are none.
#[pyfunction]
#[pyo3(signature = (paths=None, *, names=Vec::new(), update=false, threads=0, canceller=None, progress=None))]
#[pyo3(text_signature = "(paths='.', *, names=(), update=False, threads=0, canceller=None, \
    progress=None)")]
pub fn run_tests(
    py: Python<'_>,
    paths: Option<Paths>,
    names: Vec<String>,
    update: bool,
    threads: usize,
    canceller: Option<&Bound<'_, Stop>>,
    progress: Option<&Bound<'_, PyAny>>,
) -> PyResult<TestReport> {
    let study = Study::new(threads, false, canceller, progress)?;
    let paths = match paths {
        None => vec![PathBuf::from(".")],
        Some(Paths::One(path)) => vec![path],
        Some(Paths::Many(paths)) => paths,
    };
    let options = TestOptions {
        names,
        update,
        threads,
        progress: study.options.progress.clone(),
        stop: study.options.stop.clone(),
        ..TestOptions::default()
    };
    let report = computed(py, || session::run_tests(&paths, &options))?;
    study.check()?;
    report.map(TestReport).map_err(|error| raise(py, &error))
}

/// What the tests of `run_tests` found. As a text, it is what the command shows.
#[pyclass(module = "rustscape", frozen)]
pub struct TestReport(session::TestReport);

#[pymethods]
impl TestReport {
    /// Tells pytest that this is no class with tests.
    #[classattr]
    fn __test__() -> bool {
        false
    }

    /// The files as a list of `TestFile`.
    #[getter]
    fn files<'py>(&self, py: Python<'py>) -> PyResult<Vec<Bound<'py, PyAny>>> {
        let file = |own: &session::FileReport| {
            let runs = own.runs.iter().map(|own| run(py, own)).collect::<PyResult<Vec<_>>>()?;
            let mistakes = messages(py, &own.messages)?;
            make(py, "TestFile", (&own.path, runs, mistakes, &own.unused))
        };
        self.0.files.iter().map(file).collect()
    }

    /// `failed` if a test failed, otherwise `broken` if one could not run, otherwise
    /// `passed`.
    #[getter]
    fn status(&self) -> &'static str {
        self.0.status().name()
    }

    /// Whether all tests ran and found everything as wanted.
    #[getter]
    fn passed(&self) -> bool {
        self.0.passed()
    }

    /// Whether the tests were stopped, so that some may be missing.
    #[getter]
    fn stopped(&self) -> bool {
        self.0.stopped
    }

    /// What `rustscape test` shows.
    fn to_text(&self) -> String {
        self.0.to_text()
    }

    /// What `rustscape test --format json` writes.
    fn to_json(&self) -> String {
        self.0.to_json()
    }

    /// The report as JUnit XML, for services.
    fn to_junit(&self) -> String {
        self.0.to_junit()
    }

    fn __str__(&self) -> String {
        self.0.to_text()
    }

    fn __repr__(&self) -> String {
        format!("<rustscape.TestReport {} with {} runs>", self.status(), self.0.runs().count())
    }
}

fn run<'py>(py: Python<'py>, own: &session::TestRun) -> PyResult<Bound<'py, PyAny>> {
    let checks = own.checks.iter().map(|own| check(py, own)).collect::<PyResult<Vec<_>>>()?;
    let fields = (
        &own.test,
        own.case.as_deref(),
        own.line,
        own.column,
        own.status.name(),
        checks,
        messages(py, &own.messages)?,
        own.seconds,
    );
    make(py, "TestRun", fields)
}

fn check<'py>(py: Python<'py>, own: &session::TestCheck) -> PyResult<Bound<'py, PyAny>> {
    let deviation = |own: &session::Deviation| {
        make(py, "TestDeviation", (own.time, own.stored, own.value, own.difference))
    };
    let fields = [
        own.kind.name().into_pyobject(py)?.into_any(),
        (&own.text).into_pyobject(py)?.into_any(),
        own.line.into_pyobject(py)?.into_any(),
        own.column.into_pyobject(py)?.into_any(),
        own.status.name().into_pyobject(py)?.into_any(),
        (&own.variable).into_pyobject(py)?.into_any(),
        (&own.unit).into_pyobject(py)?.into_any(),
        own.lower.into_pyobject(py)?.into_any(),
        own.upper.into_pyobject(py)?.into_any(),
        own.value.into_pyobject(py)?.into_any(),
        own.time.into_pyobject(py)?.into_any(),
        own.first.as_ref().map(deviation).transpose()?.into_pyobject(py)?.into_any(),
        own.largest.as_ref().map(deviation).transpose()?.into_pyobject(py)?.into_any(),
        own.ends.into_pyobject(py)?.into_any(),
        own.updated.into_pyobject(py)?.to_owned().into_any(),
        (&own.message).into_pyobject(py)?.into_any(),
    ];
    make(py, "TestCheck", pyo3::types::PyTuple::new(py, fields)?)
}
