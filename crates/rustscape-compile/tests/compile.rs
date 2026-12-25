//! Whole models through the compiler, checked against their own equations and
//! closed-form answers.
#![allow(clippy::unwrap_used, clippy::many_single_char_names)]

mod common;

use std::fmt::Write;
use std::sync::Arc;

use common::parts::{Electrical, Outcome, electrical};
use common::{Simulation, add, single};
use rustscape_compile::{Options, Point, compile};
use rustscape_ir::{
    Action, BinaryOp, ChartBuilder, ChildId, ComponentBuilder, ComponentId, Diagnostic,
    DomainBuilder, Expr, Library, Model, Operator, Priority, Shape, UnaryOp,
};

fn close(actual: f64, expected: f64, relative: f64) {
    assert!(
        (actual - expected).abs() <= relative * expected.abs().max(1e-12),
        "{actual} instead of {expected}"
    );
}

#[test]
fn arrays_that_would_fill_the_memory_are_refused() {
    for shape in [Shape::vector(2_000_001), Shape { rows: u32::MAX, columns: u32::MAX }] {
        let model = single(|c| {
            let x = c.array_variable("x", "1", shape)?;
            c.equation(&x, 1.0)
        });
        let errors = compile(&model, &Options::default()).unwrap_err();
        assert_eq!(errors[0].code.as_deref(), Some("too-large"));
        assert!(errors[0].to_string().contains(&format!("the largest is {shape}")));
    }
}

/// Connects children `(name, component, from, to)` between numbered points.
/// Point 0 is grounded.
fn circuit(e: &mut Electrical, parts: &[(&str, ComponentId, usize, usize)]) -> Model {
    let ground = e.ground;
    let id = add(&mut e.library, "Circuit", |c| {
        let g = c.child("ground", ground)?;
        let mut points: Vec<(usize, ChildId, &str)> = vec![(0, g, "p")];
        for &(name, component, from, to) in parts {
            let child = c.child(name, component)?;
            for (point, node) in [(from, "p"), (to, "n")] {
                if let Some(&(_, other, at)) = points.iter().find(|(p, ..)| *p == point) {
                    c.connect(c.port(other, at)?, c.port(child, node)?)?;
                } else {
                    points.push((point, child, node));
                }
            }
        }
        Ok(())
    });
    e.library.flatten(id).unwrap()
}

/// A two-terminal part with voltage `v` and current `i`.
fn two_terminal(
    e: &mut Electrical,
    name: &str,
    law: impl FnOnce(&mut ComponentBuilder, Expr, Expr) -> Outcome,
) -> ComponentId {
    let domain = e.domain;
    add(&mut e.library, name, |c| {
        let (p, n) = (c.node("p", domain)?, c.node("n", domain)?);
        let i = c.branch("i", "i", p, Some(n))?;
        let v = c.across(p, "v")? - c.across(n, "v")?;
        law(c, v, i)
    })
}

fn resistor(e: &mut Electrical, ohms: f64) -> ComponentId {
    two_terminal(e, "R", |c, v, i| {
        let r = c.parameter("R", ohms, "Ohm")?;
        c.equation(v, r * i)
    })
}

fn source(e: &mut Electrical, volts: f64) -> ComponentId {
    two_terminal(e, "V", |c, v, _| {
        let value = c.parameter("V", volts, "V")?;
        c.equation(v, value)
    })
}

fn inductor(e: &mut Electrical, henries: f64) -> ComponentId {
    two_terminal(e, "L", |c, v, i| {
        let l = c.parameter("L", henries, "H")?;
        c.equation(v, l * i.der())
    })
}

fn capacitor(e: &mut Electrical, farads: f64) -> ComponentId {
    two_terminal(e, "C", |c, v, i| {
        let value = c.parameter("C", farads, "F")?;
        let u = c.variable("u", "V")?;
        c.equation(&u, v)?;
        c.equation(i, value * u.der())
    })
}

/// Closed while `time` modulo one second lies between two moments.
fn switch(e: &mut Electrical, from: f64, to: f64) -> ComponentId {
    two_terminal(e, "Switch", |c, v, i| {
        let phase = Expr::time().combine(BinaryOp::Modulo, Expr::quantity(1.0, "s"));
        let after = phase.combine(BinaryOp::GreaterEqual, Expr::quantity(from, "s"));
        let before = phase.combine(BinaryOp::Less, Expr::quantity(to, "s"));
        let closed = after.combine(BinaryOp::And, before);
        c.equation(closed.select(v / Expr::quantity(1.0, "V"), i / Expr::quantity(1.0, "A")), 0.0)
    })
}

fn errors(model: &Model, options: &Options) -> Vec<Diagnostic> {
    let compiled = compile(model, options).unwrap();
    compiled.system(&compiled.mode(|_, _| true)).unwrap_err()
}

