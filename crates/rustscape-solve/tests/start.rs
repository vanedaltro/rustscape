//! Finding values to start from.
#![allow(clippy::unwrap_used)]

mod common;

use common::{close, compiled, simulator, single, text};
use rustscape_ir::{BinaryOp, Expr, Model, Priority, UnaryOp};
use rustscape_solve::{Sampling, Settings, Simulator, Start};

fn volts(value: f64) -> Expr {
    Expr::quantity(value, "V")
}

fn started(model: &Model) -> Simulator {
    let mut run = simulator(model, Settings::default());
    run.start(&Start::Targets).unwrap_or_else(|errors| panic!("{}", text(&errors)));
    run
}

/// Test problems from Moré, Garbow and Hillstrom, "Testing Unconstrained
/// Optimization Software", ACM TOMS 7 (1981), from their standard starts.
#[test]
fn published_equations_are_solved() {
    let algebra = |start: &[f64], rows: &dyn Fn(&[Expr]) -> Vec<Expr>| {
        let model = single(|c| {
            let mut x = Vec::new();
            for (k, value) in start.iter().enumerate() {
                let y = c.variable(&format!("x{}", k + 1), "1")?;
                c.initial(&y, *value, Priority::Low)?;
                x.push(y);
            }
            for row in rows(&x) {
                c.equation(row, 0.0)?;
            }
            Ok(())
        });
        let run = started(&model);
        (1..=start.len()).map(|k| run.value(&format!("x{k}")).unwrap()).collect::<Vec<f64>>()
    };
    let exp = |x: Expr| x.apply(UnaryOp::Exp);

    let rosenbrock = algebra(&[-1.2, 1.0], &|x| vec![10.0 * (&x[1] - x[0].pow(2.0)), 1.0 - &x[0]]);
    close(rosenbrock[0], 1.0, 1e-9);
    close(rosenbrock[1], 1.0, 1e-9);

    let badly_scaled = algebra(&[0.0, 1.0], &|x| {
        vec![1e4 * &x[0] * &x[1] - 1.0, exp(-&x[0]) + exp(-&x[1]) - 1.0001]
    });
    close(badly_scaled[0], 1.098_159e-5, 1e-10);
    close(badly_scaled[1], 9.106_146_7, 1e-6);

    let singular = algebra(&[3.0, -1.0, 0.0, 1.0], &|x| {
        vec![
            &x[0] + 10.0 * &x[1],
            5.0_f64.sqrt() * (&x[2] - &x[3]),
            (&x[1] - 2.0 * &x[2]).pow(2.0),
            10.0_f64.sqrt() * (&x[0] - &x[3]).pow(2.0),
        ]
    });
    assert!(singular.iter().all(|x| x.abs() < 1e-3), "{singular:?}");

    let banded = algebra(&[-1.0; 10], &|x| {
        let at = |k: usize| if (1..=10).contains(&k) { x[k - 1].clone() } else { Expr::from(0.0) };
        let row = |k: usize| (3.0 - 2.0 * at(k)) * at(k) - at(k - 1) - 2.0 * at(k + 1) + 1.0;
        (1..=10).map(row).collect()
    });
    for k in 0..10 {
        let near = |j: usize| banded.get(j).copied().unwrap_or(0.0);
        let left = if k == 0 { 0.0 } else { banded[k - 1] };
        let error = (3.0 - 2.0 * banded[k]) * banded[k] - left - 2.0 * near(k + 1) + 1.0;
        close(error, 0.0, 1e-9);
    }
}

#[test]
fn an_exponential_circuit_is_solved_from_far_away() {
    // 5 V across 1 Ohm and a diode. Its exponential overflows at the start.
    let model = single(|c| {
        let (v, i) = (c.variable("v", "V")?, c.variable("i", "A")?);
        c.initial(&v, volts(5.0), Priority::Low)?;
        let bent = (&v / volts(0.0259)).apply(UnaryOp::Exp) - 1.0;
        c.equation(&i, Expr::quantity(1e-14, "A") * bent)?;
        c.equation(volts(5.0), v + Expr::quantity(1.0, "Ohm") * i)
    });
    let run = started(&model);
    let (v, i) = (run.value("v").unwrap(), run.value("i").unwrap());
    close(v + i, 5.0, 1e-9);
    close(1e-14 * ((v / 0.0259).exp() - 1.0), i, 1e-6);
}

