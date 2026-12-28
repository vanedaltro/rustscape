//! Loading models.

use std::path::PathBuf;
use std::sync::RwLock;
use std::time::Duration;

use pyo3::exceptions::PyTypeError;
use pyo3::prelude::*;
use pyo3::types::PyBool;
use rustscape::multibody::Import;
use rustscape::session;
use rustscape::session::{
    CompileOptions, DesignStudy, Error, ExportOptions, FaultStudy, Isolation, MixedOptions,
    OptimiseOptions, Options, UnitOptions, dialect, export_kinds, input_derivative, unit_kind,
};

use crate::analysis::{Stop, Study, borrowed};
use crate::compiled::{Choices, CompiledModel};
use crate::data::{channels, make};
use crate::difference::Comparison;
use crate::digital::DigitalModel;
use crate::error::{messages, panicked, raise, refuse};
use crate::faults::{FaultTable, stated};
use crate::functions::Owned;
use crate::mixed::{self, End, MixedModel};
use crate::notebook;
use crate::optimise::{Question, Search, answer};
use crate::results::Results;
use crate::running::computed;

/// Model files that belong together.
///
/// The file `pumps/gear.scape` below a directory of the project defines the
/// component `pumps.gear`. Names under `foundation` belong to the built-in
/// library.
///
/// Args:
///     path: A model file or a directory, if there is one to begin with.
#[pyclass(module = "rustscape", frozen)]
pub struct Project(RwLock<session::Project>);

impl Project {
    /// Changes the project. Nobody holds the lock of the interpreter while
    /// waiting.
    fn change<T: Send>(
        &self,
        py: Python<'_>,
        work: impl FnOnce(&mut session::Project) -> Result<T, Error> + Send,
    ) -> PyResult<T> {
        let done = computed(py, || self.0.write().ok().map(|mut own| work(&mut own)))?;
        done.ok_or_else(|| panicked(py))?.map_err(|error| raise(py, &error))
    }

    fn read<T: Send>(
        &self,
        py: Python<'_>,
        work: impl FnOnce(&session::Project) -> T + Send,
    ) -> PyResult<T> {
        computed(py, || self.0.read().ok().map(|own| work(&own)))?.ok_or_else(|| panicked(py))
    }
}

#[pymethods]
impl Project {
    #[new]
    #[pyo3(signature = (path=None))]
    fn new(py: Python<'_>, path: Option<PathBuf>) -> PyResult<Self> {
        let own = Self(RwLock::new(session::Project::new()));
        if let Some(path) = path {
            own.add_path(py, path)?;
        }
        Ok(own)
    }

    /// A project with one text, as if it stood in a file with this path below
    /// the root, such as `pumps/gear.scape`.
    #[staticmethod]
    fn from_text(path: &str, text: &str) -> Self {
        Self(RwLock::new(session::Project::from_text(path, text)))
    }

    /// Adds a model file or a directory. A file that ends in `.osdi` holds compiled
    /// compact models. It is native code, which can do anything from now on: name
    /// only a file that you trust.
    fn add_path(&self, py: Python<'_>, path: PathBuf) -> PyResult<()> {
        self.change(py, |own| own.add_path(path))
    }

    /// Adds a file or directory with definitions that the models use.
    fn add_library(&self, py: Python<'_>, path: PathBuf) -> PyResult<()> {
        self.change(py, |own| own.add_library(path))
    }

    /// Adds a file in Verilog-A, which ends in `.va`, whose modules the
    /// components use. To a project in digital Verilog, it adds another file of
    /// this language, which ends in `.v`.
    fn add_verilog(&self, py: Python<'_>, path: PathBuf) -> PyResult<()> {
        self.change(py, |own| own.add_verilog(path))
    }

    /// Says which domain nets of a discipline have in files in Verilog-A, such as
    /// `foundation.electrical.electrical`. The usual disciplines have one.
    fn add_discipline(&self, py: Python<'_>, name: &str, domain: &str) -> PyResult<()> {
        self.change(py, |own| {
            own.add_discipline(name, domain);
            Ok(())
        })
    }

    /// Adds a robot from a file in URDF as a component with the name of the robot.
    /// Its first link is fixed to the ground, and each driven joint has a port with
    /// its name. `meshes` is the folder with the files of its meshes, where paths
    /// with `package://` begin; no file outside it is read. Without it, meshes are
    /// left out.
    #[pyo3(signature = (path, meshes=None))]
    fn add_robot(&self, py: Python<'_>, path: PathBuf, meshes: Option<PathBuf>) -> PyResult<()> {
        let import = Import { meshes, ..Import::default() };
        self.change(py, |own| own.add_robot_with(path, &import))
    }