#[test]
fn broken_models_name_the_parts_involved() {
    let volts = |value| Expr::quantity(value, "V");
    let mut cases: Vec<(&str, Model, Vec<&str>)> = Vec::new();

    let e = &mut electrical().unwrap();
    let (five, six) = (source(e, 5.0), source(e, 6.0));
    let parts = [("a", five, 1, 0), ("b", six, 1, 0)];
    cases.push(("sources in parallel", circuit(e, &parts), vec!["`a`", "`b`", "a.V", "b.V"]));

    cases.push((
        "unconstrained variable",
        single(|c| {
            let (x, _) = (c.variable("x", "V")?, c.variable("loose", "V")?);
            c.equation(x, volts(1.0))
        }),
        vec!["no equation determines", "`loose`", "compile.rs"],
    ));

    cases.push((
        "set twice",
        single(|c| {
            let x = c.variable("x", "V")?;
            c.equation(&x, volts(1.0))?;
            c.equation(&x, volts(2.0))
        }),
        vec!["2 equations for only 1 unknowns: x", "x = 1", "x = 2"],
    ));

    let e = &mut electrical().unwrap();
    let amps = |e: &mut Electrical, value| {
        two_terminal(e, "I", |c, _, i| c.equation(i, Expr::quantity(value, "A")))
    };
    let (one, two) = (amps(e, 1.0), amps(e, 2.0));
    let parts = [("a", one, 0, 1), ("b", two, 1, 0)];
    cases.push(("current sources in series", circuit(e, &parts), vec!["`a`", "`b`", "a.i", "b.i"]));

    let e = &mut electrical().unwrap();
    let lawless = two_terminal(e, "Lawless", |_, _, _| Ok(()));
    let five = source(e, 5.0);
    let parts = [("s", five, 1, 0), ("part", lawless, 1, 0)];
    cases.push(("part without a law", circuit(e, &parts), vec!["unknowns have only", "part.i"]));

    let e = &mut electrical().unwrap();
    let five = source(e, 5.0);
    let parts = [("s", five, 0, 0)];
    cases.push(("shorted source", circuit(e, &parts), vec!["`s`", "contains no unknown"]));

    cases.push((
        "false statement",
        single(|c| {
            let x = c.variable("x", "1")?;
            c.equation(&x, 1.0)?;
            c.equation(1.0, 2.0)
        }),
        vec!["contains no unknown", "1 = 2"],
    ));

    cases.push((
        "repeated in disguise",
        single(|c| {
            let (x, y) = (c.variable("x", "1")?, c.variable("y", "1")?);
            c.equation(&x + &y, 3.0)?;
            c.equation(2.0 * &x + 2.0 * &y, 6.0)
        }),
        vec!["only repeats others", "2 * x + 2 * y = 6"],
    ));

    cases.push((
        "contradiction in disguise",
        single(|c| {
            let (x, y) = (c.variable("x", "1")?, c.variable("y", "1")?);
            c.equation(&x + &y, 3.0)?;
            c.equation(2.0 * &x + 2.0 * &y, 7.0)
        }),
        vec!["contradicts the others", "2 * x + 2 * y = 7"],
    ));

    cases.push((
        "states tied too often",
        single(|c| {
            let (x, y) = (c.variable("x", "1")?, c.variable("y", "1")?);
            c.equation(&x * &x + &y * &y, 1.0)?;
            c.equation(&x * &y, 0.25)?;
            c.equation(&x * &x * &x, &y)
        }),
        vec!["3 equations for only 2 unknowns: x, y"],
    ));

    assert_eq!(cases.len(), 10);
    for (name, model, parts) in cases {
        let messages = errors(&model, &Options::default());
        let text = messages.iter().map(ToString::to_string).collect::<Vec<_>>().join("\n");
        for part in parts {
            assert!(text.contains(part), "{name}: `{part}` missing from:\n{text}");
        }
    }
}

#[test]
fn eliminated_variables_are_recovered() {
    let e = &mut electrical().unwrap();
    let (s, r, k) = (source(e, 5.0), resistor(e, 1000.0), capacitor(e, 1e-6));
    let model = circuit(e, &[("s", s, 1, 0), ("r", r, 1, 2), ("c", k, 2, 0)]);
    let mut sim = Simulation::new(&model, &Options::default(), &[]);
    assert_eq!(sim.state_names(), ["c.u"]);
    let eliminated: Vec<String> =
        sim.system.eliminated().iter().map(|(id, _)| sim.system.name(*id)).collect();
    assert!(eliminated.contains(&"s.i".to_owned()), "{eliminated:?}");
    sim.run(2e-3, 1e-5);
    assert!(sim.original_error() < 1e-14, "{}", sim.original_error());
    let expected = 5.0 * (1.0 - (-2.0_f64).exp());
    close(sim.get("c.u"), expected, 1e-8);
    close(sim.get("s.i"), -(5.0 - expected) / 1000.0, 1e-8);
}

