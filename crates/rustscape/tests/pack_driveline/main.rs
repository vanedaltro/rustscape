//! The package `packs/driveline` against closed forms and separate
//! calculations, each with an energy audit.
#![allow(clippy::unwrap_used, clippy::many_single_char_names)]

#[path = "../pack_bench/mod.rs"]
mod bench;

mod car;
mod friction;
mod gears;
mod limits;
mod roads;
mod shafts;
