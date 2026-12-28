//! Faults of the parts against closed forms and healthy parts.

use crate::disc;
use crate::faulty::{Case, case, check_package};

const IMPORTS: &str = "import foundation.thermal_liquid.elements.*;
import foundation.thermal_liquid.sources.constant_mass_flow;
import foundation.signal.sources.*;
import foundation.thermal.sources.constant_temperature;
import foundation.mechanical.sources.constant_angular_velocity;";

/// Water whose density does not change.
const FIXED: &str = "w = foundation.thermal_liquid.utilities.constant_properties(rho_ref = {1000, 'kg/m^3'}, beta_ref = {1e15, 'Pa'},
    alpha_ref = {1e-12, '1/K'}, nu_ref = {1e-6, 'm^2/s'}, cp_ref = {4200, 'J/(kg*K)'}, k_ref = {0.6, 'W/(m*K)'});
    r1 = reservoir(p0 = {2e5, 'Pa'}); r2 = reservoir(p0 = {1e5, 'Pa'});";

/// The same for parts that hold water, which can be compressed.
fn held() -> String {
    FIXED.replace("1e15", "2.2e9")
}

/// Two streams of 0.05 kg/s at 75 degC through a part and through its twin.
fn twins(part: &str, twin: &str, more: &str) -> String {
    let water = held();
    format!(
        "{water} hot = reservoir(T0 = {{348.15, 'K'}}, p0 = {{2e5, 'Pa'}}); q = constant_mass_flow(mdot0 = {{0.05, 'kg/s'}}); q2 = constant_mass_flow(mdot0 = {{0.05, 'kg/s'}});
         x = {part}; twin = {twin}; {more}"
    )
}

