//! The package `packs/propulsion`: electric drives for aircraft against closed forms,
//! published tables and accounts of their energy.
#![allow(clippy::unwrap_used, clippy::many_single_char_names)]

#[path = "../pack_bench/mod.rs"]
mod bench;

mod air;
mod batteries;
mod broken;
mod controllers;
mod drives;
mod faults;
#[path = "../pack_bench/faults.rs"]
mod faulty;
mod flights;
mod measured;
mod motors;
mod reference;
mod steps;

/// The package and those that it needs.
const PACKS: &str = "propulsion electronics electrical driveline battery vehicle";
