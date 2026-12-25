//! Loading models.

use std::path::PathBuf;
use std::sync::RwLock;

use pyo3::prelude::*;
use rustscape::session;
use rustscape::session::{CompileOptions, Error, input_derivative};

use crate::compiled::CompiledModel;
use crate::data::channels;
use crate::digital::DigitalModel;
use crate::error::{messages, panicked, raise};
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

    /// Builds a component with everything it contains.
    ///
    /// Args:
    ///     component: Its name. It can be left out if there is only one.
    ///     overrides: Values of parameters and start values as texts with
    ///         units, such as `{"gear.R": "4.7 kOhm"}`.
    #[pyo3(signature = (component=None, overrides=None))]
    fn model(
        &self,
        py: Python<'_>,
        component: Option<&str>,
        overrides: Option<&Bound<'_, PyAny>>,
    ) -> PyResult<Model> {
        let given = pairs(overrides)?;
        let given: Vec<_> = given.iter().map(|(name, text)| (&**name, &**text)).collect();
        let model = self.read(py, |own| own.model(component, &given))?;
        model.map(Model).map_err(|error| raise(py, &error))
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

    fn __repr__(&self, py: Python<'_>) -> PyResult<String> {
        if self.is_digital(py)? {
            return Ok("<rustscape.Project in digital Verilog>".to_owned());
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
fn pairs(mapping: Option<&Bound<'_, PyAny>>) -> PyResult<Vec<(String, String)>> {
    let Some(mapping) = mapping else { return Ok(Vec::new()) };
    mapping.call_method0("items")?.try_iter()?.map(|pair| pair?.extract()).collect()
}

/// A component with everything it contains.
///
/// It comes from `Project.model` or `rustscape.build.Library.model`.
#[pyclass(module = "rustscape", frozen)]
pub struct Model(session::Model);

impl From<rustscape::Model> for Model {
    fn from(model: rustscape::Model) -> Self {
        Self(model.into())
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

    /// Prepares the model for running.
    ///
    /// Args:
    ///     adjustable: Names of parameters that can change without compiling
    ///         again.
    ///     input_derivatives: What is known about the rate of change of inputs:
    ///         `zero`, `supplied`, or the time constant of a filter such as
    ///         `10 ms`. It is needed only where the rate matters.
    #[pyo3(signature = (*, adjustable=Vec::new(), input_derivatives=None))]
    #[pyo3(text_signature = "($self, *, adjustable=(), input_derivatives=None)")]
    fn compile(
        &self,
        py: Python<'_>,
        adjustable: Vec<String>,
        input_derivatives: Option<&Bound<'_, PyAny>>,
    ) -> PyResult<CompiledModel> {
        let known = |(name, text): (String, String)| Ok((name, input_derivative(&text)?));
        let input_derivatives = pairs(input_derivatives)?.into_iter().map(known);
        let input_derivatives = input_derivatives.collect::<Result<_, Error>>();
        let input_derivatives = input_derivatives.map_err(|error| raise(py, &error))?;
        let options = CompileOptions { adjustable, input_derivatives, ..CompileOptions::default() };
        let compiled = computed(py, || self.0.compile(&options))?;
        compiled.map(CompiledModel).map_err(|error| raise(py, &error))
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