/// Two inverting stages that hold each other in one of two states.
fn latch() -> Model {
    single(|c| {
        let (a, b) = (c.variable("a", "V")?, c.variable("b", "V")?);
        for (x, y) in [(&a, &b), (&b, &a)] {
            let drive = ((y - volts(0.6)) / volts(0.0259)).apply(UnaryOp::Exp);
            // The collector current falls as the voltage across it vanishes.
            let open = 1.0 - (-x / volts(0.0259)).apply(UnaryOp::Exp);
            c.equation((volts(5.0) - x) / volts(1.0), drive * open)?;
        }
        Ok(())
    })
}

#[test]
fn a_bistable_circuit_starts_in_one_of_its_states() {
    // Plain Newton steps from zero do not arrive within the 100 iterations that
    // circuit simulators usually allow.
    let (mut a, mut b) = (0.0_f64, 0.0_f64);
    let row = |x: f64, y: f64| {
        let (drive, open) = (((y - 0.6) / 0.0259).exp(), 1.0 - (-x / 0.0259).exp());
        let own = -1.0 - drive * (1.0 - open) / 0.0259;
        (5.0 - x - drive * open, own, -drive * open / 0.0259)
    };
    for _ in 0..100 {
        let ((f, fa, fb), (g, gb, ga)) = (row(a, b), row(b, a));
        let size = fa * gb - fb * ga;
        (a, b) = (a - (f * gb - g * fb) / size, b - (g * fa - f * ga) / size);
    }
    let missed = row(a, b).0.abs().max(row(b, a).0.abs());
    assert!(missed.is_nan() || missed > 1e-3, "plain steps reached {a} {b}");

    let run = started(&latch());
    let (a, b) = (run.value("a").unwrap(), run.value("b").unwrap());
    let check = |x: f64, y: f64| {
        let current = ((y - 0.6) / 0.0259).exp() * (1.0 - (-x / 0.0259).exp());
        close((5.0 - x) / current, 1.0, 1e-6);
    };
    check(a, b);
    check(b, a);
}

/// Two capacitors of 1 F through 1 Ohm, or connected directly.
fn pair(direct: bool, first: f64, second: f64, low: bool) -> Model {
    single(|c| {
        let (u, w) = (c.variable("u", "V")?, c.variable("w", "V")?);
        let (i, k) = (c.variable("i", "A")?, c.variable("k", "A")?);
        c.initial(&u, volts(first), Priority::High)?;
        c.initial(&w, volts(second), if low { Priority::Low } else { Priority::High })?;
        c.equation(&i, Expr::quantity(1.0, "F") * u.der())?;
        c.equation(&k, Expr::quantity(1.0, "F") * w.der())?;
        c.equation(&i + &k, Expr::quantity(0.0, "A"))?;
        if direct { c.equation(u, w) } else { c.equation(u - w, Expr::quantity(1.0, "Ohm") * k) }
    })
}

#[test]
fn strong_targets_are_met_exactly() {
    let run = started(&pair(false, 5.0, 2.0, false));
    close(run.value("u").unwrap(), 5.0, 1e-12);
    close(run.value("w").unwrap(), 2.0, 1e-12);
    // The guess for the current was zero; the equations decide.
    close(run.value("k").unwrap(), 3.0, 1e-9);
    assert!(run.warnings().is_empty(), "{}", text(run.warnings()));
}

#[test]
fn strong_targets_win_over_weak_ones() {
    let run = started(&pair(true, 5.0, 1.0, true));
    close(run.value("u").unwrap(), 5.0, 1e-9);
    close(run.value("w").unwrap(), 5.0, 1e-9);
    assert!(run.warnings().is_empty(), "{}", text(run.warnings()));
}

/// Charge on a gate that leaks away with a current in a small unit.
#[test]
fn a_tiny_strong_target_is_met_or_missed_with_a_warning() {
    let model = |typical: Option<f64>| {
        single(|c| {
            let (q, i) = (c.variable("q", "C")?, c.variable("i", "pA")?);
            c.initial(&q, Expr::quantity(6e-12, "C"), Priority::High)?;
            if let Some(size) = typical {
                c.nominal(&q, size)?;
            }
            c.equation(q.der(), -&i)?;
            c.equation(i, q / (Expr::quantity(5e11, "Ohm") * Expr::quantity(2.0, "pF")))
        })
    };
    let run = started(&model(None));
    let missed = (run.value("q").unwrap() - 6e-12).abs() > 6e-14;
    let message = text(run.warnings());
    assert_eq!(missed, message.contains("`q` is") && message.contains("nominal"), "{message}");
    let run = started(&model(Some(1e-12)));
    close(run.value("q").unwrap(), 6e-12, 1e-18);
    assert_eq!(run.warnings(), []);
}

