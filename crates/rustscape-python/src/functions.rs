//! Python functions that a run calls.

use std::collections::BTreeMap;
use std::sync::{Arc, Weak};

use pyo3::PyTraverseError;
use pyo3::exceptions::PyException;
use pyo3::gc::PyVisit;
use pyo3::prelude::*;
use pyo3::types::PyTuple;
use rustscape::HostError;
use rustscape::session::{HostFunction, InputFunction};

use crate::error::{check_callable, refuse};
use crate::running::end_with;

/// A Python function. Only a [`Holder`] owns it, apart from calls that are
/// going on.
struct Callback(Py<PyAny>);

/// Owns a Python function for any number of simulations and snapshots.
///
/// The engine itself has only weak references, because Python must see all
/// strong ones: a function often refers to the object that owns the simulation,
/// and only the garbage collector can free such a circle.
#[pyclass(module = "rustscape._native", frozen)]
pub struct Holder(Arc<Callback>);

impl Holder {
    fn new(py: Python<'_>, function: Py<PyAny>) -> PyResult<(Py<Self>, Weak<Callback>)> {
        let owned = Arc::new(Callback(function));
        let weak = Arc::downgrade(&owned);
        Ok((Py::new(py, Self(owned))?, weak))
    }
}

#[pymethods]
impl Holder {
    /// A function that is being called has a second owner and counts as used.
    ///
    /// The garbage collector asks more than once and must get the same answer.
    /// It does, because owners change only under the lock of the interpreter.
    fn __traverse__(&self, visit: PyVisit<'_>) -> Result<(), PyTraverseError> {
        if Arc::strong_count(&self.0) == 1 { visit.call(&self.0.0) } else { Ok(()) }
    }
}

/// An exception as an error of the program, with its traceback.
pub fn failure(py: Python<'_>, error: PyErr) -> HostError {
    if !error.is_instance_of::<PyException>(py) {
        end_with(error.clone_ref(py));
    }
    HostError::new(error.to_string(), error)
}

/// Calls a function as long as the object that owns it exists.
fn call(function: &Weak<Callback>, arguments: &[f64]) -> Result<f64, HostError> {
    Python::attach(|py| {
        // Owned only while the interpreter is locked; see `Holder`.
        let function =
            function.upgrade().ok_or_else(|| HostError::new("the function is gone", ()))?;
        let result = PyTuple::new(py, arguments).and_then(|own| function.0.call1(py, own));
        result.and_then(|value| value.extract(py)).map_err(|error| failure(py, error))
    })
}

/// The functions that a simulation or snapshot owns.
///
/// Whoever changes it gets what was there before, and must drop that after
/// unlocking: the end of a Python object can run any code.
#[derive(Default)]
pub struct Owned {
    inputs: BTreeMap<String, Vec<Py<Holder>>>,
    equations: BTreeMap<String, Py<Holder>>,
}

/// When an input function is asked, and what it returns.
pub struct Manner {
    pub every: Option<f64>,
    pub continuous: bool,
    pub unit: Option<String>,
}

/// An input function with everything that must be owned while it is in use.
pub struct Input {
    pub function: InputFunction,
    parts: Vec<Py<Holder>>,
}

impl Input {
    fn new(
        py: Python<'_>,
        function: Py<PyAny>,
        rate: Option<Py<PyAny>>,
        manner: Manner,
    ) -> PyResult<Self> {
        let (value, own) = Holder::new(py, function)?;
        let mut input = InputFunction::new(move |time| call(&own, &[time]));
        if let Some(interval) = manner.every {
            input = input.every(interval);
        }
        if manner.continuous {
            input = input.continuous();
        }
        if let Some(unit) = manner.unit {
            input = input.in_unit(unit);
        }
        let mut parts = vec![value];
        if let Some(rate) = rate {
            let (rate, own) = Holder::new(py, rate)?;
            input = input.with_rate(move |time| call(&own, &[time]));
            parts.push(rate);
        }
        Ok(Self { function: input, parts })
    }

    /// An input from what a program gave.
    pub fn checked(
        py: Python<'_>,
        function: Bound<'_, PyAny>,
        rate: Option<Bound<'_, PyAny>>,
        manner: Manner,
    ) -> PyResult<Self> {
        check_callable("function", &function)?;
        rate.iter().try_for_each(|rate| check_callable("rate", rate))?;
        if manner.continuous && manner.every.is_some() {
            let text = "a continuous function has no time between samples, so `every` has no use";
            return Err(refuse(py, "invalid-argument", text));
        }
        Self::new(py, function.unbind(), rate.map(Bound::unbind), manner)
    }
}

impl Owned {
    pub fn clone_ref(&self, py: Python<'_>) -> Self {
        let equations = self.equations.iter();
        Self {
            inputs: self.clone_inputs(py),
            equations: equations.map(|(name, own)| (name.clone(), own.clone_ref(py))).collect(),
        }
    }

    fn clone_inputs(&self, py: Python<'_>) -> BTreeMap<String, Vec<Py<Holder>>> {
        let inputs = self.inputs.iter();
        inputs
            .map(|(name, own)| (name.clone(), own.iter().map(|own| own.clone_ref(py)).collect()))
            .collect()
    }

    pub fn set_input(&mut self, name: &str, input: Input) -> impl Sized + use<> {
        self.inputs.insert(name.to_owned(), input.parts)
    }

    pub fn release_input(&mut self, name: &str) -> impl Sized + use<> {
        self.inputs.remove(name)
    }

    pub fn set_function(&mut self, name: &str, function: Py<Holder>) -> impl Sized + use<> {
        self.equations.insert(name.to_owned(), function)
    }

    /// Takes over the input functions of a snapshot. Functions in equations stay.
    pub fn restore(&mut self, py: Python<'_>, snapshot: &Self) -> impl Sized + use<> {
        std::mem::replace(&mut self.inputs, snapshot.clone_inputs(py))
    }

    pub fn traverse(&self, visit: &PyVisit<'_>) -> Result<(), PyTraverseError> {
        let mut all = self.inputs.values().flatten().chain(self.equations.values());
        all.try_for_each(|function| visit.call(function))
    }
}

/// A function in the equations, and what must be owned while it is in use.
pub fn equation(py: Python<'_>, function: Py<PyAny>) -> PyResult<(HostFunction, Py<Holder>)> {
    let (owned, own) = Holder::new(py, function)?;
    Ok((HostFunction::new(move |arguments: &[f64]| call(&own, arguments)), owned))
}