fn valves() -> Vec<Case> {
    let nets = "w.A r1.A x.A; x.B r2.A; u.y x.s";
    let falls = "u = ramp(slope = {-0.5, '1/s'}, start = 1, t_stop = {2, 's'});";
    let control = format!("{FIXED} {falls} x = piping.valves.control_valve(leak = 1e-9);");
    let shut = format!(
        "{FIXED} {falls} x = piping.valves.shut_off_valve(leak = 1e-9, F_L = 1, kind = piping.valves.shut_off_kind.gate);"
    );
    let kvs = 2500.0 / 3600.0;
    // Half open, Weisbach's gate adds 2.06.
    let gate = 1000.0 * disc(0.025) * (200.0 / 2.16_f64).sqrt();
    let air = "u = ramp(slope = {-0.5, '1/s'}, start = 1, t_stop = {2, 's'}); x = piping.air.damper; twin = piping.air.damper; half = constant(c = 0.5);
        r1 = foundation.gas.elements.reservoir(p0 = {101345, 'Pa'}); r2 = foundation.gas.elements.reservoir;";
    let warm = format!("{FIXED} x = piping.valves.thermostatic_valve(leak = 1e-9, t_sensor = {{1, 's'}}, T_start = {{20, 'degC'}});
        cools = foundation.thermal.sources.temperature; t = ramp(slope = {{1, 'K/s'}}, start = {{293.15, 'K'}}); z = foundation.thermal.elements.reference;");
    vec![
        case("piping.valves.control_valve.stuck", &control, nets, "x.stuck(from = 1 s)", 3.0).is(
            "x.mdot",
            kvs * 0.51,
            1e-4,
        ),
        case("piping.valves.control_valve.leaking", &control, nets, "x.leaking(from = 1 s)", 3.0)
            .is("x.mdot", kvs * 0.02, 1e-5),
        case("piping.valves.shut_off_valve.stuck", &shut, nets, "x.stuck(from = 1 s)", 3.0)
            .is("x.mdot", gate, 1e-3),
        case(
            "piping.valves.thermostatic_valve.stuck",
            &warm,
            "w.A r1.A x.A; x.B r2.A; t.y cools.S; cools.B x.S; cools.A z.H",
            "x.stuck(from = 1 ms)",
            20.0,
        )
        .is("x.mdot", 500.0 / 3600.0, 1e-3),
        case(
            "piping.air.damper.stuck",
            air,
            "r1.A x.A twin.A; x.B twin.B r2.A; u.y x.s; half.y twin.s",
            "x.stuck(from = 1 s)",
            3.0,
        )
        .same("x.mdot", "twin.mdot", 1e-5),
    ]
}

fn machines() -> Vec<Case> {
    let shaft = "s = constant_angular_velocity(w0 = {2900, 'rpm'}); still = foundation.mechanical.rotational.reference;";
    let pump = format!(
        "{FIXED} {shaft} q = constant_mass_flow(mdot0 = {{{}, 'kg/s'}}); x = piping.pumps.centrifugal_pump;",
        2.0 / 3.6
    );
    let fan = "u = constant(c = 1); q = foundation.gas.sources.constant_mass_flow(mdot0 = {0.05, 'kg/s'}); x = piping.air.fan(speed_start = 1);
        r1 = foundation.gas.elements.reservoir; r2 = foundation.gas.elements.reservoir;";
    vec![
        // The rest of the head is 0.85 of 5 m.
        case(
            "piping.pumps.centrifugal_pump.worn",
            &pump,
            "w.A r1.A x.A; x.B q.A; q.B r2.A; s.R x.R; s.C x.C still.W",
            "x.worn(from = 1 s)",
            2.0,
        )
        .is("x.H", 4.25, 1e-5),
        case(
            "piping.air.fan.dusty",
            fan,
            "r1.A x.A; x.B q.A; q.B r2.A; u.y x.u",
            "x.dusty(from = 1 s)",
            2.0,
        )
        .healthy("x.dp", [2.0, 0.7, 0.0], 1e-3),
    ]
}

fn heat() -> Vec<Case> {
    let water = held();
    let air = "air = constant_temperature(T0 = {293.15, 'K'}); z = foundation.thermal.elements.reference;";
    let both = "w.A hot.A q.A q2.A; q.B x.A; x.B r2.A; q2.B twin.A; twin.B r1.A; air.B x.H twin.H; air.A z.H";
    let pipe = |k: f64| {
        format!(
            "piping.pipes.insulated_pipe(k_insulation = {{{k}, 'W/(m*K)'}}, length = {{50, 'm'}})"
        )
    };
    let radiator = |q: f64| format!("piping.heating.radiator(Q_n = {{{q}, 'W'}})");
    let boiler = format!(
        "{water} u = constant(c = 1); q = constant_mass_flow(mdot0 = {{0.3, 'kg/s'}}); x = piping.heating.boiler;"
    );
    let vessel = format!(
        "{water} x = piping.storage.expansion_vessel(p_start = {{2.5e5, 'Pa'}}, diameter = {{50, 'mm'}}); f = piping.fittings.fitting; r3 = reservoir(p0 = {{2.5e5, 'Pa'}});"
    );
    let tank = format!(
        "{FIXED} x = piping.storage.open_tank(level_start = {{0.6, 'm'}}, area = {{50, 'm^2'}}); r3 = reservoir; r4 = reservoir;"
    );
    vec![
        case(
            "piping.pipes.insulated_pipe.wet",
            &twins(&pipe(0.035), &pipe(0.14), air),
            both,
            "x.wet(from = 1 s)",
            2e4,
        )
        .same("x.core.cell(5).T", "twin.core.cell(5).T", 1e-4),
        case(
            "piping.heating.radiator.sludge",
            &twins(&radiator(1500.0), &radiator(900.0), air),
            both,
            "x.sludge(from = 1 s)",
            2e4,
        )
        .same("x.P", "twin.P", 1e-2),
        case(
            "piping.heating.boiler.locked",
            &boiler,
            "w.A r1.A q.A; q.B x.A; x.B r2.A; u.y x.u",
            "x.locked(from = 1 s, left = 0.4)",
            5e3,
        )
        .is("x.T", 293.15 + 8e3 / (0.3 * 4200.0), 1e-3),
        // Gas at 0.3 bar above the air takes less of the volume at the same pressure.
        case(
            "piping.storage.expansion_vessel.lost_gas",
            &vessel,
            "w.A r3.A f.A; f.B x.A",
            "x.lost_gas(from = 1 s)",
            1e3,
        )
        .is("x.fill", 1.01 - (101_325.0 + 3e4) / 2.5e5, 1e-4),
        // A large tank, whose level stays nearly the same: a fifth of the area gives a fifth of the flow.
        case(
            "piping.storage.open_tank.clogged",
            &tank,
            "w.A r3.A x.A; r4.A x.T",
            "x.clogged(from = 1 s)",
            2.0,
        )
        .healthy("x.bottom.mdot", [2.0, 0.2, 0.0], 1e-3),
    ]
}

#[test]
fn faults_of_piping_do_what_they_say() {
    let cases: Vec<Case> = [valves(), machines(), heat()].into_iter().flatten().collect();
    check_package("piping", "", IMPORTS, &cases);
}