#[test]
fn conflicting_strong_targets_are_approximated_with_a_warning() {
    let run = started(&pair(true, 4.0, 1.0, false));
    close(run.value("u").unwrap(), 2.5, 1e-6);
    close(run.value("w").unwrap(), 2.5, 1e-6);
    let warnings = text(run.warnings());
    assert!(warnings.contains("`u`") && warnings.contains("`w`"), "{warnings}");
}

#[test]
fn weak_targets_choose_what_is_left_open() {
    let model = single(|c| {
        let (x, y) = (c.variable("x", "1")?, c.variable("y", "1")?);
        c.initial(&y, 3.0, Priority::Low)?;
        c.equation(x.der() * Expr::quantity(1.0, "s"), -&x)?;
        c.equation(y, 2.0 * x + 1.0)
    });
    close(started(&model).value("x").unwrap(), 1.0, 1e-9);
}

#[test]
fn bounds_choose_between_solutions() {
    for (lower, upper, root) in [(0.0, f64::INFINITY, 2.0), (f64::NEG_INFINITY, 0.0, -2.0)] {
        let model = single(|c| {
            let x = c.variable("x", "1")?;
            // This pulls towards the other solution.
            c.initial(&x, -0.5 * root, Priority::Low)?;
            c.bounds(&x, lower, upper)?;
            c.equation(x.pow(2.0), 4.0)
        });
        close(started(&model).value("x").unwrap(), root, 1e-9);
    }
}

fn rlc() -> Model {
    single(|c| {
        let (v, i) = (c.variable("v", "V")?, c.variable("i", "A")?);
        let source = c.input("source", "V", volts(10.0))?;
        c.equation(Expr::quantity(0.1, "F") * v.der(), &i - &v / Expr::quantity(4.0, "Ohm"))?;
        let drop = Expr::quantity(1.0, "Ohm") * &i;
        c.equation(Expr::quantity(0.5, "H") * i.der(), source - drop - v)
    })
}

#[test]
fn a_steady_start_has_no_transient() {
    let mut run = simulator(&rlc(), Settings::default());
    run.record(&["v", "i"], Sampling::Every(0.1)).unwrap();
    run.start(&Start::Steady).unwrap();
    run.advance(10.0).unwrap();
    for v in run.trace().get("v").unwrap() {
        close(*v, 8.0, 1e-8);
    }
    for i in run.trace().get("i").unwrap() {
        close(*i, 2.0, 1e-8);
    }
}

#[test]
fn a_saved_point_continues_a_run() {
    let model = rlc();
    let mut whole = simulator(&model, Settings::default());
    whole.advance(1.0).unwrap();
    let mut point = whole.operating_point();
    whole.advance(2.0).unwrap();
    point.insert("old.variable".into(), vec![1.0]);

    let mut rest = simulator(&model, Settings::default());
    rest.start(&Start::From(point)).unwrap();
    let warnings = text(rest.warnings());
    assert!(warnings.contains("`old.variable`"), "{warnings}");
    // The model does not depend on time itself.
    rest.advance(1.0).unwrap();
    for name in ["v", "i"] {
        close(rest.value(name).unwrap(), whole.value(name).unwrap(), 2e-5);
    }
}

#[test]
fn initial_equations_hold_only_at_the_start() {
    let model = single(|c| {
        let x = c.variable("x", "1")?;
        let rate = Expr::quantity(1.0, "1/s");
        let ramp = Expr::time() * &rate;
        c.equation(x.der(), &rate * (3.0 + ramp - &x))?;
        c.initial_equation(x.der(), 0.0 * rate)
    });
    let mut run = started(&model);
    close(run.value("x").unwrap(), 3.0, 1e-9);
    run.advance(1.0).unwrap();
    // x = 2 + t + e^-t
    close(run.value("x").unwrap(), 3.0 + (-1.0_f64).exp(), 1e-5);
}

#[test]
fn an_impossible_start_names_the_equation() {
    let model = single(|c| {
        let x = c.variable("x", "1")?;
        c.equation(x.pow(2.0) + 1.0, 0.0)
    });
    let mut run = Simulator::new(compiled(&model), Settings::default()).unwrap();
    let message = text(&run.start(&Start::Targets).unwrap_err());
    assert!(message.contains("no consistent values"), "{message}");
    assert!(message.contains("start.rs"), "{message}");
}

