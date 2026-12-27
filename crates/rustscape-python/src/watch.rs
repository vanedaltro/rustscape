//! Looking at a run while it goes on, and repeating what changed in it.

use std::sync::Arc;
use std::time::{Duration, Instant};

use pyo3::prelude::*;
use rustscape::session::{self, Picture, RunState};

use crate::data::{array, channels, make};
use crate::error::{raise, unusable};
use crate::exclusive::{Exclusive, Refusal};

/// How long waiting goes on before it asks whether a signal has arrived.
const PAUSE: Duration = Duration::from_millis(50);

/// Looks at a run while another thread advances it, or between the parts of an
/// advance with `Simulation.advance_for`.
///
/// Any thread can use it at any time, but only one at a time can take pictures.
/// When it is gone, the run waits no more.
#[pyclass(module = "rustscape", frozen)]
pub struct Watch {
    own: session::Watch,
    taker: Exclusive<session::Watch>,
}

impl Watch {
    pub fn new(own: session::Watch) -> Self {
        Self { taker: Exclusive::new(own.clone()), own }
    }

    fn take<'py>(
        &self,
        py: Python<'py>,
        act: impl FnOnce(&mut session::Watch) -> PyResult<Option<Arc<Picture>>>,
    ) -> PyResult<Option<Bound<'py, PyAny>>> {
        let own = self.taker.with(act).map_err(|refusal| unusable(py, "watch", refusal))??;
        own.map(|own| picture(py, &own)).transpose()
    }
}

fn picture<'py>(py: Python<'py>, own: &Picture) -> PyResult<Bound<'py, PyAny>> {
    let place = |own: &rustscape::Pose| make(py, "Pose", (own.position, own.turn));
    let places = own.places.iter().map(place).collect::<PyResult<Vec<_>>>()?;
    let state = match own.state {
        RunState::Paused => "paused",
        RunState::Resting => "resting",
        _ => "running",
    };
    let values = array(py, own.values.clone())?;
    make(py, "Picture", (own.time, places, values, own.behind, state, own.number))
}

/// Changes as a list of `InputChange`.
pub fn changes<'py>(
    py: Python<'py>,
    changes: &[session::InputChange],
) -> PyResult<Vec<Bound<'py, PyAny>>> {
    changes.iter().map(|own| make(py, "InputChange", (own.time, &own.name, own.value))).collect()
}

/// Anything with the fields of `InputChange`.
#[derive(FromPyObject)]
pub struct Given {
    time: f64,
    name: String,
    value: f64,
}

/// The changes for a run.
pub fn given(changes: Vec<Given>) -> Vec<session::InputChange> {
    let convert = |own: Given| session::InputChange::new(own.time, own.name, own.value);
    changes.into_iter().map(convert).collect()
}

/// The text of a file with changes, which loses nothing. The command line reads
/// it too.
#[pyfunction]
pub fn write_changes(changes: Vec<Given>) -> String {
    session::write_changes(&given(changes))
}

/// Reads the text of a file with changes, as a list of `InputChange`.
#[pyfunction]
pub fn read_changes<'py>(py: Python<'py>, text: &str) -> PyResult<Vec<Bound<'py, PyAny>>> {
    changes(py, &session::read_changes(text).map_err(|error| raise(py, &error))?)
}

#[pymethods]
impl Watch {
    /// The names of the bodies, with the path of their mechanism.
    #[getter]
    fn bodies(&self) -> Vec<String> {
        self.own.bodies().to_vec()
    }

    /// The variables whose values are in each picture, as a list of `Channel`.
    #[getter]
    fn variables<'py>(&self, py: Python<'py>) -> PyResult<Vec<Bound<'py, PyAny>>> {
        channels(py, self.own.variables())
    }

    /// The newest `Picture`, or None if it was taken already. This never waits.
    fn latest<'py>(&self, py: Python<'py>) -> PyResult<Option<Bound<'py, PyAny>>> {
        self.take(py, |own| Ok(own.latest()))
    }

    /// The newest `Picture` that was not taken yet. If there is none, this waits
    /// for one, at most so many seconds. The run must go on in another thread
    /// meanwhile. None also means that there will be no more; see `is_over`.
    fn wait<'py>(&self, py: Python<'py>, seconds: f64) -> PyResult<Option<Bound<'py, PyAny>>> {
        let begin = Instant::now();
        self.take(py, |own| {
            loop {
                let left = (seconds - begin.elapsed().as_secs_f64()).max(0.0);
                let part = left.min(PAUSE.as_secs_f64());
                let found = py.detach(|| own.wait(part));
                if found.is_some() || left <= part || own.is_over() {
                    return Ok(found);
                }
                py.check_signals()?;
            }
        })
    }

    /// Whether there will be no more pictures, since the simulation is gone or
    /// has another watch, and its last picture was taken. While another thread
    /// takes a picture, this is false.
    #[getter]
    fn is_over(&self, py: Python<'_>) -> PyResult<bool> {
        match self.taker.with(|own| own.is_over()) {
            Err(Refusal::Busy) => Ok(false),
            other => other.map_err(|refusal| unusable(py, "watch", refusal)),
        }
    }

    /// Lets the run wait after its present step. The clock of its pace waits
    /// too.
    fn pause(&self) {
        self.own.pause();
    }

    /// Lets the run go on.
    fn resume(&self) {
        self.own.resume();
    }

    /// Whether the run is paused, or will be after its present step.
    #[getter]
    fn is_paused(&self) -> bool {
        self.own.is_paused()
    }

    /// Seconds of the model in a second of the clock. With None, the run is as
    /// fast as it can be.
    #[getter]
    fn pace(&self) -> Option<f64> {
        self.own.pace()
    }

    #[setter]
    fn set_pace(&self, py: Python<'_>, pace: Option<f64>) -> PyResult<()> {
        self.own.set_pace(pace).map_err(|error| raise(py, &error))
    }

    /// Changes an input or an adjustable parameter from the moment on that the
    /// run shows, in a unit or in SI units. The run notes it among
    /// `Simulation.changes`.
    #[pyo3(signature = (name, value, unit=None))]
    fn set(&self, py: Python<'_>, name: &str, value: f64, unit: Option<&str>) -> PyResult<()> {
        self.own.set(name, value, unit).map_err(|error| raise(py, &error))
    }

    fn __repr__(&self) -> String {
        format!("<rustscape.Watch of {} bodies>", self.own.bodies().len())
    }
}
