//! Parts for thermal liquids against closed forms, with accounts of mass and
//! energy.

use std::f64::consts::PI;

use rustscape::results::{FluidMeter, FluidReport};
use rustscape::solver::Simulator;

use crate::bench::{advance, close, closes, run, text, try_run, try_run_within};
use crate::water::water;

const ATM: f64 = 101_325.0;

/// Sections of a bench. `E`, `S`, `T` and `M` stand for elements and sources of
/// the family, and for thermal and mechanical parts.
fn bench(parts: &str, joins: &str) -> String {
    let parts = parts.replace("E.", "foundation.thermal_liquid.elements.");
    let parts = parts.replace("S.", "foundation.thermal_liquid.sources.");
    let parts =
        parts.replace("T.", "foundation.thermal.").replace("foundation.thermal.value", "T.value");
    let parts = parts.replace("M.", "foundation.mechanical.");
    format!("  components\n{parts}\n  end\n  connections\n{joins}\n  end")
}

fn value(run: &Simulator, name: &str) -> f64 {
    run.value(name).unwrap_or_else(|| panic!("there is no `{name}`"))
}

/// Declares what volumes contain.
fn metered(run: &mut Simulator, volumes: &[&str], masses: &[(&str, f64)]) -> FluidMeter {
    let mut meter = FluidMeter::new(run.model());
    for volume in volumes {
        for (quantity, content) in [("mdot", "mass"), ("energy", "energy")] {
            meter.stores(volume, quantity, &[&format!("{volume}.{content}")], |v| v[0]).unwrap();
        }
    }
    for (body, capacity) in masses {
        let capacity = *capacity;
        meter.stores(body, "energy", &[&format!("{body}.T")], move |v| capacity * v[0]).unwrap();
    }
    meter.attach(run).unwrap();
    meter
}

/// Checks accounts where a thermal reference, which has none of its own, supplies
/// this much heat.
#[track_caller]
fn balanced(meter: &FluidMeter, run: &Simulator, sources: &[&str], heat: f64) -> FluidReport {
    let report = meter.report(run).unwrap();
    assert!(report.open(sources, 1e-5).is_empty(), "{report}");
    let moved: f64 =
        report.accounts.iter().filter(|a| a.quantity == "energy").map(|a| a.exchanged).sum();
    let left = report.at_junctions("energy") - heat;
    assert!(left.abs() <= 1e-9 * moved, "{left} J of {moved} J\n{report}");
    assert!(report.at_junctions("mdot").abs() < 1e-9, "{report}");
    report
}

/// A sealed vessel that is heated: constant mass, and the energy put in. The
/// pressure follows from the density of water.
#[test]
fn a_heated_vessel_keeps_its_mass() {
    let sections = bench(
        "    v = E.constant_volume_chamber(p.value = {1, 'MPa'}, T.value = {300, 'K'});
    fire = T.sources.constant_heat_flow(Q0 = {1, 'kW'});
    zero = T.elements.reference;",
        "    connect(zero.H, fire.A);\n    connect(fire.B, v.H);",
    );
    let mut run = run(&[], &sections);
    advance(&mut run, 0.0);
    let mass = value(&run, "v.mass");
    let start = value(&run, "v.energy");
    advance(&mut run, 60.0);
    close(value(&run, "v.mass"), mass, 1e-8);
    close(value(&run, "v.energy") - start, 6e4, 1e-6);
    // Search for the state with this density and energy.
    let (mut t, mut p) = (310.0, 1e7);
    for _ in 0..20 {
        let off = |t: f64, p: f64| {
            let state = water(t, p);
            (state.density - mass / 1e-3, state.energy - (start + 6e4) / mass)
        };
        let (a, b) = off(t, p);
        let ((at, bt), (ap, bp)) = (off(t + 1e-3, p), off(t, p + 1e2));
        let (rt, ut, rp, up) = ((at - a) / 1e-3, (bt - b) / 1e-3, (ap - a) / 1e2, (bp - b) / 1e2);
        let determinant = rt * up - rp * ut;
        t -= (a * up - b * rp) / determinant;
        p -= (rt * b - ut * a) / determinant;
    }
    // The error of the density in the table, up to 2e-5, is 40 kPa here.
    assert!((value(&run, "v.T") - t).abs() < 0.01, "{} K, not {t}", value(&run, "v.T"));
    assert!((value(&run, "v.p") - p).abs() < 8e4, "{} Pa, not {p}", value(&run, "v.p"));
}

/// Water that passes a throttle keeps its enthalpy, and an ideal pump raises it by
/// volume times pressure.
#[test]
fn throttles_warm_and_ideal_pumps_hardly_do() {
    let sections = bench(
        "    a = E.reservoir;
    pump = S.constant_pressure(p0 = {20, 'MPa'});
    high = E.constant_volume_chamber(p.value = {20101325, 'Pa'});
    hole = E.local_restriction;
    low = E.constant_volume_chamber;
    drain = E.local_restriction(area = {1, 'cm^2'});
    b = E.reservoir;",
        "    connect(a.A, pump.A);
    connect(pump.B, high.A, hole.A);
    connect(hole.B, low.A, drain.A);
    connect(drain.B, b.A);",
    );
    let mut run = run(&[], &sections);
    advance(&mut run, 200.0);
    let start = water(293.15, ATM);
    // Along a line of constant entropy, dh = v dp.
    let mut enthalpy = start.enthalpy;
    let warm = |enthalpy: f64, pressure: f64| {
        let mut t = 293.15;
        for _ in 0..30 {
            let state = water(t, pressure);
            t += (enthalpy - state.enthalpy) / state.heat_capacity;
        }
        t
    };
    for step in 0..200 {
        let p = ATM + 1e5 * (f64::from(step) + 0.5);
        enthalpy += 1e5 / water(warm(enthalpy, p), p).density;
    }
    let ideal = warm(enthalpy, value(&run, "high.p"));
    assert!((value(&run, "high.T") - ideal).abs() < 0.01, "{} {ideal}", value(&run, "high.T"));
    let low = warm(enthalpy, value(&run, "low.p"));
    assert!((value(&run, "low.T") - low).abs() < 0.01, "{} {low}", value(&run, "low.T"));
    assert!(low - ideal > 4.0);
}

