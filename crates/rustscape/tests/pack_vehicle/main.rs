//! The package `packs/vehicle`: a car on the whole urban cycle against the
//! permitted deviation, a balance of all energies and a separate calculation,
//! and its parts against closed forms.
#![allow(clippy::unwrap_used, clippy::many_single_char_names)]

#[path = "../pack_bench/mod.rs"]
mod bench;

mod by_hand;
mod control;
mod cycle;
mod drives;
mod energy;
mod faults;
#[path = "../pack_bench/faults.rs"]
mod faulty;
mod limits;
mod trace;

use std::sync::Arc;

use rustscape::solver::{Settings, Simulator};

/// The package and those that it needs.
const PACKS: &str = "vehicle electrical driveline battery";

/// A car with a coolant of 25 degC that follows the output `y` of `plan`.
fn car(plan: &str, parameters: &str) -> String {
    format!(
        "components
            plan = {plan};
            car = vehicle.cars.electric_car({parameters});
            coolant = foundation.thermal.sources.constant_temperature(T0 = {{298.15, 'K'}});
            zero = foundation.thermal.elements.reference;
          end
          connections
            connect(plan.{}, car.wanted);
            connect(car.H, coolant.B);
            connect(coolant.A, zero.H);
          end",
        if plan.starts_with("vehicle.cycles") { "v" } else { "y" }
    )
}

/// Starts a model without a meter for the energy of each part, which takes most
/// of the time of a long run.
#[track_caller]
fn simulator(sections: &str) -> Simulator {
    let model = bench::try_compile(PACKS, sections).unwrap_or_else(|errors| panic!("{errors}"));
    let settings =
        Settings { relative_tolerance: 1e-4, absolute_tolerance: 1e-7, ..Settings::default() };
    Simulator::new(Arc::new(model), settings).unwrap_or_else(|e| panic!("{}", bench::text(&e)))
}
