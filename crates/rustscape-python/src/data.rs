//! Plain values that Python defines, in `python/rustscape/_data.py`, and lists
//! of numbers.

use pyo3::call::PyCallArgs;
use pyo3::prelude::*;
use pyo3::sync::PyOnceLock;
use pyo3::types::{IntoPyDict, PyComplex, PyComplexMethods, PyDict};
use rustscape::rf::Complex;
use rustscape::session::{Channel, Matrix};

use crate::results::{Numbers, Source};

/// Makes an object of a class in `_data.py` from its fields in order.
pub fn make<'py>(
    py: Python<'py>,
    class: &str,
    fields: impl PyCallArgs<'py>,
) -> PyResult<Bound<'py, PyAny>> {
    static DATA: PyOnceLock<Py<PyModule>> = PyOnceLock::new();
    let data = DATA.get_or_try_init(py, || py.import("rustscape._data").map(Bound::unbind))?;
    data.bind(py).getattr(class)?.call1(fields)
}

/// A list of `Channel`.
pub fn channels<'py>(py: Python<'py>, list: &[Channel]) -> PyResult<Vec<Bound<'py, PyAny>>> {
    list.iter().map(|own| make(py, "Channel", (&own.name, &own.unit, &own.si_unit))).collect()
}

/// A read-only array around numbers that stay where they are. The array keeps
/// them alive.
pub fn view(py: Python<'_>, source: Source) -> PyResult<Bound<'_, PyAny>> {
    let (numpy, numbers) = (py.import("numpy")?, Numbers::new(source));
    if numbers.is_empty() {
        // NumPy does not accept memory without contents.
        let empty = numpy.call_method1("empty", (0,))?;
        empty.call_method("setflags", (), Some(&[("write", false)].into_py_dict(py)?))?;
        return Ok(empty);
    }
    let kind = numpy.getattr("float64")?;
    numpy.call_method("frombuffer", (numbers,), Some(&[("dtype", kind)].into_py_dict(py)?))
}

/// An array of its own that can be changed.
pub fn array(py: Python<'_>, values: Vec<f64>) -> PyResult<Bound<'_, PyAny>> {
    view(py, Source::Own(values))?.call_method0("copy")
}

/// A matrix as an array with two dimensions.
pub fn matrix<'py>(py: Python<'py>, own: &Matrix) -> PyResult<Bound<'py, PyAny>> {
    array(py, own.values.clone())?.call_method1("reshape", (own.rows, own.columns))
}

/// Complex numbers as an array.
pub fn complex<'py>(py: Python<'py>, values: &[(f64, f64)]) -> PyResult<Bound<'py, PyAny>> {
    let values: Vec<_> =
        values.iter().map(|(re, im)| PyComplex::from_doubles(py, *re, *im)).collect();
    let numpy = py.import("numpy")?;
    let options = PyDict::new(py);
    options.set_item("dtype", numpy.getattr("complex128")?)?;
    numpy.call_method("array", (values,), Some(&options))
}

/// Numbers from a list, an array or anything else that NumPy understands.
pub struct Floats(pub Vec<f64>);

impl<'py> FromPyObject<'_, 'py> for Floats {
    type Error = PyErr;

    fn extract(object: Borrowed<'_, 'py, PyAny>) -> PyResult<Self> {
        let numpy = object.py().import("numpy")?;
        let array = numpy.call_method1("asarray", (object, numpy.getattr("float64")?))?;
        let dimensions: usize = array.getattr("ndim")?.extract()?;
        if dimensions != 1 {
            let text = format!("expected a list of numbers, not {dimensions} dimensions");
            return Err(pyo3::exceptions::PyValueError::new_err(text));
        }
        Ok(Self(array.call_method0("tolist")?.extract()?))
    }
}

/// One number or several.
#[derive(FromPyObject)]
pub enum OneOrMore {
    One(f64),
    More(Floats),
}

impl OneOrMore {
    pub fn list(self) -> Vec<f64> {
        match self {
            Self::One(own) => vec![own],
            Self::More(own) => own.0,
        }
    }
}

/// Complex numbers from one number, a list, an array or anything else that NumPy
/// understands.
pub struct Complexes(pub Vec<Complex>);

impl<'py> FromPyObject<'_, 'py> for Complexes {
    type Error = PyErr;

    fn extract(object: Borrowed<'_, 'py, PyAny>) -> PyResult<Self> {
        let numpy = object.py().import("numpy")?;
        let array = numpy.call_method1("asarray", (object, numpy.getattr("complex128")?))?;
        let array = numpy.call_method1("atleast_1d", (array,))?;
        let dimensions: usize = array.getattr("ndim")?.extract()?;
        if dimensions != 1 {
            let text = format!("expected a list of numbers, not {dimensions} dimensions");
            return Err(pyo3::exceptions::PyValueError::new_err(text));
        }
        let list: Vec<Bound<'py, PyComplex>> = array.call_method0("tolist")?.extract()?;
        Ok(Self(list.iter().map(|own| Complex::new(own.real(), own.imag())).collect()))
    }
}
