//! Libraries with domains, functions of the program and tables.

use std::sync::{Arc, PoisonError, RwLock, RwLockReadGuard};

use pyo3::prelude::*;
use pyo3::types::PyTuple;
use rustscape::session;
use rustscape::{
    DomainBuilder, DomainId, ExprKind, Extrapolation, HostId, Interpolation, Library as Inner,
    Table as Data,
};

use super::component::{Component, Definition};
use super::expr::{Expr, Operand, Owner, join};
use super::{Identity, Sized, built, choose, here};
use crate::data::Floats;
use crate::error::{raise, refuse};
use crate::project::Model;
use crate::running::computed;

/// A library that its components share.
pub struct Shelf {
    pub identity: Identity,
    own: RwLock<Inner>,
}

impl Shelf {
    pub fn read(&self) -> RwLockReadGuard<'_, Inner> {
        self.own.read().unwrap_or_else(PoisonError::into_inner)
    }

    pub fn change<T>(&self, work: impl FnOnce(&mut Inner) -> T) -> T {
        work(&mut self.own.write().unwrap_or_else(PoisonError::into_inner))
    }

    /// Fails if something was made by another library.
    pub fn check(&self, py: Python<'_>, other: Identity, what: &str) -> PyResult<()> {
        self.identity.check(py, other, what, "library")
    }
}

/// Everything that the components of a model refer to.
#[pyclass(module = "rustscape.build", frozen)]
pub struct Library(Arc<Shelf>);

/// The entries of a mapping that may be missing.
fn entries<'py, T>(mapping: Option<&Bound<'py, PyAny>>) -> PyResult<Vec<(String, T)>>
where
    T: for<'a> FromPyObject<'a, 'py, Error = PyErr>,
{
    let Some(mapping) = mapping else { return Ok(Vec::new()) };
    let entry = |pair: PyResult<Bound<'py, PyAny>>| {
        let pair = pair?;
        Ok((pair.get_item(0)?.extract()?, pair.get_item(1)?.extract()?))
    };
    mapping.call_method0("items")?.try_iter()?.map(entry).collect()
}

const EXTRAPOLATION: [(&str, Extrapolation); 3] = [
    ("linear", Extrapolation::Linear),
    ("nearest", Extrapolation::Nearest),
    ("error", Extrapolation::Error),
];

#[pymethods]
impl Library {
    #[new]
    fn new() -> Self {
        Self(Arc::new(Shelf { identity: Identity::new(), own: RwLock::new(Inner::new()) }))
    }

    /// Defines what connected nodes share.
    ///
    /// Args:
    ///     name: Its name.
    ///     across: Variables that are equal at connected nodes, with their
    ///         units, such as `{"v": "V"}`. Arrays have a size too:
    ///         `{"v": ("V", 3)}`.
    ///     through: Variables that sum to zero at connected nodes.
    ///     parameters: Values that each network has, with units, such as
    ///         `{"density": (1000, "kg/m^3")}`.
    ///     reference: If each network needs a path to a reference, advice on how
    ///         to provide one.
    #[pyo3(signature = (name, *, across, through, parameters=None, reference=None))]
    fn domain(
        &self,
        py: Python<'_>,
        name: &str,
        across: &Bound<'_, PyAny>,
        through: &Bound<'_, PyAny>,
        parameters: Option<&Bound<'_, PyAny>>,
        reference: Option<&str>,
    ) -> PyResult<Domain> {
        let across: Vec<(String, Sized)> = entries(Some(across))?;
        let through: Vec<(String, Sized)> = entries(Some(through))?;
        let parameters: Vec<(String, (f64, String))> = entries(parameters)?;
        let origin = here(py)?;
        let define = |library: &mut Inner| {
            let mut own = DomainBuilder::new(library, name);
            own.locate(&origin);
            for (name, Sized { unit, shape }) in &across {
                own.across(name, unit, *shape)?;
            }
            for (name, Sized { unit, shape }) in &through {
                own.through(name, unit, *shape)?;
            }
            for (name, (value, unit)) in &parameters {
                own.parameter(name, *value, unit)?;
            }
            if let Some(advice) = reference {
                own.require_reference(advice);
            }
            let domain = own.finish()?;
            Ok(library.add_domain(domain))
        };
        let id = built(py, self.0.change(define))?;
        Ok(Domain { id, library: self.0.identity, name: name.to_owned() })
    }

