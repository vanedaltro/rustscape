//! Radio circuits: S-parameters, stability and noise, and lines.

use std::path::PathBuf;

use pyo3::prelude::*;
use rustscape::rf::{Beyond, Complex, LineOptions, Matrix, RationalOptions, Substrate};
use rustscape::session::{
    self, LineLosses, Outcome, RadioFile, RadioLine, RadioNetwork, RadioOptions, write_options,
};

use crate::analysis::items;
use crate::data::{Complexes, Floats, array, complex, make};
use crate::error::{messages, raise};
use crate::running::computed;

/// Computes without the lock of the interpreter.
fn ask<T: Send>(py: Python<'_>, work: impl FnOnce() -> Outcome<T> + Send) -> PyResult<T> {
    computed(py, work)?.map_err(|error| raise(py, &error))
}

fn pairs(list: &[Complex]) -> Vec<(f64, f64)> {
    list.iter().map(|own| (own.re, own.im)).collect()
}

fn time_model(py: Python<'_>, own: session::TimeModel) -> PyResult<Bound<'_, PyAny>> {
    make(py, "TimeModel", (own.text, own.error, own.worst, own.states, own.delays))
}

/// The S-parameters of a circuit over frequency, from a Touchstone file, from numbers,
/// from `Simulation.s_parameters` or from a `Line`.
///
/// Ports count from 1, and a pair of ports names first where a wave goes and then where
/// it comes from: `decibels(2, 1)` is the gain from port 1 to port 2.
///
/// Args:
///     path: A Touchstone file. The number of ports of an older file is the number in
///         the ending of its name, as in `filter.s2p`.
#[pyclass(module = "rustscape", frozen)]
pub struct Network(pub RadioNetwork);

/// The choices for writing a file, by their names.
type Choices<'a> =
    (Option<&'a str>, Option<&'a str>, Option<&'a str>, Option<&'a str>, Option<usize>);

impl Network {
    fn written(&self, py: Python<'_>, own: Choices<'_>) -> PyResult<String> {
        ask(py, || self.0.text(&write_options(own.0, own.1, own.2, own.3, own.4)?))
    }
}

#[pymethods]
impl Network {
    #[new]
    fn new(py: Python<'_>, path: PathBuf) -> PyResult<Self> {
        ask(py, || RadioNetwork::open(path)).map(Self)
    }

    /// Reads the text of a Touchstone file with a name such as `filter.s2p`.
    #[staticmethod]
    fn from_text(py: Python<'_>, name: &str, text: &str) -> PyResult<Self> {
        ask(py, || RadioNetwork::from_text(name, text)).map(Self)
    }

    /// Makes a network from numbers.
    ///
    /// Args:
    ///     frequencies: Frequencies in Hz that rise.
    ///     matrices: An array with the frequency, the port where a wave goes and the port
    ///         where it comes from as its indices.
    ///     references: The reference impedance of each port in ohms, or one for all.
    ///     parameter: What the matrices are: `S`, `Y`, `Z`, `H`, `G` or `ABCD`.
    #[staticmethod]
    #[pyo3(signature = (frequencies, matrices, *, references=None, parameter="S"))]
    fn from_matrices(
        py: Python<'_>,
        frequencies: Floats,
        matrices: Vec<Vec<Complexes>>,
        references: Option<Complexes>,
        parameter: &str,
    ) -> PyResult<Self> {
        let matrix = |rows: Vec<Complexes>| {
            let (height, width) = (rows.len(), rows.first().map_or(0, |own| own.0.len()));
            let numbers = rows.into_iter().flat_map(|own| own.0).collect();
            Matrix::from_rows(height, width, numbers).ok_or_else(|| {
                pyo3::exceptions::PyValueError::new_err("the rows of a matrix differ in length")
            })
        };
        let matrices = matrices.into_iter().map(matrix).collect::<PyResult<Vec<_>>>()?;
        let ports = matrices.first().map_or(1, Matrix::rows);
        let references = match references.map(|own| own.0) {
            None => vec![Complex::from(50.0); ports],
            Some(one) if one.len() == 1 => vec![one[0]; ports],
            Some(all) => all,
        };
        ask(py, || RadioNetwork::new(frequencies.0, references, parameter, matrices)).map(Self)
    }

    /// The names of the ports: components of a model, or numbers.
    #[getter]
    fn ports(&self) -> Vec<String> {
        self.0.ports().to_vec()
    }

    /// The frequencies in Hz.
    #[getter]
    fn frequencies<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyAny>> {
        array(py, self.0.frequencies().to_vec())
    }

    /// The reference impedances of the ports in ohms, as complex numbers.
    #[getter]
    fn references<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyAny>> {
        complex(py, &pairs(self.0.references()))
    }

    /// What to know, such as frequencies that a file does not have.
    #[getter]
    fn warnings<'py>(&self, py: Python<'py>) -> PyResult<Vec<Bound<'py, PyAny>>> {
        messages(py, self.0.warnings())
    }

    /// The comments of the file.
    #[getter]
    fn comments(&self) -> Vec<String> {
        self.0.comments().to_vec()
    }

    /// All matrices as an array of complex numbers with the frequency, the port where a
    /// wave goes and the port where it comes from as its indices, which count from 0.
    ///
    /// Args:
    ///     parameter: `S`, `Y`, `Z`, `H`, `G` or `ABCD`.
    #[pyo3(signature = (parameter="S"))]
    fn matrices<'py>(&self, py: Python<'py>, parameter: &str) -> PyResult<Bound<'py, PyAny>> {
        let all = ask(py, || self.0.matrices(parameter))?;
        let ports = self.0.ports().len();
        let numbers: Vec<_> = all.iter().flat_map(|own| pairs(own.values())).collect();
        complex(py, &numbers)?.call_method1("reshape", (all.len(), ports, ports))
    }

    /// One element of the matrices at each frequency, as complex numbers.
    #[pyo3(signature = (to, start, /, parameter="S"))]
    fn element<'py>(
        &self,
        py: Python<'py>,
        to: usize,
        start: usize,
        parameter: &str,
    ) -> PyResult<Bound<'py, PyAny>> {
        complex(py, &pairs(&ask(py, || self.0.element(parameter, to, start))?))
    }

    /// The size of an S-parameter in decibels at each frequency.
    #[pyo3(signature = (to, start, /))]
    fn decibels<'py>(
        &self,
        py: Python<'py>,
        to: usize,
        start: usize,
    ) -> PyResult<Bound<'py, PyAny>> {
        array(py, ask(py, || self.0.decibels(to, start))?)
    }

    /// The delay of a group of waves in seconds at each frequency, NaN where nothing
    /// passes. It is exact if the simulation was asked for it, and otherwise it follows
    /// from neighbouring frequencies.
    #[pyo3(signature = (to, start, /))]
    fn group_delay<'py>(
        &self,
        py: Python<'py>,
        to: usize,
        start: usize,
    ) -> PyResult<Bound<'py, PyAny>> {
        array(py, ask(py, || self.0.group_delay(to, start))?)
    }

    /// The largest factor between waves that go out and that come in, at each frequency.
    /// Above 1, the network gives out power.
    fn largest_gains<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyAny>> {
        array(py, ask(py, || Ok(self.0.largest_gains()))?)
    }

    /// The stability and the largest gains of a two-port as a `Stability`.
    fn stability<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyAny>> {
        let all = ask(py, || self.0.stability())?;
        let column =
            |pick: fn(&rustscape::rf::Stability) -> f64| array(py, all.iter().map(pick).collect());
        let fields = (
            array(py, self.0.frequencies().to_vec())?,
            column(|own| own.k)?,
            column(|own| own.delta)?,
            column(|own| own.mu)?,
            column(|own| own.mu_source)?,
            column(|own| own.available_gain.unwrap_or(f64::NAN))?,
            column(|own| own.stable_gain)?,
        );
        make(py, "Stability", fields)
    }

    /// Whether there is anything about noise.
    #[getter]
    fn has_noise(&self) -> bool {
        self.0.has_noise()
    }

    /// The noise from a port to another as `NoiseParameters`: at each frequency if a
    /// simulation was asked for noise, and at those of the noise data of a file.
    #[pyo3(signature = (to=2, start=1, /))]
    fn noise<'py>(&self, py: Python<'py>, to: usize, start: usize) -> PyResult<Bound<'py, PyAny>> {
        let all = ask(py, || self.0.noise(to, start))?;
        let column = |pick: fn(&session::NoiseAt) -> f64| array(py, all.iter().map(pick).collect());
        let best: Vec<_> = all.iter().map(|own| own.parameters.best_source).collect();
        let fields = (
            column(|own| own.frequency)?,
            column(|own| own.parameters.figure())?,
            column(|own| own.parameters.minimum_figure())?,
            column(|own| own.parameters.minimum)?,
            complex(py, &pairs(&best))?,
            column(|own| own.parameters.resistance())?,
        );
        make(py, "NoiseParameters", fields)
    }

    /// The same circuit for other references in ohms, one for each port or one for all,
    /// with the noise of a two-port.
    fn renormalised(&self, py: Python<'_>, references: Complexes) -> PyResult<Self> {
        ask(py, || self.0.renormalised(&references.0)).map(Self)
    }

    /// Port 2 of this two-port connected with port 1 of the next one. The result has no
    /// noise.
    fn then(&self, py: Python<'_>, next: &Self) -> PyResult<Self> {
        ask(py, || self.0.then(&next.0)).map(Self)
    }

    /// The text of a Touchstone file, with the noise of a two-port.
    ///
    /// Args:
    ///     version: `1`, with one reference for all ports, or `2`.
    ///     parameter: `S`, `Y`, `Z`, `H` or `G`.
    ///     format: `RI` for real and imaginary parts, `MA` for size and angle, or `DB`
    ///         for decibels and angle.
    ///     unit: The unit of the frequencies: `Hz`, `kHz`, `MHz` or `GHz`.
    ///     digits: The number of digits; without it, all that a number needs.
    #[pyo3(signature = (*, version=None, parameter=None, format=None, unit=None, digits=None))]
    fn to_text(
        &self,
        py: Python<'_>,
        version: Option<&str>,
        parameter: Option<&str>,
        format: Option<&str>,
        unit: Option<&str>,
        digits: Option<usize>,
    ) -> PyResult<String> {
        self.written(py, (version, parameter, format, unit, digits))
    }

    /// Writes a Touchstone file, whose name should end in `.s2p` for two ports. The
    /// choices are those of `to_text`.
    #[pyo3(signature = (
        path, *, version=None, parameter=None, format=None, unit=None, digits=None
    ))]
    #[expect(clippy::too_many_arguments, reason = "they are named in Python")]
    fn save(
        &self,
        py: Python<'_>,
        path: PathBuf,
        version: Option<&str>,
        parameter: Option<&str>,
        format: Option<&str>,
        unit: Option<&str>,
        digits: Option<usize>,
    ) -> PyResult<()> {
        ask(py, || self.0.save(path, &write_options(version, parameter, format, unit, digits)?))
    }

    /// Makes a component for runs over time from a network that gives out no power. It
    /// is causal and never gives out more energy than it got.
    ///
    /// Args:
    ///     name: The name of the component.
    ///     error: The largest difference that an S-parameter may have.
    ///     poles: The most poles.
    ///     gain: How far above 1 the largest gain of the network may be, such as by
    ///         errors of measurement.
    ///
    /// Returns a `TimeModel`.
    #[pyo3(signature = (name, *, error=0.005, poles=40, gain=0.001))]
    fn over_time<'py>(
        &self,
        py: Python<'py>,
        name: &str,
        error: f64,
        poles: usize,
        gain: f64,
    ) -> PyResult<Bound<'py, PyAny>> {
        let options = RationalOptions { error, poles, gain };
        time_model(py, ask(py, || self.0.over_time(name, &options))?)
    }

    fn __len__(&self) -> usize {
        self.0.frequencies().len()
    }

    fn __repr__(&self) -> String {
        let (ports, count) = (self.0.ports().len(), self.0.frequencies().len());
        format!("<rustscape.Network with {ports} ports at {count} frequencies>")
    }
}