/// Four points with a resistor between every two, fed from one side. No
/// equation has few enough unknowns to be solved by simplification.
fn mesh(nonlinear: bool) -> Model {
    let e = &mut electrical().unwrap();
    let s = source(e, 10.0);
    let r: Vec<ComponentId> = (0..9).map(|k| resistor(e, 100.0 + 35.0 * f64::from(k))).collect();
    let last = if nonlinear {
        two_terminal(e, "Cubic", |c, v, i| {
            let k = c.parameter("k", 0.002, "A/V^3")?;
            c.equation(i, k * v.pow(3.0))
        })
    } else {
        resistor(e, 50.0)
    };
    let parts = [
        ("s", s, 1, 0),
        ("r1", r[0], 1, 2),
        ("r2", r[1], 1, 3),
        ("r3", r[2], 4, 0),
        ("r4", r[3], 5, 0),
        ("r5", r[4], 2, 3),
        ("r6", r[5], 2, 4),
        ("r7", r[6], 2, 5),
        ("r8", r[7], 3, 4),
        ("r9", r[8], 3, 5),
        ("m", last, 4, 5),
    ];
    circuit(e, &parts)
}

#[test]
fn long_chains_are_simplified_accurately() {
    // Sources at either end, so that a wrong order of elimination would
    // multiply rounding errors at every joint in one of the two.
    for from_start in [true, false] {
        let e = &mut electrical().unwrap();
        let (s, r, shunt) = (source(e, 5.0), resistor(e, 1000.0), resistor(e, 2000.0));
        let names: Vec<String> = (0..200).map(|k| format!("r{k}")).collect();
        let shunts: Vec<String> = (0..200).map(|k| format!("q{k}")).collect();
        let mut parts = vec![("s", s, if from_start { 1 } else { 201 }, 0)];
        for k in 0..200 {
            parts.push((&names[k], r, k + 1, k + 2));
            parts.push((&shunts[k], shunt, if from_start { k + 2 } else { k + 1 }, 0));
        }
        let sim = Simulation::new(&circuit(e, &parts), &Options::default(), &[]);
        assert!(sim.original_error() < 1e-12, "{}", sim.original_error());
        // An endless chain of these has a resistance of 2 kOhm, and half of
        // the voltage remains after each section.
        close(sim.get("s.i"), -0.0025, 1e-12);
        let ten = if from_start { "q9.i" } else { "q190.i" };
        close(sim.get(ten), 0.0025 / 1024.0, 1e-10);
    }
}

#[test]
fn torn_loops_have_the_same_solution() {
    for nonlinear in [false, true] {
        let model = mesh(nonlinear);
        let torn = Simulation::new(&model, &Options::default(), &[]);
        let whole = Simulation::new(&model, &Options { tearing: false, ..Options::default() }, &[]);
        let size = |sim: &Simulation| -> usize {
            sim.system.blocks().iter().map(|b| b.iterated.len()).sum()
        };
        assert!(size(&torn) < size(&whole), "{} and {}", size(&torn), size(&whole));
        for variable in &model.variables {
            let (a, b) = (torn.get(&variable.name), whole.get(&variable.name));
            assert!((a - b).abs() <= 1e-9 * b.abs().max(1e-3), "{}: {a} and {b}", variable.name);
        }
        assert!(torn.original_error() < 1e-9, "{}", torn.original_error());
    }
}

#[test]
fn capacitors_in_parallel_share_one_state() {
    let e = &mut electrical().unwrap();
    let (s, r) = (source(e, 5.0), resistor(e, 1000.0));
    let (a, b) = (capacitor(e, 1e-6), capacitor(e, 3e-6));
    let parts = [("s", s, 1, 0), ("r", r, 1, 2), ("a", a, 2, 0), ("b", b, 2, 0)];
    let model = circuit(e, &parts);
    let mut sim = Simulation::new(&model, &Options::default(), &[]);
    assert_eq!(sim.state_names().len(), 1);
    sim.run(4e-3, 2e-5);
    close(sim.get("a.u"), 5.0 * (1.0 - (-1.0_f64).exp()), 1e-8);
    close(sim.get("b.i"), 3.0 * sim.get("a.i"), 1e-10);
    assert!(sim.original_error() < 1e-12);
}

#[test]
fn capacitor_loop_needs_differentiation() {
    // Two capacitors in series across a third: three voltages, two states.
    let e = &mut electrical().unwrap();
    let (s, r, load) = (source(e, 5.0), resistor(e, 1000.0), resistor(e, 1000.0));
    let k = capacitor(e, 1e-6);
    let parts = [
        ("s", s, 1, 0),
        ("r", r, 1, 2),
        ("x", k, 2, 3),
        ("y", k, 3, 0),
        ("z", k, 2, 0),
        ("load", load, 3, 0),
    ];
    let model = circuit(e, &parts);
    let mut sim = Simulation::new(&model, &Options::default(), &[]);
    assert_eq!(sim.state_names().len(), 2);
    sim.run(1e-3, 1e-5);
    assert!(sim.original_error() < 1e-12);
    // Long after switching on, no current flows and the load holds no voltage.
    sim.run(40e-3, 5e-5);
    close(sim.get("x.u"), 5.0, 1e-4);
    assert!(sim.get("y.u").abs() < 1e-3);
}

