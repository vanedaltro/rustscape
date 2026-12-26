//! Mechanisms from the assemblies of CAD files.

use std::path::PathBuf;

use pyo3::exceptions::PyTypeError;
use pyo3::prelude::*;
use pyo3::types::{PyBool, PyBytes};
use rustscape::session::{self, AssemblyOptions, AssemblyText, JointChoice, Matrix, Outcome};
use rustscape::step::Site;

use crate::analysis::items;
use crate::data::{make, matrix};
use crate::error::{message, messages, raise};
use crate::running::computed;

/// The parts of a STEP file in their places, which become a mechanism in Scape.
///
/// `write` makes a text in which every part keeps its place, `accept` puts some of
/// the `joints` into it that the shapes suggest, and `update` brings a text up to
/// date when the file has changed. None of them writes a file.
///
/// Args:
///     path: The file, which ends in `.step` or `.stp`.
#[pyclass(module = "rustscape", frozen)]
pub struct Assembly(session::Assembly);

fn options(
    density: Option<f64>,
    masses: Option<&Bound<'_, PyAny>>,
    name: Option<String>,
    file: Option<String>,
) -> PyResult<AssemblyOptions> {
    let masses = masses.map(items).transpose()?.unwrap_or_default();
    Ok(AssemblyOptions { name, file, density, masses })
}

fn three_by_three(py: Python<'_>, own: [[f64; 3]; 3]) -> PyResult<Bound<'_, PyAny>> {
    matrix(py, &Matrix { rows: 3, columns: 3, values: own.concat() })
}

fn choice(own: &Bound<'_, PyAny>) -> PyResult<JointChoice> {
    if own.is_instance_of::<PyBool>() {
        return Err(PyTypeError::new_err("a joint is a number or a JointChoice, not a bool"));
    }
    if let Ok(joint) = own.extract() {
        return Ok(JointChoice::new(joint));
    }
    if !own.hasattr("joint")? {
        let kind = own.get_type().name()?;
        let text = format!("a joint is a number from 0 on or a JointChoice, not {kind}");
        return Err(PyTypeError::new_err(text));
    }
    Ok(JointChoice {
        joint: own.getattr("joint")?.extract()?,
        kind: own.getattr("kind")?.extract()?,
        name: own.getattr("name")?.extract()?,
    })
}

impl Assembly {
    /// Runs a function without the lock of the interpreter.
    fn ask<T: Send>(
        &self,
        py: Python<'_>,
        work: impl FnOnce(&session::Assembly) -> Outcome<T> + Send,
    ) -> PyResult<T> {
        computed(py, || work(&self.0))?.map_err(|error| raise(py, &error))
    }

    fn made<'py>(
        &self,
        py: Python<'py>,
        work: impl FnOnce(&session::Assembly) -> Outcome<AssemblyText> + Send,
    ) -> PyResult<Bound<'py, PyAny>> {
        let own = self.ask(py, work)?;
        let change = |own: session::AssemblyChange| {
            make(py, "AssemblyChange", (own.kind, own.bodies, own.text))
        };
        let changes = own.changes.into_iter().map(change).collect::<PyResult<Vec<_>>>()?;
        make(py, "AssemblyText", (own.text, changes, messages(py, &own.messages)?))
    }
}

#[pymethods]
impl Assembly {
    #[new]
    fn new(py: Python<'_>, path: PathBuf) -> PyResult<Self> {
        let own = computed(py, || session::Assembly::open(path))?;
        own.map(Self).map_err(|error| raise(py, &error))
    }

    /// Reads the content of a STEP file, a text or bytes. Texts name it by `name`.
    #[staticmethod]
    fn from_text(py: Python<'_>, name: &str, text: &Bound<'_, PyAny>) -> PyResult<Self> {
        let bytes = match text.cast::<PyBytes>() {
            Ok(bytes) => bytes.as_bytes().to_vec(),
            Err(_) => text.extract::<String>()?.into_bytes(),
        };
        let own = computed(py, || session::Assembly::read(name, &bytes))?;
        own.map(Self).map_err(|error| raise(py, &error))
    }