/// All power of the shaft arrives in the liquid, in both directions, and a motor
/// takes its power out of the liquid.
#[test]
fn shafts_exchange_their_power_with_the_liquid() {
    for speed in [1500.0, -1500.0] {
        let parts = format!(
            "    a = E.reservoir;
    b = E.reservoir(p0 = {{50, 'bar'}}, T0 = {{303.15, 'K'}});
    pump = E.fixed_displacement_pump;
    motor = E.fixed_displacement_motor;
    drive = M.sources.constant_angular_velocity(w0 = {{{speed}, 'rpm'}});
    ground = M.rotational.reference;"
        );
        let sections = bench(
            &parts,
            "    connect(a.A, pump.A, motor.B);
    connect(pump.B, b.A, motor.A);
    connect(drive.R, pump.R, motor.R);
    connect(drive.C, pump.C, motor.C, ground.W);",
        );
        let mut run = run(&[], &sections);
        let meter = metered(&mut run, &[], &[]);
        advance(&mut run, 1.0);
        closes(&meter, &run, &["a", "b", "drive"], 1e-9);
        // The liquid carries the enthalpy of the reservoir that it comes from.
        let [pump, shaft] = ["pump.mdot", "pump.t"].map(|name| value(&run, name));
        let power = shaft * speed * PI / 30.0;
        let (into, out) = (value(&run, "pump.Phi"), value(&run, "pump.Phi") + power);
        if speed > 0.0 {
            close(into / pump, water(293.15, ATM).enthalpy, 1e-4);
        } else {
            close(out / pump, water(303.15, 5e6).enthalpy, 1e-4);
        }
    }
}

const SIMPLE: &str = "    w = foundation.thermal_liquid.utilities.constant_properties(rho_ref = {1000, 'kg/m^3'}, ...
        beta_ref = {1e11, 'Pa'}, alpha_ref = {0, '1/K'}, nu_ref = {1e-5, 'm^2/s'}, ...
        cp_ref = {4000, 'J/(kg*K)'}, k_ref = {0.5, 'W/(m*K)'});";

/// Laminar flow in a pipe with a warm wall: each segment is a stirred vessel, and
/// many of them approach the exponential law.
#[test]
fn a_wall_warms_the_liquid() {
    // Re = 4*0.02/(pi*0.01*0.01) = 255 with this viscosity
    let (flow, length) = (0.02, 8.0);
    let exchange = 3.66 * 0.5 / 0.01 * PI * 0.01 * length / (flow * 4000.0);
    let mut errors = Vec::new();
    for segments in [2, 8] {
        let parts = format!(
            "{SIMPLE}
    a = E.reservoir;
    b = E.reservoir;
    q = S.constant_mass_flow(mdot0 = {{0.02, 'kg/s'}});
    x = E.pipe(length = {{8, 'm'}}, segments = {segments});
    hot = T.sources.constant_temperature(T0 = {{343.15, 'K'}});
    zero = T.elements.reference;"
        );
        let sections = bench(
            &parts,
            "    connect(a.A, q.A, w.A);
    connect(q.B, x.A);
    connect(x.B, b.A);
    connect(hot.A, zero.H);
    connect(hot.B, x.H);",
        );
        let mut run = run(&[], &sections);
        let meter = metered(&mut run, &["x.cell(1)", "x.cell(2)"], &[]);
        advance(&mut run, 2000.0);
        let count = f64::from(segments);
        let last = value(&run, &format!("x.cell({segments}).T"));
        // Friction and the pump warm the water by less than 1 mK.
        let expected = 343.15 - 50.0 * (1.0 + exchange / count).powf(-count);
        assert!((last - expected).abs() < 2e-3, "{segments}: {last}, not {expected}");
        errors.push(last - (343.15 - 50.0 * (-exchange).exp()));
        if segments == 2 {
            // Four time constants of a segment, 0.3 kg over 0.02 kg/s, are long
            // over, so the heat flow of the wall is constant. What it gave in all
            // is what the water took away and what it holds now.
            let report = meter.report(&run).unwrap();
            assert!(report.open(&["a", "b", "hot", "q"], 1e-6).is_empty(), "{report}");
        }
    }
    assert!(errors[1].abs() < 0.3 * errors[0].abs(), "{errors:?}");
}

