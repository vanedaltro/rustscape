//! The package `packs/rf` and the analysis of S-parameters against closed forms.
#![cfg(feature = "rf")]
#![allow(
    clippy::unwrap_used,
    clippy::many_single_char_names,
    clippy::cast_precision_loss,
    clippy::similar_names
)]

mod amplifiers;
mod files;
mod lines;
mod noise;
mod ports;
mod shared;

use std::f64::consts::TAU;
use std::path::PathBuf;

use rustscape::rf::{Complex, Matrix};
use rustscape::session::{CompileOptions, Options, Project, RadioOptions, RadioResult, Simulation};

fn c(re: f64, im: f64) -> Complex {
    Complex::new(re, im)
}

/// A component `trial` with these parts and connections, and short names for the
/// library: `EE.` for electrical elements, `ES.` for sources, `EC.` for couplers.
fn text(components: &str, connections: &str) -> String {
    let sections = format!(
        "component trial\ncomponents\n{components}\nend\nconnections\n{connections}\nend\nend\n"
    );
    sections
        .replace("EE.", "foundation.electrical.elements.")
        .replace("ES.", "foundation.electrical.sources.")
        .replace("EC.", "foundation.electrical.couplers.")
}

fn project(components: &str, connections: &str) -> Project {
    let mut project = Project::from_text("trial.scape", &text(components, connections));
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
    project.add_library(root.join("packs/rf/models")).unwrap();
    project
}

/// A run at rest.
#[track_caller]
fn at_rest(project: &Project) -> Simulation {
    let model = project.model(Some("trial"), &[]).unwrap_or_else(|error| panic!("{error}"));
    let model = model.compile(&CompileOptions::default()).unwrap_or_else(|e| panic!("{e}"));
    let run = model.simulate(&Options::until(1e-6)).unwrap_or_else(|error| panic!("{error}"));
    run.operating_point().unwrap_or_else(|error| panic!("{error}")).simulation
}

#[track_caller]
fn solve(project: &Project, frequencies: &[f64], options: &RadioOptions) -> RadioResult {
    let found = at_rest(project).s_parameters(frequencies, options);
    found.unwrap_or_else(|error| panic!("{error}"))
}

/// The S-parameters of a circuit without noise.
#[track_caller]
fn scatter(components: &str, connections: &str, frequencies: &[f64]) -> RadioResult {
    solve(&project(components, connections), frequencies, &RadioOptions::default())
}

/// With noise, and the usual temperature.
#[track_caller]
fn noisy(components: &str, connections: &str, frequencies: &[f64]) -> RadioResult {
    let options = RadioOptions { noise: true, ..RadioOptions::default() };
    solve(&project(components, connections), frequencies, &options)
}

#[track_caller]
fn close(a: Complex, b: Complex, within: f64) {
    assert!((a - b).abs() <= within, "{a} is not {b}, but {:e} away", (a - b).abs());
}

/// Every S-parameter of a two-port against a matrix.
#[track_caller]
fn same(own: &RadioResult, at: usize, wanted: [[Complex; 2]; 2], within: f64) {
    for (i, row) in wanted.iter().enumerate() {
        for (j, wanted) in row.iter().enumerate() {
            close(own.network.matrices()[at][(i, j)], *wanted, within);
        }
    }
}

/// S-parameters of a two-port from its admittances, for the same real reference.
fn from_admittances(y: [[Complex; 2]; 2], r: f64) -> [[Complex; 2]; 2] {
    let one = c(1.0, 0.0);
    let y = y.map(|row| row.map(|own| own * r));
    let below = (one + y[0][0]) * (one + y[1][1]) - y[0][1] * y[1][0];
    [
        [((one - y[0][0]) * (one + y[1][1]) + y[0][1] * y[1][0]) / below, y[0][1] * -2.0 / below],
        [y[1][0] * -2.0 / below, ((one + y[0][0]) * (one - y[1][1]) + y[0][1] * y[1][0]) / below],
    ]
}

/// The largest difference between `S* S` and the unit matrix.
fn losses(s: &Matrix) -> f64 {
    let one = Matrix::diagonal(&vec![c(1.0, 0.0); s.rows()]);
    s.adjoint().times(s).minus(&one).largest_gain()
}

const PORTS: &str = "a = rf.port(port_number = 1);\nb = rf.port(port_number = 2);\n";
const GROUND: &str = "connect(a.n, b.n, *);\n";

/// Three resistors that lose 10 dB between 50 ohms.
const PAD: &str = "p = EE.resistor(R = {96.24752, 'Ohm'});
    s = EE.resistor(R = {71.15125, 'Ohm'});
    q = EE.resistor(R = {96.24752, 'Ohm'});\n";
const PAD_WIRES: &str = "connect(a.p, p.p, s.p);
    connect(s.n, q.p, b.p);
    connect(p.n, q.n, a.n);\n";
