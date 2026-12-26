//! Energy accounts compared with closed forms.
#![allow(clippy::unwrap_used, clippy::many_single_char_names)]

mod common;

use common::{Kit, Outcome, close, domain, q, switched, text};
use rustscape_ir::{
    BinaryOp, ChartBuilder, ComponentBuilder, ComponentId, DomainBuilder, DomainId, Expr,
    FlowEnergy, Priority, Shape, UnaryOp,
};
use rustscape_results::{Audit, EnergyMeter, EnergyReport};
use rustscape_solve::{Method, Settings, Simulator};

fn measure(run: &mut Simulator, until: f64) -> EnergyReport {
    let meter = EnergyMeter::new(run.model());
    meter.attach(run).unwrap();
    run.advance(until).unwrap();
    meter.report(run).unwrap()
}

/// Checks supplied, stored and dissipated energy.
#[track_caller]
fn account(report: &EnergyReport, name: &str, expected: [f64; 3], tolerance: f64) {
    let account = report.account(name).unwrap();
    assert!(account.resolved, "`{name}` is not resolved");
    close(account.supplied, expected[0], tolerance);
    close(account.stored, expected[1], tolerance);
    close(account.dissipated, expected[2], tolerance);
}

/// Parts in series between a battery and the ground.
fn series(kit: &mut Kit, volts: f64, parts: &[(&str, ComponentId)]) -> ComponentId {
    let (battery, ground) = (kit.battery(volts), kit.ground(kit.electrical));
    let mut all = vec![("battery", battery), ("ground", ground)];
    all.extend(parts);
    let mut points = vec![format!("battery.p {}.p", parts[0].0)];
    points.extend(parts.windows(2).map(|pair| format!("{}.n {}.p", pair[0].0, pair[1].0)));
    points.push(format!("{}.n battery.n ground.p", parts[parts.len() - 1].0));
    let points: Vec<&str> = points.iter().map(String::as_str).collect();
    kit.assemble("Loop", &all, &points)
}

#[test]
fn a_capacitor_charged_through_a_resistor() {
    let (volts, ohms, farads, until) = (10.0, 50.0, 2e-3, 0.15);
    let mut kit = Kit::new();
    let (r, c) = (kit.resistor(ohms), kit.capacitor(farads, 0.0));
    let circuit = series(&mut kit, volts, &[("r", r), ("c", c)]);
    let report = measure(&mut kit.simulator(circuit, 1e-9), until);
    let decay = f64::exp(-until / (ohms * farads));
    let whole = farads * volts * volts;
    account(&report, "battery", [whole * (1.0 - decay), 0.0, 0.0], 1e-7);
    account(&report, "c", [0.0, whole / 2.0 * (1.0 - decay).powi(2), 0.0], 1e-7);
    account(&report, "r", [0.0, 0.0, whole / 2.0 * (1.0 - decay * decay)], 1e-7);
    close(report.imbalance(), 0.0, 1e-12);
    assert_eq!(report.left_out.len(), 0);
    let text = report.to_string();
    assert!(text.contains("dissipated/J") && text.contains("battery"), "{text}");
}

#[test]
fn an_oscillation_moves_energy_back_and_forth() {
    // x'' + 2 d x' + w^2 x = 0 with x = 0.3 at the start and at rest.
    let (mass, stiffness, damping, until) = (2.0, 50.0, 1.0, 3.0);
    let mut kit = Kit::new();
    let moving = kit.translational;
    let body = kit.add("Mass", |c| {
        let p = c.node("p", moving)?;
        let f = c.branch("f", "f", p, None)?;
        let v = c.variable("v", "m/s")?;
        c.initial(&v, q(0.0, "m/s"), Priority::High)?;
        c.equation(&v, c.across(p, "v")?)?;
        c.equation(f, q(mass, "kg") * v.der())
    });
    let spring = kit.dipole(moving, |c, v, f| {
        let x = c.variable("x", "m")?;
        c.initial(&x, q(0.3, "m"), Priority::High)?;
        c.equation(x.der(), v)?;
        c.equation(f, q(stiffness, "N/m") * x)
    });
    let damper = kit.dipole(moving, |c, v, f| c.equation(f, q(damping, "N*s/m") * v));
    let wall = kit.ground(moving);
    let id = kit.assemble(
        "Oscillator",
        &[("mass", body), ("spring", spring), ("damper", damper), ("wall", wall)],
        &["mass.p spring.p damper.p", "spring.n damper.n wall.p"],
    );
    let report = measure(&mut kit.simulator(id, 1e-9), until);
    let decay = damping / (2.0 * mass);
    let frequency = (stiffness / mass - decay * decay).sqrt();
    let (sin, cos) = (frequency * until).sin_cos();
    let size = 0.3 * f64::exp(-decay * until);
    let x = size * (cos + decay / frequency * sin);
    let v = -size * (stiffness / mass) / frequency * sin;
    let (kinetic, elastic) = (mass / 2.0 * v * v, stiffness / 2.0 * x * x);
    let start = stiffness / 2.0 * 0.09;
    account(&report, "mass", [0.0, kinetic, 0.0], 1e-6);
    account(&report, "spring", [0.0, elastic - start, 0.0], 1e-6);
    account(&report, "damper", [0.0, 0.0, start - kinetic - elastic], 1e-6);
    close(report.imbalance(), 0.0, 1e-10);
    // Much more passed through the ports than remained.
    assert!(report.account("spring").unwrap().exchanged > 2.0 * start);
}

#[test]
fn a_body_that_almost_stands_still_is_resolved() {
    // Powers near 1e-318 W have only a few digits left, which must not count as
    // a contradiction in the equations.
    let mut kit = Kit::new();
    let moving = kit.translational;
    let body = kit.add("Mass", |c| {
        let p = c.node("p", moving)?;
        let f = c.branch("f", "f", p, None)?;
        let v = c.variable("v", "m/s")?;
        c.initial(&v, q(1.234_567e-159, "m/s"), Priority::High)?;
        c.equation(&v, c.across(p, "v")?)?;
        c.equation(f, q(0.7, "kg") * v.der())
    });
    let damper = kit.dipole(moving, |c, v, f| c.equation(f, q(0.9, "N*s/m") * v));
    let wall = kit.ground(moving);
    let parts = [("mass", body), ("damper", damper), ("wall", wall)];
    let id = kit.assemble("Slow", &parts, &["mass.p damper.p", "damper.n wall.p"]);
    let report = measure(&mut kit.simulator(id, 1e-9), 1.0);
    assert!(report.account("mass").unwrap().resolved, "{report}");
}

/// Resistance, inductance, constant, inertia and friction of a motor.
const MOTOR: [f64; 5] = [0.8, 0.02, 0.15, 3e-3, 2e-3];

/// Adds the ports of a motor: `p` and `n` electrical and `shaft` rotational.
/// Returns the voltage, the current into `p`, the speed of the shaft and the
/// torque into it.
fn motor_ports(c: &mut ComponentBuilder, kit: [rustscape_ir::DomainId; 2]) -> Outcome<[Expr; 4]> {
    let (p, n) = (c.node("p", kit[0])?, c.node("n", kit[0])?);
    let shaft = c.node("shaft", kit[1])?;
    let i = c.branch("i", "i", p, Some(n))?;
    let t = c.branch("t", "t", shaft, None)?;
    let v = c.across(p, "v")? - c.across(n, "v")?;
    Ok([v, i, c.across(shaft, "w")?, t])
}

/// A motor in one component. `sign` is that of the torque of the current.
fn whole_motor(kit: &mut Kit, sign: f64) -> ComponentId {
    let [r, l, k, j, b] = MOTOR;
    let domains = [kit.electrical, kit.rotational];
    kit.add("Motor", |c| {
        let [v, i, across, t] = motor_ports(c, domains)?;
        let w = c.variable("w", "rad/s")?;
        c.initial(&w, q(0.0, "rad/s"), Priority::High)?;
        c.initial(&i, q(0.0, "A"), Priority::High)?;
        c.equation(&w, across)?;
        let back = q(k, "V*s/rad") * &w;
        c.equation(v, q(r, "Ohm") * &i + q(l, "H") * i.der() + back)?;
        let push = q(sign * k, "N*m/A") * &i;
        c.equation(t, q(j, "kg*m^2") * w.der() + q(b, "N*m*s/rad") * &w - push)
    })
}

