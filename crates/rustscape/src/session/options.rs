//! Choices for compiling and running, named as on the command line.

use super::Outcome;
use super::quantity::seconds;
use crate::Diagnostic;
use crate::compiler::{InputDerivative, Phasor};
use crate::results::{Recording, Selection};
use crate::solver::{Method, Sampling, Settings};

/// How to compile a model.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct CompileOptions {
    /// Names of parameters that can change without compiling again.
    pub adjustable: Vec<String>,
    /// What is known about the rate of change of inputs, by name. It is needed
    /// only for inputs whose rate matters to the model.
    pub input_derivatives: Vec<(String, InputDerivative)>,
    /// Computes the amplitudes of everything that alternates with one frequency,
    /// if given, so that steps can be longer than a period. A variable `x` that
    /// alternates then consists of `x.re` and `x.im`; see [`Phasor`].
    pub phasor: Option<Phasor>,
}

impl CompileOptions {
    /// Options with some adjustable parameters.
    #[must_use]
    pub fn adjustable(names: &[&str]) -> Self {
        let adjustable = names.iter().map(ToString::to_string).collect();
        Self { adjustable, ..Self::default() }
    }

    /// Options for the amplitudes at a frequency in hertz.
    #[must_use]
    pub fn phasor(frequency: f64) -> Self {
        Self { phasor: Some(Phasor::new(frequency)), ..Self::default() }
    }

    /// Sets or removes [`phasor`](Self::phasor) from choices that are separate
    /// in other languages: a frequency in hertz, and the names of angles that
    /// turn with the network.
    ///
    /// # Errors
    ///
    /// Fails if there are names without a frequency, which would be ignored.
    pub fn set_phasor(&mut self, frequency: Option<f64>, rotating: Vec<String>) -> Outcome<()> {
        if frequency.is_none() && !rotating.is_empty() {
            let text = "`rotating` has a meaning only with `phasor`";
            return Err(Diagnostic::error("invalid-setting", text).into());
        }
        self.phasor = frequency.map(|frequency| Phasor { frequency, rotating });
        Ok(())
    }

    pub(super) fn for_compiler(&self) -> crate::compiler::Options {
        crate::compiler::Options {
            adjustable: self.adjustable.clone(),
            input_derivatives: self.input_derivatives.iter().cloned().collect(),
            phasor: self.phasor.clone(),
            ..crate::compiler::Options::default()
        }
    }
}

/// How to run a model and what to record. The names and defaults are those of
/// `rustscape run`; all times are in seconds.
// Each is a choice of its own, as on the command line.
#[allow(clippy::struct_excessive_bools)]
#[derive(Debug, Clone, PartialEq)]
pub struct Options {
    /// How long a complete run is.
    pub stop: f64,
    /// Error allowed relative to the value of a variable.
    pub rtol: f64,
    /// Error allowed relative to the typical size of a variable.
    pub atol: f64,
    /// The integration method; [`method`] reads its name.
    pub method: Method,
    /// Longest step of the solver, or a fiftieth of `stop` if there is none. It
    /// does not depend on how a run is divided.
    pub max_step: Option<f64>,
    /// Take steps of this length instead of choosing them by the tolerances, as a
    /// computer with a fixed rate does. Steps still end early at events, and
    /// nothing checks the errors of the method.
    pub fixed_step: Option<f64>,
    /// Patterns of variables to record, as in `motor.*`. See [`Selection`].
    pub record: Vec<String>,
    /// Patterns of variables not to record.
    pub without: Vec<String>,
    /// Record at multiples of this time instead of after each step.
    pub interval: Option<f64>,
    /// With `interval`, also record just before and just after each event.
    pub events: bool,
    /// Keep momentum and charge when a change of mode makes states jump.
    pub conserve_impulses: bool,
    /// Keep energy accounts.
    pub energy: bool,
    /// Note which components the work of the run belongs to.
    pub profile: bool,
    /// How many threads compute one step of a large network, or zero for as many
    /// as there are processors. The results are the same to the last bit for every
    /// number. See [`Simulator::set_threads`](crate::solver::Simulator::set_threads).
    pub threads: usize,
    /// How many bytes of memory the recorded values may use before older ones
    /// move to a temporary file, from where they can only be copied. Without a
    /// limit, everything stays in memory.
    pub memory_limit: Option<usize>,
}

