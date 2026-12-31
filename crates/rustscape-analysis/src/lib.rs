//! Analyses of compiled models: operating points, parameter studies, linear
//! models, sensitivities, fitting and the best design.
//!
//! An [`Experiment`] holds a compiled model with everything that is needed to
//! run it. All analyses share the compiled model. Values are in SI units.
//!
//! | Question | Function |
//! |---|---|
//! | Where does the model rest, and are all equations satisfied? | [`operating_point`], [`report`] |
//! | Which input holds it where I want it? | [`trim`] |
//! | What happens for other values? | [`sweep()`], [`sweep_with`] |
//! | How does it respond to small changes? | [`linearise`], then [`Linear`] |
//! | How much noise reaches an output, and from where? | [`noise()`], [`noise_total`] |
//! | How much does each parameter matter? | [`sensitivities`] |
//! | Which parameters explain my measurements? | [`fit()`] |
//! | How large, how early or how much is something in a run? | [`measure()`] |
//! | Which parameters are best while limits hold? | [`optimise()`] |
//!
//! # Static and linear analyses
//!
//! ```
//! use rustscape_analysis::{Experiment, Trim, linearise, logarithmic, trim};
//! use rustscape_compile::{Options, compile};
//! use rustscape_ir::{ComponentBuilder, Diagnostic, Expr, Library, Model};
//!
//! // A motor whose voltage is an input.
//! fn motor() -> Result<Model, Diagnostic> {
//!     let q = Expr::quantity;
//!     let mut library = Library::new();
//!     let mut c = ComponentBuilder::new(&library, "Motor");
//!     let u = c.input("u", "V", q(0.0, "V"))?;
//!     let (i, w) = (c.variable("i", "A")?, c.variable("w", "rad/s")?);
//!     let (k, rad) = (c.parameter("k", 0.05, "N*m/A")?, q(1.0, "rad"));
//!     c.equation(u, q(1.2, "Ohm") * &i + q(3.0, "mH") * i.der() + &k * &w / &rad)?;
//!     c.equation(q(2e-4, "kg*m^2") * w.der() / &rad, k * i - q(1e-4, "N*m*s") * w / rad)?;
//!     let motor = library.add(c.finish()?);
//!     library.flatten(motor).map_err(|mut errors| errors.remove(0))
//! }
//!
//! # fn main() -> Result<(), Vec<Diagnostic>> {
//! let model = motor().map_err(|error| vec![error])?;
//! let experiment = Experiment::new(compile(&model, &Options::default())?.into());
//!
//! // The voltage that holds 100 rad/s.
//! let point = trim(&experiment, &Trim::default().fix("w", 100.0).free("u"))?;
//! assert!((point.value("u").unwrap() - 5.24).abs() < 1e-9);
//! assert!(point.report.is_satisfied(), "{}", point.report);
//!
//! // Small changes around this speed.
//! let linear = linearise(&point.run, &["u"], &["w"])?;
//! let space = linear.state_space()?;
//! assert_eq!(space.states.len(), 2);
//! assert!(linear.poles()?.iter().all(|pole| pole.re < 0.0));
//! let response = linear.frequency_response(&logarithmic(0.1, 1e3, 20))?;
//! let (gain, phase) = (response.gain_db(0, 0), response.phase(0, 0));
//! assert!(gain[0] > 25.0 && phase[80] < -90.0);
//! # Ok(())
//! # }
//! ```
//!
//! # Studies, sensitivities and fitting
//!
//! Parameters must be named in the compiler options before they can change.
//!
//! ```
//! use rustscape_analysis::{
//!     Design, Distribution, Experiment, FitOptions, Measurement, SweepOptions, Trial, Unknown,
//!     fit, sensitivities, sweep,
//! };
//! use rustscape_compile::{Options, compile};
//! use rustscape_ir::{ComponentBuilder, Diagnostic, Expr, Library, Model, Priority};
//!
//! // A tank that empties through an outlet.
//! fn tank() -> Result<Model, Diagnostic> {
//!     let q = Expr::quantity;
//!     let mut library = Library::new();
//!     let mut c = ComponentBuilder::new(&library, "Tank");
//!     let time = c.parameter("T", 20.0, "s")?;
//!     let first = c.parameter("first", 2.0, "m")?;
//!     let level = c.variable("level", "m")?;
//!     c.initial(&level, first, Priority::High)?;
//!     c.equation(time * level.der(), -&level)?;
//!     let tank = library.add(c.finish()?);
//!     library.flatten(tank).map_err(|mut errors| errors.remove(0))
//! }
//!
//! # fn main() -> Result<(), Vec<Diagnostic>> {
//! let model = tank().map_err(|error| vec![error])?;
//! let options =
//!     Options { adjustable: vec!["T".to_owned(), "first".to_owned()], ..Options::default() };
//! let experiment = Experiment::new(compile(&model, &options)?.into()).until(30.0);
//!
//! // 100 tanks that differ a little, on all processors.
//! let spread = Distribution::normal(20.0, 1.0).within(15.0, 25.0);
//! let design = Design::random(1, 100, &[("T", spread)]);
//! let samples =
//!     sweep(&experiment, &design, &SweepOptions::default(), |run| run.value("level").unwrap())?;
//! assert!(samples.iter().all(|sample| sample.done().is_some_and(|level| *level < 0.7)));
//!
//! // How the level after 20 s depends on the time constant: 2 m / e / 20 s.
//! let found = sensitivities(&experiment, &["level"], &["T"], &[20.0])?;
//! assert!((found.of("level", "T")[0] - 0.036_788).abs() < 1e-5);
//!
//! // Both parameters from four measurements.
//! let points = vec![(0.0, 1.52), (10.0, 0.77), (20.0, 0.36), (30.0, 0.19)];
//! let measurements = vec![Measurement::new("level", points)];
//! let unknowns = [Unknown::new("T"), Unknown::new("first").within(0.0, 5.0)];
//! let best = fit(&[Trial { experiment, measurements }], &unknowns, &FitOptions::default())?;
//! let (low, high) = best.parameters[0].interval.unwrap();
//! assert!(low < 14.2 && 14.2 < high, "{best}");
//! # Ok(())
//! # }
//! ```
//!
//! # The best design
//!
//! ```
//! use rustscape_analysis::{
//!     DesignParameter, DesignProblem, Experiment, Goal, Limit, Measure, OptimiseOptions, optimise,
//! };
//! use rustscape_compile::{Options, compile};
//! use rustscape_ir::{ComponentBuilder, Diagnostic, Expr, Library, Model, Priority};
//!
//! // A capacitor that is charged through a resistor.
//! fn charger() -> Result<Model, Diagnostic> {
//!     let q = Expr::quantity;
//!     let mut library = Library::new();
//!     let mut c = ComponentBuilder::new(&library, "Charger");
//!     let (r, size) = (c.parameter("R", 100.0, "Ohm")?, c.parameter("C", 1e-6, "F")?);
//!     let (u, i) = (c.variable("u", "V")?, c.variable("i", "A")?);
//!     c.initial(&u, q(0.0, "V"), Priority::High)?;
//!     c.equation(q(5.0, "V") - &u, r * &i)?;
//!     c.equation(size * u.der(), i)?;
//!     let charger = library.add(c.finish()?);
//!     library.flatten(charger).map_err(|mut errors| errors.remove(0))
//! }
//!
//! # fn main() -> Result<(), Vec<Diagnostic>> {
//! let model = charger().map_err(|error| vec![error])?;
//! let options = Options { adjustable: vec!["R".into(), "C".into()], ..Options::default() };
//! let experiment = Experiment::new(compile(&model, &options)?.into()).until(1e-3);
//!
//! // The largest capacitor that has 4 V within 0.2 ms, with at most 0.1 A.
//! let problem = DesignProblem::new(
//!     vec![DesignParameter::between("R", 1.0, 1e4), DesignParameter::between("C", 1e-9, 1e-3)],
//!     Goal::large(Measure::end("C")),
//! )
//! .subject_to(Limit::at_most(Measure::reaches("u", 4.0), 2e-4))
//! .subject_to(Limit::at_most(Measure::largest("i"), 0.1));
//! let found = optimise(&experiment, &problem, &OptimiseOptions::default())?;
//!
//! // R = 5 V / 0.1 A, and C = 0.2 ms / (R ln 5).
//! let best = found.best();
//! assert!((best.value("R").unwrap() / 50.0 - 1.0).abs() < 1e-4, "{found}");
//! assert!((best.value("C").unwrap() / 2.485_34e-6 - 1.0).abs() < 1e-4, "{found}");
//! assert!(best.limits.iter().all(|limit| limit.kept && limit.decides));
//! # Ok(())
//! # }
//! ```

