//! The faults that parts of the built-in library state, against closed forms and
//! healthy parts, with an audit of the energy.
#![allow(clippy::unwrap_used)]

#[path = "../pack_bench/faults.rs"]
mod faults;

mod electrical;
mod fluid;
mod mechanical;
mod sensors;

#[test]
fn every_stated_fault_is_tested() {
    let library = faults::root().join("crates/rustscape-lang/library/foundation");
    let cases = [electrical::cases(), mechanical::cases(), fluid::cases(), sensors::cases()];
    faults::complete(&library, cases.iter().flat_map(|cases| faults::names(cases)));
}
