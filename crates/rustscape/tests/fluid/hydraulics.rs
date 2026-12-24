//! Parts for isothermal liquids against hand calculation.

use std::f64::consts::PI;

use rustscape::results::FluidMeter;
use rustscape::solver::Simulator;

use crate::bench::{advance, close, run, text, try_run};

const RHO: f64 = 998.21;
const BETA: f64 = 2.179e9;
const NU: f64 = 1.0034e-6;
const ATM: f64 = 101_325.0;

/// A bench of parts of the family; `E` and `S` stand for elements and sources.
fn bench(parts: &str, joins: &str) -> String {
    let parts = parts.replace("E.", "foundation.isothermal_liquid.elements.");
    let parts = parts.replace("S.", "foundation.isothermal_liquid.sources.");
    let parts = parts.replace("M.", "foundation.mechanical.");
    format!("  components\n{parts}\n  end\n  connections\n{joins}\n  end")
}

fn value(run: &Simulator, name: &str) -> f64 {
    run.value(name).unwrap_or_else(|| panic!("there is no `{name}`"))
}

/// Darcy's friction factor after Haaland, written out again.
fn haaland(reynolds: f64, relative_roughness: f64) -> f64 {
    let sum = (relative_roughness / 3.7).powf(1.11) + 6.9 / reynolds;
    (-1.8 * sum.log10()).powi(-2)
}

/// The same after Colebrook and White, by repeated insertion.
fn colebrook(reynolds: f64, relative_roughness: f64) -> f64 {
    let mut root = 7.0_f64;
    for _ in 0..50 {
        root = -2.0 * (relative_roughness / 3.7 + 2.51 * root / reynolds).log10();
    }
    root.powi(-2)
}

/// 4 m of pipe with a bore of 20 mm at Reynolds numbers of all three kinds.
#[test]
fn a_pipe_loses_pressure_as_calculated_by_hand() {
    let (length, bore, rough) = (4.0, 0.02, 4e-5);
    let area = PI * bore * bore / 4.0;
    let head = |factor: f64, re: f64| {
        let speed = re * NU / bore;
        factor * length / bore * RHO / 2.0 * speed * speed
    };
    for (re, segments) in [(500.0, 1), (1900.0, 3), (3000.0, 2), (3500.0, 1), (1e4, 3), (2e5, 1)] {
        let flow = re * NU / bore * RHO * area;
        let parts = format!(
            "    a = E.reservoir;
    q = S.constant_mass_flow(mdot0 = {{{flow}, 'kg/s'}});
    x = E.pipe(length = {{4, 'm'}}, diameter = {{2, 'cm'}}, roughness = {{0.04, 'mm'}}, segments = {segments});
    b = E.reservoir;"
        );
        let joins = "    connect(a.A, q.A);\n    connect(q.B, x.A);\n    connect(x.B, b.A);";
        let mut run = run(&[], &bench(&parts, joins));
        advance(&mut run, 20.0);
        let loss: f64 = (1..=segments + 1).map(|k| value(&run, &format!("x.rub({k}).dp"))).sum();
        let laminar = head(64.0 / re, re);
        let turbulent = head(haaland(re, rough / bore), re);
        let expected = if re < 2000.0 {
            laminar
        } else if re > 4000.0 {
            turbulent
        } else {
            let s = (re - 2000.0) / 2000.0;
            laminar + (turbulent - laminar) * s * s * (3.0 - 2.0 * s)
        };
        // The loss is in proportion to 1/density, which grows with the mean pressure.
        let expected = expected * (-0.5 * expected / BETA).exp();
        close(loss, expected, 2e-6);
        if re > 4000.0 {
            // Haaland's formula stays within 2 % of the one it approximates.
            close(loss, head(colebrook(re, rough / bore), re), 0.02);
        }
    }
}