/// Turbulent heat transfer after Gnielinski with the default water, by hand.
#[test]
fn turbulent_heat_transfer() {
    let sections = bench(
        "    a = E.reservoir;
    b = E.reservoir;
    q = S.constant_mass_flow(mdot0 = {0.2, 'kg/s'});
    x = E.pipe;
    warm = T.sources.constant_heat_flow(Q0 = {1, 'W'});
    zero = T.elements.reference;",
        "    connect(a.A, q.A);
    connect(q.B, x.A);
    connect(x.B, b.A);
    connect(warm.A, zero.H);
    connect(warm.B, x.H);",
    );
    let mut run = run(&[], &sections);
    advance(&mut run, 100.0);
    // Water at 293.15 K: nu, k and Pr of the releases of IAPWS
    let (nu, k, prandtl) = (1.003_4e-6, 0.598_0, 7.007);
    let reynolds = 4.0 * 0.2 / (PI * 0.01 * 998.2 * nu);
    let f = (-1.8 * ((0.0015_f64 / 3.7).powf(1.11) + 6.9 / reynolds).log10()).powi(-2);
    let nusselt = f / 8.0 * (reynolds - 1000.0) * prandtl
        / (1.0 + 12.7 * (f / 8.0).sqrt() * (prandtl.powf(2.0 / 3.0) - 1.0));
    let conductance = nusselt * k / 0.01 * PI * 0.01;
    close(1.0 / (value(&run, "x.H.T") - value(&run, "x.cell.T")), conductance, 3e-3);
}

/// Outlet temperatures of a heat exchanger whose segments are stirred vessels,
/// from their linear equations, by sweeps until nothing changes.
fn exchanged(
    segments: usize,
    opposite: bool,
    inlets: [f64; 2],
    flows: [f64; 2],
    ua: f64,
) -> [f64; 2] {
    let share = ua / f64::from(u32::try_from(segments).unwrap());
    let mut t = [vec![inlets[0]; segments], vec![inlets[1]; segments]];
    for _ in 0..20_000 {
        for k in 0..segments {
            for (side, inlet) in inlets.iter().enumerate() {
                let other = t[1 - side][if opposite { segments - 1 - k } else { k }];
                let before = if k == 0 { *inlet } else { t[side][k - 1] };
                t[side][k] = (flows[side] * before + share * other) / (flows[side] + share);
            }
        }
    }
    [t[0][segments - 1], t[1][segments - 1]]
}

fn exchanger(segments: usize, opposite: bool) -> (Simulator, FluidMeter) {
    let parts = format!(
        "{SIMPLE}
    v = {}
    a1 = E.reservoir(T0 = {{353.15, 'K'}});
    b1 = E.reservoir;
    q1 = S.constant_mass_flow(mdot0 = {{0.01, 'kg/s'}});
    a2 = E.reservoir;
    b2 = E.reservoir;
    q2 = S.constant_mass_flow(mdot0 = {{0.02, 'kg/s'}});
    x = E.heat_exchanger(length = {{20, 'm'}}, segments = {segments}, opposite = {opposite}, ...
        wall_mass = {{0.1, 'kg'}});",
        SIMPLE.trim_start().trim_start_matches("w = ")
    );
    let sections = bench(
        &parts,
        "    connect(a1.A, q1.A, w.A);
    connect(q1.B, x.A1);
    connect(x.B1, b1.A);
    connect(a2.A, q2.A, v.A);
    connect(q2.B, x.A2);
    connect(x.B2, b2.A);",
    );
    let mut run =
        try_run_within(1e-7, 1e-9, &[], &sections).unwrap_or_else(|errors| panic!("{errors}"));
    let mut cells = Vec::new();
    let mut walls = Vec::new();
    for k in 1..=segments {
        cells.extend([format!("x.side1.cell({k})"), format!("x.side2.cell({k})")]);
        walls.push(format!("x.wall({k})"));
    }
    let cells: Vec<&str> = cells.iter().map(String::as_str).collect();
    let mass = 0.1 * 385.0 / f64::from(u32::try_from(segments).unwrap());
    let walls: Vec<(&str, f64)> = walls.iter().map(|wall| (wall.as_str(), mass)).collect();
    let meter = metered(&mut run, &cells, &walls);
    advance(&mut run, 3000.0);
    (run, meter)
}

#[test]
fn a_heat_exchanger_closes_its_balance() {
    let side = 3.66 * 0.5 / 0.01 * PI * 0.01 * 20.0;
    let (ua, flows) = (side / 2.0, [40.0, 80.0]);
    let units = ua / flows[0];
    let limit = |opposite: bool| {
        if opposite {
            let e = (-units * 0.5).exp();
            (1.0 - e) / (1.0 - 0.5 * e)
        } else {
            (1.0 - (-units * 1.5).exp()) / 1.5
        }
    };
    for (segments, opposite) in [(3, true), (3, false), (12, true)] {
        let (run, meter) = exchanger(segments, opposite);
        let found = [1, 2].map(|side| value(&run, &format!("x.side{side}.cell({segments}).T")));
        let expected = exchanged(segments, opposite, [353.15, 293.15], flows, ua);
        for (found, expected) in found.iter().zip(expected) {
            assert!(
                (found - expected).abs() < 5e-3,
                "{segments} {opposite}: {found}, not {expected}"
            );
        }
        let report = balanced(&meter, &run, &["a1", "b1", "a2", "b2", "q1", "q2"], 0.0);
        assert!(report.accounts.iter().any(|a| a.component.starts_with("x.wall")), "{report}");
        // What one liquid gives off, the other takes up, once nothing changes.
        let heat = |side: u32| -> f64 {
            (1..=segments).map(|k| value(&run, &format!("x.side{side}.cell({k}).Q"))).sum()
        };
        close(-heat(1), heat(2), 1e-6);
        if segments == 12 {
            let effectiveness = (353.15 - found[0]) / 60.0;
            close(effectiveness, limit(opposite), 0.04);
        }
    }
    let swept = exchanged(400, true, [353.15, 293.15], flows, ua);
    close((353.15 - swept[0]) / 60.0, limit(true), 2e-3);
}

