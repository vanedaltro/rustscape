//! Faults of solar cells, stores, stacks and rotors against closed forms and healthy parts.

use std::f64::consts::PI;

use crate::faulty::{Case, case, check_package};

const IMPORTS: &str = "import foundation.electrical.elements.*;
import foundation.electrical.sources.*;
import foundation.mechanical.rotational.inertia;
import foundation.mechanical.sources.constant_angular_velocity;
import foundation.signal.sources.*;";

fn cases() -> Vec<Case> {
    let sun = "light = constant(c = {1000, 'W/m^2'}); less = constant(c = {600, 'W/m^2'}); air = constant(c = {298.15, 'K'});
        x = energy.solar.cell; twin = energy.solar.cell; r1 = resistor(R = {0.05, 'Ohm'}); r2 = resistor(R = {0.05, 'Ohm'}); g = reference;";
    let nets = "light.y x.E; less.y twin.E; air.y x.T twin.T; x.p r1.p; twin.p r2.p; x.n r1.n twin.n r2.n g.V";
    // Rated point of the blades: 0.42 of the power of the wind through their circle.
    let swept = 0.5 * 1.225 * PI * 2.7 * 2.7 * 1000.0;
    vec![
        case("energy.solar.cell.soiled", sun, nets, "x.soiled(from = 1 s, share = 0.6)", 2.0)
            .same("x.i", "twin.i", 1e-8),
        case("energy.solar.cell.open", sun, nets, "x.open(from = 1 s)", 2.0).is("x.i", 0.0, 1e-6),
        // 10 A into 300 F, then into 0.8 of these.
        case(
            "energy.storage.supercapacitor.aged",
            "s = dc_current(i0 = {10, 'A'}); g = reference;
             x = energy.storage.supercapacitor(C_0 = {300, 'F'}, C_v = {0, 'F/V'}, R_2 = {1e9, 'Ohm'}, R_leak = {1e9, 'Ohm'}, v_1.value = {1, 'V'});",
            "s.n x.p; x.n s.p g.V",
            "x.aged(from = 12 s)",
            24.0,
        )
        .is("x.v", 1.0 + 0.4 + 0.5 + 10.0 * 6.4e-3, 1e-6),
        case(
            "energy.wind.turbine.iced",
            "a = constant_angular_velocity(w0 = {70/2.7, 'rad/s'}); still = foundation.mechanical.rotational.reference;
             wind = constant(c = {10, 'm/s'}); flat = constant(c = {0, 'deg'}); x = energy.wind.turbine;",
            "a.R x.R; a.C x.C still.W; wind.y x.wind; flat.y x.pitch",
            "x.iced(from = 1 s)",
            2.0,
        )
        .is("x.power", 0.7 * 0.42 * swept, 1e-6 * swept),
        // 50 cells of 100 cm^2 at 50 A lose 0.3 Ohm*cm^2 * 0.5 A/cm^2 = 0.15 V more each.
        case(
            "energy.hydrogen.stack.dried",
            "s = dc_current(i0 = {50, 'A'}); g = reference; x = energy.hydrogen.fuel_cell; twin = energy.hydrogen.fuel_cell;
             s2 = dc_current(i0 = {50, 'A'}); loss = dc_voltage(v0 = {7.5, 'V'});",
            "x.p s.p; s.n x.n g.V twin.n s2.n loss.n; twin.p s2.p",
            "x.dried(from = 1 s)",
            2.0,
        )
        .healthy("x.v", [2.0, 1.0, -7.5], 1e-8),
    ]
}

#[test]
fn faults_of_energy_parts_do_what_they_say() {
    check_package("energy", "battery driveline electrical", IMPORTS, &cases());
}
