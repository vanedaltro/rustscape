//! Simulations with lookup tables.
#![allow(clippy::unwrap_used)]

mod common;

use std::f64::consts::PI;

use common::{close, simulator, single, text, tight};
use rustscape_ir::{
    BinaryOp, Expr, Extrapolation, Interpolation, Library, Model, Operator, Partial, Priority,
    Shape, Table, UnaryOp,
};
use rustscape_solve::{Settings, Simulator};

fn second() -> Expr {
    Expr::quantity(1.0, "s")
}

fn below(a: impl Into<Expr>, b: impl Into<Expr>) -> Expr {
    a.into().combine(BinaryOp::Less, b)
}

fn table(x: &[f64], y: &[f64], i: Interpolation, outside: Extrapolation) -> Table {
    Library::new().gridded_table(&[(x, "1")], (y, "1"), i, outside).unwrap()
}

/// Slope 1 up to 1 and slope 1000 above.
fn stiff_curve(x: &Expr, from_table: bool) -> Expr {
    if from_table {
        let data = ([-1.0, 1.0, 2.0], [-1.0, 1.0, 1001.0]);
        let table = table(&data.0, &data.1, Interpolation::Linear, Extrapolation::Linear);
        Expr::lookup(&table, vec![x.clone()])
    } else {
        below(x.clone(), 1.0).select(x, 1.0 + 1000.0 * (x - 1.0))
    }
}

/// A capacitor charged by a current of 5 until 1 s, which leaks through the
/// curve above.
fn leaking(from_table: bool) -> Model {
    single(|c| {
        let x = c.variable("x", "1")?;
        c.initial(&x, 0.0, Priority::High)?;
        let drive = below(Expr::time(), second()).select(5.0, 0.0);
        c.equation(x.der() * second(), drive - stiff_curve(&x, from_table))
    })
}

fn leaking_exactly(t: f64) -> f64 {
    let first = (5.0_f64 / 4.0).ln();
    let back = 1.0 + 5.0_f64.ln() / 1000.0;
    if t < first {
        5.0 * (1.0 - (-t).exp())
    } else if t < 1.0 {
        1.0 + 0.004 * (1.0 - (-1000.0 * (t - first)).exp())
    } else if t < back {
        0.999 + 0.005 * (-1000.0 * (t - 1.0)).exp()
    } else {
        (back - t).exp()
    }
}

/// The number of steps and the largest error.
fn quality(mut run: Simulator) -> (usize, f64) {
    run.advance(3.0).unwrap();
    let trace = run.trace();
    let pairs = trace.times.iter().zip(trace.get("x").unwrap());
    let error = pairs.map(|(t, x)| (x - leaking_exactly(*t)).abs()).fold(0.0, f64::max);
    (trace.times.len(), error)
}

/// A kink of a table is not an event. The error control of the solver finds
/// it, which costs a few rejected steps instead of a search and a restart.
#[test]
fn kinks_of_a_table_in_a_stiff_loop_cost_no_accuracy() {
    for tolerance in [1e-3, 1e-5, 1e-7, 1e-9] {
        let (steps, error) = quality(simulator(&leaking(true), tight(tolerance)));
        let (other_steps, other_error) = quality(simulator(&leaking(false), tight(tolerance)));
        println!("{tolerance:e}: {steps} steps, {error:e}; events {other_steps}, {other_error:e}");
        assert!(error < 30.0 * tolerance, "{tolerance:e}: {error:e}");
        assert!(steps < 2 * other_steps, "{steps} instead of {other_steps}");
    }
}

#[test]
fn motion_along_a_smooth_table_has_exact_accelerations() {
    let x: Vec<f64> = (0..=16).map(|k| -2.0 + 0.25 * f64::from(k)).collect();
    let y: Vec<f64> = x.iter().map(|x| (1.5 * x).cos()).collect();
    let track = table(&x, &y, Interpolation::Smooth, Extrapolation::Error);
    let model = single(|c| {
        let (x, y) = (c.variable("x", "1")?, c.variable("y", "1")?);
        let (v, a) = (c.variable("v", "1/s")?, c.variable("a", "1/s^2")?);
        c.equation(&x, 1.5 * (Expr::time() / second()).apply(UnaryOp::Sin))?;
        c.equation(&y, Expr::lookup(&track, vec![x]))?;
        c.equation(&v, y.der())?;
        c.equation(a, v.der())
    });
    let mut run = simulator(&model, tight(1e-8));
    for step in 1..=50 {
        let t = 0.1 * f64::from(step) + 0.013;
        run.advance(t).unwrap();
        let (x, speed, rate) = (1.5 * t.sin(), 1.5 * t.cos(), -1.5 * t.sin());
        let part = |order| track.evaluate(Partial([order, 0, 0, 0]), &[x]);
        close(run.value("y").unwrap(), part(0), 1e-9);
        close(run.value("v").unwrap(), part(1) * speed, 1e-8);
        close(run.value("a").unwrap(), part(2) * speed * speed + part(1) * rate, 1e-7);
    }
}