/// The same motor made of one component for each effect.
fn motor_parts(kit: &mut Kit) -> ComponentId {
    let [r, l, k, j, b] = MOTOR;
    let (r, l) = (kit.resistor(r), kit.inductor(l));
    let domains = [kit.electrical, kit.rotational];
    let converter = kit.add("Converter", |c| {
        let [v, i, w, t] = motor_ports(c, domains)?;
        c.equation(v, q(k, "V*s/rad") * w)?;
        c.equation(t, -(q(k, "N*m/A") * i))
    });
    let rotor = kit.add("Rotor", |c| {
        let p = c.node("p", domains[1])?;
        let t = c.branch("t", "t", p, None)?;
        let w = c.variable("w", "rad/s")?;
        c.initial(&w, q(0.0, "rad/s"), Priority::High)?;
        c.equation(&w, c.across(p, "w")?)?;
        c.equation(t, q(j, "kg*m^2") * w.der())
    });
    let bearing = kit.add("Bearing", |c| {
        let p = c.node("p", domains[1])?;
        let t = c.branch("t", "t", p, None)?;
        c.equation(t, q(b, "N*m*s/rad") * c.across(p, "w")?)
    });
    kit.add("Motor", |c| {
        let (p, n) = (c.node("p", domains[0])?, c.node("n", domains[0])?);
        let shaft = c.node("shaft", domains[1])?;
        let (r, l) = (c.child("winding", r)?, c.child("coil", l)?);
        let converter = c.child("converter", converter)?;
        let (rotor, bearing) = (c.child("rotor", rotor)?, c.child("bearing", bearing)?);
        c.connect(p, c.port(r, "p")?)?;
        c.connect(c.port(r, "n")?, c.port(l, "p")?)?;
        c.connect(c.port(l, "n")?, c.port(converter, "p")?)?;
        c.connect(c.port(converter, "n")?, n)?;
        for part in [rotor, bearing] {
            c.connect(c.port(converter, "shaft")?, c.port(part, "p")?)?;
        }
        c.connect(c.port(converter, "shaft")?, shaft)
    })
}

/// A motor at a battery, driving a load with friction.
fn drive(kit: &mut Kit, motor: ComponentId) -> ComponentId {
    let (battery, ground) = (kit.battery(12.0), kit.ground(kit.electrical));
    let rotational = kit.rotational;
    let load = kit.add("Load", |c| {
        let p = c.node("p", rotational)?;
        let t = c.branch("t", "t", p, None)?;
        c.equation(t, q(1e-3, "N*m*s/rad") * c.across(p, "w")?)
    });
    kit.assemble(
        "Drive",
        &[("battery", battery), ("motor", motor), ("load", load), ("ground", ground)],
        &["battery.p motor.p", "motor.n battery.n ground.p", "motor.shaft load.p"],
    )
}

/// Current and speed of the drive at a time, and the integrals of their
/// squares, from the eigenvalues of `x' = A x + g`.
fn drive_solution(until: f64) -> [f64; 5] {
    let [r, l, k, j, b] = MOTOR;
    let b = b + 1e-3;
    let volts = 12.0;
    // i' = (V - R i - K w) / L and w' = (K i - b w) / J
    let end = [volts * b / (r * b + k * k), volts * k / (r * b + k * k)];
    let (trace, determinant) = (-r / l - b / j, (r * b + k * k) / (l * j));
    let root = (trace * trace / 4.0 - determinant).sqrt();
    let (p, s) = (trace / 2.0 + root, trace / 2.0 - root);
    // x = end + a e^pt + c e^st with x(0) = 0 and i'(0) = V / L, w'(0) = 0
    let slopes = [volts / l, 0.0];
    let parts = [0, 1].map(|n| {
        let a = (slopes[n] + s * end[n]) / (p - s);
        (end[n], a, -end[n] - a)
    });
    let value = |(e, a, c): (f64, f64, f64)| e + a * (p * until).exp() + c * (s * until).exp();
    let grow = |rate: f64| ((rate * until).exp() - 1.0) / rate;
    let square = |(e, a, c): (f64, f64, f64)| {
        e * e * until
            + a * a * grow(2.0 * p)
            + c * c * grow(2.0 * s)
            + 2.0 * (e * a * grow(p) + e * c * grow(s) + a * c * grow(p + s))
    };
    let charge = parts[0].0 * until + parts[0].1 * grow(p) + parts[0].2 * grow(s);
    [value(parts[0]), value(parts[1]), square(parts[0]), square(parts[1]), charge]
}

#[test]
fn the_accounts_of_a_motor_drive_close() {
    let [r, l, _, j, b] = MOTOR;
    let until = 0.4;
    let [i, w, heat, turn, charge] = drive_solution(until);
    let (coil, rotor) = (l / 2.0 * i * i, j / 2.0 * w * w);
    let supplied = 12.0 * charge;

    let mut kit = Kit::new();
    let motor = motor_parts(&mut kit);
    let id = drive(&mut kit, motor);
    let report = measure(&mut kit.simulator(id, 1e-9), until);
    let allowed = 1e-6 * supplied;
    account(&report, "battery", [supplied, 0.0, 0.0], allowed);
    account(&report, "motor.winding", [0.0, 0.0, r * heat], allowed);
    account(&report, "motor.coil", [0.0, coil, 0.0], allowed);
    account(&report, "motor.converter", [0.0, 0.0, 0.0], allowed);
    account(&report, "motor.rotor", [0.0, rotor, 0.0], allowed);
    account(&report, "motor.bearing", [0.0, 0.0, b * turn], allowed);
    account(&report, "load", [0.0, 0.0, 1e-3 * turn], allowed);
    close(report.imbalance(), 0.0, 1e-9);
    let motor = report.within("motor").unwrap();
    close(motor.stored, coil + rotor, allowed);
    close(motor.dissipated, r * heat + b * turn, allowed);

    // The split is found for the motor in one component as well.
    let motor = whole_motor(&mut kit, 1.0);
    let id = drive(&mut kit, motor);
    let report = measure(&mut kit.simulator(id, 1e-9), until);
    account(&report, "motor", [0.0, coil + rotor, r * heat + b * turn], allowed);
}

#[test]
fn a_reversed_sign_is_found() {
    let [r, l, _, j, b] = MOTOR;
    let mut kit = Kit::new();
    let audit = |kit: &Kit, id: ComponentId| {
        Audit::new(&kit.library, id)
            .source("battery")
            .stores("motor", &["motor.i", "motor.w"], move |x| {
                l / 2.0 * x[0] * x[0] + j / 2.0 * x[1] * x[1]
            })
            .dissipates("motor", &["motor.i", "motor.w"], move |x| {
                r * x[0] * x[0] + b * x[1] * x[1]
            })
            .run(0.05)
    };
    let motor = whole_motor(&mut kit, 1.0);
    let right = drive(&mut kit, motor);
    let report = audit(&kit, right).unwrap();
    assert!(report.account("motor").unwrap().mismatch.unwrap() < 1e-6);
    let motor = whole_motor(&mut kit, -1.0);
    let wrong = drive(&mut kit, motor);
    let message = text(&audit(&kit, wrong).unwrap_err());
    assert!(message.contains("`motor`") && message.contains("differs from the declared loss"));
    assert!(message.contains("energy.rs:"), "{message}");
    // Without any declaration, its losses hide the created energy at first.
    let plain = |id| Audit::new(&kit.library, id).source("battery");
    assert!(plain(wrong).run(0.05).is_ok());
    let message = text(&plain(wrong).run(0.4).unwrap_err());
    assert!(message.contains("`motor` created"), "{message}");
    let report = plain(right).run(0.4).unwrap();
    // The same circuit after it was expanded.
    let model = kit.library.flatten(right).unwrap();
    assert_eq!(Audit::of_model(&model).source("battery").run(0.4).unwrap(), report);
}