#[test]
fn inductors_in_series_share_one_state() {
    let e = &mut electrical().unwrap();
    let (s, r) = (source(e, 5.0), resistor(e, 100.0));
    let (a, b) = (inductor(e, 0.1), inductor(e, 0.3));
    let parts = [("s", s, 1, 0), ("r", r, 1, 2), ("a", a, 2, 3), ("b", b, 3, 0)];
    let model = circuit(e, &parts);
    let mut sim = Simulation::new(&model, &Options::default(), &[]);
    assert_eq!(sim.state_names().len(), 1);
    sim.run(4e-3, 2e-5);
    close(sim.get("a.i"), 0.05 * (1.0 - (-1.0_f64).exp()), 1e-8);
    assert!(sim.original_error() < 1e-12);
}

#[test]
fn geared_inertias_move_as_one() {
    let mut library = Library::new();
    let mut d = DomainBuilder::new(&library, "rotational");
    d.across("w", "rad/s", Shape::SCALAR).unwrap();
    d.through("t", "N*m", Shape::SCALAR).unwrap();
    let domain = d.finish().unwrap();
    let domain = library.add_domain(domain);
    let inertia = add(&mut library, "Inertia", |c| {
        let a = c.node("a", domain)?;
        let t = c.branch("t", "t", a, None)?;
        let j = c.parameter("J", 1.0, "kg*m^2")?;
        c.equation(t, j * c.across(a, "w")?.der())
    });
    let gear = add(&mut library, "Gear", |c| {
        let (a, b) = (c.node("a", domain)?, c.node("b", domain)?);
        let (ta, tb) = (c.branch("ta", "t", a, None)?, c.branch("tb", "t", b, None)?);
        let ratio = c.parameter("ratio", 4.0, "1")?;
        c.equation(c.across(a, "w")?, &ratio * c.across(b, "w")?)?;
        c.equation(tb, -ratio * ta)
    });
    let torque = add(&mut library, "Torque", |c| {
        let a = c.node("a", domain)?;
        let t = c.branch("t", "t", a, None)?;
        c.equation(t, Expr::quantity(-2.0, "N*m"))
    });
    let train = add(&mut library, "Train", |c| {
        let (m, g) = (c.child("motor", inertia)?, c.child("gear", gear)?);
        let (l, t) = (c.child("load", inertia)?, c.child("torque", torque)?);
        c.set(m, "J", Expr::quantity(0.5, "kg*m^2"))?;
        c.set(l, "J", Expr::quantity(3.0, "kg*m^2"))?;
        c.connect(c.port(t, "a")?, c.port(m, "a")?)?;
        c.connect(c.port(m, "a")?, c.port(g, "a")?)?;
        c.connect(c.port(g, "b")?, c.port(l, "a")?)
    });
    let model = library.flatten(train).unwrap();
    let mut sim = Simulation::new(&model, &Options::default(), &[]);
    assert_eq!(sim.state_names().len(), 1);
    sim.run(2.0, 0.1);
    // The load sees the torque times the ratio, and its own inertia plus that
    // of the motor times the ratio squared.
    close(sim.get("gear.b.w"), 2.0 * 2.0 * 4.0 / (3.0 + 16.0 * 0.5), 1e-10);
    assert!(sim.original_error() < 1e-12);
}

fn pendulum() -> Model {
    single(|c| {
        let length = c.parameter("L", 1.0, "m")?;
        let (x, y) = (c.variable("x", "m")?, c.variable("y", "m")?);
        let (vx, vy) = (c.variable("vx", "m/s")?, c.variable("vy", "m/s")?);
        let pull = c.variable("pull", "1/s^2")?;
        c.equation(x.der(), &vx)?;
        c.equation(y.der(), &vy)?;
        c.equation(vx.der(), -&pull * &x)?;
        c.equation(vy.der(), -pull * &y - Expr::quantity(9.81, "m/s^2"))?;
        c.equation(x.pow(2.0) + y.pow(2.0), length.pow(2.0))
    })
}

#[test]
fn systems_are_freed_with_their_model() {
    let model = pendulum();
    let mut sim = Simulation::new(&model, &Options::default(), &[("x", 1.0), ("y", 0.0)]);
    let first = Arc::downgrade(&sim.system);
    while sim.reselections < 2 {
        sim.step(0.005);
        assert!(sim.time < 10.0, "the states never changed");
    }
    let last = Arc::downgrade(&sim.system);
    // The same choice gives the same system again as long as the model exists.
    let Simulation { compiled, system, values, .. } = sim;
    assert!(first.upgrade().is_some());
    drop(compiled);
    // A system can be used without it.
    let point = Point { time: 0.0, symbols: &values, parameters: &[1.0], host: None };
    assert!(system.reselect(&point).is_ok());
    drop(system);
    assert_eq!((first.strong_count(), last.strong_count()), (0, 0));
}

