//! The package `packs/piping` against closed forms, published values and separate calculations:
//! pumps, valves, fittings, pipes, waves, tanks, heating, ducts, functions for data sheets, and
//! the heating of a flat over a day.
#![allow(clippy::unwrap_used, clippy::many_single_char_names)]

#[path = "../pack_bench/mod.rs"]
mod bench;
mod faults;
#[path = "../pack_bench/faults.rs"]
mod faulty;

mod air;
mod circuits;
mod data_sheets;
mod fittings;
mod heating;
mod limits;
mod pipes;
mod pumps;
mod storage;
mod tees;
mod valves;

use rustscape::results::EnergyReport;
use rustscape::solver::Settings;

use bench::{Bench, text};

const G: f64 = 9.80665;

/// Water whose density does not change, so that closed forms hold to many digits.
const FIXED: &str = "w = foundation.thermal_liquid.utilities.constant_properties(rho_ref = {1000, 'kg/m^3'}, \
    beta_ref = {1e15, 'Pa'}, alpha_ref = {1e-12, '1/K'}, nu_ref = {1e-6, 'm^2/s'}, cp_ref = {4200, 'J/(kg*K)'}, k_ref = {0.6, 'W/(m*K)'});";

/// The same, but it can be compressed like water, for parts that hold some.
const WATER: &str = "w = foundation.thermal_liquid.utilities.constant_properties(rho_ref = {1000, 'kg/m^3'}, \
    beta_ref = {2.2e9, 'Pa'}, alpha_ref = {1e-12, '1/K'}, nu_ref = {1e-6, 'm^2/s'}, cp_ref = {4200, 'J/(kg*K)'}, k_ref = {0.6, 'W/(m*K)'});";

/// Tolerances for runs with many events or a long time.
fn usual() -> Settings {
    Settings { relative_tolerance: 1e-7, absolute_tolerance: 1e-9, ..Settings::default() }
}

/// Sections with these parts and nets. `nets` lists the nodes of each net, separated by
/// semicolons.
fn circuit(parts: &str, nets: &str) -> String {
    let parts = [
        ("TL.", "foundation.thermal_liquid.elements."),
        ("TLS.", "foundation.thermal_liquid.sources."),
        ("GE.", "foundation.gas.elements."),
        ("GS.", "foundation.gas.sources."),
        ("SS.", "foundation.signal.sources."),
        ("TS.", "foundation.thermal.sources."),
        ("TE.", "foundation.thermal.elements."),
        ("MS.", "foundation.mechanical.sources."),
        ("MR.", "foundation.mechanical.rotational."),
    ]
    .iter()
    .fold(parts.to_owned(), |text, (short, long)| {
        text.replace(&format!("={short}"), &format!("={long}"))
            .replace(&format!("= {short}"), &format!("= {long}"))
    });
    let nets: String = nets
        .split(';')
        .map(|net| net.split_whitespace().collect::<Vec<_>>().join(", "))
        .filter(|net| !net.is_empty())
        .flat_map(|net| ["connect(".to_owned(), net, ");\n".to_owned()])
        .collect();
    format!("components\n{parts}\nend\nconnections\n{nets}end")
}

/// A circuit with narrow tolerances.
#[track_caller]
fn bench(parts: &str, nets: &str) -> Bench {
    Bench::new("piping", &circuit(parts, nets))
}

/// A circuit with the usual tolerances.
#[track_caller]
fn quick(parts: &str, nets: &str) -> Bench {
    Bench::with("piping", &circuit(parts, nets), usual(), &[])
}

/// Audits the energy of a run in which reservoirs and `sources` may bring in energy.
#[track_caller]
fn closes(run: &mut Bench, sources: &[&str]) -> EnergyReport {
    let mut all = vec!["r1", "r2", "r3", "r4"];
    all.extend(sources);
    run.audit(&all)
}

/// The warnings of a run up to now.
fn warnings(bench: &Bench) -> String {
    text(bench.run.warnings())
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

/// Area of a circle.
fn disc(diameter: f64) -> f64 {
    std::f64::consts::PI * diameter * diameter / 4.0
}