/// What a part does: a `Network` or a `NetworkFile`.
struct Part(RadioFile);

impl<'py> FromPyObject<'_, 'py> for Part {
    type Error = PyErr;

    fn extract(own: Borrowed<'_, 'py, PyAny>) -> PyResult<Self> {
        if let Ok(network) = own.cast::<Network>() {
            return Ok(Self(RadioFile::new("", network.get().0.touchstone().clone())));
        }
        let network = own.getattr("network")?;
        let network = network.cast::<Network>()?.get().0.touchstone().clone();
        let mut file = RadioFile::new("", network);
        if own.getattr("hold")?.extract()? {
            file.beyond = Beyond::Hold;
        }
        file.temperature = own.getattr("temperature")?.extract()?;
        Ok(Self(file))
    }
}

/// What `Simulation.s_parameters` was asked for.
pub fn options(
    files: Option<&Bound<'_, PyAny>>,
    noise: bool,
    group_delay: bool,
    temperature: f64,
    temperatures: Option<&Bound<'_, PyAny>>,
) -> PyResult<RadioOptions> {
    let files: Vec<(String, Part)> = files.map(items).transpose()?.unwrap_or_default();
    let named = |(component, Part(own)): (String, Part)| RadioFile { component, ..own };
    Ok(RadioOptions {
        files: files.into_iter().map(named).collect(),
        noise,
        temperature,
        temperatures: temperatures
            .map(items)
            .transpose()?
            .unwrap_or_default()
            .into_iter()
            .collect(),
        group_delay,
    })
}