#[test]
fn pendulum_keeps_its_length_over_100_swings() {
    const STEP: f64 = 0.005;
    let model = pendulum();
    let mut sim = Simulation::new(&model, &Options::default(), &[("x", 1.0), ("y", 0.0)]);
    assert_eq!(sim.state_names().len(), 2);
    let (mut worst, mut crossings, mut before) = (0.0_f64, 0, sim.get("x"));
    while crossings < 200 {
        sim.step(STEP);
        let (x, y) = (sim.get("x"), sim.get("y"));
        worst = worst.max((x.hypot(y) - 1.0).abs());
        crossings += usize::from(x * before < 0.0);
        before = x;
        assert!(sim.time < 300.0, "only {crossings} crossings");
    }
    assert!(worst < 1e-6, "{worst}");
    // Both coordinates must take turns as the state.
    assert!(sim.reselections > 100, "{}", sim.reselections);
    // Released level, the period is 2 pi sqrt(L/g) times 1.18034. The first
    // crossing comes after a quarter of it.
    close(sim.time, 99.75 * 2.0 * std::f64::consts::PI * (1.0_f64 / 9.81).sqrt() * 1.180_34, 1e-4);
    let energy = f64::midpoint(sim.get("vx").powi(2), sim.get("vy").powi(2)) + 9.81 * sim.get("y");
    assert!(energy.abs() < 0.005, "{energy}");
    assert!(sim.original_error() < 1e-8, "{}", sim.original_error());
}

#[test]
fn projection_crosses_a_point_without_valid_states() {
    // A bead on crossed wires, x^2 = y^2. Where they cross, the constraint has
    // no slope, so neither coordinate can be computed from the other.
    let model = single(|c| {
        let (x, y) = (c.variable("x", "1")?, c.variable("y", "1")?);
        let pull = c.variable("pull", "1/s^2")?;
        let (vx, vy) = (c.variable("vx", "1/s")?, c.variable("vy", "1/s")?);
        c.equation(x.der(), &vx)?;
        c.equation(y.der(), &vy)?;
        c.equation(vx.der(), Expr::quantity(1.0, "1/s^2") + &pull * &x)?;
        c.equation(vy.der(), -pull * &y)?;
        c.equation(x.pow(2.0), y.pow(2.0))
    });
    let start = [("x", -1.0), ("y", -1.0), ("der(x)", 1.0), ("der(y)", 1.0)];
    for step in [1e-3, 1e-2] {
        let mut sim = Simulation::new(&model, &Options::default(), &start);
        assert!(!sim.is_projecting());
        let mut projected = 0;
        while sim.time < 2.0 - 0.5 * step {
            sim.step(step);
            projected += usize::from(sim.is_projecting());
        }
        assert!(projected > 5 && !sim.is_projecting(), "{projected}");
        // Half the pull accelerates each coordinate: x = -1 + t + t^2/4.
        close(sim.get("x"), 2.0, 1e-9);
        close(sim.get("y"), 2.0, 1e-9);
    }
}

#[test]
fn parallel_switches_share_current() {
    let e = &mut electrical().unwrap();
    let (s, r, k) = (source(e, 5.0), resistor(e, 10.0), switch(e, 0.0, 0.5));
    let parts = [("s", s, 1, 0), ("r", r, 1, 2), ("a", k, 2, 0), ("b", k, 2, 0)];
    let model = circuit(e, &parts);
    let sim = Simulation::new(&model, &Options::default(), &[]);
    close(sim.get("a.i"), 0.25, 1e-12);
    close(sim.get("b.i"), 0.25, 1e-12);
    assert!(sim.original_error() < 1e-12);
    let note = sim.system.notes()[0].to_string();
    assert!(note.starts_with("note") && note.contains("a.i") && note.contains("b.i"), "{note}");

    let strict = Options { share_flows: false, ..Options::default() };
    let text = errors(&model, &strict)[0].to_string();
    assert!(text.starts_with("error") && text.contains("a.i, b.i"), "{text}");
}

/// Neither end of the switches is at a fixed voltage, so the rates of both
/// capacitors stand next to the currents that are open.
#[test]
fn parallel_switches_between_capacitors_share_current() {
    let e = &mut electrical().unwrap();
    let (s, r, k) = (source(e, 5.0), resistor(e, 10.0), switch(e, 0.0, 1e3));
    let (left, right) = (capacitor(e, 1.0), capacitor(e, 3.0));
    let parts = [
        ("s", s, 1, 0),
        ("r", r, 1, 2),
        ("left", left, 2, 0),
        ("a", k, 2, 3),
        ("b", k, 2, 3),
        ("right", right, 3, 0),
    ];
    let sim = Simulation::new(&circuit(e, &parts), &Options::default(), &[]);
    // 0.5 A flow into 4 F, three quarters of them through the switches.
    close(sim.get("a.i"), 0.1875, 1e-12);
    close(sim.get("b.i"), 0.1875, 1e-12);
    assert!(sim.original_error() < 1e-12);
    let note = sim.system.notes()[0].to_string();
    assert!(note.contains("a.i") && note.contains("b.i"), "{note}");
}