    /// Adds a simulation unit of FMI 2.0 or 3.0 as a component.
    ///
    /// The file is read now, but nothing of it runs. Each run then loads the library
    /// in it, which is code of others with all rights of the program that hosts it.
    ///
    /// Args:
    ///     path: The file.
    ///     name: Its name in models. Without it, this is that of the file.
    ///     kind: `me` for Model Exchange, `cs` for Co-Simulation, or `auto` for
    ///         Model Exchange if the unit has it.
    ///     step: Seconds between two communication points of Co-Simulation.
    ///     tolerance: The relative tolerance for a solver in the unit.
    ///     outputs: Other variables of the unit that shall be outputs too.
    ///     isolate: Run the unit in a process of its own, so that a crash of the
    ///         unit is only an error of the run.
    ///     host: The program `rustscape` that hosts an isolated unit. Without it,
    ///         this is the one beside this program or in the search path.
    ///     time_limit: Seconds that an isolated unit may take for one answer; a
    ///         minute if not given.
    ///
    /// Returns what the user should know, as a list of `Message`.
    #[allow(clippy::too_many_arguments)]
    #[pyo3(signature = (
        path, name=None, *, kind="auto", step=None, tolerance=None, outputs=Vec::new(),
        isolate=false, host=None, time_limit=None
    ))]
    #[pyo3(text_signature = "($self, path, name=None, *, kind='auto', step=None, tolerance=None, \
        outputs=(), isolate=False, host=None, time_limit=None)")]
    fn add_unit<'py>(
        &self,
        py: Python<'py>,
        path: PathBuf,
        name: Option<&str>,
        kind: &str,
        step: Option<f64>,
        tolerance: Option<f64>,
        outputs: Vec<String>,
        isolate: bool,
        host: Option<PathBuf>,
        time_limit: Option<f64>,
    ) -> PyResult<Vec<Bound<'py, PyAny>>> {
        let mut isolation = Isolation { program: host, ..Isolation::default() };
        if let Some(seconds) = time_limit {
            let limit = Duration::try_from_secs_f64(seconds).ok().filter(|limit| !limit.is_zero());
            let text = "`time_limit` must be a positive number of seconds";
            isolation.time_limit = limit.ok_or_else(|| refuse(py, "invalid-setting", text))?;
        }
        let options = UnitOptions {
            kind: unit_kind(kind).map_err(|error| raise(py, &error))?,
            step,
            tolerance,
            outputs,
            isolation: isolate.then_some(isolation),
            ..UnitOptions::default()
        };
        let notes =
            self.change(py, |own| Ok(own.add_unit(path, name, options)?.notes().to_vec()))?;
        messages(py, &notes)
    }

    /// Answers models in Verilog-A and compiled ones that ask the simulator for a
    /// value with `$simparam`, such as `gmin`. Without an answer, they use the
    /// default that they name themselves, or fail if there is none.
    fn set_simulator_value(&self, py: Python<'_>, name: &str, value: f64) -> PyResult<()> {
        self.change(py, |own| {
            own.set_simulator_value(name, value);
            Ok(())
        })
    }

    /// Says for which program the netlists among the files were written: `ngspice`,
    /// the default, `ltspice` or `pspice`.
    fn set_dialect(&self, py: Python<'_>, name: &str) -> PyResult<()> {
        self.change(py, |own| {
            own.set_dialect(dialect(name)?);
            Ok(())
        })
    }

    /// Declares a function that equations of components in Scape call by its name.
    ///
    /// `Simulation.set_function` supplies it. `arguments` and `result` are units,
    /// such as "m/s", or "1" for a number. The function gets and returns numbers
    /// in SI units.
    #[allow(clippy::needless_pass_by_value, reason = "Python hands over a list")]
    fn add_function(
        &self,
        py: Python<'_>,
        name: &str,
        arguments: Vec<String>,
        result: &str,
    ) -> PyResult<()> {
        let units: Vec<&str> = arguments.iter().map(String::as_str).collect();
        self.change(py, |own| own.add_function(name, &units, result))
    }

    /// Adds a text as if it stood in a file with this path below the root.
    fn add_text(&self, py: Python<'_>, path: String, text: String) -> PyResult<()> {
        self.change(py, |own| {
            own.add_text(path, text);
            Ok(())
        })
    }

    /// The names of all components that can be built, without those of
    /// libraries.
    fn components(&self, py: Python<'_>) -> PyResult<Vec<String>> {
        self.read(py, session::Project::components)
    }

    /// Looks for mistakes in all files. Returns errors, warnings and notes as
    /// a list of `Message`.
    fn check<'py>(&self, py: Python<'py>) -> PyResult<Vec<Bound<'py, PyAny>>> {
        messages(py, &self.read(py, session::Project::check)?)
    }

    /// Adds the model files at a path as they are in a commit of the Git repository
    /// around it, and returns the full name of the commit. The files and the index
    /// of the repository stay as they are.
    ///
    /// Args:
    ///     path: A model file or a directory.
    ///     revision: A name that Git knows, such as `HEAD~1`, `main` or a tag.
    fn add_revision(&self, py: Python<'_>, path: PathBuf, revision: &str) -> PyResult<String> {
        self.change(py, |own| own.add_revision(path, revision))
    }

    /// Compares a component with the one in a newer version of the project, by its
    /// parts and connections. Spaces, comments and the order of declarations make
    /// no difference.
    ///
    /// Args:
    ///     newer: The other version.
    ///     component: Its name. It can be left out if each version has only one.
    #[pyo3(signature = (newer, component=None))]
    fn difference(
        &self,
        py: Python<'_>,
        newer: PyRef<'_, Self>,
        component: Option<&str>,
    ) -> PyResult<Comparison> {
        // Only one lock at a time, since both can be the same project.
        let newer = newer.read(py, Clone::clone)?;
        let found = self.read(py, |own| own.difference(&newer, component))?;
        found.map(Comparison).map_err(|error| raise(py, &error))
    }

    /// Builds a component with everything it contains.
    ///
    /// Args:
    ///     component: Its name. It can be left out if there is only one.
    ///     overrides: Values of parameters and start values as texts with
    ///         units, such as `{"gear.R": "4.7 kOhm"}`.
    ///     faults: What can fail during a run, each as a text such as
    ///         `lamp.burnt(from = 2 ms)`, `open(coil.p)` for a wire, or
    ///         `touch(a.p, b.n, from = call)`.
    #[pyo3(signature = (component=None, overrides=None, *, faults=Vec::new()))]
    #[pyo3(text_signature = "($self, component=None, overrides=None, *, faults=())")]
    fn model(
        &self,
        py: Python<'_>,
        component: Option<&str>,
        overrides: Option<&Bound<'_, PyAny>>,
        faults: Vec<String>,
    ) -> PyResult<Model> {
        let (given, faults) = (pairs(overrides)?, borrowed(&faults));
        let given: Vec<_> = given.iter().map(|(name, text)| (&**name, &**text)).collect();
        let model = self.read(py, |own| own.model_with_faults(component, &given, &faults))?;
        model.map(Model).map_err(|error| raise(py, &error))
    }

    /// Compares a model without faults with runs that have some.
    ///
    /// The table does not depend on the number of threads. A run that fails has
    /// its error in the table, and the others go on.
    ///
    /// Args:
    ///     component, overrides: As for `model`, for all runs.
    ///     cases: A text for each run besides the healthy one, as for the `faults`
    ///         of `model`. With ` + ` between them, several faults act together.
    ///         Without any, each fault that the parts state has a run.
    ///     outputs: Values at the end, such as `motor.i`, or the largest or smallest
    ///         during the run, such as `max(motor.i)`. Without any, the outputs of
    ///         the model.
    ///     input_derivatives, phasor, rotating: As in `Model.compile`.
    ///     stop, rtol, atol, method, max_step, record, conserve_impulses: As in
    ///         `CompiledModel.simulate`.
    ///     threads: Number of threads, 0 for one on each processor.
    ///     keep: Whether to keep the results of each run.
    ///     canceller: Stops the study early.
    ///     progress: Is called with the number of finished runs and that of all
    ///         runs, from any thread but only one at a time.
    #[allow(clippy::too_many_arguments)]
    #[pyo3(signature = (
        component=None, overrides=None, *, cases=Vec::new(), outputs=Vec::new(),
        input_derivatives=None, phasor=None, rotating=Vec::new(), stop=10.0, rtol=1e-6,
        atol=1e-9, method="bdf", max_step=None, record=None, conserve_impulses=false, threads=0,
        keep=false, canceller=None, progress=None
    ))]
    #[pyo3(text_signature = "($self, component=None, overrides=None, *, cases=(), outputs=(), \
        input_derivatives=None, phasor=None, rotating=(), stop=10.0, rtol=1e-06, atol=1e-09, \
        method='bdf', max_step=None, record=None, conserve_impulses=False, threads=0, \
        keep=False, canceller=None, progress=None)")]
    fn fault_study(
        &self,
        py: Python<'_>,
        component: Option<String>,
        overrides: Option<&Bound<'_, PyAny>>,
        cases: Vec<String>,
        outputs: Vec<String>,
        input_derivatives: Option<&Bound<'_, PyAny>>,
        phasor: Option<Frequency>,
        rotating: Vec<String>,
        stop: f64,
        rtol: f64,
        atol: f64,
        method: &str,
        max_step: Option<f64>,
        record: Option<Vec<String>>,
        conserve_impulses: bool,
        threads: usize,
        keep: bool,
        canceller: Option<&Bound<'_, Stop>>,
        progress: Option<&Bound<'_, PyAny>>,
    ) -> PyResult<FaultTable> {
        let sweep = Study::new(threads, keep, canceller, progress)?;
        let run = Choices { method, record }.read(py)?;
        let study = FaultStudy {
            component,
            overrides: pairs(overrides)?,
            cases,
            outputs,
            compile: compile_options(py, Vec::new(), input_derivatives, (phasor, rotating))?,
            run: Options { stop, rtol, atol, max_step, conserve_impulses, ..run },
            sweep: sweep.options.clone(),
        };
        // The function for progress may change the project.
        let project = self.read(py, session::Project::clone)?;
        let found = computed(py, || project.fault_study(&study))?;
        sweep.check()?;
        found.map(FaultTable).map_err(|error| raise(py, &error))
    }

    /// Finds the best design of a component like `Simulation.optimise`, and builds
    /// models again for what cannot change in a compiled one, such as the size of
    /// an array. What can be chosen becomes adjustable by itself.
    ///
    /// Args:
    ///     parameters: What can be chosen, a list of `DesignParameter`.
    ///     goals: One `Goal`, or a list of two.
    ///     limits: What must hold, a list of `Limit`.
    ///     cases: Values of parameters and inputs with which the design has to work,
    ///         such as `{"light": {"load": 1}, "heavy": {"load": 1.5}}`.
    ///     component, overrides: As in `model`.
    ///     input_derivatives, phasor, rotating: As in `Model.compile`.
    ///     stop, rtol, atol, method, max_step, record, conserve_impulses: As in
    ///         `CompiledModel.simulate`. What is recorded matters only for
    ///         functions as goals or limits.
    ///     starts: From how many places the search with derivatives starts.
    ///     seed: Chooses the random numbers.
    ///     runs: About how many runs the search may take.
    ///     combinations: Up to so many combinations of whole numbers, lists and
    ///         parts are all computed.
    ///     points: How many designs a curve for two goals has.
    ///     tolerance: The search ends when parameters change by less than this part
    ///         of their range.
    ///     threads: Number of threads, 0 for one on each processor.
    ///     canceller: Stops the search early. The best design so far is the answer.
    ///     progress: Is called with a `SearchProgress` now and then, from the thread
    ///         that called this method. If it raises, the search ends.
    #[allow(clippy::too_many_arguments)]
    #[pyo3(signature = (
        parameters, goals, limits=None, *, cases=None, component=None, overrides=None,
        input_derivatives=None, phasor=None, rotating=Vec::new(), stop=10.0, rtol=1e-6,
        atol=1e-9, method="bdf", max_step=None, record=None, conserve_impulses=false, starts=8,
        seed=1, runs=20000, combinations=10000, points=11, tolerance=1e-6, threads=0,
        canceller=None, progress=None
    ))]
    #[pyo3(text_signature = "($self, parameters, goals, limits=(), *, cases=None, \
        component=None, overrides=None, input_derivatives=None, phasor=None, rotating=(), \
        stop=10.0, rtol=1e-06, atol=1e-09, method='bdf', max_step=None, record=None, \
        conserve_impulses=False, starts=8, seed=1, runs=20000, combinations=10000, points=11, \
        tolerance=1e-06, threads=0, canceller=None, progress=None)")]
    fn optimise<'py>(
        &self,
        py: Python<'py>,
        parameters: &Bound<'py, PyAny>,
        goals: &Bound<'py, PyAny>,
        limits: Option<&Bound<'py, PyAny>>,
        cases: Option<&Bound<'py, PyAny>>,
        component: Option<String>,
        overrides: Option<&Bound<'py, PyAny>>,
        input_derivatives: Option<&Bound<'py, PyAny>>,
        phasor: Option<Frequency>,
        rotating: Vec<String>,
        stop: f64,
        rtol: f64,
        atol: f64,
        method: &str,
        max_step: Option<f64>,
        record: Option<Vec<String>>,
        conserve_impulses: bool,
        starts: usize,
        seed: u64,
        runs: usize,
        combinations: usize,
        points: usize,
        tolerance: f64,
        threads: usize,
        canceller: Option<&Bound<'py, Stop>>,
        progress: Option<&Bound<'py, PyAny>>,
    ) -> PyResult<Bound<'py, PyAny>> {
        let question = Question::new(parameters, goals, limits, cases)?;
        let options = OptimiseOptions {
            starts,
            seed,
            runs,
            combinations,
            points,
            tolerance,
            threads,
            ..OptimiseOptions::default()
        };
        let search = Search::new(options, canceller, progress)?;
        let run = Choices { method, record }.read(py)?;
        let mut study = DesignStudy {
            component,
            overrides: pairs(overrides)?,
            compile: compile_options(py, Vec::new(), input_derivatives, (phasor, rotating))?,
            run: Options { stop, rtol, atol, max_step, conserve_impulses, ..run },
            problem: question.problem.clone(),
            search: OptimiseOptions::default(),
            functions: search.functions(py, &question, &Owned::default()),
        };
        // The function for progress may change the project.
        let project = self.read(py, session::Project::clone)?;
        let found = search.run(py, &question, |options| {
            study.search = options.clone();
            project.optimise(&study)
        })?;
        answer(py, &question, found)
    }

    /// Whether this is a design in digital Verilog, which has no equations.
    #[getter]
    fn is_digital(&self, py: Python<'_>) -> PyResult<bool> {
        self.read(py, session::Project::is_digital)
    }

    /// Builds a design in digital Verilog.
    ///
    /// Args:
    ///     module: The uppermost module. Without it, these are all modules that no
    ///         other one uses.
    ///     overrides: Values of parameters as texts of the language, such as
    ///         `{"WIDTH": "8", "stage.INIT": "4'b0101"}`.
    #[pyo3(signature = (module=None, overrides=None))]
    fn digital(
        &self,
        py: Python<'_>,
        module: Option<&str>,
        overrides: Option<&Bound<'_, PyAny>>,
    ) -> PyResult<DigitalModel> {
        let given = pairs(overrides)?;
        let given: Vec<_> = given.iter().map(|(name, text)| (&**name, &**text)).collect();
        let model = self.read(py, |own| own.digital(module, &given))?;
        model.map(DigitalModel).map_err(|error| raise(py, &error))
    }

    /// Whether this is a program in Verilog-AMS, which has a digital and an analog
    /// part.
    #[getter]
    fn is_mixed(&self, py: Python<'_>) -> PyResult<bool> {
        self.read(py, session::Project::is_mixed)
    }

    /// Builds a program in Verilog-AMS.
    ///
    /// Args:
    ///     module: The uppermost module. Without it, this is the one that no other
    ///         one uses.
    ///     overrides: Values of parameters as texts of the language.
    ///     rules: The name of the `connectrules` that decide which converters stand
    ///         between nets of both parts.
    ///     detailed: Resolve disciplines in the detailed way of the language.
    ///     links: Other connections between both parts and pins of the program, as
    ///         pairs of `End`. The second one gets what the first one has.
    ///     adjustable: As in `Model.compile`.
    ///     input_derivatives, phasor, rotating: As in `Model.compile`.
    #[allow(clippy::too_many_arguments)]
    #[pyo3(signature = (
        module=None, overrides=None, *, rules=None, detailed=false, links=Vec::new(),
        adjustable=Vec::new(), input_derivatives=None, phasor=None, rotating=Vec::new()
    ))]
    #[pyo3(text_signature = "($self, module=None, overrides=None, *, rules=None, detailed=False, \
        links=(), adjustable=(), input_derivatives=None, phasor=None, rotating=())")]
    fn mixed(
        &self,
        py: Python<'_>,
        module: Option<&str>,
        overrides: Option<&Bound<'_, PyAny>>,
        rules: Option<String>,
        detailed: bool,
        links: Vec<(End, End)>,
        adjustable: Vec<String>,
        input_derivatives: Option<&Bound<'_, PyAny>>,
        phasor: Option<Frequency>,
        rotating: Vec<String>,
    ) -> PyResult<MixedModel> {
        let compile = compile_options(py, adjustable, input_derivatives, (phasor, rotating))?;
        let options = MixedOptions { rules, detailed, links: mixed::links(py, links)?, compile };
        let given = pairs(overrides)?;
        let given: Vec<_> = given.iter().map(|(name, text)| (&**name, &**text)).collect();
        let model = self.read(py, |own| own.mixed(module, &given, &options))?;
        model.map(MixedModel).map_err(|error| raise(py, &error))
    }

    fn __repr__(&self, py: Python<'_>) -> PyResult<String> {
        if self.is_digital(py)? {
            return Ok("<rustscape.Project in digital Verilog>".to_owned());
        }
        if self.is_mixed(py)? {
            return Ok("<rustscape.Project in Verilog-AMS>".to_owned());
        }
        let names = self.components(py)?;
        Ok(match names.as_slice() {
            [] => "<rustscape.Project without components>".to_owned(),
            [name] => format!("<rustscape.Project with {name}>"),
            [first, .., last] => {
                format!("<rustscape.Project with {} components, {first} to {last}>", names.len())
            }
        })
    }
}

