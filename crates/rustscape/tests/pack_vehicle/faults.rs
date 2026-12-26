//! The fault of the machine in the frame of its rotor against its closed form.

use crate::faulty::{case, check_package};

/// A fixed voltage of the controlled inverter at a machine with 200 rad/s, in the end.
/// Half of 360 V times the shares drives the currents through 10 mOhm and the fields.
#[test]
fn a_machine_with_weak_magnets_takes_the_current_of_its_equations() {
    let (r, x_d, x_q) = (0.01, 800.0 * 0.15e-3, 800.0 * 0.35e-3);
    let (v_d, v_q) = (-36.0, 90.0 - 800.0 * 1.5_f64.sqrt() * 0.075 * 0.8);
    // v_d = r i_d - x_q i_q and v_q = r i_q + x_d i_d.
    let whole = r * r + x_d * x_q;
    let (i_d, i_q) = ((r * v_d + x_q * v_q) / whole, (r * v_q - x_d * v_d) / whole);
    let cases = [case(
        "vehicle.drives.magnet_machine.weakened",
        "s = foundation.electrical.sources.dc_voltage(v0 = {360, 'V'}); g = foundation.electrical.elements.reference;
         share = foundation.signal.sources.constant(c = [-0.2, 0.5]);
         inverter = vehicle.drives.averaged_inverter(V_switch = {zeros(6, 2), 'V'}, V_diode = {zeros(6, 2), 'V'});
         x = vehicle.drives.magnet_machine(w_rotor.value = {200, 'rad/s'});
         a = foundation.mechanical.sources.constant_angular_velocity(w0 = {200, 'rad/s'});
         still = foundation.mechanical.rotational.reference; zero = foundation.thermal.elements.reference;
         sink = foundation.thermal.sources.constant_temperature(T0 = {298.15, 'K'});",
        "share.y inverter.u; s.p inverter.p; s.n inverter.n g.V; inverter.s x.s; a.R x.R; a.C x.C still.W;
         sink.B inverter.H; sink.A zero.H",
        "x.weakened(from = 0.1 s)",
        2.0,
    )
    .is("x.i(1)", i_d, 1e-3)
    .is("x.i(2)", i_q, 1e-3)];
    check_package("vehicle", "electrical driveline battery", "", &cases);
}