#[test]
fn a_store_with_a_reversed_sign_gives_away_energy_it_never_had() {
    let mut kit = Kit::new();
    let electrical = kit.electrical;
    let wrong = kit.dipole(electrical, |c, drop, i| {
        let v = c.variable("v", "V")?;
        c.initial(&v, q(0.0, "V"), Priority::High)?;
        c.equation(&v, drop)?;
        c.equation(i, -(q(1e-3, "F") * v.der()))
    });
    let r = kit.resistor(100.0);
    let circuit = series(&mut kit, 5.0, &[("r", r), ("c", wrong)]);
    let message = text(&Audit::new(&kit.library, circuit).source("battery").run(0.1).unwrap_err());
    assert!(message.contains("`c` gave away"), "{message}");

    // A capacitor that is charged at the start may do so.
    let (r, c) = (kit.resistor(100.0), kit.capacitor(1e-3, 5.0));
    let circuit = series(&mut kit, 0.0, &[("r", r), ("c", c)]);
    let audit = || Audit::new(&kit.library, circuit);
    assert!(text(&audit().run(0.1).unwrap_err()).contains("`c` gave away"));
    audit().charged("c", 0.5e-3 * 25.0).run(0.1).unwrap();
    let message = text(&audit().lossless("r").charged("c", 1.0).run(0.1).unwrap_err());
    assert!(message.contains("`r` lost"), "{message}");
    let message = text(&audit().source("batery").run(0.1).unwrap_err());
    assert!(message.contains("did you mean `battery`?"), "{message}");
}

#[test]
fn stored_energy_is_found_inside_mixed_components() {
    let mut kit = Kit::new();
    let electrical = kit.electrical;
    // A resistance, an inductance and a capacitor in one component.
    let mixed = kit.dipole(electrical, |c, drop, i| {
        let u = c.variable("u", "V")?;
        c.initial(&u, q(0.0, "V"), Priority::High)?;
        c.initial(&i, q(0.0, "A"), Priority::High)?;
        c.equation(q(1e-3, "F") * u.der(), &i)?;
        c.equation(drop, q(3.0, "Ohm") * &i + q(0.01, "H") * i.der() + u)
    });
    let source = kit.dipole(electrical, |c, v, i| {
        let wave = (Expr::time() * q(300.0, "1/s")).apply(UnaryOp::Sin);
        c.equation(v, q(20.0, "V") * wave - q(0.5, "Ohm") * i)
    });
    let ground = kit.ground(electrical);
    let id = kit.assemble(
        "Mixed",
        &[("source", source), ("load", mixed), ("ground", ground)],
        &["source.p load.p", "source.n load.n ground.p"],
    );
    let mut run = kit.simulator(id, 1e-9);
    let report = measure(&mut run, 0.05);
    let (u, i) = (run.value("load.u").unwrap(), run.value("load.flow").unwrap());
    let load = report.account("load").unwrap();
    close(load.stored, 0.5e-3 * u * u + 5e-3 * i * i, 1e-6);
    assert!(load.dissipated > 0.1 && load.gained < 1e-7);
}

#[test]
fn a_pendulum_stores_energy_of_position_and_motion() {
    let mut kit = Kit::new();
    let rotational = kit.rotational;
    let pendulum = kit.add("Pendulum", |c| {
        let p = c.node("p", rotational)?;
        let t = c.branch("t", "t", p, None)?;
        let (angle, w) = (c.variable("angle", "rad")?, c.variable("w", "rad/s")?);
        c.initial(&angle, q(1.0, "rad"), Priority::High)?;
        c.initial(&w, q(0.0, "rad/s"), Priority::High)?;
        c.equation(&w, c.across(p, "w")?)?;
        c.equation(angle.der(), &w)?;
        let weight = q(4.0, "N*m") * angle.apply(UnaryOp::Sin);
        c.equation(t, q(0.5, "kg*m^2") * w.der() + weight + q(0.1, "N*m*s/rad") * &w)
    });
    // Dry friction, smooth around zero.
    let brake = kit.add("Brake", |c| {
        let p = c.node("p", rotational)?;
        let t = c.branch("t", "t", p, None)?;
        let slip = (c.across(p, "w")? / q(0.01, "rad/s")).apply(UnaryOp::Tanh);
        c.equation(t, q(0.05, "N*m") * slip)
    });
    let id = kit.assemble("Swing", &[("body", pendulum), ("brake", brake)], &["body.p brake.p"]);
    let mut run = kit.simulator(id, 1e-9);
    let report = measure(&mut run, 2.0);
    let (angle, w) = (run.value("body.angle").unwrap(), run.value("body.w").unwrap());
    let stored = 0.25 * w * w + 4.0 * (1.0_f64.cos() - angle.cos());
    let body = report.account("body").unwrap();
    close(body.stored, stored, 1e-6);
    close(body.dissipated + report.account("brake").unwrap().dissipated, -stored, 1e-6);
}

#[test]
fn a_stop_that_damps_only_one_way_keeps_its_condition() {
    let mut kit = Kit::new();
    let moving = kit.translational;
    let body = kit.add("Mass", |c| {
        let p = c.node("p", moving)?;
        let f = c.branch("f", "f", p, None)?;
        let v = c.variable("v", "m/s")?;
        c.initial(&v, q(1.0, "m/s"), Priority::High)?;
        c.equation(&v, c.across(p, "v")?)?;
        c.equation(f, q(1.0, "kg") * v.der())
    });
    let stop = kit.add("Stop", |c| {
        let p = c.node("p", moving)?;
        let f = c.branch("f", "f", p, None)?;
        let v = c.across(p, "v")?;
        let x = c.variable("x", "m")?;
        c.initial(&x, q(0.0, "m"), Priority::High)?;
        c.equation(x.der(), &v)?;
        let inward = v.combine(BinaryOp::Greater, q(0.0, "m/s"));
        let damping = inward.select(q(2.0, "N*s/m") * &v, q(0.0, "N"));
        c.equation(f, q(100.0, "N/m") * x + damping)
    });
    let id = kit.assemble("Impact", &[("mass", body), ("stop", stop)], &["mass.p stop.p"]);
    let mut run = kit.simulator(id, 1e-9);
    let report = measure(&mut run, 0.25);
    let (x, v) = (run.value("stop.x").unwrap(), run.value("mass.v").unwrap());
    assert!(v < 0.0);
    account(&report, "stop", [0.0, 50.0 * x * x, 0.5 - 0.5 * v * v - 50.0 * x * x], 1e-6);
}

/// Two capacitors with a resistor between them inside one component.
fn hidden_loss(kit: &mut Kit) -> ComponentId {
    kit.dipole(kit.electrical, |c, drop, i| {
        let (a, b) = (c.variable("a", "V")?, c.variable("b", "V")?);
        c.initial(&a, q(0.0, "V"), Priority::High)?;
        c.initial(&b, q(0.0, "V"), Priority::High)?;
        let between = (&a - &b) / q(10.0, "Ohm");
        c.equation(&a, drop)?;
        c.equation(i, q(1e-3, "F") * a.der() + &between)?;
        c.equation(q(1e-3, "F") * b.der(), between)
    })
}

#[test]
fn what_cannot_be_split_is_said_so_and_can_be_declared() {
    let mut kit = Kit::new();
    let (r, c) = (kit.resistor(20.0), hidden_loss(&mut kit));
    let circuit = series(&mut kit, 5.0, &[("r", r), ("c", c)]);
    let mut run = kit.simulator(circuit, 1e-9);
    let report = measure(&mut run, 0.02);
    let own = report.account("c").unwrap();
    assert!(!own.resolved && own.unresolved > 1e-3 && own.stored == 0.0);
    close(own.unresolved, own.absorbed, 0.0);
    close(report.imbalance(), 0.0, 1e-12);

    let mut meter = EnergyMeter::new(run.model());
    meter.stores("c", &["c.a", "c.b"], |x| 0.5e-3 * (x[0] * x[0] + x[1] * x[1])).unwrap();
    meter.dissipates("c", &["c.a", "c.b"], |x| (x[0] - x[1]).powi(2) / 10.0).unwrap();
    let mut run = kit.simulator(circuit, 1e-9);
    meter.attach(&mut run).unwrap();
    run.advance(0.02).unwrap();
    let report = meter.report(&run).unwrap();
    let own = report.account("c").unwrap();
    assert!(own.resolved && own.dissipated > 1e-4 && own.mismatch.unwrap() < 1e-8);

    let error = meter.stores("c", &["c.aa"], |x| x[0]).unwrap_err().to_string();
    assert!(error.contains("did you mean `c.a`?"), "{error}");
    let error = meter.stores("d", &[], |_| 0.0).unwrap_err().to_string();
    assert!(error.contains("no port carries power into `d`"), "{error}");
}