/// The names and texts of a mapping, in its order.
pub fn pairs(mapping: Option<&Bound<'_, PyAny>>) -> PyResult<Vec<(String, String)>> {
    let Some(mapping) = mapping else { return Ok(Vec::new()) };
    mapping.call_method0("items")?.try_iter()?.map(|pair| pair?.extract()).collect()
}

/// A frequency in hertz, from a number or a text such as `50 Hz`.
pub struct Frequency(f64);

impl<'py> FromPyObject<'_, 'py> for Frequency {
    type Error = PyErr;

    fn extract(object: Borrowed<'_, 'py, PyAny>) -> PyResult<Self> {
        // It would count as 0 or 1 Hz.
        if object.is_instance_of::<PyBool>() {
            let text = "expected a frequency such as 50 or '50 Hz', not a bool";
            return Err(PyTypeError::new_err(text));
        }
        match object.extract::<String>() {
            Ok(text) => hertz(object.py(), &text).map(Self),
            Err(_) => object.extract().map(Self),
        }
    }
}

/// How to compile a model.
fn compile_options(
    py: Python<'_>,
    adjustable: Vec<String>,
    input_derivatives: Option<&Bound<'_, PyAny>>,
    (phasor, rotating): (Option<Frequency>, Vec<String>),
) -> PyResult<CompileOptions> {
    let known = |(name, text): (String, String)| Ok((name, input_derivative(&text)?));
    let input_derivatives = pairs(input_derivatives)?.into_iter().map(known);
    let input_derivatives = input_derivatives.collect::<Result<_, Error>>();
    let input_derivatives = input_derivatives.map_err(|error| raise(py, &error))?;
    let mut options = CompileOptions { adjustable, input_derivatives, phasor: None };
    let set = options.set_phasor(phasor.map(|own| own.0), rotating);
    set.map_err(|error| raise(py, &error))?;
    Ok(options)
}

