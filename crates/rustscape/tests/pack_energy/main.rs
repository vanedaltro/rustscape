//! The package `packs/energy` against closed forms and separate calculations:
//! sun and light, solar modules, converters, cells with hydrogen, storage, wind,
//! a generator set, functions for data sheets, and a house over a day.
#![allow(clippy::unwrap_used, clippy::many_single_char_names)]

#[path = "../pack_bench/mod.rs"]
mod bench;
mod faults;
#[path = "../pack_bench/faults.rs"]
mod faulty;

mod audits;
mod converters;
mod data_sheets;
mod generators;
mod house;
mod hydrogen;
mod limits;
mod solar;
mod storage;
mod sun;
mod wind;

use std::path::Path;
use std::sync::Arc;

use rustscape::compiler::{Options, Phasor, compile};
use rustscape::language::model::Project;
use rustscape::solver::{Settings, Simulator};

use bench::{Bench, text};

/// The package and those that it needs.
const PACKS: &str = "energy electrical battery driveline";

/// Boltzmann's constant over the charge of an electron, in volts for each kelvin.
const K_Q: f64 = 1.380_649e-23 / 1.602_176_634e-19;

/// Tolerances for runs with waves or many events.
fn usual() -> Settings {
    Settings { relative_tolerance: 1e-7, absolute_tolerance: 1e-9, ..Settings::default() }
}

/// Writes the short names of namespaces out.
fn full(sections: &str) -> String {
    sections
        .replace("EE.", "foundation.electrical.elements.")
        .replace("ES.", "foundation.electrical.sources.")
        .replace("SS.", "foundation.signal.sources.")
        .replace("GE.", "foundation.gas.elements.")
        .replace("TS.", "foundation.thermal.sources.")
        .replace("TE.", "foundation.thermal.elements.")
        .replace("MS.", "foundation.mechanical.sources.")
}

/// Starts a bench with narrow tolerances.
#[track_caller]
fn bench(sections: &str) -> Bench {
    Bench::new(PACKS, &full(sections))
}

/// Starts a bench with the usual tolerances.
#[track_caller]
fn quick(sections: &str) -> Bench {
    Bench::with(PACKS, &full(sections), usual(), &[])
}

/// A circuit whose alternating quantities are amplitudes at 50 Hz. `rotating` names angles that
/// turn with the network.
#[track_caller]
fn amplitudes(sections: &str, rotating: &[&str], share: f64) -> Simulator {
    let packs = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../packs");
    let project = PACKS
        .split_whitespace()
        .fold(Project::new(), |project, name| project.root(packs.join(name).join("models")))
        .source("bench.scape", format!("component bench\n{}\nend\n", full(sections)));
    let model = project.model("bench", &[]).unwrap_or_else(|errors| panic!("{}", text(&errors)));
    let rotating = rotating.iter().map(ToString::to_string).collect();
    let options =
        Options { phasor: Some(Phasor { frequency: 50.0, rotating }), ..Options::default() };
    let model = compile(&model, &options).unwrap_or_else(|errors| panic!("{}", text(&errors)));
    let settings = Settings {
        relative_tolerance: share,
        absolute_tolerance: share / 100.0,
        ..Settings::default()
    };
    Simulator::new(Arc::new(model), settings).unwrap_or_else(|errors| panic!("{}", text(&errors)))
}

/// Compares with a tolerance relative to what is expected.
#[track_caller]
fn near(actual: f64, expected: f64, share: f64) {
    let error = (actual - expected).abs();
    assert!(error <= share * expected.abs(), "{actual} instead of {expected}");
}

/// The place at which a function that changes its sign once is zero.
#[track_caller]
fn root(mut low: f64, mut high: f64, f: impl Fn(f64) -> f64) -> f64 {
    let sign = f(low).signum();
    assert!(sign * f(high) <= 0.0, "no root between {low} and {high}");
    for _ in 0..200 {
        let middle = f64::midpoint(low, high);
        if sign * f(middle) > 0.0 { low = middle } else { high = middle }
    }
    f64::midpoint(low, high)
}