impl Default for Options {
    fn default() -> Self {
        let settings = Settings::default();
        Self {
            stop: 10.0,
            rtol: settings.relative_tolerance,
            atol: settings.absolute_tolerance,
            method: settings.method,
            max_step: None,
            fixed_step: None,
            record: vec!["**".to_owned()],
            without: Vec::new(),
            interval: None,
            events: false,
            conserve_impulses: false,
            energy: false,
            profile: false,
            threads: 1,
            memory_limit: None,
        }
    }
}

impl Options {
    /// The default options for a run of this length in seconds.
    #[must_use]
    pub fn until(stop: f64) -> Self {
        Self { stop, ..Self::default() }
    }

    pub(super) fn check(&self) -> Result<(), Diagnostic> {
        if !(self.stop.is_finite() && self.stop >= 0.0) {
            let text = format!("a run cannot stop at {} s", self.stop);
            return Err(Diagnostic::error("invalid-setting", text));
        }
        if self.events && self.interval.is_none() {
            let text = "`events` has a meaning only with `interval`";
            return Err(Diagnostic::error("invalid-setting", text)
                .help("without an interval, events are recorded anyway"));
        }
        Ok(())
    }

    /// The settings of the solver.
    #[must_use]
    pub fn settings(&self) -> Settings {
        Settings {
            method: self.method,
            relative_tolerance: self.rtol,
            absolute_tolerance: self.atol,
            max_step: self.max_step.or(Some(self.stop / 50.0).filter(|step| *step > 0.0)),
            fixed_step: self.fixed_step,
            conserve_impulses: self.conserve_impulses,
            ..Settings::default()
        }
    }

    /// The number of threads, with zero for one on each processor.
    pub(super) fn processors(&self) -> usize {
        match self.threads {
            0 => std::thread::available_parallelism().map_or(1, usize::from),
            threads => threads,
        }
    }

    pub(super) fn selection(&self) -> Selection {
        Selection::new(&texts(&self.record)).without(&texts(&self.without))
    }

    /// What is recorded, with the charts of chosen faults in any case.
    pub(super) fn recording(&self, faults: impl Iterator<Item = String>) -> Recording {
        let selection = self.selection().keeping(faults);
        let sampling = match self.interval {
            None => Sampling::Steps,
            Some(interval) if self.events => Sampling::EveryAndEvents(interval),
            Some(interval) => Sampling::Every(interval),
        };
        let limit = self.memory_limit.unwrap_or(usize::MAX);
        Recording::new(selection).sampling(sampling).memory_limit(limit)
    }
}

fn texts(list: &[String]) -> Vec<&str> {
    list.iter().map(String::as_str).collect()
}

/// Finds an integration method by its name on the command line: `bdf`, `bdf1`
/// to `bdf5`, `trapezoidal` or `backward-euler`.
///
/// # Errors
///
/// Fails if there is no such method.
pub fn method(name: &str) -> Outcome<Method> {
    Ok(match name {
        "bdf" | "bdf5" => Method::Bdf { max_order: 5 },
        "bdf1" => Method::Bdf { max_order: 1 },
        "bdf2" => Method::Bdf { max_order: 2 },
        "bdf3" => Method::Bdf { max_order: 3 },
        "bdf4" => Method::Bdf { max_order: 4 },
        "trapezoidal" => Method::Trapezoidal,
        "backward-euler" => Method::BackwardEuler,
        _ => {
            let text = format!(
                "there is no method `{name}`; there are `bdf`, `bdf1` to `bdf5`, `trapezoidal` \
                 and `backward-euler`"
            );
            return Err(Diagnostic::error("invalid-setting", text).into());
        }
    })
}

/// Reads what is known about the rate of change of an input: `zero`,
/// `supplied`, or the time constant of a filter such as `10 ms`.
///
/// # Errors
///
/// Fails if the text is something else.
pub fn input_derivative(text: &str) -> Outcome<InputDerivative> {
    match text.trim() {
        "zero" => Ok(InputDerivative::Zero),
        "supplied" => Ok(InputDerivative::Supplied),
        other => match seconds(other) {
            Ok(time) if time > 0.0 && time.is_finite() => Ok(InputDerivative::Filtered(time)),
            _ => {
                let text = format!("`{other}` is not `zero`, `supplied` or a time such as `10 ms`");
                Err(Diagnostic::error("invalid-setting", text).into())
            }
        },
    }
}