#[test]
fn only_reached_modes_are_analysed() {
    // Two switches that take turns: four modes exist, two occur.
    let e = &mut electrical().unwrap();
    let (s, r) = (source(e, 5.0), resistor(e, 10.0));
    let (high, low) = (switch(e, 0.0, 0.3), switch(e, 0.3, 1.0));
    let l = inductor(e, 1.0);
    let parts =
        [("s", s, 1, 0), ("high", high, 1, 2), ("low", low, 2, 0), ("l", l, 2, 3), ("r", r, 3, 0)];
    let model = circuit(e, &parts);
    let mut sim = Simulation::new(&model, &Options::default(), &[]);
    assert_eq!(sim.compiled.conditions().len(), 2);
    assert_eq!(sim.compiled.modes_analysed(), 1);
    for tick in 0..300 {
        sim.time = f64::from(tick) * 0.01 + 1e-9;
        sim.update_mode();
        sim.step(0.01 - 2e-9);
    }
    assert_eq!(sim.compiled.modes_analysed(), 2);
    // Settled: during each low part the current decays with L/R = 0.1 s.
    let top = 0.5 * (1.0 - (-3.0_f64).exp()) / (1.0 - (-10.0_f64).exp());
    close(sim.get("l.i"), top * (-7.0_f64).exp(), 1e-3);
}

#[test]
fn adjustable_parameters_need_no_new_analysis() {
    let e = &mut electrical().unwrap();
    let (s, r, load) = (source(e, 5.0), resistor(e, 1000.0), resistor(e, 1000.0));
    let model = circuit(e, &[("s", s, 1, 0), ("r", r, 1, 2), ("load", load, 2, 0)]);
    let options = Options { adjustable: vec!["load.R".to_owned()], ..Options::default() };
    let mut sim = Simulation::new(&model, &options, &[]);
    assert_eq!(sim.compiled.adjustable(), [("load.R".to_owned(), 1000.0)]);
    for step in 1..=100 {
        let ohms = 50.0 * f64::from(step);
        sim.parameters[0] = ohms;
        sim.update_mode();
        sim.solve();
        close(sim.get("load.i"), 5.0 / (1000.0 + ohms), 1e-10);
        assert!(sim.original_error() < 1e-9);
    }
    assert_eq!(sim.compiled.modes_analysed(), 1);

    let unknown = Options { adjustable: vec!["load.Q".to_owned()], ..Options::default() };
    assert!(compile(&model, &unknown).unwrap_err()[0].to_string().contains("`load.Q`"));
}

#[test]
fn each_mode_of_a_chart_has_its_own_system() {
    let model = single(|c| {
        let (a, b) = (c.variable("a", "1")?, c.variable("b", "1")?);
        let second = Expr::quantity(1.0, "s");
        c.equation(a.der() * &second, 1.0)?;
        let mut chart = ChartBuilder::new();
        let (free, tied) = (chart.mode("free"), chart.mode("tied"));
        chart.equation(free, b.der() * &second, 2.0);
        chart.equation(tied, &a, &b);
        chart.transition(free, tied, a.combine(BinaryOp::Greater, 1.0));
        chart.transition(tied, free, a.combine(BinaryOp::Greater, 2.0));
        c.chart("link", &chart).map(|_| ())
    });
    let compiled = compile(&model, &Options::default()).unwrap();
    for (free, states, line) in [(true, 2, "`b`"), (false, 1, "`a`")] {
        let mode = compiled.mode(|_, _| free);
        assert_eq!(compiled.active_modes(&mode), [usize::from(!free)]);
        let statistics = compiled.system(&mode).unwrap().statistics();
        assert_eq!(statistics.states.len(), states, "{line}");
        let names: Vec<&str> = statistics.conditions.iter().map(|e| e.name.as_str()).collect();
        assert_eq!(names, ["free -> tied in link", "tied -> free in link"]);
    }
}

#[test]
fn structural_parameters_cannot_be_adjustable() {
    let model = single(|c| {
        let half = c.parameter("half", 2.0, "1")?;
        c.structural_parameter("count", 3.0, "1")?;
        c.derived_parameter("other", "1", half)?;
        let x = c.variable("x", "1")?;
        c.equation(x, 1.0)
    });
    let options = |name: &str| Options { adjustable: vec![name.to_owned()], ..Options::default() };
    let text = compile(&model, &options("count")).unwrap_err()[0].to_string();
    assert!(text.contains("`count` cannot be adjustable") && text.contains("shape"), "{text}");
    assert!(compile(&model, &options("half")).is_ok());
}

#[test]
fn systems_are_shared_while_used_and_released_afterwards() {
    let mut sim = Simulation::new(&pendulum(), &Options::default(), &[("x", 1.0), ("y", 0.0)]);
    let mut used = vec![Arc::clone(&sim.system)];
    for _ in 0..2000 {
        sim.step(0.01);
        if !used.iter().any(|own| Arc::ptr_eq(own, &sim.system)) {
            used.push(Arc::clone(&sim.system));
        }
    }
    // It returns to the same few objects, one for each choice of states.
    assert!(sim.reselections > 5, "{}", sim.reselections);
    assert!((2..=3).contains(&used.len()), "{}", used.len());
    let watched: Vec<_> = used.iter().map(Arc::downgrade).collect();
    drop((used, sim));
    for system in watched {
        assert!(system.upgrade().is_none(), "a system is still in memory");
    }
}

#[test]
fn compiling_twice_gives_the_same_system() {
    let models = [mesh(true), pendulum()];
    for model in &models {
        let build = || {
            let compiled = compile(model, &Options::default()).unwrap();
            compiled.system(&compiled.mode(|_, _| true)).unwrap()
        };
        assert_eq!(*build(), *build());
    }
    let other = compile(&models[0], &Options::default()).unwrap();
    let other = other.system(&other.mode(|_, _| true)).unwrap();
    let first = compile(&models[1], &Options::default()).unwrap();
    assert_ne!(*other, *first.system(&first.mode(|_, _| true)).unwrap());
}

