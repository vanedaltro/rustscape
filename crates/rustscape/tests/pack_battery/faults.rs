//! Faults of cells against closed forms.

use crate::faulty::{Case, case, check_package};

const IMPORTS: &str = "import foundation.electrical.elements.*;
import foundation.electrical.sources.*;
import foundation.mechanical.rotational.inertia;
import foundation.mechanical.sources.constant_angular_velocity;
import foundation.signal.sources.*;";

fn cases() -> Vec<Case> {
    // Above a level of 0.9 the voltage at rest falls by 1 V for the whole charge of
    // 5 Ah. At its reference temperature the cell with 10 Ohm inside is thus an RC
    // circuit with 18000 F.
    let left = 4.19 * f64::exp(-1800.0 / 180_000.0);
    let heat = left * left / 10.0 + 298.15 * 0.05e-3 * left / 10.0;
    // 22 mOhm at 25 degC, and half of it beside 1000 F for the fast pair.
    let before = 0.055 * (1.0 - f64::exp(-100.0 / 11.0));
    let after = 0.11 + (before - 0.11) * f64::exp(-1.0);
    vec![
        case(
            "battery.cells.charge_store.shorted",
            "x = battery.cells.cell; g = reference;",
            "x.n g.V",
            "x.store.shorted(from = 1 s, resistance = 10 Ohm)",
            1801.0,
        )
        .is("x.v", left, 1e-8)
        .is("x.soc", 1.0 - (4.19 - left), 1e-8)
        .is("x.heat", heat, 1e-7),
        case(
            "battery.cells.cell.aged",
            "x = battery.cells.cell(soc.value = 0.5); g = reference; s = dc_current(i0 = {5, 'A'});",
            "x.n g.V s.p; s.n x.p",
            "x.aged(from = 100 s)",
            122.0,
        )
        .is("x.ohmic.v", 0.22, 1e-9)
        .is("x.fast.v", after, 1e-7),
    ]
}

#[test]
fn faults_of_cells_do_what_they_say() {
    check_package("battery", "", IMPORTS, &cases());
}