mod decompose;
mod design;
mod eigen;
mod experiment;
mod fit;
mod gradient;
mod linear;
mod matrix;
mod measure;
mod names;
mod noise;
mod normal;
mod optimise;
mod point;
mod precise;
#[cfg(feature = "rf")]
mod radio;
mod random;
mod reduce;
mod response;
mod review;
mod roots;
mod sensitivity;
mod sparse;
mod sweep;
mod threshold;

use rustscape_ir::{Diagnostic, Severity};

pub use design::{Design, MOST_SAMPLES};
pub use experiment::{Experiment, Prepare};
pub use fit::{
    Estimate, Fit, FitOptions, FitProgress, FitSearch, Measurement, Residual, Trial, Unknown, fit,
    fit_with,
};
pub use linear::{DelayedTerms, Linear, linearise};
pub use matrix::{Matrix, SparseMatrix};
pub use measure::{Measure, MeasureKind, Measured, Observer, Reading, Way, measure};
pub use names::{Channel, si_unit};
pub use noise::{NoiseSource, NoiseSpectrum, NoiseTotal, noise, noise_total, stimulated};
pub use optimise::{
    Coverage, DesignCase, DesignParameter, DesignProblem, DesignValues, Ending, FailedDesign,
    FoundDesign, FoundGoal, FoundLimit, FoundParameter, Goal, Limit, MOST_FAILURES,
    MOST_NEIGHBOURS, Neighbour, OptimiseOptions, Optimum, Over, Part, RangeEnd, SearchProgress,
    SearchReport, SearchStep, SearchSteps, Workshop, optimise,
};
pub use point::{
    EquationReport, OperatingPoint, PointReport, RateReport, operating_point, report,
    small_signal_point, trim,
};
#[cfg(feature = "rf")]
pub use radio::{
    RadioFunction, RadioNoise, RadioPart, RadioPort, RadioResponse, RadioWaves, eigenvalues, radio,
    radio_ports,
};
pub use random::{Distribution, Draws};
pub use reduce::{MOST_STATES, StateSpace};
pub use response::{FrequencyResponse, continuous_phase, logarithmic};
pub use review::Pattern;
pub use rustscape_solve::{Analysis, Complex, Free, Trim};
pub use sensitivity::{Sensitivities, sensitivities};
pub use sweep::{
    Completion, MOST_THREADS, Progress, Sample, Stop, SweepOptions, in_parallel, sweep,
    sweep_owned, sweep_with,
};

/// A result, or messages that explain why there is none.
pub type Outcome<T> = Result<T, Vec<Diagnostic>>;

fn error(message: impl Into<String>) -> Diagnostic {
    Diagnostic::new(Severity::Error, message)
}

fn warning(message: impl Into<String>) -> Diagnostic {
    Diagnostic::new(Severity::Warning, message)
}
