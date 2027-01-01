//! The faults that the package states, against closed forms.

use crate::faulty::{case, check_package};

/// Every fault of the package. A cell ages after 10 s: its resistances become three times as large. With a voltage of 3 V + 1 V soc, 20 A
/// and 5 mOhm, the charge until 3.3 V ends at soc = 0.3 + 0.1, and with 15 mOhm at 0.6.
#[test]
fn each_part_fails_as_its_page_says() {
    let cells = "x = propulsion.batteries.polymer_cell(capacity = {4, 'A*hr'}, soc_points = [0, 1], \
         ocv = {[3, 4], 'V'}, entropy = {[0, 0], 'mV/K'}, resistance_factors = [1, 1], resistance = {5, 'mOhm'}, \
         specific_heat = {1e12, 'J/(kg*K)'});
         load = foundation.electrical.sources.dc_current(i0 = {20, 'A'}); ground = foundation.electrical.elements.reference;
         air = foundation.thermal.sources.constant_temperature(T0 = {298.15, 'K'}); zero = foundation.thermal.elements.reference;";
    let nets = "x.p load.p; x.n load.n ground.V; x.H air.B; air.A zero.H";
    let case = case(
        "propulsion.batteries.polymer_cell.aged",
        cells,
        nets,
        "x.aged(from = 10 s, factor = 3)",
        100.0,
    )
    .is("x.usable", 14_400.0 * (1.0 - 0.6) - 20.0 * 100.0, 1e-2)
    .is("x.soc", 1.0 - 2000.0 / 14_400.0, 1e-7);
    let mut cases = crate::broken::cases();
    cases.push(case);
    check_package("propulsion", "electronics electrical driveline battery vehicle", "", &cases);
}