#[test]
fn openings_follow_bernoulli() {
    // Area, pressure difference and expected share of the flow without friction.
    let flow = |area: f64, dp: f64| {
        let share = 1.0 - (area / 1e-3_f64).powi(2);
        0.64 * area * (2.0 * RHO * dp / share).sqrt()
    };
    let through = |part: &str, dp: f64| {
        let parts = format!(
            "    a = E.reservoir(p0 = {{{}, 'Pa'}});\n    b = E.reservoir(p0 = {{{}, 'Pa'}});\n    x = E.{part};",
            ATM + dp.max(0.0),
            ATM - dp.min(0.0)
        );
        let extra = if part.starts_with("variable") {
            (
                "\n    c = foundation.signal.sources.constant(c = {30, 'mm^2'});",
                "\n    connect(c.y, x.S);",
            )
        } else {
            ("", "")
        };
        let mut run = run(
            &[],
            &bench(
                &(parts + extra.0),
                &format!("    connect(a.A, x.A);\n    connect(x.B, b.A);{}", extra.1),
            ),
        );
        advance(&mut run, 0.0);
        value(&run, "x.mdot")
    };
    // The density at the mean pressure is above that at 1 bar by dp/(2*beta).
    close(through("local_restriction", 1e5), flow(1e-5, 1e5), 2e-5);
    close(through("local_restriction", -1e5), -flow(1e-5, 1e5), 5e-5);
    close(
        through("variable_local_restriction(area_max = {1, 'cm^2'})", 1e5),
        flow(3e-5, 1e5),
        2e-5,
    );
    close(through("variable_local_restriction", 1e5), flow(1e-5, 1e5), 2e-5);
    // At rest: mdot/dp = Cd*A*sqrt(2*rho/share)/sqrt(turning pressure).
    let bore = (4e-5 / PI).sqrt();
    let turning = RHO / 2.0 * (1.0 - 1e-4) * (150.0 * NU / (0.64 * bore)).powi(2);
    let slope = 0.64 * 1e-5 * (2.0 * RHO / (1.0 - 1e-4) / turning).sqrt();
    close(through("local_restriction", 1e-3), slope * 1e-3, 1e-6);
    // Half open between 0.1 and 0.5 bar, open, and closed.
    close(through("check_valve", 3e4), flow(f64::midpoint(1e-4, 1e-10), 3e4), 2e-5);
    close(through("check_valve", 1e5), flow(1e-4, 1e5), 2e-5);
    let leak = through("check_valve", -1e6);
    assert!(leak < 0.0 && leak > -flow(1e-10, 1e6), "{leak}");
    let relief = "pressure_relief_valve(dp_set = {10, 'bar'}, dp_range = {2, 'bar'})";
    close(through(relief, 11e5), flow(f64::midpoint(1e-4, 1e-10), 11e5), 3e-4);
    assert!(through(relief, 9.9e5) < 1e-5);
}

/// Without gas, pressure is the logarithm of the mass times the bulk modulus.
#[test]
fn liquid_is_compressed() {
    let mut run = run(
        &[],
        &bench(
            "    v = E.constant_volume_chamber;
    r = E.reservoir;
    q = S.constant_mass_flow(mdot0 = {1, 'g/s'});",
            "    connect(r.A, q.A);\n    connect(q.B, v.A);",
        ),
    );
    advance(&mut run, 10.0);
    close(value(&run, "v.p"), ATM + BETA * (0.01 / (RHO * 1e-3)).ln_1p(), 1e-6);
}

/// Pumps and motors have their efficiencies at the nominal point.
#[test]
fn machines_have_their_efficiencies() {
    let sections = bench(
        "    low = E.reservoir;
    high = E.reservoir(p0 = {101.01325, 'bar'});
    pump = E.fixed_displacement_pump(no_load_torque = {1, 'N*m'});
    motor = E.fixed_displacement_motor;
    drive = M.sources.constant_angular_velocity(w0 = {1500, 'rpm'});
    ground = M.rotational.reference;",
        "    connect(low.A, pump.A, motor.B);
    connect(pump.B, high.A, motor.A);
    connect(drive.R, pump.R, motor.R);
    connect(drive.C, pump.C, motor.C, ground.W);",
    );
    let mut run = run(&[], &sections);
    advance(&mut run, 0.0);
    // At the mean of both pressures
    let rho = RHO * (0.5 * 1e7 / BETA).exp();
    let (displaced, speed) = (30e-6 / (2.0 * PI), 50.0 * PI);
    close(value(&run, "pump.mdot"), 0.95 * rho * displaced * speed, 1e-9);
    close(value(&run, "pump.t"), displaced * 1e7 / 0.9, 1e-6);
    close(value(&run, "motor.mdot"), rho * displaced * speed / 0.95, 1e-9);
    close(value(&run, "motor.t"), -0.9 * displaced * 1e7, 1e-6);
}

/// A piston moves at the speed of the volume flow and carries its load.
#[test]
fn a_cylinder_moves_and_stops() {
    let sections = bench(
        "    tank = E.reservoir;
    pump = S.constant_volume_flow(q0 = {1e-4, 'm^3/s'});
    x = E.double_acting_cylinder(p_A_start = {2201325, 'Pa'});
    load = M.sources.constant_force(f0 = {-2, 'kN'});
    slow = M.translational.damper(D = {1000, 'N*s/m'});
    body = M.translational.mass(mass = {10, 'kg'}, v.value = {0.1, 'm/s'});
    wall = M.translational.reference;",
        "    connect(tank.A, pump.A, x.B);
    connect(pump.B, x.A);
    connect(x.R, load.R, body.M, slow.R);
    connect(x.C, load.C, slow.C, wall.V);",
    );
    let mut run = run(&[], &sections);
    advance(&mut run, 1.0);
    // The pump measures its volume at the mean of its two pressures, and the liquid
    // is denser at the piston.
    let speed = 0.1 * (-0.5 * 2.1e6 / BETA).exp();
    close(value(&run, "body.v"), speed, 1e-6);
    // Load and damper; B is at the pressure of the surroundings.
    close(value(&run, "x.a.p") - ATM, (2000.0 + 0.1 * 1000.0) / 1e-3, 1e-4);
    // It arrives after 0.2 m at its speed. What the pump moves from then on is
    // pressed into 0.21 l, and the stop gives way by the force over its stiffness.
    advance(&mut run, 2.01);
    let position = value(&run, "x.ends.x");
    assert!((0.2..0.2001).contains(&position), "{position}");
    let pressure = value(&run, "x.a.p");
    let late = 1e-4 * (2.01 - 0.2 / speed);
    let gives_way = 2.1e-4 / BETA + 1e-3 * 1e-3 / 1e8;
    close(pressure, ATM + 2.1e6 + late / gives_way, 0.02);
}