    /// Defines a domain that joins several others in one connection, such as
    /// `{"power": electrical, "shaft": rotational}`.
    fn bundle(&self, py: Python<'_>, name: &str, members: &Bound<'_, PyAny>) -> PyResult<Domain> {
        let mut parts: Vec<(String, DomainId)> = Vec::new();
        for pair in members.call_method0("items")?.try_iter()? {
            let (name, domain): (String, Bound<'_, PyAny>) = pair?.extract()?;
            let domain = domain.cast::<Domain>()?.get();
            self.0.check(py, domain.library, "domain")?;
            parts.push((name, domain.id));
        }
        let origin = here(py)?;
        let define = |library: &mut Inner| {
            let mut own = DomainBuilder::new(library, name);
            own.locate(&origin);
            parts.iter().try_for_each(|(name, domain)| own.member(name, *domain))?;
            let domain = own.finish()?;
            Ok(library.add_domain(domain))
        };
        let id = built(py, self.0.change(define))?;
        Ok(Domain { id, library: self.0.identity, name: name.to_owned() })
    }

    /// Declares a function that the program supplies for each run with
    /// `Simulation.set_function`. Call the result to use it in an equation.
    ///
    /// Args:
    ///     name: Its name.
    ///     arguments: The units of its arguments.
    ///     result: The unit of its result.
    ///     partials: For each argument the function that gives the derivative by
    ///         it, or `None`. Without them, derivatives are estimated.
    #[pyo3(signature = (name, arguments, result, *, partials=None))]
    fn function(
        &self,
        py: Python<'_>,
        name: &str,
        arguments: Vec<String>,
        result: &str,
        partials: Option<Vec<Option<Bound<'_, Function>>>>,
    ) -> PyResult<Function> {
        let partials = partials.unwrap_or_else(|| arguments.iter().map(|_| None).collect());
        let mut ids = Vec::new();
        for own in partials {
            let own = own.map(|own| (own.get().library, own.get().id));
            own.iter().try_for_each(|(library, _)| self.0.check(py, *library, "function"))?;
            ids.push(own.map(|(_, id)| id));
        }
        let units: Vec<&str> = arguments.iter().map(String::as_str).collect();
        let added = self.0.change(|own| own.add_host_function(name, &units, result, &ids));
        let (library, name) = (self.0.identity, name.to_owned());
        Ok(Function { id: built(py, added)?, library, name, count: arguments.len() })
    }

    /// Prepares data on a grid as a function of one to four coordinates. Call
    /// the result to look up a point.
    ///
    /// Args:
    ///     axes: For each coordinate its rising values and their unit, such as
    ///         `[([0, 1, 2], "A")]`.
    ///     values: An array with the value at each combination, and the unit.
    ///     interpolation: `linear` or `smooth`.
    ///     extrapolation: `linear`, `nearest`, or `error` to stop the run
    ///         outside the data.
    #[pyo3(signature = (axes, values, *, interpolation="linear", extrapolation="linear"))]
    fn table(
        &self,
        py: Python<'_>,
        axes: Vec<(Floats, String)>,
        values: (Bound<'_, PyAny>, String),
        interpolation: &str,
        extrapolation: &str,
    ) -> PyResult<Table> {
        let methods = [("linear", Interpolation::Linear), ("smooth", Interpolation::Smooth)];
        let interpolation = choose(py, "interpolation", interpolation, &methods)?;
        let extrapolation = choose(py, "extrapolation", extrapolation, &EXTRAPOLATION)?;
        let (array, unit) = values;
        let array = py.import("numpy")?.call_method1("asarray", (array,))?;
        let shape: Vec<usize> = array.getattr("shape")?.extract()?;
        let wanted: Vec<usize> = axes.iter().map(|(own, _)| own.0.len()).collect();
        if shape != wanted {
            let text = format!("the axes need values of the shape {wanted:?}, not {shape:?}");
            return Err(refuse(py, "invalid-table", text));
        }
        let data: Floats = array.call_method0("ravel")?.extract()?;
        let axes: Vec<_> = axes.iter().map(|(own, unit)| (&*own.0, &**unit)).collect();
        let (origin, data) = (here(py)?, (&*data.0, &*unit));
        // The library is free again before `built`, which can let another thread
        // run that then waits for the library.
        let made = {
            let units = &self.0.read().units;
            Data::gridded(units, &axes, data, interpolation, extrapolation, &origin)
        };
        Ok(Table(built(py, made)?))
    }

    /// Prepares data at points anywhere, with two or three coordinates. Call the
    /// result to look up a point.
    #[pyo3(signature = (coordinates, values, *, extrapolation="linear"))]
    fn scattered_table(
        &self,
        py: Python<'_>,
        coordinates: Vec<(Floats, String)>,
        values: (Floats, String),
        extrapolation: &str,
    ) -> PyResult<Table> {
        let extrapolation = choose(py, "extrapolation", extrapolation, &EXTRAPOLATION)?;
        let coordinates: Vec<_> =
            coordinates.iter().map(|(own, unit)| (&*own.0, &**unit)).collect();
        let values = (&*values.0.0, &*values.1);
        let origin = here(py)?;
        let made = {
            let library = self.0.read();
            Data::scattered(&library.units, &coordinates, values, extrapolation, &origin)
        };
        Ok(Table(built(py, made)?))
    }

    /// Starts a component. Its method `finish` completes it.
    fn component(&self, py: Python<'_>, name: &str) -> PyResult<Component> {
        Component::new(py, &self.0, name)
    }

    /// Builds a component with everything it contains into a `Model`.
    fn model(&self, py: Python<'_>, component: &Bound<'_, Definition>) -> PyResult<Model> {
        let component = component.get();
        self.0.check(py, component.library, "component")?;
        let model = computed(py, || session::Model::built(&self.0.read(), component.id))?;
        model.map(Model::new).map_err(|error| raise(py, &error))
    }

    fn __repr__(&self) -> &'static str {
        "<rustscape.build.Library>"
    }
}

/// What connected nodes share; see `Library.domain`.
#[pyclass(module = "rustscape.build", frozen)]
pub struct Domain {
    pub id: DomainId,
    pub library: Identity,
    name: String,
}

#[pymethods]
impl Domain {
    fn __repr__(&self) -> String {
        format!("<rustscape.build.Domain {}>", self.name)
    }
}

/// A function that the program supplies; see `Library.function`.
#[pyclass(module = "rustscape.build", frozen)]
pub struct Function {
    pub id: HostId,
    pub library: Identity,
    name: String,
    count: usize,
}

#[pymethods]
impl Function {
    /// The value for some arguments, for use in equations.
    #[pyo3(signature = (*arguments))]
    fn __call__(&self, py: Python<'_>, arguments: &Bound<'_, PyTuple>) -> PyResult<Expr> {
        if arguments.len() != self.count {
            let (name, count, given) = (&self.name, self.count, arguments.len());
            let text = format!("`{name}` has {count} arguments, not {given}");
            return Err(refuse(py, "argument-count", text));
        }
        let owner = Owner { library: Some(self.library), component: None };
        join(py, owner, operands(arguments)?, |own| ExprKind::Call(self.id, own))
    }

    fn __repr__(&self) -> String {
        format!("<rustscape.build.Function {}>", self.name)
    }
}

fn operands(arguments: &Bound<'_, PyTuple>) -> PyResult<Vec<Operand>> {
    arguments.iter().map(|own| own.extract()).collect()
}

/// Data as a function; see `Library.table`.
#[pyclass(module = "rustscape.build", frozen)]
pub struct Table(Data);

#[pymethods]
impl Table {
    /// The value at a point with one expression for each coordinate.
    #[pyo3(signature = (*point))]
    fn __call__(&self, py: Python<'_>, point: &Bound<'_, PyTuple>) -> PyResult<Expr> {
        join(py, Owner::default(), operands(point)?, |own| ExprKind::Lookup(self.0.clone(), own))
    }

    fn __repr__(&self) -> String {
        format!("<rustscape.build.Table with {} coordinates>", self.0.axes().len())
    }
}