/// A coil that says what it stores, `factor` times too much.
fn talking_coil(kit: &mut Kit, factor: f64) -> ComponentId {
    kit.dipole(kit.electrical, |c, drop, i| {
        let own = c.variable("own", "A")?;
        c.initial(&own, q(0.0, "A"), Priority::High)?;
        c.equation(&own, i)?;
        c.equation(drop, q(0.1, "H") * own.der() + q(2.0, "Ohm") * &own)?;
        c.stores(q(factor * 0.05, "H") * &own * &own)?;
        c.loses(q(2.0, "Ohm") * &own * &own)
    })
}

#[test]
fn a_component_can_say_what_it_stores() {
    for (factor, right) in [(1.0, true), (1.05, false), (0.95, false)] {
        let mut kit = Kit::new();
        let coil = talking_coil(&mut kit, factor);
        let circuit = series(&mut kit, 6.0, &[("coil", coil)]);
        let mut run = kit.simulator(circuit, 1e-9);
        let meter = EnergyMeter::new(run.model());
        // Nothing is known about a run that it does not measure.
        assert_eq!(text(&meter.doubts(&run)), "");
        meter.attach(&mut run).unwrap();
        run.advance(0.05).unwrap();
        let doubts = text(&meter.doubts(&run));
        assert_eq!(doubts.is_empty(), right, "{doubts}");
        // i = 3 A (1 - e^(-20 t))
        let current = 3.0 * (1.0 - f64::exp(-1.0));
        let report = meter.report(&run).unwrap();
        let own = report.account("coil").unwrap();
        close(own.stored, factor * 0.05 * current * current, 1e-7);
        assert_eq!(own.mismatch.unwrap() < 1e-8, right);
        // An audit is stricter, and a user can still overrule the component.
        let audit = || Audit::new(&kit.library, circuit).source("battery");
        assert_eq!(audit().run(0.05).is_ok(), right);
        let audit = audit().stores("coil", &["coil.own"], |x| 0.05 * x[0] * x[0]);
        audit.run(0.05).unwrap();
    }
}

/// A coil and a capacitor that exchange 0.5 uJ, with 5 periods in 1 ms.
/// `factor` is 1 if they say the truth about what they store.
fn swinging_circuit(factor: f64, settings: Settings) -> String {
    let mut kit = Kit::new();
    let coil = kit.dipole(kit.electrical, |c, drop, i| {
        let own = c.variable("own", "A")?;
        c.initial(&own, q(0.0, "A"), Priority::High)?;
        c.equation(&own, i)?;
        c.equation(drop, q(1e-3, "H") * own.der())?;
        c.stores(q(factor * 0.5e-3, "H") * &own * &own)?;
        c.loses(q(0.0, "W"))
    });
    let store = kit.dipole(kit.electrical, |c, drop, i| {
        let own = c.variable("own", "V")?;
        c.initial(&own, q(1.0, "V"), Priority::High)?;
        c.equation(&own, drop)?;
        c.equation(i, q(1e-6, "F") * own.der())?;
        c.stores(q(factor * 0.5e-6, "F") * &own * &own)?;
        c.loses(q(0.0, "W"))
    });
    let circuit = series(&mut kit, 0.0, &[("coil", coil), ("store", store)]);
    let mut run = kit.simulator_with(circuit, settings);
    let meter = EnergyMeter::new(run.model());
    meter.attach(&mut run).unwrap();
    run.advance(1e-3).unwrap();
    text(&meter.doubts(&run))
}

#[test]
fn errors_of_the_solver_are_no_reason_to_doubt_a_component() {
    let settings =
        |method, relative_tolerance| Settings { method, relative_tolerance, ..Settings::default() };
    let bdf = Settings::default().method;
    for method in [bdf, Method::Bdf { max_order: 2 }, Method::Trapezoidal, Method::BackwardEuler] {
        for tolerance in [1e-2, 1e-3, 1e-4, 1e-5] {
            let doubts = swinging_circuit(1.0, settings(method, tolerance));
            assert_eq!(doubts, "", "{method:?} {tolerance}");
        }
        for step in [2e-4, 2e-5, 2e-6] {
            let fixed = Settings { fixed_step: Some(step), ..settings(method, 1e-6) };
            assert_eq!(swinging_circuit(1.0, fixed), "", "{method:?} {step}");
        }
    }
    // Mistakes are found also with fixed steps, the smaller the shorter they are. One
    // period is 199 us.
    for (factor, step, method) in [
        (2.0, 2e-6, Method::BackwardEuler),
        (0.5, 2e-6, Method::BackwardEuler),
        (2.0, 2e-6, bdf),
        (1.05, 1e-7, Method::Trapezoidal),
    ] {
        let fixed = Settings { fixed_step: Some(step), ..settings(method, 1e-6) };
        let doubts = swinging_circuit(factor, fixed);
        let both = doubts.contains("`coil`") && doubts.contains("`store`");
        assert!(both, "{method:?} {factor} {step}: {doubts}");
    }
    // A mistake of 5 % is still found, and a large one also with a large tolerance.
    for (factor, tolerance) in [(1.05, 1e-6), (0.95, 1e-6), (2.0, 1e-3)] {
        let doubts = swinging_circuit(factor, settings(bdf, tolerance));
        assert!(doubts.contains("`coil`") && doubts.contains("`store`"), "{doubts}");
    }
}

/// Steps ten times as long as the time constant miss so much of the integral that the
/// charge would end below zero, where this store is not defined. It never gets there.
#[test]
fn a_store_need_not_be_defined_where_the_state_never_was() {
    let mut kit = Kit::new();
    let load = kit.resistor(1.0);
    let store = kit.dipole(kit.electrical, |c, drop, i| {
        let own = c.variable("own", "V")?;
        c.initial(&own, q(1.0, "V"), Priority::High)?;
        c.equation(&own, drop)?;
        c.equation(i, q(0.01, "F") * own.der())?;
        let root = (&own / q(1.0, "V")).apply(UnaryOp::Sqrt);
        let square = &root * &root;
        c.stores(q(0.005, "J") * &square * &square)?;
        c.loses(q(0.0, "W"))
    });
    let circuit = series(&mut kit, 0.0, &[("load", load), ("store", store)]);
    let fixed_step = Some(0.1);
    let settings = Settings { method: Method::BackwardEuler, fixed_step, ..Settings::default() };
    let mut run = kit.simulator_with(circuit, settings);
    let meter = EnergyMeter::new(run.model());
    meter.attach(&mut run).unwrap();
    run.advance(1.0).unwrap();
    assert_eq!(text(&meter.doubts(&run)), "");
    let own = meter.report(&run).unwrap().account("store").unwrap().clone();
    assert!((own.stored + 0.005).abs() < 1e-9 && own.mismatch.unwrap() > 1e-3, "{own:?}");
}

#[test]
fn an_open_division_of_a_flow_is_detected() {
    // Two resistors that meet at an inner capacitor: how the reversed current
    // divides is not determined.
    let mut kit = Kit::new();
    let electrical = kit.electrical;
    let tee = kit.add("Tee", |c| {
        let (p, n) = (c.node("p", electrical)?, c.node("n", electrical)?);
        let (a, b) = (c.branch("a", "i", p, None)?, c.branch("b", "i", n, None)?);
        let u = c.variable("u", "V")?;
        c.initial(&u, q(0.0, "V"), Priority::High)?;
        c.equation(c.across(p, "v")? - &u, q(5.0, "Ohm") * &a)?;
        c.equation(c.across(n, "v")? - &u, q(7.0, "Ohm") * &b)?;
        c.equation(q(1e-3, "F") * u.der(), a + b)
    });
    let circuit = series(&mut kit, 5.0, &[("tee", tee)]);
    let report = measure(&mut kit.simulator(circuit, 1e-8), 0.01);
    assert!(!report.account("tee").unwrap().resolved);
}

