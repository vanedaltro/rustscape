//! The package `packs/mechanics` against geometry, closed forms and separate
//! calculations, each with an energy audit.
#![allow(clippy::unwrap_used, clippy::many_single_char_names)]

#[path = "../pack_bench/mod.rs"]
mod bench;
mod faults;
#[path = "../pack_bench/faults.rs"]
mod faulty;

mod data_sheets;
mod guides;
mod limits;
mod linkages;
mod mounts;
mod press;
mod ropes;
mod springs;
mod steps;

use std::f64::consts::PI;

use bench::{Bench, tight};
use rustscape::solver::Settings;

/// The package, and the one that it needs.
const PACKS: &str = "mechanics driveline";

/// Compares with a tolerance relative to what is expected.
#[track_caller]
fn near(actual: f64, expected: f64, share: f64) {
    let error = (actual - expected).abs();
    assert!(error <= share * expected.abs(), "{actual} instead of {expected}");
}

/// Members of a component and its nets, which semicolons separate. `T.` stands for the
/// translational parts of the library, and `M.` for this package.
fn sections(parts: &str, nets: &str) -> String {
    let parts =
        parts.replace(" T.", " foundation.mechanical.translational.").replace(" M.", " mechanics.");
    let nets: Vec<String> = nets
        .split(';')
        .map(|net| net.split_whitespace().collect::<Vec<_>>().join(", "))
        .filter(|net| !net.is_empty())
        .map(|net| format!("connect({net});\n"))
        .collect();
    format!("components\n{parts}\nend\nconnections\n{}end", nets.concat())
}

#[track_caller]
fn circuit(parts: &str, nets: &str) -> Bench {
    Bench::new(PACKS, &sections(parts, nets))
}

/// With momentum that is kept when something stops at once.
#[track_caller]
fn with_impacts(parts: &str, nets: &str) -> Bench {
    let settings = Settings { conserve_impulses: true, ..tight() };
    Bench::with(PACKS, &sections(parts, nets), settings, &[])
}

/// Amplitude of the first harmonic of a variable, and its angle ahead of a sine that is zero
/// at the start, from one period after `from`.
fn harmonic(bench: &mut Bench, name: &str, frequency: f64, from: f64) -> (f64, f64) {
    const POINTS: u32 = 64;
    let first = (from * frequency).ceil() / frequency;
    let (mut sine, mut cosine) = (0.0, 0.0);
    for k in 0..POINTS {
        let phase = 2.0 * PI * f64::from(k) / f64::from(POINTS);
        bench.to(first + phase / (2.0 * PI * frequency));
        let value = bench.value(name);
        sine += value * phase.sin() * 2.0 / f64::from(POINTS);
        cosine += value * phase.cos() * 2.0 / f64::from(POINTS);
    }
    (sine.hypot(cosine), cosine.atan2(sine))
}

/// Integral by the rule of Simpson.
fn integral(from: f64, to: f64, f: impl Fn(f64) -> f64) -> f64 {
    const STEPS: u32 = 2000;
    let h = (to - from) / f64::from(STEPS);
    let inner = |k: u32| f(from + h * f64::from(k)) * if k % 2 == 1 { 4.0 } else { 2.0 };
    (f(from) + (1..STEPS).map(inner).sum::<f64>() + f(to)) * h / 3.0
}