/// A component with everything it contains.
///
/// It comes from `Project.model` or `rustscape.build.Library.model`.
#[pyclass(module = "rustscape", frozen)]
pub struct Model(session::Model);

impl Model {
    pub fn new(model: session::Model) -> Self {
        Self(model)
    }
}

#[pymethods]
impl Model {
    /// The name of the component.
    #[getter]
    fn name(&self) -> &str {
        self.0.name()
    }

    /// What is probably wrong but does not prevent using the model.
    #[getter]
    fn warnings<'py>(&self, py: Python<'py>) -> PyResult<Vec<Bound<'py, PyAny>>> {
        messages(py, &self.0.warnings())
    }

    /// All parameters as a list of `Channel`.
    #[getter]
    fn parameters<'py>(&self, py: Python<'py>) -> PyResult<Vec<Bound<'py, PyAny>>> {
        channels(py, &self.0.parameters())
    }

    /// The parts of the model and the connections between them, as a `Figure`.
    /// Chosen faults are not in it.
    ///
    /// Args:
    ///     levels: How many levels of parts within parts to show.
    #[pyo3(signature = (levels=1))]
    fn diagram<'py>(&self, py: Python<'py>, levels: usize) -> PyResult<Bound<'py, PyAny>> {
        let diagram = computed(py, || self.0.diagram(levels))?;
        notebook::figure(py, self.0.name(), diagram)
    }

    /// What a notebook shows.
    #[pyo3(name = "_repr_html_")]
    fn shown<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyAny>> {
        let diagram = computed(py, || self.0.diagram(1))?;
        let groups = [("parameter", self.0.parameters())];
        notebook::model(py, self.0.name(), diagram, &groups, &[])
    }

    /// The faults that its parts state, as a list of `Fault`. Any wire can open
    /// and any two nodes can touch besides.
    #[getter]
    fn stated_faults<'py>(&self, py: Python<'py>) -> PyResult<Vec<Bound<'py, PyAny>>> {
        stated(py, self.0.stated_faults())
    }

    /// Prepares the model for running.
    ///
    /// Args:
    ///     adjustable: Names of parameters that can change without compiling
    ///         again.
    ///     input_derivatives: What is known about the rate of change of inputs:
    ///         `zero`, `supplied`, or the time constant of a filter such as
    ///         `10 ms`. It is needed only where the rate matters.
    ///     phasor: A frequency in hertz, or as a text such as `50 Hz`. The
    ///         amplitudes of what alternates with it are then computed.
    ///     rotating: With `phasor`, names of angles that turn with the network.
    #[pyo3(signature = (
        *, adjustable=Vec::new(), input_derivatives=None, phasor=None, rotating=Vec::new()
    ))]
    #[pyo3(text_signature = "($self, *, adjustable=(), input_derivatives=None, phasor=None, \
        rotating=())")]
    fn compile(
        &self,
        py: Python<'_>,
        adjustable: Vec<String>,
        input_derivatives: Option<&Bound<'_, PyAny>>,
        phasor: Option<Frequency>,
        rotating: Vec<String>,
    ) -> PyResult<CompiledModel> {
        let options = compile_options(py, adjustable, input_derivatives, (phasor, rotating))?;
        let compiled = computed(py, || self.0.compile(&options))?;
        compiled.map(CompiledModel).map_err(|error| raise(py, &error))
    }

    /// Splits the model at the couplers in it, such as
    /// `foundation.electrical.couplers.split_inductor`, and runs it in pieces with
    /// steps of their own. Returns a `SplitRun`.
    ///
    /// Args:
    ///     interval: Record at multiples of this time. It is needed, because each
    ///         piece has steps of its own.
    ///     threads: How many pieces are computed at the same time, 0 for one on each
    ///         processor. The results are the same for every number.
    ///     stop: As in `CompiledModel.simulate`, and so on.
    #[allow(clippy::too_many_arguments)]
    #[pyo3(signature = (
        *, stop=10.0, rtol=1e-6, atol=1e-9, method="bdf", max_step=None, record=None,
        without=Vec::new(), interval=None, conserve_impulses=false, memory_limit=None, threads=0
    ))]
    #[pyo3(text_signature = "($self, *, stop=10.0, rtol=1e-06, atol=1e-09, method='bdf', \
        max_step=None, record=None, without=(), interval=None, conserve_impulses=False, \
        memory_limit=None, threads=0)")]
    fn run_split<'py>(
        &self,
        py: Python<'py>,
        stop: f64,
        rtol: f64,
        atol: f64,
        method: &str,
        max_step: Option<f64>,
        record: Option<Vec<String>>,
        without: Vec<String>,
        interval: Option<f64>,
        conserve_impulses: bool,
        memory_limit: Option<usize>,
        threads: usize,
    ) -> PyResult<Bound<'py, PyAny>> {
        let options = Options {
            stop,
            rtol,
            atol,
            max_step,
            without,
            interval,
            conserve_impulses,
            memory_limit,
            threads,
            ..Choices { method, record }.read(py)?
        };
        let run = || {
            let mut run = self.0.split(&session::CompileOptions::default())?.simulate(&options)?;
            run.run()?;
            Ok((run.results()?, run.report(), run.warnings()))
        };
        let (results, report, warnings) = computed(py, run)?.map_err(|error| raise(py, &error))?;
        let error = |own: &session::CouplerError| {
            make(py, "CouplerError", (&own.coupler, own.error, own.largest))
        };
        let couplers: Vec<_> = report.couplers.iter().map(error).collect::<PyResult<_>>()?;
        let results = Bound::new(py, Results(results))?;
        make(py, "SplitRun", (results, couplers, messages(py, &warnings)?, report.to_string()))
    }

    /// Runs the model once in one piece and proposes components that a coupler could
    /// replace, with the gain and the error to expect. Splits nothing. Returns
    /// `SplitPlaces`.
    ///
    /// Args:
    ///     threads: How many pieces would be computed at the same time, 0 for one on
    ///         each processor.
    ///     stop: As in `CompiledModel.simulate`, and so on.
    #[allow(clippy::too_many_arguments)]
    #[pyo3(signature = (
        *, stop=10.0, rtol=1e-6, atol=1e-9, method="bdf", max_step=None, threads=0
    ))]
    #[pyo3(text_signature = "($self, *, stop=10.0, rtol=1e-06, atol=1e-09, method='bdf', \
        max_step=None, threads=0)")]
    fn places_to_split<'py>(
        &self,
        py: Python<'py>,
        stop: f64,
        rtol: f64,
        atol: f64,
        method: &str,
        max_step: Option<f64>,
        threads: usize,
    ) -> PyResult<Bound<'py, PyAny>> {
        let run = Choices { method, record: None }.read(py)?;
        let options = Options { stop, rtol, atol, max_step, threads, ..run };
        let find = || self.0.places_to_split(&session::CompileOptions::default(), &options);
        let found = computed(py, find)?.map_err(|error| raise(py, &error))?;
        let place = |own: &session::SplitPlace| {
            let (component, coupler) = (&own.component, &own.coupler);
            let numbers = (own.delay_time, own.error, own.largest, own.gain);
            let (delay, error, largest, gain) = numbers;
            make(py, "SplitPlace", (component, coupler, delay, error, largest, gain))
        };
        let places: Vec<_> = found.places.iter().map(place).collect::<PyResult<_>>()?;
        let text = found.to_string();
        make(py, "SplitPlaces", (places, found.together, found.gain, found.reason, text))
    }

    /// Connects the model, whose variables and inputs are the analog part, with a
    /// design in digital Verilog or with pins of the program.
    ///
    /// Args:
    ///     digital: The design, or `None` for pins alone.
    ///     links: What acts on what, as pairs of `End`. The second one gets what
    ///         the first one has.
    ///     adjustable: As in `compile`.
    ///     input_derivatives, phasor, rotating: As in `compile`.
    #[allow(clippy::too_many_arguments)]
    #[pyo3(signature = (
        digital, links, *, adjustable=Vec::new(), input_derivatives=None, phasor=None,
        rotating=Vec::new()
    ))]
    #[pyo3(text_signature = "($self, digital, links, *, adjustable=(), input_derivatives=None, \
        phasor=None, rotating=())")]
    fn coupled(
        &self,
        py: Python<'_>,
        digital: Option<&Bound<'_, DigitalModel>>,
        links: Vec<(End, End)>,
        adjustable: Vec<String>,
        input_derivatives: Option<&Bound<'_, PyAny>>,
        phasor: Option<Frequency>,
        rotating: Vec<String>,
    ) -> PyResult<MixedModel> {
        let links = mixed::links(py, links)?;
        let options = compile_options(py, adjustable, input_derivatives, (phasor, rotating))?;
        let digital = digital.map(|own| own.get().0.clone());
        let model = computed(py, || self.0.coupled(digital.as_ref(), &links, &options))?;
        model.map(MixedModel).map_err(|error| raise(py, &error))
    }

    /// Writes the model as a unit of FMI 3.0, which other tools can run.
    ///
    /// Args:
    ///     path: The file, which should end in `.fmu`.
    ///     kinds: `cs` for Co-Simulation, `me` for Model Exchange, `both`, or
    ///         `auto` for all that the model allows.
    ///     name: The name of the libraries in the unit.
    ///     outputs: Variables that are outputs, besides the declared ones.
    ///     runtimes: Runtime libraries for the platforms on which the unit shall
    ///         run. Without any, it is the one beside this program, for systems
    ///         like this one.
    ///     adjustable: Parameters that are tunable.
    ///     input_derivatives, phasor, rotating: As in `compile`.
    ///     stop: The usual length of a run in seconds.
    ///     rtol: As in `CompiledModel.simulate`, and so on, for Co-Simulation.
    ///
    /// Returns what the user should know, as a list of `Message`.
    #[allow(clippy::too_many_arguments)]
    #[pyo3(signature = (
        path, *, kinds="auto", name=None, outputs=Vec::new(), runtimes=Vec::new(),
        adjustable=Vec::new(), input_derivatives=None, phasor=None, rotating=Vec::new(),
        stop=10.0, rtol=1e-6, atol=1e-9, method="bdf", max_step=None
    ))]
    #[pyo3(text_signature = "($self, path, *, kinds='auto', name=None, outputs=(), runtimes=(), \
        adjustable=(), input_derivatives=None, phasor=None, rotating=(), stop=10.0, rtol=1e-06, \
        atol=1e-09, method='bdf', max_step=None)")]
    fn export_unit<'py>(
        &self,
        py: Python<'py>,
        path: PathBuf,
        kinds: &str,
        name: Option<String>,
        outputs: Vec<String>,
        runtimes: Vec<PathBuf>,
        adjustable: Vec<String>,
        input_derivatives: Option<&Bound<'_, PyAny>>,
        phasor: Option<Frequency>,
        rotating: Vec<String>,
        stop: f64,
        rtol: f64,
        atol: f64,
        method: &str,
        max_step: Option<f64>,
    ) -> PyResult<Vec<Bound<'py, PyAny>>> {
        let run =
            Options { stop, rtol, atol, max_step, ..Choices { method, record: None }.read(py)? };
        let options = ExportOptions {
            kinds: export_kinds(kinds).map_err(|error| raise(py, &error))?,
            name,
            outputs,
            runtimes,
            compile: compile_options(py, adjustable, input_derivatives, (phasor, rotating))?,
            run,
        };
        let unit = computed(py, || {
            let unit = self.0.export_unit(&options)?;
            unit.save(path)?;
            Ok(unit.notes)
        })?;
        messages(py, &unit.map_err(|error: Error| raise(py, &error))?)
    }

    fn __repr__(&self) -> String {
        format!("<rustscape.Model {}>", self.0.name())
    }
}

/// Reads a time such as `2 ms` or `3 hr` and returns it in seconds.
#[pyfunction]
pub fn seconds(py: Python<'_>, text: &str) -> PyResult<f64> {
    session::seconds(text).map_err(|error| raise(py, &error))
}

/// Reads a frequency such as `50 Hz` or `0.4 kHz` and returns it in hertz.
#[pyfunction]
pub fn hertz(py: Python<'_>, text: &str) -> PyResult<f64> {
    session::hertz(text).map_err(|error| raise(py, &error))
}