/// A line for radio circuits that is the same everywhere along its length.
///
/// Lengths are in metres. `on_board` makes one from dimensions, and `with_impedances`
/// finds the width.
///
/// Args:
///     impedances: Its impedance in ohms, or for two conductors those of the even and of
///         the odd mode.
///     permittivities: The effective permittivity of each mode.
///     resistance: The resistance of each conductor in ohms for each metre.
///     skin: What the skin effect adds, in ohms for each metre and root of a hertz.
///     conductance: The conductance of each conductor in siemens for each metre.
///     loss_tangent: The loss tangent of the dielectric.
///     frequency: The frequency in Hz where it has this loss tangent.
#[pyclass(module = "rustscape", frozen)]
pub struct Line(RadioLine);

fn board(own: &Bound<'_, PyAny>) -> PyResult<Substrate> {
    Ok(Substrate {
        permittivity: own.getattr("permittivity")?.extract()?,
        height: own.getattr("height")?.extract()?,
        thickness: own.getattr("thickness")?.extract()?,
        loss_tangent: own.getattr("loss_tangent")?.extract()?,
        conductivity: own.getattr("conductivity")?.extract()?,
        roughness: own.getattr("roughness")?.extract()?,
    })
}

/// One number or several.
#[derive(FromPyObject)]
enum OneOrMore {
    One(f64),
    More(Floats),
}