/// Two vessels at rest: heat is conducted through the liquid between them.
#[test]
fn liquid_at_rest_conducts() {
    let sections = bench(
        &format!(
            "{SIMPLE}
    a = E.reservoir(T0 = {{313.15, 'K'}});
    b = E.reservoir;
    x = E.local_restriction(port_area = {{1, 'cm^2'}}, port_distance = {{5, 'cm'}});"
        ),
        "    connect(a.A, x.A, w.A);\n    connect(x.B, b.A);",
    );
    let mut run = run(&[], &sections);
    advance(&mut run, 0.0);
    close(value(&run, "x.Phi"), 0.5 * 1e-4 / 0.05 * 20.0, 1e-9);
}

/// A piston that is pressed in without heat exchange. The work of the piston and
/// of the surroundings is in the liquid.
#[test]
fn pistons_exchange_work() {
    let sections = bench(
        "    x = E.translational_mechanical_converter(dead_volume = {2, 'l'});
    push = M.sources.velocity;
    move = foundation.signal.sources.sine(amp = {-20, 'mm/s'}, frequency = {0.25, 'Hz'});
    wall = M.translational.reference;",
        "    connect(move.y, push.S);\n    connect(push.R, x.R);\n    connect(push.C, x.C, wall.V);",
    );
    let mut run = run(&[], &sections);
    let mut meter = FluidMeter::new(run.model());
    let content = |v: &[f64]| v[0] + ATM * 1e-3 * v[1];
    meter.stores("x", "energy", &["x.energy", "x.x"], content).unwrap();
    meter.stores("x", "mdot", &["x.mass"], |v| v[0]).unwrap();
    meter.attach(&mut run).unwrap();
    advance(&mut run, 0.0);
    let mass = value(&run, "x.mass");
    advance(&mut run, 2.0);
    // The integral of the sine over half a period: 20 mm/s * 2/pi * 2 s = 25.5 mm
    let position = -0.02 * 4.0 / PI;
    close(value(&run, "x.x"), position, 1e-6);
    let mut p = 3e7;
    let start = water(293.15, ATM);
    // Along a line of constant entropy
    let mut t = 293.15;
    let steps = 400;
    let density = mass / (2e-3 + 1e-3 * position);
    for _ in 0..20 {
        t = 293.15;
        for k in 0..steps {
            let step = (p - ATM) / f64::from(steps);
            let state = water(t, ATM + step * f64::from(k));
            let volume = 1.0 / state.density;
            let warmer = 1.0 / water(t + 0.01, ATM + step * f64::from(k)).density;
            t += t * (warmer - volume) / 0.01 / state.heat_capacity * step;
        }
        p += (density - water(t, p).density) * 2.2e6;
    }
    assert!(start.density < density);
    assert!((value(&run, "x.T") - t).abs() < 0.02, "{} K, not {t}", value(&run, "x.T"));
    assert!((value(&run, "x.p") - p).abs() < 1.2e5, "{} Pa, not {p}", value(&run, "x.p"));
    let report = meter.report(&run).unwrap();
    let account = report.account("x", "energy").unwrap();
    assert!(account.received > 300.0, "{report}");
    assert!(account.created().abs() < 1e-6 * account.exchanged, "{report}");
    close(value(&run, "x.mass"), mass, 1e-8);
    advance(&mut run, 4.0);
    assert!((value(&run, "x.T") - 293.15).abs() < 1e-3, "{}", value(&run, "x.T"));
}

/// A loop whose pump turns back every second, with a heated pipe.
#[test]
fn mass_and_energy_close_while_a_pump_reverses() {
    let sections = bench(
        "    tank = E.constant_volume_chamber(volume = {5, 'l'}, p.value = {1, 'MPa'});
    far = E.constant_volume_chamber(T.value = {330, 'K'}, p.value = {1, 'MPa'});
    pump = E.fixed_displacement_pump(displacement = {10, 'cm^3/rev'});
    drive = M.sources.angular_velocity;
    turn = foundation.signal.sources.sine(amp = {60, 'rad/s'}, frequency = {0.5, 'Hz'});
    ground = M.rotational.reference;
    pipe = E.pipe(segments = 2, p_start = {1, 'MPa'});
    valve = E.check_valve;
    hole = E.local_restriction;
    fire = T.sources.constant_heat_flow(Q0 = {500, 'W'});
    zero = T.elements.reference;",
        "    connect(turn.y, drive.S);
    connect(drive.R, pump.R);
    connect(drive.C, pump.C, ground.W);
    connect(tank.A, pump.A, valve.B, hole.B);
    connect(pump.B, pipe.A);
    connect(pipe.B, far.A, valve.A, hole.A);
    connect(zero.H, fire.A);
    connect(fire.B, pipe.H);",
    );
    let mut run =
        try_run_within(1e-7, 1e-9, &[], &sections).unwrap_or_else(|errors| panic!("{errors}"));
    let stores = ["tank", "far", "pipe.cell(1)", "pipe.cell(2)"];
    let meter = metered(&mut run, &stores, &[]);
    let total = |run: &Simulator, what: &str| {
        stores.iter().map(|s| value(run, &format!("{s}.{what}"))).sum::<f64>()
    };
    advance(&mut run, 0.0);
    let (mass, energy) = (total(&run, "mass"), total(&run, "energy"));
    advance(&mut run, 6.0);
    close(total(&run, "mass"), mass, 1e-7);
    let report = balanced(&meter, &run, &["drive", "fire"], 3000.0);
    let work = report.account("pump", "energy").unwrap();
    assert!(work.exchanged > 0.0);
    // 500 W for 6 s, and the work of the pump, which is a few joules
    let gained = total(&run, "energy") - energy;
    let drive = -report.account("drive", "energy").unwrap().received;
    assert!((gained - 3000.0 - drive).abs() < 0.1, "{gained} {drive}");
    assert!(run.statistics().steps < 20_000, "{:?}", run.statistics());
}