#[test]
fn flows_that_are_no_power_are_left_out() {
    let mut kit = Kit::new();
    let gas = domain(&mut kit.library, "gas", ["p", "Pa"], ["mdot", "kg/s"]);
    let heat = domain(&mut kit.library, "heat", ["T", "K"], ["Q", "W"]);
    let oil = domain(&mut kit.library, "oil", ["p", "Pa"], ["q", "m^3/s"]);
    let source = |kit: &mut Kit, domain, across: &str, through: &str, value: Expr| {
        kit.add("Source", |c| {
            let p = c.node("p", domain)?;
            c.branch("flow", through, p, None)?;
            c.equation(c.across(p, across)?, value)
        })
    };
    let leak = |kit: &mut Kit, domain, across: &str, through: &str, value: Expr| {
        kit.add("Leak", |c| {
            let p = c.node("p", domain)?;
            let flow = c.branch("flow", through, p, None)?;
            c.equation(value * flow, c.across(p, across)?)
        })
    };
    let parts = [
        ("compressor", source(&mut kit, gas, "p", "mdot", q(2e5, "Pa"))),
        ("pipe", leak(&mut kit, gas, "p", "mdot", q(1e6, "Pa*s/kg"))),
        ("heater", source(&mut kit, heat, "T", "Q", q(300.0, "K"))),
        ("window", leak(&mut kit, heat, "T", "Q", q(3.0, "K/W"))),
        ("pump", source(&mut kit, oil, "p", "q", q(1e5, "Pa"))),
        ("orifice", leak(&mut kit, oil, "p", "q", q(1e7, "Pa*s/m^3"))),
    ];
    let points = ["compressor.p pipe.p", "heater.p window.p", "pump.p orifice.p"];
    let id = kit.assemble("Plant", &parts, &points);
    let mut run = kit.simulator(id, 1e-8);
    let meter = EnergyMeter::new(run.model()).name_domains(&kit.library, id);
    meter.attach(&mut run).unwrap();
    run.advance(1.0).unwrap();
    let report = meter.report(&run).unwrap();
    account(&report, "pump", [1e3, 0.0, 0.0], 1e-6);
    account(&report, "orifice", [0.0, 0.0, 1e3], 1e-6);
    // 300 K over 3 K/W are 100 W. The window takes them out of the model.
    account(&report, "heater", [100.0, 0.0, 0.0], 1e-6);
    account(&report, "window", [0.0, 0.0, 100.0], 1e-6);
    assert_eq!(report.accounts.len(), 4);
    let names: Vec<&str> = report.left_out.iter().map(|l| l.domain.as_deref().unwrap()).collect();
    assert_eq!(names, ["gas"]);
    let text = report.to_string();
    let line = "domain `gas`: `mdot` in kg/s is not a power times `p` in Pa (at compressor.p)";
    assert!(text.contains(line), "{text}");
}

/// A flow of heat beside another flow hides its power only where matter flows: a warm
/// wire at 10 V and 2 ohm takes 50 W and 100 W of heat, but the enthalpy of a fluid is
/// in its energy flow.
#[test]
fn a_flow_of_heat_hides_only_what_a_fluid_carries() {
    for (across, through, resistance, power) in [
        (("v", "V"), ("i", "A"), q(2.0, "Ohm"), 150.0),
        (("u", "J/kg"), ("mdot", "kg/s"), q(2.0, "J*s/kg^2"), 100.0),
    ] {
        let mut kit = Kit::new();
        let mut warm = DomainBuilder::new(&kit.library, "warm");
        warm.across(across.0, across.1, Shape::SCALAR).unwrap();
        warm.across("T", "K", Shape::SCALAR).unwrap();
        warm.through(through.0, through.1, Shape::SCALAR).unwrap();
        warm.through("Q", "W", Shape::SCALAR).unwrap();
        let warm = warm.finish().unwrap();
        let warm = kit.library.add_domain(warm);
        let source = kit.add("Source", |c| {
            let p = c.node("p", warm)?;
            c.branch("flow", through.0, p, None)?;
            c.branch("heat", "Q", p, None)?;
            c.equation(c.across(p, across.0)?, q(10.0, across.1))?;
            c.equation(c.across(p, "T")?, q(300.0, "K"))
        });
        let load = kit.add("Load", |c| {
            let p = c.node("p", warm)?;
            let flow = c.branch("flow", through.0, p, None)?;
            let heat = c.branch("heat", "Q", p, None)?;
            c.equation(resistance * flow, c.across(p, across.0)?)?;
            c.equation(q(3.0, "K/W") * heat, c.across(p, "T")?)
        });
        let id = kit.assemble("Bench", &[("source", source), ("load", load)], &["source.p load.p"]);
        let report = measure(&mut kit.simulator(id, 1e-8), 1.0);
        account(&report, "source", [power, 0.0, 0.0], 1e-6);
        account(&report, "load", [0.0, 0.0, power], 1e-6);
        assert!(report.left_out.is_empty(), "{report}");
    }
}

#[test]
fn accounts_go_through_events_and_snapshots() {
    let mut kit = Kit::new();
    let circuit = switched(&mut kit);
    let mut run = kit.simulator(circuit, 1e-8);
    let meter = EnergyMeter::new(run.model());
    meter.attach(&mut run).unwrap();
    run.advance(0.5e-3).unwrap();
    let snapshot = run.snapshot();
    for _ in 0..2 {
        run.advance(2e-3).unwrap();
        // 10 W for 1 ms, then nothing.
        let report = meter.report(&run).unwrap();
        account(&report, "battery", [10e-3, 0.0, 0.0], 1e-8);
        close(report.within("load").unwrap().dissipated, 10e-3, 1e-8);
        run.restore(&snapshot).unwrap();
    }
    let mut other = kit.simulator(circuit, 1e-8);
    assert!(meter.report(&other).is_err());
    let resistor = kit.resistor(1.0);
    let loop_ = series(&mut kit, 1.0, &[("r", resistor)]);
    let error = EnergyMeter::new(kit.simulator(loop_, 1e-8).model()).attach(&mut other);
    assert!(error.unwrap_err().to_string().contains("another model"));
}

#[test]
fn measuring_does_not_change_the_run() {
    let mut kit = Kit::new();
    let motor = whole_motor(&mut kit, 1.0);
    let id = drive(&mut kit, motor);
    let mut plain = kit.simulator(id, 1e-6);
    plain.advance(0.3).unwrap();
    let mut measured = kit.simulator(id, 1e-6);
    measure(&mut measured, 0.3);
    assert_eq!(plain.trace(), measured.trace());
}

#[test]
fn the_energy_is_as_accurate_as_the_steps() {
    let until = 0.1;
    let decay = f64::exp(-until / 0.1);
    let exact = 1e-3 * 100.0 / 2.0 * (1.0 - decay * decay);
    let mut kit = Kit::new();
    let (r, c) = (kit.resistor(100.0), kit.capacitor(1e-3, 0.0));
    let circuit = series(&mut kit, 10.0, &[("r", r), ("c", c)]);
    let error = |method, steps: f64| {
        let fixed_step = Some(until / steps);
        let settings = Settings { method, fixed_step, ..Settings::default() };
        let report = measure(&mut kit.simulator_with(circuit, settings), until);
        (report.account("r").unwrap().dissipated - exact).abs()
    };
    let methods = [
        (Method::BackwardEuler, 1.0),
        (Method::Trapezoidal, 2.0),
        (Method::Bdf { max_order: 2 }, 2.0),
    ];
    for (method, order) in methods {
        let observed = (error(method, 50.0) / error(method, 200.0)).log2() / 2.0;
        assert!(observed > order - 0.3, "{method:?}: order {observed}");
    }
}

/// A mass of 2 kg that moves freely with a small friction outside. `force`
/// gets position and speed; the position is 0.3 m at the start, the speed
/// 1 m/s. Returns its account after 0.2 s with position and speed then.
fn moving_body(
    position_first: bool,
    force: impl Fn(&Expr, &Expr) -> Expr,
) -> (rustscape_results::EnergyAccount, f64, f64) {
    let mut kit = Kit::new();
    let moving = kit.translational;
    let body = kit.add("Body", |c| {
        let p = c.node("p", moving)?;
        let f = c.branch("f", "f", p, None)?;
        let early = if position_first { Some(c.variable("x", "m")?) } else { None };
        let v = c.variable("v", "m/s")?;
        let x = early.map_or_else(|| c.variable("x", "m"), Ok)?;
        c.initial(&x, q(0.3, "m"), Priority::High)?;
        c.initial(&v, q(1.0, "m/s"), Priority::High)?;
        c.equation(&v, c.across(p, "v")?)?;
        c.equation(x.der(), &v)?;
        c.equation(f, q(2.0, "kg") * v.der() + force(&x, &v))
    });
    let friction = kit.add("Friction", |c| {
        let p = c.node("p", moving)?;
        let f = c.branch("f", "f", p, None)?;
        c.equation(f, q(0.1, "N*s/m") * c.across(p, "v")?)
    });
    let parts = [("body", body), ("friction", friction)];
    let id = kit.assemble("Ride", &parts, &["body.p friction.p"]);
    let mut run = kit.simulator(id, 1e-9);
    let report = measure(&mut run, 0.2);
    let account = report.account("body").unwrap().clone();
    (account, run.value("body.x").unwrap(), run.value("body.v").unwrap())
}

