//! Loading, compiling, running and analysing models with few types.
//!
//! This is the interface that the command line and the bindings for other
//! languages are made of. There are four concepts:
//!
//! - a [`Model`] is a component with everything it contains, from the files or
//!   texts of a [`Project`] or built in Rust,
//! - a [`CompiledModel`] is prepared for running, and shared by threads,
//! - a [`Simulation`] is one run, which can pause, change its inputs, go back
//!   and be analysed,
//! - [`Results`] are the recorded values, in a list for each variable.
//!
//! A project in digital Verilog gives a [`DigitalModel`] instead, and this a
//! [`DigitalSimulation`], which an event engine runs.
//!
//! Options have the names of the command line. Numbers without a unit are in SI
//! units. `docs/bindings.md` describes what is the same in all languages.
//!
//! # Build, compile and run
//!
//! ```
//! use rustscape::session::{CompileOptions, Options, Project};
//!
//! let text = "
//! component tank
//!   inputs
//!     inflow = {0, 'm^3/s'};
//!   end
//!   parameters
//!     area = {2, 'm^2'};
//!     drain = {100, 's/m^2'};
//!   end
//!   variables
//!     level = {value = {0, 'm'}, priority = priority.high};
//!   end
//!   equations
//!     area*der(level) == inflow - level/drain;
//!   end
//! end";
//!
//! // Build it, with a parameter changed as by `--set`.
//! let project = Project::from_text("tank.scape", text);
//! let model = project.model(None, &[("area", "5000 cm^2")])?;
//!
//! // Compile it. The drain can still be changed later.
//! let compiled = model.compile(&CompileOptions::adjustable(&["drain"]))?;
//! assert_eq!(compiled.inputs()[0].name, "inflow");
//!
//! // Run it for a minute, then close the drain half and go on.
//! let mut run = compiled.simulate(&Options::until(120.0))?;
//! run.set("inflow", 1.0, Some("l/s"))?;
//! run.advance_to(60.0)?;
//! run.set("drain", 200.0, None)?;
//! run.run()?;
//!
//! // At rest, the level is the inflow times the resistance of the drain. The
//! // time constants are 50 s and then 100 s.
//! let half = 0.1 * (1.0 - (-60.0_f64 / 50.0).exp());
//! let level = 0.2 + (half - 0.2) * (-60.0_f64 / 100.0).exp();
//! assert!((run.value("level", Some("cm"))? - 100.0 * level).abs() < 1e-3);
//!
//! // The recorded values, without copying them.
//! let results = run.results();
//! let (times, levels) = (results.times()?, results.column("level")?);
//! assert_eq!((times.len(), times.last()), (levels.len(), Some(&120.0)));
//! # Ok::<(), rustscape::session::Error>(())
//! ```
//!
//! # Sweep
//!
//! A simulation is the pattern for the runs of an analysis:
//!
//! ```
//! use rustscape::analysis::Design;
//! use rustscape::session::{CompileOptions, Options, Project, SweepOptions};
//!
//! let text = "
//! component cooling
//!   parameters
//!     tau = {10, 's'};
//!   end
//!   variables
//!     T = {value = {80, 'K'}, priority = priority.high};
//!   end
//!   equations
//!     tau*der(T) == -T;
//!   end
//! end";
//! let model = Project::from_text("cooling.scape", text).model(None, &[])?;
//! let compiled = model.compile(&CompileOptions::adjustable(&["tau"]))?;
//! let run = compiled.simulate(&Options::until(10.0))?;
//!
//! let design = Design::grid(&[("tau", &[5.0, 10.0, 20.0])]);
//! let samples = run.sweep(&design, &["T"], &SweepOptions::default())?;
//! for (sample, tau) in samples.iter().zip([5.0, 10.0, 20.0_f64]) {
//!     let end = sample.done().unwrap().outputs[0];
//!     assert!((end - 80.0 * (-10.0 / tau).exp()).abs() < 1e-3);
//! }
//! # Ok::<(), rustscape::session::Error>(())
//! ```
//!
//! # Faults
//!
//! [`Project::model_with_faults`] builds a model in which parts fail or wires
//! open during the run, and [`Project::fault_study`] compares many such faults
//! with the healthy model. See `docs/faults.md`.
//!
//! # The best design
//!
//! [`Simulation::optimise`] finds parameters that make a measure of a run as small
//! or as large as possible while limits hold, and explains what decides.
//! [`Project::optimise`] also chooses parts and values that the model must be
//! built with. [`Project::search`] does this in steps, and [`DesignTexts`] reads
//! questions that people write.
//!
//! # The energy of a year
//!
//! [`Project::site_yield`] computes the mean power of a device in the sea for each state of
//! a site and the energy of a year, and [`Project::site_optimise`] the settings with
//! which it is the largest. See `docs/water.md`.
//!
//! # Tests
//!
//! [`run_tests`] runs the tests that stand beside models in files such as
//! `motor.test.toml`, and says what was wanted, what came and when. See
//! `docs/model-tests.md`.
//!
//! # Two versions
//!
//! [`Project::difference`] compares two versions of a model by its parts and
//! connections and draws what differs, and [`Project::add_revision`] reads one of
//! them from a commit. See `docs/model-tests.md`.
//!
//! # Fits to measurements
//!
//! [`fit`] finds parameters with which runs agree best with measured values.
//! [`MeasuredTable`] reads such values from the text of a file and asks where it has two
//! meanings, and [`FitTexts`] reads questions that people write, like `rustscape fit`.
//!
//! # Functions of the program
//!
//! An input can follow a function. If it fails, the run stops and the error
//! comes back as it was, with the time. See [`InputFunction`] and
//! [`HostFunction`].
//!
//! ```
//! # use rustscape::session::{CompileOptions, InputFunction, Options, Project};
//! #[derive(Debug, PartialEq)]
//! struct Unplugged(u32);
//!
//! # let text = "
//! # component follow
//! #   inputs
//! #     u = 0;
//! #   end
//! #   outputs
//! #     y = 0;
//! #   end
//! #   equations
//! #     y == 2*u;
//! #   end
//! # end";
//! # let model = Project::from_text("follow.scape", text).model(None, &[])?;
//! # let compiled = model.compile(&CompileOptions::default())?;
//! use rustscape::HostError;
//!
//! let sensor = |time: f64| {
//!     if time < 0.5 { Ok(time) } else { Err(HostError::new("no sensor", Unplugged(3))) }
//! };
//! let mut run = compiled.simulate(&Options::until(1.0))?;
//! run.set_input_function("u", InputFunction::new(sensor).every(0.25))?;
//! let error = run.run().unwrap_err();
//! assert_eq!(error.code(), "host-function-failed");
//! assert_eq!(error.time(), Some(0.5));
//! assert_eq!(*error.original::<Unplugged>().unwrap(), Unplugged(3));
//! # Ok::<(), rustscape::session::Error>(())
//! ```
//!
//! # Watching a run
//!
//! [`Simulation::watch`] shows the places of bodies and chosen variables while a
//! run goes on, keeps pace with the clock, pauses, and changes inputs.
//! [`Simulation::changes`] and [`Simulation::repeat`] repeat such a run. See
//! `docs/live-view.md`.
//!
//! # Digital and analog parts together
//!
//! [`Project::mixed`] builds a program in Verilog-AMS, whose file ends in
//! `.vams`. [`Model::coupled`] connects a model with digital Verilog, and with
//! pins for a program that hands over edges and gets crossings back. Both give
//! a [`MixedModel`]. See `docs/language/mixed-signal.md`.

