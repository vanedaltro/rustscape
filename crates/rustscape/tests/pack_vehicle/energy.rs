//! Every part of the car keeps its energy.

use std::sync::Arc;

use crate::bench::{Bench, Energy, Store};
use crate::{PACKS, car};

fn store(part: &str, variables: &[&str], energy: Arc<Energy>) -> Store {
    let variables = variables.iter().map(|name| format!("car.{part}.{name}")).collect();
    Store { part: format!("car.{part}"), variables, energy }
}

/// Speeds up to 8 m/s and stops, with machine and brakes.
#[test]
fn no_part_makes_or_loses_energy() {
    let plan = "foundation.signal.sources.time_table(t_table = {[0, 1, 5, 6, 10, 12], 's'}, \
                y_table = {[0, 0, 8, 8, 0, 0], 'm/s'})";
    let cells = 96.0 * 36.0;
    let pair =
        |farad: f64| -> Arc<Energy> { Arc::new(move |v| 36.0 / 96.0 * farad * v[0] * v[0] / 2.0) };
    let stores = [
        store("body", &["v"], Arc::new(|v| 800.0 * v[0] * v[0])),
        store(
            "drive.machine",
            &["i(1)", "i(2)", "w"],
            Arc::new(|x| {
                (0.15e-3 * x[0] * x[0] + 0.35e-3 * x[1] * x[1] + 0.03 * x[2] * x[2]) / 2.0
            }),
        ),
        store("pack.cells.fast", &["v"], pair(1000.0)),
        store("pack.cells.slow", &["v"], pair(50_000.0)),
        // Near 0.9 the voltage is 4.09 V plus 1 V for each unit above, or 0.6 V below.
        store(
            "pack.cells.store",
            &["soc"],
            Arc::new(move |soc| {
                let more = soc[0] - 0.9;
                let slope = if more > 0.0 { 1.0 } else { 0.6 };
                cells * 18_000.0 * (4.09 + slope * more / 2.0) * more
            }),
        ),
    ];
    let settings = rustscape::solver::Settings {
        relative_tolerance: 1e-7,
        absolute_tolerance: 1e-10,
        ..Default::default()
    };
    let mut bench = Bench::with(PACKS, &car(plan, ""), settings, &stores);
    let report = bench.to(12.0).audit(&[]);
    let used = report.account("car.brake_left").unwrap().dissipated;
    assert!(used > 1.0, "the brakes did nothing:\n{report}");
}
