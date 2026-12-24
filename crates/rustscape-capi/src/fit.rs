//! Fitting: finding parameters with which a model reproduces measurements.

use std::ffi::CString;

use rustscape::analysis::{FitOptions, Measurement, Residual, Unknown};
use rustscape::session::{self, Fit, Outcome};

use crate::foreign::{Give, In, Items, Made, Numbers, Out, RecordIn, RecordOut, Text};
use crate::list::{entry, matrix, rustscape_matrix, texts};
use crate::message::{Messages, rustscape_messages};
use crate::object::Opaque;
use crate::options::{Wanted, rustscape_unknowns, unknowns};
use crate::simulation::rustscape_simulation;
use crate::status::{call, invalid, rustscape_status};

/// Measured values of one variable. This struct will never change.
#[repr(C)]
#[derive(Debug, Clone, Copy)]
pub struct rustscape_measurement {
    /// The simulation that describes the run in which this was measured.
    /// Measurements of several runs can be used together.
    pub simulation: In<rustscape_simulation>,
    /// The name of the variable.
    pub output: Text,
    /// Times in seconds, in any order.
    pub times: Numbers,
    /// The measured values in SI units.
    pub values: Numbers,
    /// How many there are.
    pub count: usize,
    /// How large errors of the values are, as a standard deviation in SI units,
    /// or 0 if this is not known.
    pub deviation: f64,
}

/// When a search ends. `rustscape_fit_options_init` sets the defaults.
#[repr(C)]
#[derive(Debug, Clone, Copy)]
pub struct rustscape_fit_options {
    /// The size of this struct.
    pub size: usize,
    /// The most times that all runs are computed. Default: 100.
    pub evaluations: usize,
    /// The search ends when a step would improve less than this part. Default:
    /// 1e-8.
    pub tolerance: f64,
    /// The probability that a confidence interval contains the true value.
    /// Default: 0.95.
    pub confidence: f64,
}

/// Sets the defaults. Pass the size of the struct.
#[unsafe(no_mangle)]
pub extern "C" fn rustscape_fit_options_init(
    options: RecordOut<rustscape_fit_options>,
    size: usize,
) -> rustscape_status {
    call(|| {
        let FitOptions { evaluations, tolerance, confidence } = FitOptions::default();
        let defaults = rustscape_fit_options { size, evaluations, tolerance, confidence };
        options.begin(&defaults, size, "options")
    })
}

/// Parameters that were found.
pub struct rustscape_fit {
    _private: [u8; 0],
}

/// A fit with its texts for C.
#[derive(Debug)]
pub struct Found {
    fit: Fit,
    names: Vec<CString>,
    units: Vec<CString>,
    /// Position of each measurement in the list of the program, by trial and
    /// position there.
    positions: Vec<Vec<usize>>,
}

impl Opaque for rustscape_fit {
    type Value = Found;
    const NAME: &'static str = "fit";
}

fn measurement(own: &rustscape_measurement) -> Outcome<Measurement> {
    let times = own.times.get(own.count, "times")?;
    let values = own.values.get(own.count, "values")?;
    let points = times.iter().copied().zip(values.iter().copied()).collect();
    let found = Measurement::new(own.output.get("output")?, points);
    Ok(if own.deviation == 0.0 { found } else { found.with_deviation(own.deviation) })
}

/// Finds the parameters with which one or several simulations agree best with
/// measurements. A parameter has the same value in all of them.
///
/// `options` can be null for the defaults.
#[unsafe(no_mangle)]
pub extern "C" fn rustscape_fit_run(
    measurements: Items<rustscape_measurement>,
    measurement_count: usize,
    unknowns: RecordIn<rustscape_unknowns>,
    options: RecordIn<rustscape_fit_options>,
    fit: Made<rustscape_fit>,
) -> rustscape_status {
    call(|| {
        fit.clear("fit")?;
        let given = measurements.get(measurement_count, "measurements")?;
        let unknowns = self::unknowns(unknowns)?;
        let options = options.optional("options")?.map_or_else(FitOptions::default, |own| {
            let rustscape_fit_options { evaluations, tolerance, confidence, .. } = own;
            FitOptions { evaluations, tolerance, confidence }
        });
        fit.put(compute(given, unknowns, &options)?);
        Ok(())
    })
}

/// Collects the measurements of each simulation and fits all together.
fn compute(
    given: &[rustscape_measurement],
    unknowns: Vec<Wanted>,
    options: &FitOptions,
) -> Outcome<Found> {
    let mut handles: Vec<In<rustscape_simulation>> = Vec::new();
    let mut lists: Vec<Vec<Measurement>> = Vec::new();
    let mut positions: Vec<Vec<usize>> = Vec::new();
    for (position, own) in given.iter().enumerate() {
        let known = handles.iter().position(|handle| handle.is_same(&own.simulation));
        let trial = known.unwrap_or_else(|| {
            handles.push(own.simulation);
            lists.push(Vec::new());
            positions.push(Vec::new());
            handles.len() - 1
        });
        lists[trial].push(measurement(own)?);
        positions[trial].push(position);
    }
    let runs = handles.iter().map(In::get).collect::<Outcome<Vec<_>>>()?;
    let runs = runs.iter().map(|run| run.lock()).collect::<Outcome<Vec<_>>>()?;
    let trials: Vec<_> = runs.iter().map(|run| &**run).zip(lists).collect();
    let convert = |Wanted { name, guess, bounds }: Wanted| {
        let mut unknown = Unknown::new(&name).within(bounds.0, bounds.1);
        unknown.guess = guess;
        unknown
    };
    let unknowns: Vec<_> = unknowns.into_iter().map(convert).collect();
    let fit = session::fit(&trials, &unknowns, options)?;
    let names = texts(fit.parameters.iter().map(|own| &own.name));
    let units = texts(fit.parameters.iter().map(|own| &own.unit));
    Ok(Found { fit, names, units, positions })
}