/// A sealed cooling loop for an hour: the radiator gives off what heater and pump
/// put in.
#[test]
fn a_cooling_loop_runs_for_an_hour() {
    let sections = bench(
        "    tank = E.constant_volume_chamber(volume = {2, 'l'});
    air = foundation.thermal.sources.constant_temperature(T0 = {293.15, 'K'});
    pump = E.fixed_displacement_pump(displacement = {10, 'cm^3/rev'}, dp_nominal = {1, 'bar'});
    drive = M.sources.constant_angular_velocity(w0 = {1500, 'rpm'});
    ground = M.rotational.reference;
    hot = E.pipe(diameter = {15, 'mm'}, length = {2, 'm'});
    cold = E.pipe(diameter = {15, 'mm'}, length = {10, 'm'}, segments = 2);
    fire = T.sources.constant_heat_flow(Q0 = {1, 'kW'});
    fins = T.elements.convection(area = {2, 'm^2'}, heat_tr_coeff = {50, 'W/(m^2*K)'});
    zero = T.elements.reference;",
        "    connect(tank.A, pump.A);
    connect(pump.B, hot.A);
    connect(hot.B, cold.A);
    connect(cold.B, tank.A);
    connect(drive.R, pump.R);
    connect(drive.C, pump.C, ground.W);
    connect(zero.H, fire.A, air.A);
    connect(fire.B, hot.H);
    connect(cold.H, fins.A);
    connect(fins.B, air.B);",
    );
    let mut run =
        try_run_within(1e-6, 1e-9, &[], &sections).unwrap_or_else(|errors| panic!("{errors}"));
    let stores = ["tank", "hot.cell", "cold.cell(1)", "cold.cell(2)"];
    let total =
        |run: &Simulator| stores.iter().map(|s| value(run, &format!("{s}.mass"))).sum::<f64>();
    advance(&mut run, 0.0);
    let mass = total(&run);
    advance(&mut run, 3600.0);
    close(total(&run), mass, 1e-6);
    let work = value(&run, "pump.t") * 50.0 * PI;
    assert!(work > 1.0);
    close(value(&run, "fins.Q"), 1000.0 + work, 1e-5);
    close(value(&run, "cold.H.T"), 293.15 + (1000.0 + work) / 100.0, 1e-6);
}

/// An isothermal circuit that is joined to a thermal one.
#[test]
fn both_domains_can_be_joined() {
    let build = |oil: &str| {
        bench(
            &format!(
                "    a = foundation.isothermal_liquid.elements.reservoir;
    q = foundation.isothermal_liquid.sources.mass_flow;
    s = foundation.signal.sources.constant(c = {{0.1, 'kg/s'}});
    x = E.isothermal_interface(T0 = {{313.15, 'K'}});
    v = E.constant_volume_chamber;
    y = E.isothermal_interface;
    b = foundation.isothermal_liquid.elements.reservoir;{oil}"
            ),
            "    connect(s.y, q.S);
    connect(a.A, q.A);
    connect(q.B, x.A);
    connect(x.B, v.A, y.B);
    connect(y.A, b.A);",
        )
    };
    let mut joined = run(&[], &build(""));
    advance(&mut joined, 200.0);
    close(value(&joined, "y.mdot"), -0.1, 1e-6);
    let enthalpy = water(313.15, ATM).enthalpy;
    close(value(&joined, "x.Phi"), 0.1 * enthalpy, 1e-4);
    close(value(&joined, "y.Phi"), -0.1 * enthalpy, 1e-4);
    close(value(&joined, "v.T"), 313.15, 1e-5);
    // The volume settles with its mass over the flow, 10 s; the warning comes for
    // liquids that do not fit.
    assert!(!text(joined.warnings()).contains("different density"));
    let oil =
        "\n    w = foundation.isothermal_liquid.utilities.properties(rho_L_atm = {870, 'kg/m^3'});";
    let sections = build(oil).replace("connect(a.A, q.A);", "connect(a.A, q.A, w.A);");
    let mut mixed = run(&[], &sections);
    advance(&mut mixed, 0.1);
    assert!(text(mixed.warnings()).contains("different density"), "{}", text(mixed.warnings()));
}