mod analysis;
mod assembly;
mod compiled;
mod difference;
mod digital;
mod digital_run;
mod error;
mod explain;
mod export;
mod faults;
mod foreign;
mod functions;
mod inquiry;
mod journal;
mod live;
mod mixed;
mod model_tests;
mod netlist;
mod optimise;
mod options;
mod outside;
mod packages;
mod parts;
#[cfg(feature = "periodic")]
mod periodic;
mod picture;
mod places;
mod project;
mod quantity;
mod question;
#[cfg(feature = "rf")]
mod radio;
#[cfg(feature = "rf")]
mod radio_line;
#[cfg(feature = "rf")]
mod radio_network;
mod reasons;
mod results;
mod signals;
mod simulation;
#[cfg(feature = "site")]
mod site;
mod split;
mod steady;
mod table;
mod view;

pub use analysis::{
    Descriptor, EquationCheck, Estimate, Fit, FitSearch, FrequencyResponse, Linear, Matrix,
    NoiseSpectrum, NoiseTotal, OperatingPoint, Quantity, RunEnd, Sample, SampleOutcome,
    Sensitivities, StateSpace, SweepOptions, analysis_kind, fit, fit_with, logarithmic,
};
pub use assembly::{
    Assembly, AssemblyBody, AssemblyChange, AssemblyJoint, AssemblyOptions, AssemblyPart,
    AssemblyText, JointChoice, part_mass,
};
pub use compiled::{Channel, CompiledModel, Signature};
pub use digital::DigitalModel;
pub use digital_run::{DigitalOptions, DigitalSignal, DigitalSimulation, DigitalSnapshot, Trace};
pub use error::{Error, Outcome, level, readable, sample_failed, severity};
pub use export::{ExportOptions, export_kinds, unit_kind};
pub use faults::{Fault, FaultCase, FaultChange, FaultStudy, FaultTable};
pub use functions::{HostFunction, InputFunction};
pub use inquiry::{Finding, Inquiry};
pub use live::{
    InputChange, Picture, RunState, Turn, Watch, WatchOptions, read_changes, write_changes,
};
pub use mixed::{
    Edge, End, Link, MixedModel, MixedOptions, MixedSimulation, MixedSnapshot, Written,
};
pub use model_tests::{
    CheckKind, Deviation, FileReport, LimitAxis, ModelTest, ModelTests, StoredCurve, TestBench,
    TestCase, TestCheck, TestCurve, TestFiles, TestOptions, TestReport, TestRun, TestSettings,
    TestStatus, TestText, find_tests, run_tests,
};
pub use netlist::{Column, Computed, Netlist, Table, dialect};
pub use optimise::{DesignSearch, DesignStudy, RunFunction};
pub use options::{CompileOptions, Options, input_derivative, method};
pub use packages::{find_package, install_packages, installed_packages, is_package, package_pages};
pub use parts::circuits;
pub use picture::{PartsPicture, mesh_picture};
pub use places::{SplitPlace, SplitPlaces};
pub use project::{Model, Project};
pub use quantity::{density, hertz, quantity, seconds};
pub use question::{
    AnswerFormat, DesignQuestion, DesignTexts, FitChecks, FitError, FitInput, FitPoint,
    FitQuestion, FitSeries, FitTexts, FitTrial, FittedSeries, FoundFit, PointUse, TrialChecks,
    TrialTexts,
};
#[cfg(feature = "rf")]
pub use radio::{RadioFile, RadioOptions, RadioResult};
#[cfg(feature = "rf")]
pub use radio_line::{LineLosses, LineWave, RadioLine};
#[cfg(feature = "rf")]
pub use radio_network::{NoiseAt, RadioNetwork, TimeModel, write_options};
pub use reasons::{Explanation, Reason};
pub use results::{Format, Results};
pub use simulation::{Simulation, Snapshot};
#[cfg(feature = "site")]
pub use site::{
    MeanPower, SeaShape, SeaState, SiteBest, SiteForces, SiteSearch, SiteStudy, SiteYield,
    StateYield, YearEnergy,
};
pub use split::{CouplerError, SplitModel, SplitReport, SplitSimulation};
pub use steady::{
    SteadyAccuracy, SteadyDrive, SteadyFollowed, SteadyLine, SteadyPower, SteadyRequest,
    SteadyShare, SteadyState,
};
pub use table::{
    ClockForm, ColumnKind, DateOrder, MeasuredTable, TableColumn, TableQuestion, TableReading,
};
pub use view::{BoundedView, ViewOptions};

