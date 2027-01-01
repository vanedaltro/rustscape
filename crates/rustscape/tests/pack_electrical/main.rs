//! The package `packs/electrical`: every part against a closed form, a
//! published value or an independent calculation, and an audit of its energy.

mod bench;
mod converters;
mod faults;
#[path = "../pack_bench/faults.rs"]
mod faulty;
mod harmonics;
mod isolated;
mod load_flow;
mod machines;
mod multilevel;
mod networks;
mod phasor;
mod resonant;
mod semiconductors;
mod thyristor_bridges;