#[test]
fn gravity_is_stored_whatever_is_declared_first() {
    for position_first in [true, false] {
        let (body, x, v) = moving_body(position_first, |_, _| q(9.0, "N"));
        assert!(body.resolved);
        close(body.stored, v * v - 1.0 + 9.0 * (x - 0.3), 1e-7);
        close(body.lost + body.gained, 0.0, 1e-7);
        // A force that is an even function of the position.
        let cosine = |x: &Expr, _: &Expr| q(9.0, "N") * (x * q(1.0, "1/m")).apply(UnaryOp::Cos);
        let (body, x, v) = moving_body(position_first, cosine);
        assert!(body.resolved);
        close(body.stored, v * v - 1.0 + 9.0 * (x.sin() - 0.3_f64.sin()), 1e-7);
    }
}

#[test]
fn a_loss_that_ignores_the_direction_is_not_taken_for_storage() {
    for position_first in [true, false] {
        let drag = |_: &Expr, v: &Expr| q(3.0, "N*s^2/m^2") * (v * v);
        let (body, ..) = moving_body(position_first, drag);
        assert!(!body.resolved && body.stored == 0.0, "{body:?}");
        close(body.unresolved, body.absorbed, 0.0);
        // Written with the direction, it is a loss.
        let drag = |_: &Expr, v: &Expr| q(3.0, "N*s^2/m^2") * (v * v.clone().apply(UnaryOp::Abs));
        let (body, _, v) = moving_body(position_first, drag);
        assert!(body.resolved && body.dissipated > 0.1);
        close(body.stored, v * v - 1.0, 1e-7);
    }
}

#[test]
fn a_magnet_whose_inductance_depends_on_position_is_resolved() {
    // Flux (20 mH - 1 H/m x) i, pulled by a spring and a damper outside.
    let mut kit = Kit::new();
    let (electrical, moving) = (kit.electrical, kit.translational);
    let magnet = kit.add("Magnet", |c| {
        let (p, rod) = (c.node("p", electrical)?, c.node("rod", moving)?);
        let i = c.branch("i", "i", p, None)?;
        let f = c.branch("f", "f", rod, None)?;
        let x = c.variable("x", "m")?;
        c.initial(&x, q(0.0, "m"), Priority::High)?;
        c.initial(&i, q(0.0, "A"), Priority::High)?;
        let v = c.across(rod, "v")?;
        c.equation(x.der(), &v)?;
        let inductance = q(0.02, "H") - q(1.0, "H/m") * &x;
        let motion = q(1.0, "H/m") * &v * &i;
        c.equation(c.across(p, "v")?, inductance * i.der() - motion + q(2.0, "Ohm") * &i)?;
        c.equation(f, q(0.5, "H/m") * &i * &i + q(100.0, "N/m") * x + q(5.0, "N*s/m") * v)
    });
    let source = kit.add("Source", |c| {
        let p = c.node("p", electrical)?;
        c.branch("i", "i", p, None)?;
        c.equation(c.across(p, "v")?, q(1.0, "V"))
    });
    let body = kit.add("Mass", |c| {
        let p = c.node("p", moving)?;
        let f = c.branch("f", "f", p, None)?;
        let v = c.variable("v", "m/s")?;
        c.initial(&v, q(0.0, "m/s"), Priority::High)?;
        c.equation(&v, c.across(p, "v")?)?;
        c.equation(f, q(0.1, "kg") * v.der())
    });
    let parts = [("magnet", magnet), ("source", source), ("mass", body)];
    let id = kit.assemble("Valve", &parts, &["magnet.p source.p", "magnet.rod mass.p"]);
    let mut run = kit.simulator(id, 1e-9);
    let report = measure(&mut run, 0.05);
    let (x, i) = (run.value("magnet.x").unwrap(), run.value("magnet.i").unwrap());
    let magnet = report.account("magnet").unwrap();
    assert!(magnet.resolved && x < 0.0);
    close(magnet.stored, 0.5 * (0.02 - x) * i * i + 50.0 * x * x, 1e-8);
    assert!(magnet.gained < 1e-9 && magnet.dissipated > 1e-3);
}

#[test]
fn a_declaration_that_is_not_a_number_fails_the_audit() {
    let mut kit = Kit::new();
    let r = kit.resistor(100.0);
    let circuit = series(&mut kit, 5.0, &[("r", r)]);
    let audit = || Audit::new(&kit.library, circuit).source("battery");
    let message = text(&audit().stores("r", &[], |_| f64::NAN).run(0.1).unwrap_err());
    assert!(message.contains("`r` is not finite"), "{message}");
    let message = text(&audit().dissipates("r", &[], |_| f64::NAN).run(0.1).unwrap_err());
    assert!(message.contains("differs from the declared loss"), "{message}");
}

#[test]
fn an_audit_without_any_power_is_an_error() {
    let mut kit = Kit::new();
    let gas = domain(&mut kit.library, "gas", ["p", "Pa"], ["mdot", "kg/s"]);
    let source = kit.add("Source", |c| {
        let p = c.node("p", gas)?;
        c.branch("flow", "mdot", p, None)?;
        c.equation(c.across(p, "p")?, q(2e5, "Pa"))
    });
    let id = kit.assemble("Tank", &[("source", source)], &[]);
    let message = text(&Audit::new(&kit.library, id).run(1.0).unwrap_err());
    assert!(message.contains("nothing was checked"), "{message}");
    assert!(message.contains("domain `gas`"), "{message}");
}

#[test]
fn a_report_needs_the_meter_that_measured() {
    let mut kit = Kit::new();
    let r = kit.resistor(1.0);
    let circuit = series(&mut kit, 1.0, &[("r", r)]);
    let mut run = kit.simulator(circuit, 1e-8);
    let mut meter = EnergyMeter::new(run.model());
    let other = meter.clone();
    meter.attach(&mut run).unwrap();
    meter.dissipates("r", &["r.flow"], |x| 5.0 * x[0]).unwrap();
    run.advance(1.0).unwrap();
    // The declaration came too late to be compared with anything.
    let error = meter.report(&run).unwrap_err();
    assert!(error.to_string().contains("not attached"), "{error}");
    assert!(other.report(&run).is_ok());

    // Totals of another meter do not come back with a snapshot.
    let snapshot = run.snapshot();
    meter.attach(&mut run).unwrap();
    run.restore(&snapshot).unwrap();
    assert!(meter.report(&run).is_err());
    run.advance(2.0).unwrap();
    assert!(meter.report(&run).is_err());
}

#[test]
fn a_subsystem_must_exist() {
    let mut kit = Kit::new();
    let circuit = switched(&mut kit);
    let report = measure(&mut kit.simulator(circuit, 1e-8), 0.5e-3);
    close(report.within("load").unwrap().dissipated, 5e-3, 1e-8);
    assert_eq!(report.within("load.a").unwrap().dissipated, report.accounts[2].dissipated);
    let error = report.within("laod.a").unwrap_err().to_string();
    assert!(error.contains("no port carries power into `laod.a`"), "{error}");
    let error = report.within("lod").unwrap_err().to_string();
    assert!(error.contains("did you mean `load`?"), "{error}");
    // The name of the model stands for everything.
    let whole = report.within("Switched").unwrap();
    assert_eq!(whole.exchanged.to_bits(), report.total().exchanged.to_bits());
}