#[test]
fn a_table_can_be_solved_for_its_coordinate() {
    // The speed of x follows from differentiating the table.
    let x: Vec<f64> = (0..=20).map(|k| 0.1 * f64::from(k)).collect();
    let y: Vec<f64> = x.iter().map(|x| x.exp()).collect();
    let curve = table(&x, &y, Interpolation::Smooth, Extrapolation::Linear);
    let model = single(|c| {
        let (x, v) = (c.variable("x", "1")?, c.variable("v", "1/s")?);
        c.initial(&x, 0.1, Priority::Low)?;
        c.equation(Expr::lookup(&curve, vec![x.clone()]), 1.2 + Expr::time() / second())?;
        c.equation(v, x.der())
    });
    let mut run = simulator(&model, tight(1e-9));
    for step in 1..=40 {
        let t = 0.1 * f64::from(step);
        run.advance(t).unwrap();
        let x = run.value("x").unwrap();
        close(curve.evaluate(Partial::VALUE, &[x]), 1.2 + t, 1e-7);
        let slope = curve.evaluate(Partial([1, 0, 0, 0]), &[x]);
        close(run.value("v").unwrap(), 1.0 / slope, 1e-6);
    }
}

/// `x` rises at a speed of 1 and is looked up in a table that ends at 1.5.
fn leaves(outside: Extrapolation, guarded: bool) -> Model {
    let mut library = Library::new();
    let table = library
        .gridded_table(
            &[(&[0.0, 1000.0, 1500.0], "mm")],
            (&[0.0, 1.0, 3.0], "V"),
            Interpolation::Linear,
            outside,
        )
        .unwrap();
    let mut c = rustscape_ir::ComponentBuilder::new(&library, "Sensor");
    let (x, y) = (c.variable("x", "m").unwrap(), c.variable("y", "V").unwrap());
    c.initial(&x, Expr::quantity(0.0, "m"), Priority::High).unwrap();
    c.equation(x.der(), Expr::quantity(1.0, "m/s")).unwrap();
    let mut value = Expr::lookup(&table, vec![x.clone()]);
    if guarded {
        value = below(&x, Expr::quantity(1.25, "m")).select(value, Expr::quantity(7.0, "V"));
    }
    c.equation(y, value).unwrap();
    let sensor = c.finish().unwrap();
    let sensor = library.add(sensor);
    let mut c = rustscape_ir::ComponentBuilder::new(&library, "Rig");
    c.child("probe", sensor).unwrap();
    let rig = c.finish().unwrap();
    let rig = library.add(rig);
    library.flatten(rig).unwrap()
}

#[test]
fn leaving_a_table_stops_the_run() {
    let mut run = simulator(&leaves(Extrapolation::Error, false), Settings::default());
    run.advance(1.4).unwrap();
    let message = text(&run.advance(3.0).unwrap_err());
    println!("{message}");
    for part in [
        "a table was used outside its data at 1.5",
        "`probe`: coordinate 1 is 1500",
        "the table covers 0 to 1500 [mm]",
        "tables.rs:",
    ] {
        assert!(message.contains(part), "{part} is not in {message}");
    }
    close(run.time(), 1.5, 1e-6);
    // It does not go on by itself.
    assert_eq!(text(&run.advance(3.0).unwrap_err()), message);
}

#[test]
fn other_extrapolation_goes_on() {
    for (outside, expected) in [(Extrapolation::Linear, 5.0), (Extrapolation::Nearest, 3.0)] {
        let mut run = simulator(&leaves(outside, false), Settings::default());
        run.advance(2.0).unwrap();
        close(run.value("probe.y").unwrap(), expected, 1e-6);
    }
}