/// A parameter that was found, in SI units. Set `size` before asking for it. The
/// texts belong to the fit.
#[repr(C)]
#[derive(Debug, Clone, Copy)]
pub struct rustscape_estimate {
    /// The size of this struct.
    pub size: usize,
    /// Its name.
    pub name: Text,
    /// Its SI unit.
    pub unit: Text,
    /// 1 if it ended at a bound, otherwise 0.
    pub is_at_bound: i32,
    /// Its value.
    pub value: f64,
    /// Its standard deviation, or NaN if the measurements do not determine it or
    /// it ended at a bound.
    pub deviation: f64,
    /// The lower end of the confidence interval, or NaN.
    pub lower: f64,
    /// The upper end of the confidence interval, or NaN.
    pub upper: f64,
}

/// Gives the number of parameters.
#[unsafe(no_mangle)]
pub extern "C" fn rustscape_fit_parameter_count(
    fit: In<rustscape_fit>,
    count: Out<usize>,
) -> rustscape_status {
    call(|| count.put(fit.get()?.fit.parameters.len(), "count"))
}

/// Gives a parameter, in the order that was asked for.
#[unsafe(no_mangle)]
pub extern "C" fn rustscape_fit_parameter(
    fit: In<rustscape_fit>,
    index: usize,
    estimate: RecordOut<rustscape_estimate>,
) -> rustscape_status {
    call(|| {
        let own = fit.get()?;
        let found = entry(&own.fit.parameters, index, "parameter")?;
        let (lower, upper) = found.interval.unwrap_or((f64::NAN, f64::NAN));
        let parts = rustscape_estimate {
            size: 0,
            name: Text::of(entry(&own.names, index, "parameter")?),
            unit: Text::of(entry(&own.units, index, "parameter")?),
            value: found.value,
            is_at_bound: i32::from(found.is_at_bound),
            deviation: found.deviation.unwrap_or(f64::NAN),
            lower,
            upper,
        };
        estimate.put(&parts, "estimate")
    })
}

/// Gives the covariance of the parameters in SI units. The numbers belong to the
/// fit.
#[unsafe(no_mangle)]
pub extern "C" fn rustscape_fit_covariance(
    fit: In<rustscape_fit>,
    covariance: RecordOut<rustscape_matrix>,
) -> rustscape_status {
    call(|| covariance.put(&matrix(&fit.get()?.fit.covariance), "covariance"))
}

/// How a search ended. Set `size` before asking for it.
#[repr(C)]
#[derive(Debug, Clone, Copy)]
pub struct rustscape_fit_outcome {
    /// The size of this struct.
    pub size: usize,
    /// 1 if the search ended at a minimum and not by a limit, otherwise 0.
    pub converged: i32,
    /// The sum of squares of all differences, each divided by the deviation of
    /// its measurement.
    pub sum_of_squares: f64,
    /// How often all runs were computed.
    pub evaluations: usize,
}

/// Tells how the search ended.
#[unsafe(no_mangle)]
pub extern "C" fn rustscape_fit_get(
    fit: In<rustscape_fit>,
    outcome: RecordOut<rustscape_fit_outcome>,
) -> rustscape_status {
    call(|| {
        let Fit { sum_of_squares, evaluations, converged, .. } = fit.get()?.fit;
        let converged = i32::from(converged);
        let parts = rustscape_fit_outcome { size: 0, sum_of_squares, evaluations, converged };
        outcome.put(&parts, "outcome")
    })
}

/// A difference that is left. Set `size` before asking for it.
#[repr(C)]
#[derive(Debug, Clone, Copy)]
pub struct rustscape_residual {
    /// The size of this struct.
    pub size: usize,
    /// The index of the measurement in the list that was passed.
    pub measurement: usize,
    /// The time in seconds.
    pub time: f64,
    /// The measured value.
    pub measured: f64,
    /// The value of the model.
    pub computed: f64,
}

/// Gives the number of differences, which is that of all measured values.
#[unsafe(no_mangle)]
pub extern "C" fn rustscape_fit_residual_count(
    fit: In<rustscape_fit>,
    count: Out<usize>,
) -> rustscape_status {
    call(|| count.put(fit.get()?.fit.residuals.len(), "count"))
}

/// Gives a difference that is left.
#[unsafe(no_mangle)]
pub extern "C" fn rustscape_fit_residual(
    fit: In<rustscape_fit>,
    index: usize,
    residual: RecordOut<rustscape_residual>,
) -> rustscape_status {
    call(|| {
        let own = fit.get()?;
        let found: &Residual = entry(&own.fit.residuals, index, "difference")?;
        let position = own.positions.get(found.trial).and_then(|list| list.get(found.measurement));
        let parts = rustscape_residual {
            size: 0,
            measurement: *position.ok_or_else(|| invalid("this difference has no measurement"))?,
            time: found.time,
            measured: found.measured,
            computed: found.computed,
        };
        residual.put(&parts, "residual")
    })
}

/// Gives what to know about the result.
#[unsafe(no_mangle)]
pub extern "C" fn rustscape_fit_warnings(
    fit: In<rustscape_fit>,
    messages: Made<rustscape_messages>,
) -> rustscape_status {
    call(|| {
        messages.clear("messages")?;
        messages.put(Messages::new(&fit.get()?.fit.warnings));
        Ok(())
    })
}

/// Releases a fit.
#[unsafe(no_mangle)]
pub extern "C" fn rustscape_fit_release(fit: Give<rustscape_fit>) -> rustscape_status {
    call(|| fit.release())
}
