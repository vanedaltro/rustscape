//! The package `packs/battery` against closed forms and measured discharges,
//! with balances of charge, energy and heat.
#![allow(clippy::unwrap_used, clippy::many_single_char_names)]

#[path = "../pack_bench/mod.rs"]
mod bench;
mod faults;
#[path = "../pack_bench/faults.rs"]
mod faulty;

mod cell;
mod cycles;
mod dataset;
mod limits;
mod module;