    /// What was left out of the file or is not known.
    #[getter]
    fn warnings<'py>(&self, py: Python<'py>) -> PyResult<Vec<Bound<'py, PyAny>>> {
        messages(py, self.0.warnings())
    }

    /// All uses of parts as a list of `AssemblyBody`, in the order of the file.
    #[getter]
    fn bodies<'py>(&self, py: Python<'py>) -> PyResult<Vec<Bound<'py, PyAny>>> {
        let body = |own: session::AssemblyBody| {
            let rotation = three_by_three(py, own.rotation)?;
            let position = <(f64, f64, f64)>::from(own.position);
            make(py, "AssemblyBody", (own.name, own.path, own.part, position, rotation))
        };
        self.0.bodies().into_iter().map(body).collect()
    }

    /// The joints that the shapes suggest as a list of `AssemblyJoint`, those with
    /// the highest confidence first.
    #[getter]
    fn joints<'py>(&self, py: Python<'py>) -> PyResult<Vec<Bound<'py, PyAny>>> {
        let joints = self.ask(py, |own| Ok(own.joints().to_vec()))?;
        let joint = |own: session::AssemblyJoint| {
            let fields = (
                own.kind,
                own.others,
                own.confidence,
                own.clear,
                own.reason,
                <(String, String)>::from(own.bodies),
                <(f64, f64, f64)>::from(own.position),
                <(f64, f64, f64)>::from(own.axis),
            );
            make(py, "AssemblyJoint", fields)
        };
        joints.into_iter().map(joint).collect()
    }

    /// What about the joints is not certain or not possible.
    #[getter]
    fn notes<'py>(&self, py: Python<'py>) -> PyResult<Vec<Bound<'py, PyAny>>> {
        messages(py, &self.ask(py, |own| Ok(own.notes().to_vec()))?)
    }

    /// The parts that have solids, as a list of `AssemblyPart`.
    ///
    /// Args:
    ///     density: The density in kg/m^3 of all parts that are not in `masses`.
    ///     masses: Masses of single parts by their names: a density such as
    ///         `2700 kg/m^3`, a mass such as `0.8 kg`, or mass, centre and principal
    ///         moments about the centre by hand, such as
    ///         `0.8 kg; [20 0 0] mm; [2 3 4] kg*cm^2`.
    ///
    /// A part that cannot be computed has a `problem`, and the others are there.
    #[pyo3(signature = (*, density=None, masses=None))]
    fn parts<'py>(
        &self,
        py: Python<'py>,
        density: Option<f64>,
        masses: Option<&Bound<'_, PyAny>>,
    ) -> PyResult<Vec<Bound<'py, PyAny>>> {
        let options = options(density, masses, None, None)?;
        let parts = self.ask(py, |own| own.parts(&options))?;
        let part = |own: session::AssemblyPart| {
            let inertia = own.mass.as_ref().map(|own| three_by_three(py, own.inertia));
            let fields = (
                own.name,
                own.bodies,
                own.solids,
                own.volume.map(|own| own.0),
                own.volume.map(|own| own.1),
                own.mass.as_ref().map(|own| own.mass),
                own.centre.map(<(f64, f64, f64)>::from),
                inertia.transpose()?,
                own.problem.as_ref().map(|own| message(py, own)).transpose()?,
            );
            make(py, "AssemblyPart", fields)
        };
        parts.into_iter().map(part).collect()
    }

    /// The holes, pins and flat faces of a part as a list of `AssemblyFeature`.
    /// Holes come first, then pins, then flat faces, the largest first. `part` can
    /// be left out if the file has only one.
    #[pyo3(signature = (part=None))]
    fn features<'py>(
        &self,
        py: Python<'py>,
        part: Option<&str>,
    ) -> PyResult<Vec<Bound<'py, PyAny>>> {
        let feature = |own: Site| {
            let axis = own.frame.rotation.map(|row| row[2]);
            let fields = (
                own.kind.word(),
                <(f64, f64, f64)>::from(own.frame.position),
                <(f64, f64, f64)>::from(axis),
                own.radius,
                own.length,
                own.area,
            );
            make(py, "AssemblyFeature", fields)
        };
        self.ask(py, |own| own.features(part))?.into_iter().map(feature).collect()
    }

    /// Makes a mechanism in which every use of a part is a body that keeps its place
    /// in the file.
    ///
    /// Args:
    ///     density: As for `parts`. It is needed.
    ///     masses: As for `parts`.
    ///     name: The name of the mechanism; without it, it is made from that of the
    ///         file.
    ///     file: The path of the STEP file from the folder of the text, with `/`.
    ///         Without it, both are in one folder.
    ///
    /// Returns an `AssemblyText`.
    #[pyo3(signature = (*, density=None, masses=None, name=None, file=None))]
    fn write<'py>(
        &self,
        py: Python<'py>,
        density: Option<f64>,
        masses: Option<&Bound<'_, PyAny>>,
        name: Option<String>,
        file: Option<String>,
    ) -> PyResult<Bound<'py, PyAny>> {
        let options = options(density, masses, name, file)?;
        self.made(py, |own| own.write(&options))
    }

    /// Puts joints into a text in place of those that keep the bodies at their places.
    ///
    /// Args:
    ///     text: The text of the mechanism.
    ///     joints: Places in `joints`, or a `JointChoice` for each.
    ///     base: The body from which the others are reached. It is not needed if the
    ///         text already says which of two bodies hangs on the other.
    ///
    /// Returns an `AssemblyText`.
    #[pyo3(signature = (text, joints, *, base=None))]
    fn accept<'py>(
        &self,
        py: Python<'py>,
        text: &str,
        joints: &Bound<'_, PyAny>,
        base: Option<&str>,
    ) -> PyResult<Bound<'py, PyAny>> {
        let joints =
            joints.try_iter()?.map(|own| choice(&own?)).collect::<PyResult<Vec<JointChoice>>>()?;
        self.made(py, |own| own.accept(text, &joints, base))
    }

    /// Puts all joints into a text that are `clear` and that it does not have yet, as
    /// `accept` does.
    #[pyo3(signature = (text, *, base=None))]
    fn accept_clear<'py>(
        &self,
        py: Python<'py>,
        text: &str,
        base: Option<&str>,
    ) -> PyResult<Bound<'py, PyAny>> {
        self.made(py, |own| own.accept_clear(text, base))
    }

    /// Brings a text up to date with this file, a newer state of the one that the
    /// text was made from. Joints, names and comments of the user stay.
    ///
    /// Args:
    ///     text: The text of the mechanism.
    ///     density: The density of new parts, if the text has none for all.
    ///     masses: Masses of new parts, as for `parts`.
    ///     file: Another path of the STEP file from the folder of the text.
    ///
    /// Returns an `AssemblyText` with the changes.
    #[pyo3(signature = (text, *, density=None, masses=None, file=None))]
    fn update<'py>(
        &self,
        py: Python<'py>,
        text: &str,
        density: Option<f64>,
        masses: Option<&Bound<'_, PyAny>>,
        file: Option<String>,
    ) -> PyResult<Bound<'py, PyAny>> {
        let options = options(density, masses, None, file)?;
        self.made(py, |own| own.update(text, &options))
    }

    fn __repr__(&self) -> String {
        format!("<rustscape.Assembly with {} bodies>", self.0.bodies().len())
    }
}