#[test]
fn a_table_that_is_not_used_can_be_left() {
    let mut run = simulator(&leaves(Extrapolation::Error, true), Settings::default());
    run.advance(3.0).unwrap();
    close(run.value("probe.y").unwrap(), 7.0, 1e-9);
}

#[test]
fn elements_of_an_array_are_checked_separately() {
    let table = table(&[0.0, 1.0], &[0.0, 2.0], Interpolation::Linear, Extrapolation::Error);
    let model = single(|c| {
        let x = c.array_variable("x", "1", Shape::vector(2))?;
        let y = c.array_variable("y", "1", Shape::vector(2))?;
        let t = Expr::time() / second();
        c.equation(&x, Expr::array(vec![vec![0.25 * &t], vec![0.5 * &t]]))?;
        c.equation(y, Expr::lookup(&table, vec![x]))
    });
    let mut run = simulator(&model, Settings::default());
    let message = text(&run.advance(5.0).unwrap_err());
    assert!(message.contains("coordinate 1 is 1.0"), "{message}");
    close(run.time(), 2.0, 1e-6);
}

#[test]
fn an_event_that_looks_outside_a_table_stops_the_run() {
    let table = table(&[0.0, 1.0], &[0.0, 2.0], Interpolation::Linear, Extrapolation::Error);
    let model = single(|c| {
        let kept = c.discrete("kept", "1", 0.0)?;
        let x = c.variable("x", "1")?;
        c.equation(&x, 2.0 * Expr::time() / second())?;
        let late = below(Expr::quantity(0.75, "s"), Expr::time());
        c.when(late, &[(&kept, Expr::lookup(&table, vec![x]))])
    });
    let mut run = simulator(&model, Settings::default());
    // Outside from 0.5 s on, which matters only at the event.
    run.advance(0.7).unwrap();
    let message = text(&run.advance(2.0).unwrap_err());
    assert!(message.contains("coordinate 1 is 1.5"), "{message}");
}

#[test]
fn a_pump_map_with_two_coordinates_fills_a_tank() {
    // Bilinear data, so the result is that of the formula.
    let (speeds, heads) = ([0.0, 50.0, 100.0], [0.0, 1.0, 4.0]);
    let flow = |n: f64, h: f64| 0.01 * n * (1.0 - 0.2 * h);
    let data: Vec<f64> = speeds.iter().flat_map(|n| heads.map(|h| flow(*n, h))).collect();
    let map = Library::new()
        .gridded_table(
            &[(&speeds, "1/s"), (&heads, "m")],
            (&data, "m/s"),
            Interpolation::Linear,
            Extrapolation::Error,
        )
        .unwrap();
    let model = single(|c| {
        let h = c.variable("h", "m")?;
        c.initial(&h, Expr::quantity(0.0, "m"), Priority::High)?;
        let wave = (2.0 * PI * Expr::time() / second()).apply(UnaryOp::Sin);
        let speed = Expr::quantity(50.0, "1/s") * (1.0 + 0.5 * wave);
        c.equation(h.der(), Expr::lookup(&map, vec![speed, h.clone()]))
    });
    let mut run = simulator(&model, tight(1e-9));
    run.advance(3.0).unwrap();
    // dh/dt = 0.5 (1 + 0.5 sin(2 pi t)) (1 - 0.2 h), over whole periods.
    close(run.value("h").unwrap(), 5.0 * (1.0 - (-0.3_f64).exp()), 1e-7);
}

#[test]
fn queries_inside_an_integral_and_a_resting_flat_edge_are_handled() {
    // The coordinate starts where a table with constant extrapolation is flat.
    let flat = table(&[0.0, 1.0], &[0.0, 2.0], Interpolation::Linear, Extrapolation::Nearest);
    let model = single(|c| {
        let (x, y) = (c.variable("x", "1")?, c.variable("y", "1")?);
        c.equation(&x + Expr::lookup(&flat, vec![x.clone()]), Expr::time() / second() - 1.0)?;
        c.equation(y, Expr::lookup(&flat, vec![x]))
    });
    let mut run = simulator(&model, tight(1e-8));
    run.advance(5.0).unwrap();
    close(run.value("x").unwrap(), 2.0, 1e-7);

    let short = table(&[0.0, 1.0], &[0.0, 2.0], Interpolation::Linear, Extrapolation::Error);
    let model = single(|c| {
        let y = c.variable("y", "s")?;
        let input = Expr::lookup(&short, vec![Expr::time() / second()]);
        let initial = Expr::quantity(0.0, "s");
        let sum = c.operator("sum", &Operator::Integral { input, initial, reset: None })?;
        c.equation(y, sum)
    });
    let mut run = simulator(&model, tight(1e-8));
    let message = text(&run.advance(5.0).unwrap_err());
    assert!(message.contains("covers 0 to 1"), "{message}");
    close(run.value("y").unwrap(), 1.0, 1e-6);
}

