//! Models from texts, and runs over time to compare with.
#![allow(dead_code, clippy::missing_panics_doc, reason = "not every test needs all")]

use std::f64::consts::TAU;

use rustscape_analysis::{Complex, Experiment, Outcome};
use rustscape_compile::{Options, compile};
use rustscape_ir::{Diagnostic, Library, Model};
use rustscape_periodic::{PeriodicState, Request, periodic_state};
use rustscape_solve::{Settings, Simulator, Start};
use rustscape_spice::{Analysis, Netlist, electrical};

pub fn show(list: &[Diagnostic]) -> String {
    list.iter().map(ToString::to_string).collect::<Vec<_>>().join("\n")
}

#[track_caller]
pub fn good<T>(result: Result<T, Vec<Diagnostic>>) -> T {
    result.unwrap_or_else(|list| panic!("{}", show(&list)))
}

/// The message and code of a refusal.
#[track_caller]
pub fn refusal<T>(result: Result<T, Vec<Diagnostic>>) -> (String, String) {
    let Err(list) = result else { panic!("this must be refused") };
    (list[0].code.as_deref().unwrap_or_default().to_owned(), show(&list))
}

#[track_caller]
pub fn close(actual: f64, expected: f64, tolerance: f64) {
    let error = (actual - expected).abs();
    assert!(error <= tolerance, "{actual} instead of {expected}, off by {error:e}");
}

#[track_caller]
pub fn near(actual: f64, expected: f64, relative: f64) {
    close(actual, expected, relative * expected.abs());
}

/// Settings for runs that others are compared with.
pub fn precise() -> Settings {
    Settings { relative_tolerance: 1e-9, absolute_tolerance: 1e-12, ..Settings::default() }
}

pub fn experiment(model: &Model) -> Experiment {
    let compiled = good(compile(model, &Options::default()));
    Experiment::new(compiled.into()).with_settings(precise())
}

/// The names of the voltages of nodes in the model, and the model of a netlist.
pub struct Circuit {
    pub experiment: Experiment,
    nodes: Vec<(String, String)>,
}

impl Circuit {
    /// The name of the voltage of a node.
    #[track_caller]
    pub fn node(&self, name: &str) -> &str {
        let found = self.nodes.iter().find(|(own, _)| own == name);
        &found.unwrap_or_else(|| panic!("no node `{name}`")).1
    }
}

/// A netlist as a run over time sees it.
#[track_caller]
pub fn netlist(text: &str) -> Circuit {
    let netlist = good(Netlist::parse("t.cir", text, &rustscape_spice::Options::default()));
    let mut library = Library::new();
    let domain = electrical(&mut library);
    let given = netlist.analyses().iter().find(|own| matches!(own, Analysis::Transient { .. }));
    let circuit = good(netlist.circuit(&mut library, domain, given.expect("a `.tran`")));
    let model = good(library.flatten(circuit.component));
    Circuit { experiment: experiment(&model), nodes: circuit.nodes.into_iter().collect() }
}

/// The model of components in the language of the project, of which the last is used.
#[track_caller]
pub fn scape(texts: &[&str]) -> Experiment {
    let mut project = rustscape_lang::model::Project::new();
    let mut last = String::new();
    for text in texts {
        let text = text.trim_start();
        let word = text.split_whitespace().nth(1).expect("a name");
        word.clone_into(&mut last);
        project = project.source(format!("{word}.scape"), text);
    }
    experiment(&good(project.model(&last, &[])))
}

#[track_caller]
pub fn found(experiment: &Experiment, request: &Request) -> PeriodicState {
    good(periodic_state(experiment, request))
}

/// Runs a model over time from its own start, and returns the amplitudes of some
/// harmonics of variables, taken from one period after `settle` periods.
#[track_caller]
pub fn settled(
    experiment: &Experiment,
    names: &[&str],
    frequency: f64,
    settle: f64,
    harmonics: &[i32],
) -> Vec<Vec<Complex>> {
    good(over_time(experiment, names, frequency, settle, harmonics))
}

/// The same for a model that may have no run.
pub fn over_time(
    experiment: &Experiment,
    names: &[&str],
    frequency: f64,
    settle: f64,
    harmonics: &[i32],
) -> Outcome<Vec<Vec<Complex>>> {
    const POINTS: u32 = 1024;
    let mut run = experiment.simulator()?;
    run.start(&Start::Steady)?;
    let mut samples = vec![Vec::new(); names.len()];
    for k in 0..POINTS {
        run.advance((settle + f64::from(k) / f64::from(POINTS)) / frequency)?;
        for (list, name) in samples.iter_mut().zip(names) {
            list.push(value(&run, name));
        }
    }
    let of = |list: &Vec<f64>| harmonics.iter().map(|k| harmonic(list, *k)).collect();
    Ok(samples.iter().map(of).collect())
}

/// The amplitude of a harmonic in evenly spaced samples of one period.
pub fn harmonic(samples: &[f64], harmonic: i32) -> Complex {
    let count = f64::from(u32::try_from(samples.len()).expect("few samples"));
    let mut sum = Complex::new(0.0, 0.0);
    for (at, value) in (0_u32..).zip(samples) {
        let angle = TAU * f64::from(harmonic) * f64::from(at) / count;
        sum += Complex::new(value * angle.cos(), -value * angle.sin());
    }
    let sides = if harmonic == 0 { 1.0 } else { 2.0 };
    Complex::new(sum.re * sides / count, sum.im * sides / count)
}

pub fn value(run: &Simulator, name: &str) -> f64 {
    run.value(name).unwrap_or_else(|| panic!("no `{name}`"))
}

/// The model of the module `top` in Verilog-A.
#[track_caller]
pub fn verilog(text: &str) -> Experiment {
    let project = rustscape_vams::Project::new().source("t.va", text);
    let conditions = rustscape_vams::Conditions::default();
    experiment(&good(project.model_at("top", &[], &conditions)))
}