#[test]
fn operators_become_equations() {
    let model = single(|c| {
        let u = c.variable("u", "1")?;
        c.equation(&u, (Expr::time() / Expr::quantity(1.0, "s")).apply(UnaryOp::Cos))?;
        let area =
            Operator::Integral { input: u.clone(), initial: Expr::quantity(0.0, "s"), reset: None };
        c.operator("area", &area)?;
        // (1 + s) / (1 + 2 s + s^2) is 1 / (1 + s).
        let seconds = |value, power: i32| Expr::quantity(value, &format!("s^{power}"));
        let filter = Operator::Laplace {
            input: u,
            numerator: vec![Expr::from(1.0), seconds(1.0, 1)],
            denominator: vec![Expr::from(1.0), seconds(2.0, 1), seconds(1.0, 2)],
        };
        c.operator("filtered", &filter).map(drop)
    });
    let mut sim = Simulation::new(&model, &Options::default(), &[]);
    assert_eq!(sim.state_names().len(), 3);
    sim.run(3.0, 0.01);
    let t = 3.0_f64;
    close(sim.get("area"), t.sin(), 1e-8);
    // The solution of y' + y = cos t with y(0) = 0.
    close(sim.get("filtered"), 0.5 * (t.cos() + t.sin() - (-t).exp()), 1e-8);
}

#[test]
fn wanted_initial_values_decide_the_state() {
    // Either variable could be the state.
    for wanted in ["a", "b"] {
        let model = single(|c| {
            let (a, b) = (c.variable("a", "1")?, c.variable("b", "1")?);
            c.initial(if wanted == "a" { &a } else { &b }, 1.0, Priority::High)?;
            c.equation(&a * &a * &a, 2.0 * &b)?;
            c.equation(a.der() + b.der(), Expr::quantity(1.0, "1/s"))
        });
        let compiled = compile(&model, &Options::default()).unwrap();
        let system = compiled.system(&compiled.mode(|_, _| true)).unwrap();
        let states: Vec<String> = system.states().iter().map(|s| system.name(s.symbol)).collect();
        assert_eq!(states, [wanted]);
    }
}

#[test]
fn statistics_match_snapshots() {
    let mut text = String::new();
    let e = &mut electrical().unwrap();
    let (s, r, k) = (source(e, 5.0), resistor(e, 1000.0), capacitor(e, 1e-6));
    let rc = circuit(e, &[("s", s, 1, 0), ("r", r, 1, 2), ("c", k, 2, 0)]);
    let e = &mut electrical().unwrap();
    let (s, r, k) = (source(e, 5.0), resistor(e, 10.0), switch(e, 0.0, 0.5));
    let switched = circuit(e, &[("s", s, 1, 0), ("r", r, 1, 2), ("k", k, 2, 0)]);
    for (name, model) in
        [("rc", rc), ("switched", switched), ("mesh", mesh(true)), ("pendulum", pendulum())]
    {
        let compiled = compile(&model, &Options::default()).unwrap();
        let point = Point { time: 0.0, symbols: &[], parameters: &[], host: None };
        let mode = compiled.mode(|graph, id| graph.evaluate(id, &point) != 0.0);
        let statistics = compiled.system(&mode).unwrap().statistics();
        assert_eq!(statistics.variables.len(), statistics.equations.len());
        let all = [&statistics.variables, &statistics.states, &statistics.eliminated];
        for entry in all.into_iter().flatten() {
            assert!(entry.origin.to_string().contains(".rs:"), "{entry:?}");
        }
        writeln!(text, "# {name}\n{statistics}").unwrap();
    }
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/snapshots/stats.txt");
    // Set UPDATE_SNAPSHOTS=1 to rewrite the file after a wanted change.
    if std::env::var_os("UPDATE_SNAPSHOTS").is_some() {
        std::fs::write(&path, &text).unwrap();
    }
    assert_eq!(text, std::fs::read_to_string(&path).unwrap());
}

#[test]
fn shared_sums_are_read_once() {
    // Every step uses the one before twice, so there are 2^100 ways through.
    let model = single(|c| {
        let (x, y) = (c.variable("x", "1")?, c.variable("y", "1")?);
        let mut sum = x.clone();
        for _ in 0..100 {
            sum = (sum.clone() + sum) / 2.0;
        }
        c.equation(&x, 3.0)?;
        c.equation(&y, sum)
    });
    let compiled = compile(&model, &Options::default()).unwrap();
    assert!(compiled.system(&compiled.mode(|_, _| true)).is_ok());
}