#[test]
fn what_an_impact_destroys_is_dissipated() {
    let mut kit = Kit::new();
    let moving = kit.translational;
    let body = kit.add("Mass", |c| {
        let p = c.node("p", moving)?;
        let f = c.branch("f", "f", p, None)?;
        let v = c.variable("v", "m/s")?;
        c.initial(&v, q(3.0, "m/s"), Priority::High)?;
        c.equation(&v, c.across(p, "v")?)?;
        c.equation(f, q(2.0, "kg") * v.der())
    });
    // Its position is integrated but does not jump.
    let stop = kit.dipole(moving, |c, v, f| {
        let x = c.variable("x", "m")?;
        c.initial(&x, q(0.0, "m"), Priority::High)?;
        c.equation(x.der(), &v)?;
        let mut chart = ChartBuilder::new();
        let (free, held) = (chart.mode("free"), chart.mode("held"));
        chart.equation(free, f, q(0.0, "N"));
        chart.equation(held, v, q(0.0, "m/s"));
        chart.transition(free, held, x.combine(BinaryOp::GreaterEqual, q(1.5, "m")));
        c.chart("contact", &chart).map(|_| ())
    });
    let wall = kit.ground(moving);
    let id = kit.assemble(
        "Crash",
        &[("body", body), ("stop", stop), ("wall", wall)],
        &["body.p stop.p", "stop.n wall.p"],
    );
    let mut run = kit.simulator(id, 1e-9);
    let report = measure(&mut run, 1.0);
    assert!(run.warnings().is_empty(), "{}", text(run.warnings()));
    account(&report, "body", [0.0, -9.0, 0.0], 1e-7);
    account(&report, "stop", [0.0, 0.0, 9.0], 1e-7);
}

/// A domain that knows positions relates them to speeds at each connection,
/// outside of any component.
#[test]
fn equations_of_a_domain_belong_to_its_ports() {
    let mut kit = Kit::new();
    let mut line = DomainBuilder::new(&kit.library, "line");
    let x = line.across("x", "m", Shape::SCALAR).unwrap();
    let v = line.across("v", "m/s", Shape::SCALAR).unwrap();
    line.through("f", "N", Shape::SCALAR).unwrap();
    line.equation(v, x.der()).unwrap();
    let line = line.finish().unwrap();
    let line = kit.library.add_domain(line);
    let body = kit.add("Mass", |c| {
        let p = c.node("p", line)?;
        let f = c.branch("f", "f", p, None)?;
        let v = c.variable("v", "m/s")?;
        c.initial(&v, q(3.0, "m/s"), Priority::High)?;
        c.equation(&v, c.across(p, "v")?)?;
        c.equation(f, q(2.0, "kg") * v.der())
    });
    let spring = kit.add("Spring", |c| {
        let p = c.node("p", line)?;
        let f = c.branch("f", "f", p, None)?;
        let x = c.variable("x", "m")?;
        c.initial(&x, q(0.0, "m"), Priority::High)?;
        c.equation(&x, c.across(p, "x")?)?;
        c.equation(f, q(8.0, "N/m") * x)
    });
    let push = kit.add("Push", |c| {
        let p = c.node("p", line)?;
        let f = c.branch("f", "f", p, None)?;
        c.equation(f, q(-1.0, "N"))
    });
    let parts = [("body", body), ("spring", spring), ("push", push)];
    let id = kit.assemble("Swing", &parts, &["body.p spring.p push.p"]);
    let mut run = kit.simulator(id, 1e-10);
    let until = 0.4;
    let report = measure(&mut run, until);
    // x'' + 4 x = 1/2
    let (sin, cos) = f64::sin_cos(2.0 * until);
    let x = 1.5 * sin + 0.125 * (1.0 - cos);
    account(&report, "spring", [0.0, 4.0 * x * x, 0.0], 1e-6);
    account(&report, "body", [0.0, x - 4.0 * x * x, 0.0], 1e-6);
    // The source does not care about positions, so what it gives is not taken
    // out of a store.
    account(&report, "push", [x, 0.0, 0.0], 1e-6);
}

/// 10 V on 2 ohm warm a body of 25 J/K in a room of 300 K for 2 s. The heat is not lost in
/// the resistor, because the body gets it, and what the room gets is.
#[test]
fn heat_goes_on_through_thermal_ports() {
    let (volts, ohms, heat_capacity, resistance, until) = (10.0, 2.0, 25.0, 0.04, 2.0);
    let mut kit = Kit::new();
    let thermal = domain(&mut kit.library, "thermal", ["T", "K"], ["Q", "W"]);
    let electrical = kit.electrical;
    let resistor = kit.add("Resistor", |c| {
        let (p, n) = (c.node("p", electrical)?, c.node("n", electrical)?);
        let h = c.node("h", thermal)?;
        let i = c.branch("i", "i", p, Some(n))?;
        let heat = c.branch("heat", "Q", h, None)?;
        let v = c.across(p, "v")? - c.across(n, "v")?;
        c.equation(v.clone(), q(ohms, "Ohm") * i.clone())?;
        c.equation(heat, -(v * i))
    });
    let body = kit.add("Body", |c| {
        let h = c.node("h", thermal)?;
        let heat = c.branch("heat", "Q", h, None)?;
        let warmth = c.variable("T", "K")?;
        c.initial(&warmth, q(300.0, "K"), Priority::High)?;
        c.equation(&warmth, c.across(h, "T")?)?;
        c.equation(heat, q(heat_capacity, "J/K") * warmth.der())
    });
    let wall = kit.dipole(thermal, |c, drop, heat| c.equation(drop, q(resistance, "K/W") * heat));
    let room = kit.add("Room", |c| {
        let h = c.node("h", thermal)?;
        c.branch("heat", "Q", h, None)?;
        c.equation(c.across(h, "T")?, q(300.0, "K"))
    });
    let (battery, ground) = (kit.battery(volts), kit.ground(electrical));
    let parts = [
        ("battery", battery),
        ("ground", ground),
        ("r", resistor),
        ("body", body),
        ("wall", wall),
        ("room", room),
    ];
    let points = ["battery.p r.p", "battery.n r.n ground.p", "r.h body.h wall.p", "wall.n room.h"];
    let id = kit.assemble("Warm", &parts, &points);
    let mut run = kit.simulator(id, 1e-10);
    let report = measure(&mut run, until);
    // The body follows a law of first order with 1 s. The solver keeps 300 K to 1e-10, which
    // are 7.5e-7 J in the body.
    let power = volts * volts / ohms;
    let kept = power * resistance * heat_capacity * (1.0 - f64::exp(-until));
    let given = power * until - kept;
    let heat = |name: &str| report.account(name).unwrap().heat;
    account(&report, "battery", [power * until, 0.0, 0.0], 1e-6);
    account(&report, "r", [0.0; 3], 1e-6);
    close(heat("r"), power * until, 1e-6);
    account(&report, "body", [0.0, kept, 0.0], 1e-6);
    close(heat("body"), -kept, 1e-6);
    account(&report, "wall", [0.0; 3], 1e-6);
    close(heat("wall"), 0.0, 1e-6);
    account(&report, "room", [0.0, 0.0, given], 1e-6);
    close(heat("room"), -given, 1e-6);
    close(report.total().heat, 0.0, 1e-9);
    assert!(report.left_out.is_empty(), "{report}");
    assert!(report.to_string().contains("heat/J"), "{report}");
    // A declared loss contains the heat that leaves, as it does without a thermal port.
    for (factor, doubts) in [(1.0, 0), (0.9, 1)] {
        let mut run = kit.simulator(id, 1e-8);
        let mut meter = EnergyMeter::new(run.model());
        meter.stores("r", &[], |_| 0.0).unwrap();
        meter.dissipates("r", &["r.i"], move |x| factor * ohms * x[0] * x[0]).unwrap();
        meter.attach(&mut run).unwrap();
        run.advance(until).unwrap();
        assert_eq!(meter.doubts(&run).len(), doubts, "{factor}");
        account(&meter.report(&run).unwrap(), "r", [0.0; 3], 1e-5);
    }
    // The body may give away heat that it had at the start. The audit knows nothing of it
    // unless it is told how much there is.
    let audit = Audit::new(&kit.library, id).source("battery").source("room");
    assert!(audit.lossless("wall").lossless("body").lossless("r").run(until).is_ok());
}

