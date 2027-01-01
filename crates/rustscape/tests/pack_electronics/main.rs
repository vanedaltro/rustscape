//! The package `packs/electronics` against closed forms: small motors with
//! their drivers, protection, supplies, sensors, functions for data sheets, and
//! a robot that uses most of them.
#![allow(clippy::unwrap_used, clippy::many_single_char_names)]

#[path = "../pack_bench/mod.rs"]
mod bench;
mod faults;
#[path = "../pack_bench/faults.rs"]
mod faulty;

mod board;
mod board_limits;
mod brushless;
mod circuits;
mod converters;
mod data_sheets;
mod devices;
mod drivers;
mod gears;
mod limits;
mod passive;
mod protection;
mod published;
mod published_sensors;
mod robot;
mod semiconductors;
mod sensors;
mod stepper;
mod supplies;
mod transducers;

use rustscape::solver::Settings;

use bench::Bench;

/// The package and those that it needs.
const PACKS: &str = "electronics electrical driveline battery";

/// Tolerances for runs with many events.
fn usual() -> Settings {
    Settings { relative_tolerance: 1e-7, absolute_tolerance: 1e-9, ..Settings::default() }
}

/// Starts a bench with narrow tolerances.
#[track_caller]
fn bench(sections: &str) -> Bench {
    Bench::new(PACKS, sections)
}

/// Starts a bench with the usual tolerances.
#[track_caller]
fn quick(sections: &str) -> Bench {
    Bench::with(PACKS, sections, usual(), &[])
}

/// A source for direct voltage with the name `s`, whose lower end is the
/// reference.
fn supply(volts: f64) -> String {
    format!("s = foundation.electrical.sources.dc_voltage(v0 = {{{volts}, 'V'}});")
}

/// Compares with a tolerance relative to what is expected.
#[track_caller]
fn near(actual: f64, expected: f64, share: f64) {
    let error = (actual - expected).abs();
    assert!(error <= share * expected.abs(), "{actual} instead of {expected}");
}