/// Boiling, too much heat, and tables that make no sense.
#[test]
fn leaving_the_range_is_explained() {
    let heated = |policy: &str, start: &str| {
        bench(
            &format!(
                "    v = E.constant_volume_chamber({start});
    e = E.flow_resistance;
    r = E.reservoir;
    fire = T.sources.constant_heat_flow(Q0 = {{50, 'kW'}});
    zero = T.elements.reference;
    w = foundation.thermal_liquid.utilities.properties(range_check = foundation.enum.range_check.{policy}, ...
        T_max = {{370, 'K'}});"
            ),
            "    connect(zero.H, fire.A);
    connect(fire.B, v.H);
    connect(v.A, e.A, w.A);
    connect(e.B, r.A);",
        )
    };
    let mut stopped = run(&[], &heated("error", ""));
    let message = text(&stopped.advance(60.0).unwrap_err());
    for part in ["above the range of the liquid", "`v.A` requires", "370 K"] {
        assert!(message.contains(part), "`{part}` is not in {message}");
    }
    // At 2 kPa, water boils at 290.6 K already.
    let low = "p.value = {2, 'kPa'}, T.value = {300, 'K'}";
    let mut boiling = run(&[], &heated("warn", low));
    advance(&mut boiling, 0.0);
    assert!(text(boiling.warnings()).contains("the liquid boils"), "{}", text(boiling.warnings()));
    let tables = |change: &str| {
        let sections = bench(
            &format!(
                "    v = E.constant_volume_chamber;
    w = foundation.thermal_liquid.utilities.properties({change});"
            ),
            "    connect(v.A, w.A);",
        );
        try_run(&[], &sections).err().unwrap_or_default()
    };
    let constant = "rho_TLU = {1000, 'kg/m^3'}*ones(21, 11)";
    assert!(tables(constant).contains("rho_TLU must rise"), "{}", tables(constant));
    let short = "p_TLU = {[1, 2, 3], 'MPa'}";
    let message = tables(short);
    assert!(message.contains("elements must stay the same"), "{message}");
    assert!(message.contains("properties.scape"), "{message}");
    let falling = "p_vapor_TLU = {0, 'Pa'}*ones(20, 1)";
    assert!(tables(falling).contains("has size 20x1"), "{}", tables(falling));
}

/// Liquids of one temperature exchange no heat through a closed element, whatever
/// their pressures are. Once, the enthalpy that pressure alone adds was conducted
/// too, until the vessels were 8 K apart.
#[test]
fn pressure_alone_conducts_no_heat() {
    let sections = bench(
        "    a = E.constant_volume_chamber(volume = {1, 'cm^3'}, p.value = {40, 'MPa'});
    b = E.constant_volume_chamber(volume = {1, 'cm^3'});
    q = S.constant_mass_flow(mdot0 = {0, 'kg/s'});",
        "    connect(a.A, q.A);\n    connect(q.B, b.A);",
    );
    let mut run = run(&[], &sections);
    advance(&mut run, 20_000.0);
    for vessel in ["a.T", "b.T"] {
        assert!((value(&run, vessel) - 293.15).abs() < 1e-6, "{}", value(&run, vessel));
    }
}

/// The range counts at every junction, also where nothing stores liquid.
#[test]
fn the_range_counts_without_a_volume() {
    let start = |parts: &str, joins: &str| {
        let mut run = run(&[], &bench(parts, joins));
        run.advance(0.1).err().map_or_else(String::new, |errors| text(&errors))
    };
    let hot = start(
        "    a = E.reservoir(p0 = {2, 'bar'}, T0 = {600, 'K'});\n    r = E.local_restriction;\n    b = E.reservoir;",
        "    connect(a.A, r.A);\n    connect(r.B, b.A);",
    );
    for part in ["above the range", "`a.A` requires", "reached 600 K", "limit is 373.16 K"] {
        assert!(hot.contains(part), "`{part}` is not in {hot}");
    }
    let pump = |supply: &str, neck: &str| {
        start(
            &format!(
                "    a = E.reservoir({supply});
    r = E.local_restriction(area = {neck});
    q = E.fixed_displacement_pump;
    b = E.reservoir(p0 = {{5, 'bar'}});
    drive = M.sources.constant_angular_velocity(w0 = {{1500, 'rpm'}});
    ground = M.rotational.reference;"
            ),
            "    connect(a.A, r.A);
    connect(r.B, q.A);
    connect(q.B, b.A);
    connect(drive.R, q.R);
    connect(drive.C, q.C, ground.W);",
        )
    };
    let starved = pump("T0 = {293.15, 'K'}", "{10, 'mm^2'}");
    assert!(starved.contains("`r.B` requires") && starved.contains("above 0 Pa"), "{starved}");
    // At 363 K, water boils at 70 kPa, which is well inside the range of pressures.
    let boiling = pump("p0 = {60, 'kPa'}, T0 = {363, 'K'}", "{9, 'cm^2'}");
    assert!(boiling.contains("boils at port A") && boiling.contains("`q` requires"), "{boiling}");
}

/// A mistake in a table is shown with its place, not with the whole table.
#[test]
fn a_wrong_entry_of_a_table_is_shown() {
    let sections = bench(
        "    v = E.constant_volume_chamber;
    w = foundation.thermal_liquid.utilities.properties(T_TLU = {[280, 300, 320], 'K'}, ...
        p_TLU = {[1, 2, 3], 'MPa'}, ...
        rho_TLU = {[1000, 1001, 1002; 990, 991, 990.5; 980, 981, 982], 'kg/m^3'}, ...
        u_TLU = {[0; 1e5; 2e5]*ones(1, 3), 'J/kg'}, nu_TLU = {1, 'mm^2/s'}*ones(3, 3), ...
        cp_TLU = {4000, 'J/(kg*K)'}*ones(3, 3), k_TLU = {0.6, 'W/(m*K)'}*ones(3, 3), ...
        p_vapor_TLU = {[0; 0; 0], 'Pa'});",
        "    connect(v.A, w.A);",
    );
    let message = try_run(&[], &sections).err().unwrap_or_default();
    assert!(message.contains("rho_TLU must rise"), "{message}");
    assert!(message.contains("rho_TLU(2,2)") && message.contains("rho_TLU(2,3)"), "{message}");
    assert!(!message.contains("rho_TLU(1,"), "{message}");
}