impl OneOrMore {
    fn list(self) -> Vec<f64> {
        match self {
            Self::One(own) => vec![own],
            Self::More(own) => own.0,
        }
    }
}

#[pymethods]
impl Line {
    #[new]
    #[pyo3(signature = (
        impedances, permittivities, *, resistance=0.0, skin=0.0, conductance=0.0,
        loss_tangent=0.0, frequency=1e9
    ))]
    #[expect(clippy::too_many_arguments, reason = "they are named in Python")]
    fn new(
        py: Python<'_>,
        impedances: OneOrMore,
        permittivities: OneOrMore,
        resistance: f64,
        skin: f64,
        conductance: f64,
        loss_tangent: f64,
        frequency: f64,
    ) -> PyResult<Self> {
        let losses = LineLosses { resistance, skin, conductance, loss_tangent, frequency };
        let (impedances, permittivities) = (impedances.list(), permittivities.list());
        ask(py, || RadioLine::new(&impedances, &permittivities, &losses)).map(Self)
    }

    /// A line on a board from its width.
    ///
    /// Args:
    ///     kind: `microstrip`, `coupled-microstrip`, `stripline`, `coupled-stripline`,
    ///         `coplanar`, or `coplanar-backed` with a plane below the board.
    ///     board: A `Board`.
    ///     width: The width of a strip.
    ///     gap: The gap between two strips, or on both sides of a coplanar one.
    #[staticmethod]
    #[pyo3(signature = (kind, board, width, gap=None))]
    fn on_board(
        py: Python<'_>,
        kind: &str,
        board: &Bound<'_, PyAny>,
        width: f64,
        gap: Option<f64>,
    ) -> PyResult<Self> {
        let board = self::board(board)?;
        ask(py, || RadioLine::on_board(kind, &board, width, gap)).map(Self)
    }

    /// The line on a board that has an impedance in ohms at a frequency in Hz: a
    /// `microstrip`, a `stripline`, or a `coupled-microstrip` for those of the even and
    /// of the odd mode.
    #[staticmethod]
    fn with_impedances(
        py: Python<'_>,
        kind: &str,
        board: &Bound<'_, PyAny>,
        impedances: OneOrMore,
        frequency: f64,
    ) -> PyResult<Self> {
        let (board, impedances) = (self::board(board)?, impedances.list());
        ask(py, || RadioLine::with_impedances(kind, &board, &impedances, frequency)).map(Self)
    }

    /// Its kind, or `uniform` if it was given by impedances.
    #[getter]
    fn kind(&self) -> &'static str {
        self.0.kind()
    }

    /// The width of a strip, or None.
    #[getter]
    fn width(&self) -> Option<f64> {
        self.0.width()
    }

    /// The gap, or None.
    #[getter]
    fn gap(&self) -> Option<f64> {
        self.0.gap()
    }

    /// The number of conductors.
    #[getter]
    fn conductors(&self) -> usize {
        self.0.conductors()
    }

    /// How much longer a microstrip seems that ends open, or None for other kinds.
    #[getter]
    fn open_end(&self) -> Option<f64> {
        self.0.open_end()
    }

    /// The waves at a frequency in Hz as a list of `LineWave`: one, or the even and the
    /// odd mode of two conductors.
    fn waves<'py>(&self, py: Python<'py>, frequency: f64) -> PyResult<Vec<Bound<'py, PyAny>>> {
        let wave = |own: &session::LineWave| {
            let fields =
                (own.impedance, own.permittivity, own.conductor, own.dielectric, own.wavelength);
            make(py, "LineWave", fields)
        };
        ask(py, || self.0.waves(frequency))?.iter().map(wave).collect()
    }

    /// Where formulas are used outside of their range between two frequencies in Hz.
    fn warnings<'py>(
        &self,
        py: Python<'py>,
        lowest: f64,
        highest: f64,
    ) -> PyResult<Vec<Bound<'py, PyAny>>> {
        messages(py, &self.0.warnings(lowest, highest))
    }

    /// The S-parameters of a piece as a `Network`. Ports 1 and 2 are the near and the far
    /// end of the first conductor, 3 and 4 those of the second.
    ///
    /// Args:
    ///     length: The length.
    ///     frequencies: Frequencies in Hz that rise.
    ///     references: The reference of each port in ohms, or one for all.
    #[pyo3(signature = (length, frequencies, references=None))]
    fn network(
        &self,
        py: Python<'_>,
        length: f64,
        frequencies: Floats,
        references: Option<Complexes>,
    ) -> PyResult<Network> {
        let references = references.map_or_else(|| vec![Complex::from(50.0)], |own| own.0);
        ask(py, || self.0.network(length, &frequencies.0, &references)).map(Network)
    }

    /// Makes a component for runs over time from a piece.
    ///
    /// Args:
    ///     name: The name of the component.
    ///     length: The length.
    ///     highest: The highest frequency in Hz that matters.
    ///     at: The frequency whose impedance and speed a line on a board has over time;
    ///         without it, the highest one.
    ///     error: The largest difference that an S-parameter may have.
    ///     poles: The most poles of each mode.
    ///
    /// Returns a `TimeModel`.
    #[pyo3(signature = (name, length, highest, *, at=None, error=0.001, poles=30))]
    #[expect(clippy::too_many_arguments, reason = "they are named in Python")]
    fn over_time<'py>(
        &self,
        py: Python<'py>,
        name: &str,
        length: f64,
        highest: f64,
        at: Option<f64>,
        error: f64,
        poles: usize,
    ) -> PyResult<Bound<'py, PyAny>> {
        let options = LineOptions { highest, error, poles };
        time_model(py, ask(py, || self.0.over_time(name, length, at, &options))?)
    }

    fn __repr__(&self) -> String {
        format!("<rustscape.Line: {}>", self.0.kind())
    }
}