#[test]
fn an_assertion_that_can_never_hold_is_an_error() {
    let model = |value: f64, action: Action| {
        single(|c| {
            let mass = c.parameter("mass", value, "kg")?;
            let x = c.variable("x", "kg")?;
            c.equation(x, &mass)?;
            let positive = mass.combine(BinaryOp::Greater, Expr::quantity(0.0, "kg"));
            c.assert(positive, "mass must be greater than 0 kg", action)
        })
    };
    assert!(compile(&model(1.0, Action::Error), &Options::default()).is_ok());
    let errors = compile(&model(-1.0, Action::Error), &Options::default()).unwrap_err();
    assert_eq!(errors.len(), 1);
    let message = errors[0].to_string();
    assert!(message.contains("assertion violated: mass must be greater than 0 kg"), "{message}");
    assert!(message.contains("requires"), "{message}");
    // A warning stops nothing, and an adjustable parameter may still change.
    assert!(compile(&model(-1.0, Action::Warn), &Options::default()).is_ok());
    let options = Options { adjustable: vec!["mass".to_owned()], ..Options::default() };
    assert!(compile(&model(-1.0, Action::Error), &options).is_ok());
}

/// Many quiet conditions in one explicit equation are no reason for a system
/// for each combination. An equation of which a condition is a whole side
/// still changes the structure.
#[test]
fn quiet_conditions_in_explicit_equations_do_not_decide_the_structure() {
    let model = |explicit: bool| {
        single(|c| {
            let [x, y, z] = ["x", "y", "z"].map(|name| c.variable(name, "1").unwrap());
            c.equation(&x, Expr::time() / Expr::quantity(1.0, "s"))?;
            c.equation(&y, 1.0 - &x)?;
            let test = x.combine(BinaryOp::Greater, 0.5).apply(UnaryOp::Quiet);
            if explicit {
                return c.equation(&z, test.select(&x, &y));
            }
            c.either(test, (&z, &x), (&y, &z))
        })
    };
    let conditions =
        |explicit| compile(&model(explicit), &Options::default()).unwrap().conditions().len();
    assert_eq!((conditions(true), conditions(false)), (0, 1));
}

/// The slopes of functions of the host are not known before the run. The
/// constraints that they make must not look like repetitions of each other.
#[test]
fn unknown_functions_are_not_taken_for_equal_ones() {
    let mut library = Library::new();
    let names = ["a", "b", "c", "d"];
    let functions = names.map(|name| {
        let slopes = ["x", "y", "z"].map(|by| {
            let name = format!("{name}{by}");
            library.add_host_function(&name, &["1"; 3], "1", &[None; 3]).ok()
        });
        library.add_host_function(name, &["1"; 3], "1", &slopes).unwrap()
    });
    let id = add(&mut library, "Test", |c| {
        let unknowns = ["x", "y", "z"].map(|name| c.variable(name, "1").unwrap());
        let mut rates = Vec::new();
        for (name, function) in names.into_iter().zip(functions) {
            let charge = c.variable(&format!("charge_{name}"), "1")?;
            c.equation(&charge, Expr::call(function, unknowns.to_vec()))?;
            let rate = c.variable(&format!("rate_{name}"), "1/s")?;
            c.equation(&rate, charge.der())?;
            rates.push(rate);
        }
        for (rate, unknown) in rates.iter().zip(&unknowns) {
            c.equation(rate, -unknown / Expr::quantity(1.0, "s"))?;
        }
        Ok(())
    });
    let compiled = compile(&library.flatten(id).unwrap(), &Options::default()).unwrap();
    // Three unknowns decide all four charges.
    let system = compiled.system(&compiled.mode(|_, _| true)).unwrap();
    assert_eq!(system.states().len(), 3);
}

/// Three coils of 1 H that lead to a triangle of 3 Ohm resistors, which acts
/// like a star of 1 Ohm. One of them begins at 1 V, and `more` connects the
/// triangle to something else.
fn coils_and_triangle(more: impl FnOnce(&mut Electrical) -> Option<ComponentId>) -> Simulation {
    let e = &mut electrical().unwrap();
    let (s, l, r) = (source(e, 1.0), inductor(e, 1.0), resistor(e, 3.0));
    let mut parts = vec![
        ("s", s, 1, 0),
        ("la", l, 1, 2),
        ("lb", l, 0, 3),
        ("lc", l, 0, 4),
        ("ra", r, 2, 3),
        ("rb", r, 3, 4),
        ("rc", r, 4, 2),
    ];
    parts.extend(more(e).map(|part| ("more", part, 2, 0)));
    Simulation::new(&circuit(e, &parts), &Options::default(), &[])
}

#[test]
fn currents_that_only_the_sum_of_all_balances_ties_are_found() {
    let mut sim = coils_and_triangle(|_| None);
    // The third current follows from the other two.
    assert_eq!(sim.state_names().len(), 2);
    sim.run(1.0, 1e-3);
    let grown = 1.0 - f64::exp(-1.0);
    close(sim.get("la.i"), 2.0 / 3.0 * grown, 1e-9);
    close(sim.get("lb.i"), -grown / 3.0, 1e-9);
    close(sim.get("lc.i"), -grown / 3.0, 1e-9);
    assert!(sim.original_error() < 1e-9);
    // With another way out, the currents have no such tie.
    let sim = coils_and_triangle(|e| Some(resistor(e, 1.0)));
    assert_eq!(sim.state_names().len(), 3);
}