#[test]
fn an_unsuitable_constant_query_is_found_before_the_start() {
    let short = table(&[0.0, 1.0], &[0.0, 2.0], Interpolation::Linear, Extrapolation::Error);
    let model = single(|c| {
        let size = c.parameter("size", 1.5, "1")?;
        let y = c.variable("y", "1")?;
        c.equation(y, Expr::lookup(&short, vec![size]))
    });
    let mut run = simulator(&model, Settings::default());
    let message = text(&run.advance(1.0).unwrap_err());
    assert!(message.contains("before the start") && message.contains("is 1.5"), "{message}");
}

/// Tables multiply unknowns in constraints that must be differentiated. That
/// their values are negative as well as positive, or that both come from one
/// table, does not make the constraints dependent.
#[test]
fn tables_can_be_factors_in_a_constraint() {
    let line = |x: f64| table(&[-x, x], &[-x, x], Interpolation::Linear, Extrapolation::Linear);
    let rising = || 1.0 + Expr::time() / second();
    let model = single(|c| {
        let (x, v) = (c.variable("x", "1")?, c.variable("v", "1/s")?);
        c.equation(Expr::lookup(&line(10.0), vec![rising()]) * &x, rising() * rising())?;
        c.equation(v, x.der())
    });
    let mut run = simulator(&model, tight(1e-8));
    run.advance(2.0).unwrap();
    close(run.value("x").unwrap(), 3.0, 1e-6);
    close(run.value("v").unwrap(), 1.0, 1e-6);

    let model = single(|c| {
        let (x, y) = (c.variable("x", "1")?, c.variable("y", "1")?);
        let (v, w) = (c.variable("v", "1/s")?, c.variable("w", "1/s")?);
        let look = |point: Expr| Expr::lookup(&line(10.0), vec![point]);
        c.equation(look(rising()) * &x + look(2.0 * rising()) * &y, rising() * rising())?;
        c.equation(&x + &y, 0.0)?;
        c.equation(v, x.der())?;
        c.equation(w, y.der())
    });
    let mut run = simulator(&model, tight(1e-8));
    run.advance(2.0).unwrap();
    close(run.value("x").unwrap(), -3.0, 1e-6);
    close(run.value("w").unwrap(), 1.0, 1e-6);
}

/// An event assigns `last` to a variable and at the same moment restarts an
/// integral from a table at that variable, which was `first` before.
fn restarting(first: f64, last: f64) -> Model {
    let short = table(&[0.0, 1.0], &[0.0, 2.0], Interpolation::Linear, Extrapolation::Error);
    single(|c| {
        let go = c.input("go", "1", 0.0)?;
        let place = c.discrete("place", "1", first)?;
        let y = c.variable("y", "1")?;
        let due = below(0.5, &go);
        c.when(due.clone(), &[(&place, Expr::from(last))])?;
        let early = below(Expr::time(), Expr::quantity(0.5, "s"));
        let initial = early.select(0.0, Expr::lookup(&short, vec![place]));
        let input = 0.0 / second();
        let sum = c.operator("sum", &Operator::Integral { input, initial, reset: Some(due) })?;
        c.equation(y, sum)
    })
}

#[test]
fn a_restarted_integral_is_checked_with_the_new_values() {
    let mut run = simulator(&restarting(5.0, 0.5), Settings::default());
    run.advance(1.0).unwrap();
    run.set_input("go", 1.0).unwrap();
    run.advance(2.0).unwrap();
    close(run.value("y").unwrap(), 1.0, 1e-9);

    let mut run = simulator(&restarting(0.5, 5.0), Settings::default());
    run.advance(1.0).unwrap();
    run.set_input("go", 1.0).unwrap();
    // Trying again must not skip the restart.
    for _ in 0..2 {
        let message = text(&run.advance(2.0).unwrap_err());
        assert!(message.contains("coordinate 1 is 5"), "{message}");
        close(run.value("place").unwrap(), 0.5, 0.0);
    }
}