/// A vane turns with the volume flow, and its torque balances a spring.
#[test]
fn a_vane_turns() {
    let sections = bench(
        "    tank = E.reservoir;
    pump = S.constant_pressure(p0 = {5, 'bar'});
    throttle = E.local_restriction;
    x = E.rotational_mechanical_converter;
    spring = M.rotational.spring(spr_rate = {100, 'N*m/rad'});
    wall = M.rotational.reference;",
        "    connect(tank.A, pump.A);
    connect(pump.B, throttle.A);
    connect(throttle.B, x.A);
    connect(x.R, spring.R);
    connect(x.C, spring.C, wall.W);",
    );
    let mut run = run(&[], &sections);
    advance(&mut run, 60.0);
    // 5 bar times 1e-4 m^3/rad are 50 N*m.
    close(value(&run, "x.angle"), 0.5, 1e-6);
    close(value(&run, "x.t"), -50.0, 1e-6);
    close(value(&run, "x.mass"), RHO * (5e5_f64 / BETA).exp() * (1e-5 + 0.5e-4), 1e-6);
}

/// Pressure at the closed end of a pipe with water that is suddenly connected to
/// a reservoir. Segments make a chain of masses and springs with known modes.
#[test]
fn pressure_waves_travel_through_segments() {
    let (length, segments, bore) = (100.0, 6_u32, 0.2_f64);
    let sections = bench(
        "    r = E.reservoir;
    x = E.pipe(length = {100, 'm'}, diameter = {20, 'cm'}, roughness = {0, 'm'}, ...
        segments = 6, inertia = true, p_start = {101825, 'Pa'});",
        "    connect(r.A, x.A);",
    );
    let mut run = run(&[], &sections);
    let speed = (BETA / RHO).sqrt();
    let count = f64::from(segments);
    let modes: Vec<(f64, f64)> = (0..segments)
        .map(|mode| {
            let angle = (f64::from(mode) + 0.5) * PI / count;
            let shape = |k: u32| ((f64::from(k) - 0.5) * angle).sin();
            let (sum, square) = (1..=segments)
                .fold((0.0, 0.0), |(sum, square), k| (sum + shape(k), square + shape(k).powi(2)));
            (2.0 * count * speed / length * (angle / 2.0).sin(), sum / square * shape(segments))
        })
        .collect();
    assert!((bore - 0.2).abs() < 1e-12);
    for step in 1..=8 {
        let time = 0.03 * f64::from(step);
        advance(&mut run, time);
        let expected: f64 =
            modes.iter().map(|(rate, size)| 500.0 * size * (rate * time).cos()).sum();
        let found = value(&run, "x.cell(6).p") - ATM;
        // Laminar friction takes away about 32*nu/bore^2 = 8e-4 of it per second,
        // and the density is not quite constant.
        assert!((found - expected).abs() < 1.0, "{time} s: {found} instead of {expected}");
    }
    // The slowest mode takes about the time of four passes of sound.
    close(2.0 * PI / modes[0].0, 4.0 * length / speed, 0.003);
}