/// The resistor with a thermal port that takes in the heat it should give off.
#[test]
fn heat_with_a_wrong_sign_is_found() {
    let mut kit = Kit::new();
    let thermal = domain(&mut kit.library, "thermal", ["T", "K"], ["Q", "W"]);
    let electrical = kit.electrical;
    let resistor = kit.add("Resistor", |c| {
        let (p, h) = (c.node("p", electrical)?, c.node("h", thermal)?);
        let i = c.branch("i", "i", p, None)?;
        let heat = c.branch("heat", "Q", h, None)?;
        c.equation(c.across(p, "v")?, q(2.0, "Ohm") * i.clone())?;
        c.equation(heat, c.across(p, "v")? * i)
    });
    let source = kit.add("Source", |c| {
        let p = c.node("p", electrical)?;
        c.branch("i", "i", p, None)?;
        c.equation(c.across(p, "v")?, q(10.0, "V"))
    });
    let room = kit.add("Room", |c| {
        let h = c.node("h", thermal)?;
        c.branch("heat", "Q", h, None)?;
        c.equation(c.across(h, "T")?, q(300.0, "K"))
    });
    let parts = [("r", resistor), ("source", source), ("room", room)];
    let id = kit.assemble("Wrong", &parts, &["source.p r.p", "room.h r.h"]);
    let audit = Audit::new(&kit.library, id).source("source").source("room").lossless("r");
    let message = text(&audit.run(1.0).unwrap_err());
    assert!(message.contains("`r` lost 1.0000e2 J"), "{message}");
}

/// A domain of magnetomotive force and flux, which says how it carries energy or not.
fn magnetic(kit: &mut Kit, energy: Option<FlowEnergy>) -> DomainId {
    let mut magnetic = DomainBuilder::new(&kit.library, "magnetic");
    magnetic.across("mmf", "A", Shape::SCALAR).unwrap();
    magnetic.through("phi", "Wb", Shape::SCALAR).unwrap();
    if let Some(energy) = energy {
        magnetic.carries("phi", energy).unwrap();
    }
    let magnetic = magnetic.finish().unwrap();
    kit.library.add_domain(magnetic)
}

/// A winding of 100 turns on a core of 1e6 A/Wb, with 0.5 ohm at 2 V.
fn core(kit: &mut Kit, energy: Option<FlowEnergy>, stated: bool) -> ComponentId {
    let magnetic = magnetic(kit, energy);
    let electrical = kit.electrical;
    let winding = kit.add("Winding", |c| {
        let (p, n) = (c.node("p", electrical)?, c.node("n", electrical)?);
        let (north, south) = (c.node("north", magnetic)?, c.node("south", magnetic)?);
        let i = c.branch("i", "i", p, Some(n))?;
        let phi = c.branch("phi", "phi", north, Some(south))?;
        c.initial(&phi, q(0.0, "Wb"), Priority::High)?;
        let force = c.across(north, "mmf")? - c.across(south, "mmf")?;
        c.equation(force, 100.0 * i)?;
        c.equation(c.across(p, "v")? - c.across(n, "v")?, -100.0 * phi.der())?;
        if stated {
            c.stores(q(0.0, "J"))?;
            c.loses(q(0.0, "W"))?;
        }
        Ok(())
    });
    let iron = kit.dipole(magnetic, |c, force, phi| {
        if stated {
            c.stores(force.clone() * phi.clone() / 2.0)?;
            c.loses(q(0.0, "W"))?;
        }
        c.equation(force, q(1e6, "A/Wb") * phi)
    });
    let (wire, battery) = (kit.resistor(0.5), kit.battery(2.0));
    let (ground, zero) = (kit.ground(electrical), kit.ground(magnetic));
    let parts = [
        ("wire", wire),
        ("battery", battery),
        ("ground", ground),
        ("winding", winding),
        ("iron", iron),
        ("zero", zero),
    ];
    let points = [
        "battery.p wire.p",
        "wire.n winding.p",
        "winding.n battery.n ground.p",
        "winding.north iron.p",
        "winding.south iron.n zero.p",
    ];
    kit.assemble("Core", &parts, &points)
}

/// The winding on the core is an inductor of n^2/R, 10 mH. After 30 ms its current has
/// risen for one and a half time constants.
#[test]
fn the_field_of_a_core_has_the_energy_of_an_inductor() {
    let mut kit = Kit::new();
    let id = core(&mut kit, Some(FlowEnergy::Rate), true);
    let mut run = kit.simulator(id, 1e-10);
    let meter = EnergyMeter::new(run.model());
    meter.attach(&mut run).unwrap();
    run.advance(0.03).unwrap();
    let report = meter.report(&run).unwrap();
    let (last, lag, inductance) = (4.0, 0.02, 0.01);
    let decay = f64::exp(-0.03 / lag);
    let current = last * (1.0 - decay);
    let field = inductance * current * current / 2.0;
    let charge = last * (0.03 - lag * (1.0 - decay));
    account(&report, "iron", [0.0, field, 0.0], 1e-8);
    account(&report, "winding", [0.0; 3], 1e-8);
    account(&report, "battery", [2.0 * charge, 0.0, 0.0], 1e-8);
    account(&report, "wire", [0.0, 0.0, 2.0 * charge - field], 1e-8);
    assert!(report.account("winding").unwrap().exchanged > field, "{report}");
    assert!(meter.doubts(&run).is_empty() && report.left_out.is_empty(), "{report}");
    // Without a statement, the equations do not tell what a core stores.
    let mut kit = Kit::new();
    let id = core(&mut kit, Some(FlowEnergy::Rate), false);
    let report = measure(&mut kit.simulator(id, 1e-10), 0.03);
    let iron = report.account("iron").unwrap();
    assert!(!iron.resolved && iron.stored == 0.0, "{report}");
    close(iron.absorbed, field, 1e-8);
}

/// Force times flux is an energy, but so is torque times angle, whose rate means nothing.
#[test]
fn only_the_domain_knows_that_a_rate_carries_energy() {
    let mut kit = Kit::new();
    let id = core(&mut kit, None, false);
    let report = measure(&mut kit.simulator(id, 1e-8), 0.03);
    let text = report.to_string();
    let hint = "`phi` in Wb is not a power times `mmf` in A, but an energy; the domain can say \
                `Energy = rate`";
    assert!(text.contains(hint), "{text}");
    assert!(!report.account("winding").unwrap().resolved && report.account("iron").is_err());
    // It can also say that there is nothing to count. Then nothing is left out.
    let mut kit = Kit::new();
    let id = core(&mut kit, Some(FlowEnergy::Nothing), false);
    let report = measure(&mut kit.simulator(id, 1e-8), 0.03);
    assert!(report.left_out.is_empty() && report.account("iron").is_err(), "{report}");
    // What it says must be possible.
    let library = rustscape_ir::Library::new();
    for energy in [FlowEnergy::Power, FlowEnergy::Product] {
        let mut wrong = DomainBuilder::new(&library, "magnetic");
        wrong.across("mmf", "A", Shape::SCALAR).unwrap();
        wrong.through("phi", "Wb", Shape::SCALAR).unwrap();
        wrong.carries("phi", energy).unwrap();
        let error = wrong.finish().unwrap_err();
        assert_eq!(error.code.as_deref(), Some("unit-mismatch"), "{error:?}");
    }
}

/// In a network that is scaled to rated voltages, the flow is in watts and its product with
/// the voltage is the power. Reactive power is none.
#[test]
fn a_scaled_network_keeps_its_products() {
    let mut kit = Kit::new();
    let scaled = domain(&mut kit.library, "scaled", ["v", "1"], ["i", "W"]);
    let reactive = domain(&mut kit.library, "reactive", ["v", "V"], ["reactive", "kvar"]);
    let source = kit.dipole(scaled, |c, v, _| c.equation(v, q(1.1, "1")));
    let load = kit.dipole(scaled, |c, v, i| c.equation(v, q(0.01, "1/W") * i));
    let ground = kit.ground(scaled);
    let other = kit.add("Other", |c| {
        let p = c.node("p", reactive)?;
        c.branch("flow", "reactive", p, None)?;
        c.equation(c.across(p, "v")?, q(1.0, "V"))
    });
    let parts = [("source", source), ("load", load), ("ground", ground), ("other", other)];
    let points = ["source.p load.p", "source.n load.n ground.p"];
    let id = kit.assemble("Scaled", &parts, &points);
    let report = measure(&mut kit.simulator(id, 1e-8), 2.0);
    let energy = 1.1 * 1.1 / 0.01 * 2.0;
    account(&report, "source", [energy, 0.0, 0.0], 1e-6);
    account(&report, "load", [0.0, 0.0, energy], 1e-6);
    assert_eq!(report.left_out.len(), 1, "{report}");
    assert_eq!(report.left_out[0].through, "reactive");
}
