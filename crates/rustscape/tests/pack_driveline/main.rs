//! The package `packs/driveline` against closed forms and separate
//! calculations, each with an energy audit.
#![allow(clippy::unwrap_used, clippy::many_single_char_names)]

#[path = "../pack_bench/mod.rs"]
mod bench;
mod faults;
#[path = "../pack_bench/faults.rs"]
mod faulty;

mod bearings;
mod car;
mod clutches;
mod converter;
mod couplings;
mod data_sheets;
mod friction;
mod gears;
mod limits;
mod loads;
mod propeller;
mod roads;
mod screws;
mod shafts;
mod systems;
mod winch;

/// Compares with a tolerance relative to what is expected.
#[track_caller]
fn near(actual: f64, expected: f64, share: f64) {
    let error = (actual - expected).abs();
    assert!(error <= share * expected.abs(), "{actual} instead of {expected}");
}
