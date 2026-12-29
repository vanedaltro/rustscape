//! States that repeat, by harmonic balance.

use pyo3::prelude::*;
use pyo3::types::PyComplex;
use rustscape::session::{SteadyDrive, SteadyRequest, SteadyShare, SteadyState};

use crate::data::{OneOrMore, array, complex, make};
use crate::error::{messages, raise};
use crate::running::computed;

/// A state that repeats, from `Simulation.periodic_state`.
///
/// It is a solution of the equations. There can be others, and it is not known whether a
/// real system would stay in this one; `Simulation.follow_periodic` helps to see it.
///
/// Amplitudes are complex peak values: a variable is the sum of the real parts of
/// `X exp(2j pi f t)`, so a cosine has the phase 0. A product is a number `a` for the
/// harmonic of one tone, or `(a, b)` for the frequency `a f1 + b f2` of two.
#[pyclass(module = "rustscape", frozen)]
pub struct PeriodicState(pub SteadyState);

/// A product of the tones.
#[derive(FromPyObject)]
enum Product {
    Harmonic(i32),
    Pair(i32, i32),
}

impl From<Product> for [i32; 2] {
    fn from(own: Product) -> Self {
        match own {
            Product::Harmonic(own) => [own, 0],
            Product::Pair(a, b) => [a, b],
        }
    }
}

fn share(own: Option<SteadyShare>) -> Option<(f64, String)> {
    own.map(|own| (own.value, own.variable))
}

/// How far a run moved away from a state.
pub fn followed(
    py: Python<'_>,
    own: rustscape::session::SteadyFollowed,
) -> PyResult<Bound<'_, PyAny>> {
    make(py, "Followed", (share(Some(own.first)), share(Some(own.last))))
}

/// A request from the arguments of Python, with waves of the class `Drive`.
pub fn request(
    tones: OneOrMore,
    harmonics: Option<Bound<'_, PyAny>>,
    drives: Option<Vec<Bound<'_, PyAny>>>,
) -> PyResult<SteadyRequest> {
    let mut request = SteadyRequest::new(&tones.list());
    request.harmonics = match harmonics {
        None => Vec::new(),
        Some(own) => own.extract::<u32>().map(|one| vec![one]).or_else(|_| own.extract())?,
    };
    let drive = |own: Bound<'_, PyAny>| {
        Ok(SteadyDrive {
            input: own.getattr("input")?.extract()?,
            amplitude: own.getattr("amplitude")?.extract()?,
            frequency: own.getattr("frequency")?.extract()?,
            phase: own.getattr("phase")?.extract()?,
            mean: own.getattr("mean")?.extract()?,
        })
    };
    request.drives = drives.unwrap_or_default().into_iter().map(drive).collect::<PyResult<_>>()?;
    Ok(request)
}

#[pymethods]
impl PeriodicState {
    /// The frequencies of the tones in Hz. That of an oscillator was found.
    #[getter]
    fn tones(&self) -> Vec<f64> {
        self.0.tones()
    }

    /// The products of the tones that were kept, as pairs. Their frequencies rise, and
    /// the first is the mean.
    #[getter]
    fn products(&self) -> Vec<(i32, i32)> {
        self.0.products().into_iter().map(|own| own.0.into()).collect()
    }

    /// The frequencies of the products in Hz.
    #[getter]
    fn frequencies<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyAny>> {
        array(py, self.0.products().into_iter().map(|own| own.1).collect())
    }

    /// The names of all variables that have a spectrum.
    #[getter]
    fn names(&self) -> Vec<String> {
        self.0.names()
    }

    /// The SI unit of a variable.
    fn unit(&self, py: Python<'_>, name: &str) -> PyResult<String> {
        self.0.unit(name).map_err(|error| raise(py, &error))
    }

    /// The amplitudes of a variable for all products, in a unit or in SI units.
    #[pyo3(signature = (name, unit=None))]
    fn spectrum<'py>(
        &self,
        py: Python<'py>,
        name: &str,
        unit: Option<&str>,
    ) -> PyResult<Bound<'py, PyAny>> {
        let found = self.0.spectrum(name, unit).map_err(|error| raise(py, &error))?;
        let list: Vec<_> = found.iter().map(|own| (own.amplitude.re, own.amplitude.im)).collect();
        complex(py, &list)
    }

    /// The amplitude of one product in a variable, in a unit or in SI units.
    #[pyo3(signature = (name, product, unit=None))]
    fn amplitude<'py>(
        &self,
        py: Python<'py>,
        name: &str,
        product: Product,
        unit: Option<&str>,
    ) -> PyResult<Bound<'py, PyComplex>> {
        let own = self.0.amplitude(name, product.into(), unit);
        let own = own.map_err(|error| raise(py, &error))?;
        Ok(PyComplex::from_doubles(py, own.re, own.im))
    }

    /// The value of a variable at a time in seconds.
    #[pyo3(signature = (name, time, unit=None))]
    fn value(&self, py: Python<'_>, name: &str, time: f64, unit: Option<&str>) -> PyResult<f64> {
        self.0.value(name, time, unit).map_err(|error| raise(py, &error))
    }

    /// A variable over one period of the slowest tone, as two arrays: times and values.
    #[pyo3(signature = (name, points=200, unit=None))]
    fn waveform<'py>(
        &self,
        py: Python<'py>,
        name: &str,
        points: u32,
        unit: Option<&str>,
    ) -> PyResult<(Bound<'py, PyAny>, Bound<'py, PyAny>)> {
        let found = computed(py, || self.0.waveform(name, points, unit))?;
        let (times, values) = found.map_err(|error| raise(py, &error))?;
        Ok((array(py, times)?, array(py, values)?))
    }

    /// The mean power in W of a voltage and a current, or of any other pair whose product
    /// is a power, for all products.
    fn power<'py>(
        &self,
        py: Python<'py>,
        across: &str,
        through: &str,
    ) -> PyResult<Bound<'py, PyAny>> {
        let found = self.0.power(across, through).map_err(|error| raise(py, &error))?;
        array(py, found.iter().map(|own| own.power).collect())
    }

    /// The amplitude of a product in one variable divided by that of a product in
    /// another, in SI units, such as the conversion gain of a mixer:
    /// `gain(("out.v", (1, -1)), ("in.v", (0, 1)))`.
    fn gain<'py>(
        &self,
        py: Python<'py>,
        output: (String, Product),
        input: (String, Product),
    ) -> PyResult<Bound<'py, PyComplex>> {
        let own = self.0.gain((&output.0, output.1.into()), (&input.0, input.1.into()));
        let own = own.map_err(|error| raise(py, &error))?;
        Ok(PyComplex::from_doubles(py, own.re, own.im))
    }

    /// How well the state was computed, as a `PeriodicAccuracy`.
    #[getter]
    fn accuracy<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyAny>> {
        let own = self.0.accuracy();
        let fields = (
            share(own.omitted),
            share(own.truncation),
            share(own.aliasing),
            share(Some(own.highest)),
            own.residual,
        );
        make(py, "PeriodicAccuracy", fields)
    }

    /// What may be wrong with the state.
    #[getter]
    fn warnings<'py>(&self, py: Python<'py>) -> PyResult<Vec<Bound<'py, PyAny>>> {
        messages(py, &self.0.warnings())
    }

    fn __repr__(&self) -> String {
        let tones: Vec<_> = self.0.tones().iter().map(|own| format!("{own} Hz")).collect();
        format!("<rustscape.PeriodicState at {}>", tones.join(" and "))
    }
}