#[test]
fn a_saved_speed_is_used_although_the_state_is_a_derivative() {
    let model = single(|c| {
        let (x, v) = (c.variable("x", "m")?, c.variable("v", "m/s")?);
        c.initial(&x, Expr::quantity(1.0, "m"), Priority::High)?;
        c.initial(&v, Expr::quantity(0.0, "m/s"), Priority::High)?;
        c.equation(x.der(), &v)?;
        c.equation(v.der(), -(x * Expr::quantity(4.0, "1/s^2")))
    });
    let mut run = started(&model);
    run.advance(0.3).unwrap();
    let (point, speed) = (run.operating_point(), run.value("v").unwrap());
    assert!(speed < -0.5);
    let mut other = simulator(&model, Settings::default());
    other.start(&Start::From(point)).unwrap();
    close(other.value("v").unwrap(), speed, 1e-9);
    close(other.value("x").unwrap(), run.value("x").unwrap(), 1e-9);
}

/// The solution of `x + x^3 / 10 = 0.1` lies behind a change of sign of `x`,
/// where the outputs jump.
#[test]
fn outputs_do_not_hinder_the_search() {
    let model = single(|c| {
        let x = c.variable("x", "1")?;
        c.initial(&x, -30.0, Priority::None)?;
        c.equation(x.pow(3.0) / 10.0 + &x, 0.1)?;
        let sign = c.variable("sign", "1")?;
        c.equation(&sign, x.combine(BinaryOp::Greater, 0.0).quiet().select(1.0, -1.0))?;
        let gain = c.variable("gain", "1")?;
        c.equation(&gain, 1e9 * &sign / (&x + 1e-3))
    });
    let run = started(&model);
    let x = run.value("x").unwrap();
    close(x.powi(3) / 10.0 + x, 0.1, 1e-12);
    assert!(x > 0.0);
    close(run.value("sign").unwrap(), 1.0, 0.0);
    close(run.value("gain").unwrap() / (1e9 / (x + 1e-3)), 1.0, 1e-9);
}

/// A pendulum in the coordinates x and y whose third coordinate s stays zero.
/// Both constraints are the same there, so that s says nothing about the other
/// two, although it is wanted more.
#[test]
fn states_suit_the_values_of_the_start() {
    let model = single(|c| {
        let mut all = Vec::new();
        for (name, place, priority) in
            [("x", 0.6, Priority::Low), ("y", -0.8, Priority::Low), ("s", 0.0, Priority::High)]
        {
            let place_of = c.variable(name, "1")?;
            c.initial(&place_of, place, priority)?;
            let speed = c.variable(&format!("v{name}"), "1/s")?;
            c.initial(&speed, Expr::quantity(0.0, "1/s"), priority)?;
            c.equation(place_of.der(), &speed)?;
            all.push((place_of, speed));
        }
        let pulls = [c.variable("a", "1/s^2")?, c.variable("b", "1/s^2")?];
        let [(x, vx), (y, vy), (s, vs)] = &all[..] else { unreachable!() };
        let square = x.pow(2.0) + y.pow(2.0);
        c.equation(&square + s * x, 1.0)?;
        c.equation(&square + s * y, 1.0)?;
        c.equation(vx.der(), -(&pulls[0] * (2.0 * x + s)) - 2.0 * &pulls[1] * x)?;
        c.equation(
            vy.der(),
            -(2.0 * &pulls[0] * y) - &pulls[1] * (2.0 * y + s) - Expr::quantity(9.0, "1/s^2"),
        )?;
        c.equation(vs.der(), -(&pulls[0] * x) - &pulls[1] * y)
    });
    let mut run = started(&model);
    let value = |run: &Simulator, name: &str| run.value(name).unwrap();
    close(value(&run, "x"), 0.6, 1e-9);
    close(value(&run, "y"), -0.8, 1e-9);
    // The rod pulls with 2 (a + b) = 9 cos(angle).
    close(value(&run, "a") + value(&run, "b"), 9.0 * 0.8 / 2.0, 1e-8);
    run.advance(0.5).unwrap_or_else(|errors| panic!("{}", text(&errors)));
    let speed = value(&run, "vx").hypot(value(&run, "vy"));
    close(speed * speed / 2.0 + 9.0 * value(&run, "y"), -7.2, 1e-4);
    close(value(&run, "s"), 0.0, 1e-9);
}