/// A pump that turns back every second, in a loop with every kind of element.
#[test]
fn mass_closes_while_a_pump_reverses() {
    let sections = bench(
        "    tank = E.constant_volume_chamber(volume = {5, 'l'});
    far = E.constant_volume_chamber;
    pump = E.fixed_displacement_pump(displacement = {10, 'cm^3/rev'});
    drive = M.sources.angular_velocity;
    turn = foundation.signal.sources.sine(amp = {60, 'rad/s'}, frequency = {0.5, 'Hz'});
    ground = M.rotational.reference;
    pipe = E.pipe(segments = 2);
    valve = E.check_valve;
    hole = E.local_restriction;
    oil = foundation.isothermal_liquid.utilities.properties(air_fraction = 0.005);",
        "    connect(turn.y, drive.S);
    connect(drive.R, pump.R);
    connect(drive.C, pump.C, ground.W);
    connect(tank.A, pump.A, valve.B, hole.B, oil.A);
    connect(pump.B, pipe.A);
    connect(pipe.B, far.A, valve.A, hole.A);",
    );
    let mut run = run(&[], &sections);
    let mut meter = FluidMeter::new(run.model());
    let stores = ["tank", "far", "pipe.cell(1)", "pipe.cell(2)"];
    for part in stores {
        meter.stores(part, "mdot", &[&format!("{part}.mass")], |v| v[0]).unwrap();
    }
    meter.attach(&mut run).unwrap();
    let total =
        |run: &Simulator| stores.iter().map(|s| value(run, &format!("{s}.mass"))).sum::<f64>();
    advance(&mut run, 0.0);
    let before = total(&run);
    advance(&mut run, 0.5);
    assert!(value(&run, "pipe.rub(1).mdot") > 0.05);
    advance(&mut run, 1.5);
    assert!(value(&run, "pipe.rub(1).mdot") < -0.05);
    advance(&mut run, 6.0);
    close(total(&run), before, 1e-7);
    let report = meter.report(&run).unwrap();
    // The machine has no account of energy, because its liquid has none.
    assert!(report.open(&["drive"], 1e-5).is_empty(), "{report}");
    let moved = report.account("pump", "mdot").unwrap().exchanged;
    assert!(moved > 0.1 && report.at_junctions("mdot").abs() < 1e-9 * moved, "{report}");
}

#[test]
fn wrong_values_and_an_empty_cylinder_are_explained() {
    let build = |part: &str| {
        let parts = format!("    r = E.reservoir;\n    x = E.{part};");
        let sections = bench(&parts, "    connect(r.A, x.A);");
        try_run(&[], &sections).err().unwrap_or_default()
    };
    for (part, message) in [
        ("pipe(length = {0, 'm'})", "length must be greater than 0 m"),
        ("pipe(segments = 1.5)", "whole number"),
        ("local_restriction(area = {1, 'm^2'})", "below port_area"),
        ("check_valve(dp_crack = {9, 'bar'})", "below dp_open"),
        ("reservoir(p0 = {-1, 'Pa'})", "p0 must be greater than 0 Pa"),
    ] {
        let found = build(part);
        assert!(found.contains(message), "{part}: {found}");
    }
    let sections = bench(
        "    r = E.reservoir;
    x = E.translational_mechanical_converter;
    pull = M.sources.constant_velocity(v0 = {-10, 'mm/s'});
    wall = M.translational.reference;",
        "    connect(r.A, x.A);\n    connect(pull.R, x.R);\n    connect(pull.C, x.C, wall.V);",
    );
    let mut run = run(&[], &sections);
    let message = text(&run.advance(5.0).unwrap_err());
    assert!(
        message.contains("`x` requires") && message.contains("must stay above 0 m^3"),
        "{message}"
    );
    close(run.time(), 1.0, 1e-6);
}

/// Sensors, controlled sources and controlled reservoirs do what signals say.
#[test]
fn signals_drive_and_show_flows() {
    let sections = bench(
        "    a = E.controlled_reservoir;
    b = E.reservoir;
    up = foundation.signal.sources.constant(c = {2, 'bar'});
    q = foundation.signal.sources.constant(c = {0.2, 'l/s'});
    m = foundation.signal.sources.constant(c = {50, 'g/s'});
    dp = foundation.signal.sources.constant(c = {3, 'bar'});
    volume = S.volume_flow;
    mass = S.mass_flow;
    lift = S.pressure;
    c = E.constant_volume_chamber;
    line = E.flow_resistance;
    flow = foundation.isothermal_liquid.sensors.flow;
    gauge = foundation.isothermal_liquid.sensors.pressure;
    zero = E.reference;",
        "    connect(up.y, a.P);
    connect(q.y, volume.S);
    connect(m.y, mass.S);
    connect(dp.y, lift.S);
    connect(a.A, volume.A);
    connect(volume.B, flow.A);
    connect(flow.B, b.A);
    connect(a.A, mass.A);
    connect(mass.B, b.A);
    connect(b.A, lift.A);
    connect(lift.B, line.A);
    connect(line.B, c.A, gauge.A);
    connect(gauge.B, zero.A);",
    );
    let mut run = run(&[], &sections);
    advance(&mut run, 5.0);
    let rho = |p: f64| RHO * ((p - ATM) / BETA).exp();
    close(value(&run, "flow.M"), 2e-4 * rho(f64::midpoint(2e5, ATM)), 1e-9);
    close(value(&run, "flow.V"), 2e-4, 1e-4);
    close(value(&run, "mass.mdot"), 0.05, 1e-12);
    close(value(&run, "gauge.S"), ATM + 3e5, 1e-6);
}