pub use crate::analysis::{
    Analysis, Coverage, DesignCase, DesignParameter, DesignProblem, DesignValues, Ending,
    FailedDesign, FoundDesign, FoundGoal, FoundLimit, FoundParameter, Goal, Limit, Measure,
    MeasureKind, Neighbour, NoiseSource, OptimiseOptions, Optimum, Over, Part, RangeEnd, Reading,
    SearchProgress, SearchReport, SearchStep, Way,
};
pub use crate::compiler::Phasor;
pub use crate::diagram::{
    ChangeKind, Comparison, ConnectionDifference, OtherDifference, PartDifference, Position,
    ValueDifference, Written as WrittenText,
};
pub use crate::documentation::{Diagram, Pages};
pub use crate::fmi::import::{
    Imported as Unit, Isolation, Kind as UnitKind, UnitOptions, UnitPort,
};
pub use crate::fmi::{Export, Kinds};
pub use crate::language::model::ChosenFault;
pub use crate::osdi::Library as CompiledModels;
pub use crate::packages::{Change, Install, Package, Report as InstallReport, Update};
pub use crate::solver::{
    ActiveCondition, Activity, AskedVariable, Assignment, CauseKind, ChangeCause, Determination,
    ExplainedChange, ExplainedValue, FailedIteration, LinkedGroup, ModelMessage, RunProfile,
    RunTimes, SlowStretch, StartCause, StartProblem, StepLimit, ValueEquation, ValueTerm,
    interruptible,
};
pub use crate::spice::{Analysis as NetlistAnalysis, Dialect, Options as NetlistOptions};