/// Gnielinski's formula is negative below a Reynolds number of 1000. Heat would
/// then flow from cold to warm.
#[test]
fn heat_never_flows_from_cold_to_warm() {
    let sections = "  variables
    c = {1, 'W/(m^2*K)'};
  end
  equations
    c == foundation.fluid.wall_heat_transfer({6e-4, 'kg/s'}, {1000, 'kg/m^3'}, {1e-7, 'm^2/s'}, ...
        {0.1, 'W/(m*K)'}, {4000, 'J/(kg*K)'}, {1, 'cm^2'}, {1, 'cm'}, {0, 'm'}, 3.66, 100, 500);
  end";
    let mut run = run(&[], sections);
    advance(&mut run, 0.0);
    // Re = 6e-4*0.01/(1000*1e-7*1e-4) = 600
    assert!(value(&run, "c") >= 0.0, "{}", value(&run, "c"));
    for (wrong, message) in [
        ("Re_laminar = 100, Re_turbulent = 500", "Re_turbulent must be 2300 or greater"),
        ("roughness = {37, 'mm'}", "below half the diameter"),
    ] {
        let parts = format!("    a = E.reservoir;\n    x = E.pipe({wrong});");
        let errors = try_run(&[], &bench(&parts, "    connect(a.A, x.A);")).err();
        let errors = errors.unwrap_or_default();
        assert!(errors.contains(message), "{errors}");
    }
}

/// The start values of small volumes are met, although their pressures change by
/// 1e12 Pa/s and more. The first case once started at 3107 K.
#[test]
fn small_volumes_start_where_they_should() {
    for volume in ["1e-7", "1e-9"] {
        let sections = bench(
            &format!(
                "    a = E.reservoir(p0 = {{300, 'bar'}});
    b = E.reservoir;
    v = E.constant_volume_chamber(volume = {{{volume}, 'm^3'}});
    x = E.local_restriction;
    y = E.local_restriction(area = {{20, 'mm^2'}});"
            ),
            "    connect(a.A, x.A);\n    connect(x.B, v.A, y.A);\n    connect(y.B, b.A);",
        );
        let mut run = try_run_within(1e-6, 1e-9, &[], &sections).unwrap();
        advance(&mut run, 0.0);
        assert!(run.warnings().is_empty(), "{}", text(run.warnings()));
        close(value(&run, "v.p"), ATM, 1e-9);
        close(value(&run, "v.T"), 293.15, 1e-9);
        advance(&mut run, 1.0);
        // Bernoulli in both holes: the flows are equal, so A^2*rho*dp/(1 - (A/Ap)^2)
        // is. Densities differ by less than 1.5 %.
        let drop = 0.25 * (1.0 - 4e-4) / (1.0 - 1e-4);
        close(value(&run, "v.p") - ATM, (3e7 - ATM) * drop / (1.0 + drop), 0.02);
    }
}

/// A pump that turns back five times a second between two ports of one reservoir.
/// What the reservoir gains is the small difference of two large flows. Its last
/// digits once decided the length of the steps, 36,000 of them for 50 ms.
#[test]
fn a_reservoir_does_not_shorten_the_steps() {
    for family in ["isothermal_liquid", "thermal_liquid"] {
        let sections = bench(
            "    t = E.reservoir(p0 = {5, 'bar'});
    q = E.fixed_displacement_pump;
    x = E.pipe(p_start = {5, 'bar'});
    drive = M.sources.angular_velocity;
    turn = foundation.signal.sources.sine(amp = {100, 'rad/s'}, frequency = {5, 'Hz'});
    ground = M.rotational.reference;",
            "    connect(t.A, q.A, x.B);
    connect(q.B, x.A);
    connect(turn.y, drive.S);
    connect(drive.R, q.R);
    connect(drive.C, q.C, ground.W);",
        )
        .replace("thermal_liquid", family)
        .replace("isoisothermal", "isothermal");
        let mut run = try_run_within(1e-6, 1e-9, &[], &sections).unwrap();
        advance(&mut run, 0.05);
        assert!(run.statistics().steps < 2000, "{family}: {:?}", run.statistics());
    }
}

/// Flow of the test liquid through a sharp opening after Bernoulli, less what
/// friction takes near the Reynolds number of 150.
fn opening(area: f64, dp: f64) -> f64 {
    let share = 1.0 - (area / 1e-3).powi(2);
    let turning = 500.0 * share * (150.0 * 1e-5 / (0.64 * (4.0 * area / PI).sqrt())).powi(2);
    let bernoulli = 0.64 * area * (2.0 * 1000.0 * dp / share).sqrt();
    bernoulli / (1.0 + (turning / dp).powi(2)).powf(0.25)
}

