//! Every part of the car keeps its energy.

use crate::bench::Bench;
use crate::{PACKS, car};

/// Speeds up to 8 m/s, and then stops with machine and brakes.
#[test]
fn no_part_makes_or_loses_energy() {
    let plan = "foundation.signal.sources.time_table(t_table = {[0, 1, 5, 6, 10, 12], 's'}, \
                y_table = {[0, 0, 8, 8, 0, 0], 'm/s'})";
    let settings = rustscape::solver::Settings {
        relative_tolerance: 1e-7,
        absolute_tolerance: 1e-10,
        ..Default::default()
    };
    let mut bench = Bench::with(PACKS, &car(plan, ""), settings, &[]);
    // What the parts say about their energy, against formulas with the numbers
    // of this car: while it is fast, and at the end.
    let level = |soc: f64| {
        // The car starts with 0.9. Near that, the voltage is 4.09 V plus 1 V for
        // each unit above, or 0.6 V below.
        let more = soc - 0.9;
        let slope = if more > 0.0 { 1.0 } else { 0.6 };
        96.0 * 36.0 * 18_000.0 * (4.09 + slope * more / 2.0) * more
    };
    for time in [5.5, 12.0] {
        // While the cells are charged, they take up heat from around them.
        let report = bench.to(time).audit(&["car.pack.cells.store"]);
        let value = |name: &str| bench.value(&format!("car.{name}"));
        let body = 800.0 * value("body.v").powi(2);
        let machine = (0.15e-3 * value("drive.machine.i(1)").powi(2)
            + 0.35e-3 * value("drive.machine.i(2)").powi(2)
            + 0.03 * value("drive.machine.w").powi(2))
            / 2.0;
        let pair = |name: &str, farad: f64| {
            36.0 / 96.0 * farad * value(&format!("pack.cells.{name}.v")).powi(2) / 2.0
        };
        let (fast, slow) = (pair("fast", 1000.0), pair("slow", 50_000.0));
        let list = [
            ("body", body),
            ("drive.machine", machine),
            ("pack.cells.fast", fast),
            ("pack.cells.slow", slow),
        ];
        for (name, stored) in list {
            let own = report.account(&format!("car.{name}")).unwrap();
            let error = (own.stored - stored).abs();
            assert!(error <= 1e-5 * own.exchanged, "`{name}` stores {stored} J:\n{report}");
        }
        // The heat of the entropy leaves the cells, so what came in at the terminals is
        // not all stored.
        let passed = level(bench.value("car.pack.cells.store.soc"));
        let own = report.account("car.pack.cells.store").unwrap();
        let error = (own.absorbed + own.heat - passed).abs();
        assert!(error <= 1e-3 * own.exchanged, "{passed} J went into the cells:\n{report}");
        // It is T times -0.05 mV/K times the charge, with cells near 25 degrees.
        let charge = 96.0 * 36.0 * 18_000.0 * (value("pack.cells.store.soc") - 0.9);
        let (heat, given) = (298.15 * -0.05e-3 * charge, own.dissipated + own.heat - own.supplied);
        assert!((given - heat).abs() <= 0.01 * heat.abs(), "{heat} J of heat:\n{report}");
        // Heat only moves on: what leaves one part enters another or the reference.
        let total = report.total();
        assert!(total.heat.abs() <= 1e-9 * total.exchanged && own.heat != 0.0, "{report}");
        if time > 6.0 {
            let used = report.account("car.brake_left").unwrap().dissipated;
            assert!(used > 1.0, "the brakes did nothing:\n{report}");
        }
    }
}