/// Valves a quarter open, where a straight line and the polynomial differ, in both
/// families, and a throttle beyond its largest area.
#[test]
fn valves_open_along_their_curve() {
    let share = 0.25_f64.powi(2) * (3.0 - 0.5);
    let area = 1e-10 + (1e-4 - 1e-10) * share;
    let thermal = SIMPLE;
    let isothermal = "    w = foundation.isothermal_liquid.utilities.properties(rho_L_atm = {1000, 'kg/m^3'}, ...
        beta_L_atm = {1e11, 'Pa'}, nu_atm = {1e-5, 'm^2/s'});";
    for (family, liquid) in [("thermal", thermal), ("isothermal", isothermal)] {
        for (part, dp, area) in [
            ("check_valve", 2e4, area),
            ("pressure_relief_valve(dp_set = {10, 'bar'}, dp_range = {2, 'bar'})", 1.05e6, area),
            ("variable_local_restriction", 1e6, 1e-5),
        ] {
            let parts = format!(
                "{liquid}
    a = foundation.{family}_liquid.elements.reservoir(p0 = {{{}, 'Pa'}});
    b = foundation.{family}_liquid.elements.reservoir;
    x = foundation.{family}_liquid.elements.{part};
    wide = foundation.signal.sources.constant(c = {{30, 'mm^2'}});",
                ATM + dp
            );
            let mut joins = "    connect(a.A, x.A, w.A);\n    connect(x.B, b.A);".to_owned();
            if part.starts_with("variable") {
                joins += "\n    connect(wide.y, x.S);";
            }
            let mut run = run(&[], &bench(&parts, &joins));
            advance(&mut run, 0.0);
            // The density at the mean pressure differs by 5e-6.
            close(value(&run, "x.mdot"), opening(area, dp), 1e-5);
        }
    }
}

/// Machines of this family have their efficiencies at the nominal point too, and
/// every source gives the liquid the work of an ideal pump.
#[test]
fn machines_and_sources_do_their_work() {
    let parts = format!(
        "{SIMPLE}
    low = E.reservoir;
    high = E.reservoir(p0 = {{101.01325, 'bar'}});
    pump = E.fixed_displacement_pump;
    motor = E.fixed_displacement_motor;
    drive = M.sources.constant_angular_velocity(w0 = {{1500, 'rpm'}});
    ground = M.rotational.reference;
    m = foundation.signal.sources.constant(c = {{0.3, 'kg/s'}});
    v = foundation.signal.sources.constant(c = {{2e-4, 'm^3/s'}});
    s1 = S.mass_flow;
    s2 = S.constant_mass_flow(mdot0 = {{0.3, 'kg/s'}});
    s3 = S.volume_flow;
    s4 = S.constant_volume_flow(q0 = {{2e-4, 'm^3/s'}});"
    );
    let sections = bench(
        &parts,
        "    connect(low.A, pump.A, motor.B, s1.A, s2.A, s3.A, s4.A, w.A);
    connect(pump.B, high.A, motor.A, s1.B, s2.B, s3.B, s4.B);
    connect(m.y, s1.S);
    connect(v.y, s3.S);
    connect(drive.R, pump.R, motor.R);
    connect(drive.C, pump.C, motor.C, ground.W);",
    );
    let mut run = run(&[], &sections);
    advance(&mut run, 0.0);
    // At the mean of both pressures
    let rho = 1000.0 * (1.0 + 0.5 * 1e7 / 1e11);
    let (displaced, speed) = (30e-6 / (2.0 * PI), 50.0 * PI);
    close(value(&run, "pump.mdot"), 0.95 * rho * displaced * speed, 1e-8);
    close(value(&run, "pump.t"), displaced * 1e7 / 0.9, 1e-6);
    close(value(&run, "motor.mdot"), rho * displaced * speed / 0.95, 1e-8);
    close(value(&run, "motor.t"), -0.9 * displaced * 1e7, 1e-6);
    // Mass flow times pressure difference over density
    for (source, volume) in [("s1", 0.3 / rho), ("s2", 0.3 / rho), ("s3", 2e-4), ("s4", 2e-4)] {
        close(value(&run, &format!("{source}.work")), volume * 1e7, 1e-7);
    }
}

/// One segment of a closed pipe is a mass on a spring: 50 m of liquid move into
/// 100 m that give way. After half a period the pressure is as far below that of
/// the reservoir as it was above it.
#[test]
fn a_pipe_with_inertia_swings() {
    let sections = bench(
        &format!(
            "{SIMPLE}
    r = E.reservoir;
    x = E.pipe(length = {{100, 'm'}}, diameter = {{20, 'cm'}}, inertia = true, ...
        p_start = {{101825, 'Pa'}});"
        ),
        "    connect(r.A, x.A, w.A);",
    );
    let mut run = run(&[], &sections);
    let rate = (2.0 * 1e11_f64 / 1000.0).sqrt() / 100.0;
    for (part, expected) in [(1.0 / 3.0, 250.0), (1.0, -500.0)] {
        advance(&mut run, part * PI / rate);
        let found = value(&run, "x.cell.p") - ATM;
        // Friction takes away less than 2e-4 of it.
        assert!((found - expected).abs() < 1.0, "{found} instead of {expected}");
    }
}

/// Both sides of a cylinder that starts part of the way out.
#[test]
fn a_cylinder_starts_where_it_should() {
    let sections = bench(
        &format!(
            "{SIMPLE}
    v = {}
    x = E.double_acting_cylinder(x_start = {{5, 'cm'}});
    y = foundation.isothermal_liquid.elements.double_acting_cylinder(x_start = {{5, 'cm'}});
    wall = M.translational.reference;",
            SIMPLE.trim_start().trim_start_matches("w = ")
        ),
        "    connect(x.A, w.A);\n    connect(x.B, v.A);\n    connect(x.C, y.C, wall.V);",
    );
    let mut run = run(&[], &sections);
    advance(&mut run, 0.0);
    // 10 ml at the end, and the area times the way to it
    for (part, rho) in [("x", 1000.0), ("y", 998.21)] {
        close(value(&run, &format!("{part}.a.mass")), rho * (1e-5 + 1e-3 * 0.05), 1e-7);
        close(value(&run, &format!("{part}.b.mass")), rho * (1e-5 + 7e-4 * 0.15), 1e-7);
    }
}
