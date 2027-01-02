//! Finding values to start from.
#![allow(clippy::unwrap_used)]

mod common;

use std::sync::Arc;

use common::{close, compiled, simulator, single, text};
use rustscape_compile::{Options, compile};
use rustscape_ir::{
    BinaryOp, ComponentBuilder, Diagnostic, Expr, Library, Model, Priority, UnaryOp,
};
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

/// The first guess of `v` belongs to a mode in which `x` cannot be 1.
#[test]
fn a_target_that_only_a_first_guess_misses_gives_no_warning() {
    let model = single(|c| {
        let (x, y, v) = (c.variable("x", "1")?, c.variable("y", "1")?, c.variable("v", "V")?);
        c.initial(&x, 1.0, Priority::High)?;
        c.equation(&v, volts(5.0))?;
        c.equation(Expr::quantity(1.0, "s") * x.der(), -&y)?;
        let high = v.combine(BinaryOp::Greater, volts(1.0));
        c.equation(high.select(&y, &x), high.select(&x, 0.0))
    });
    let run = started(&model);
    close(run.value("x").unwrap(), 1.0, 1e-9);
    assert_eq!(run.warnings(), []);
}

/// Here the mode depends on what an initial equation gives to a discrete
/// variable, which is read only after a first solution.
#[test]
fn a_target_that_only_the_time_before_an_initial_event_misses_gives_no_warning() {
    let model = single(|c| {
        let (x, y) = (c.variable("x", "1")?, c.variable("y", "1")?);
        c.initial(&x, 1.0, Priority::High)?;
        let on = c.discrete("on", "1", 0.0)?;
        c.when_started(&[(&on, 1.0.into())])?;
        c.equation(Expr::quantity(1.0, "s") * x.der(), -&y)?;
        let high = on.combine(BinaryOp::Greater, 0.5);
        c.equation(high.select(&y, &x), high.select(&x, 0.0))
    });
    let run = started(&model);
    close(run.value("x").unwrap(), 1.0, 1e-9);
    assert_eq!(run.warnings(), []);
}

/// Two coils on a source that an initial event switches off, with a resistor
/// between them. Then nothing flows any more.
fn coils(
    (henry, ohm, between): (f64, f64, f64),
    source: f64,
    priority: Priority,
    more: impl FnOnce(&mut ComponentBuilder, Expr) -> Result<(), Diagnostic>,
) -> Model {
    single(|c| {
        let (i, j, v) = (c.variable("i", "A")?, c.variable("j", "A")?, c.variable("v", "V")?);
        c.initial(&i, Expr::quantity(0.0, "A"), priority)?;
        c.initial(&j, Expr::quantity(0.0, "A"), priority)?;
        let u = c.discrete("u", "V", volts(source))?;
        c.when_started(&[(&u, volts(0.0))])?;
        let drop = |i: &Expr| Expr::quantity(henry, "H") * i.der() + Expr::quantity(ohm, "Ohm") * i;
        c.equation(&u - &v, drop(&i))?;
        c.equation(&u + &v, drop(&j))?;
        c.equation(v, Expr::quantity(between, "Ohm") * (&i - &j))?;
        more(c, drop(&i) + drop(&j))
    })
}

/// The rates before the event are far larger than those after it, which are zero.
/// As a first guess they must not count more than the weak targets.
#[test]
fn rates_that_an_initial_event_ends_do_not_hinder_a_start() {
    let sizes = [
        ((8e-3, 0.066, 1e3), 5e3),
        ((1e-5, 0.066, 1e-3), 5e3),
        ((8e-3, 10.0, 1e3), 1e3),
        ((1e-3, 1e-3, 1e3), 1e6),
    ];
    for (parts, source) in sizes {
        for priority in [Priority::Low, Priority::High] {
            let run = started(&coils(parts, source, priority, |_, _| Ok(())));
            for name in ["i", "j", "v"] {
                // Weak targets are met up to a tiny part of the typical size.
                close(run.value(name).unwrap(), 0.0, 1e-6);
            }
            assert_eq!(run.warnings(), []);
        }
    }
}

/// After the event the voltages of both coils add up to zero, but a square would
/// have to be negative, by much or by little.
#[test]
fn a_start_that_an_initial_event_makes_impossible_is_refused() {
    for miss in [1.0, 1e-3, 1e-6] {
        for priority in [Priority::Low, Priority::High] {
            let model = coils((8e-3, 0.066, 1e3), 5e3, priority, |c, sum| {
                let x = c.variable("x", "1")?;
                c.equation(x.pow(2.0) + miss, sum / volts(1.0))
            });
            let mut run = simulator(&model, Settings::default());
            let message = text(&run.start(&Start::Targets).unwrap_err());
            assert!(message.contains("no consistent values"), "{message}");
        }
    }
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

/// The slope of the voltage at a small capacitance is known only as well as the
/// current through it divided by the capacitance, which can be far worse than
/// the tolerance. That must not prevent a start.
#[test]
fn small_capacitances_do_not_prevent_a_start() {
    let mut library = Library::new();
    let mut c = ComponentBuilder::new(&library, "divider");
    let low = c.parameter("low", 1.0, "Ohm").unwrap();
    let size = c.parameter("size", 1.0, "nF").unwrap();
    let mut new = |name: &str, unit: &str| c.variable(name, unit).unwrap();
    let (v, across) = (new("v", "V"), new("across", "V"));
    let (i, below, through) = (new("i", "A"), new("below", "A"), new("through", "A"));
    c.equation(&across, volts(1.0) - &v).unwrap();
    c.equation(&across, Expr::quantity(1.0, "Ohm") * &i).unwrap();
    c.equation(&v, &low * &below).unwrap();
    c.equation(&through, &size * v.der()).unwrap();
    c.equation(&i, &below + &through).unwrap();
    let c = c.finish().unwrap();
    let id = library.add(c);
    let model = library.flatten(id).unwrap();
    let adjustable = vec!["low".to_owned(), "size".to_owned()];
    let options = Options { adjustable, ..Options::default() };
    let mut run = Simulator::new(Arc::new(compile(&model, &options).unwrap()), Settings::default());
    let run = run.as_mut().unwrap();
    for size in [1e-6, 1e-9, 1e-12, 1e-15] {
        run.set_parameter("size", size).unwrap();
        for k in 1..200 {
            let low = 0.1 * f64::from(k);
            run.set_parameter("low", low).unwrap();
            run.start(&Start::Steady)
                .unwrap_or_else(|errors| panic!("{low} Ohm, {size} F: {}", text(&errors)));
            close(run.value("v").unwrap(), low / (1.0 + low), 1e-9);
        }
    }
}

/// A chain of diodes in both directions whose nodes conduct almost nothing
/// before a diode does, with what helps to find a start.
fn chain() -> Model {
    single(|c| {
        let aid = c.start_aid();
        let v: Vec<Expr> =
            (0..5).map(|k| c.variable(&format!("v{k}"), "V")).collect::<Result<_, _>>()?;
        let current = c.variable("i", "A")?;
        let flow = |from: &Expr, to: &Expr| {
            let across = from - to;
            let bent = (&across / volts(0.0259)).apply(UnaryOp::Exp) - 1.0;
            let least = Expr::quantity(1e-12, "S") + &aid * Expr::quantity(0.01, "S");
            Expr::quantity(1e-15, "A") * bent + least * across
        };
        c.equation(&v[0], volts(12.0))?;
        for pair in v.windows(2) {
            c.equation(&current, flow(&pair[0], &pair[1]))?;
        }
        c.equation(&v[4], Expr::quantity(1000.0, "Ohm") * &current)
    })
}

/// The aid is zero in the solution, and nobody sees it. That it leads to starts
/// which are not found otherwise is tested with the transistors of netlists.
#[test]
fn an_aid_for_the_start_leaves_no_trace() {
    let run = started(&chain());
    let value = |name: &str| run.value(name).unwrap();
    let current = value("i");
    // 12 V are the voltages of four equal diodes and of the resistor.
    let diode = 0.0259 * (current / 1e-15).ln_1p();
    close(4.0 * diode + 1e3 * current, 12.0, 1e-6);
    close(value("v1"), 12.0 - diode, 1e-6);
    let aids: Vec<String> = run
        .model()
        .model()
        .variables
        .iter()
        .map(|own| own.name.clone())
        .filter(|name| name.starts_with(rustscape_ir::START_AID))
        .collect();
    assert_eq!(aids.len(), 1);
    assert_eq!(run.value(&aids[0]), Some(0.0));
    assert!(run.trace().names.iter().all(|name| !name.contains('#')));
}

/// Of two points of rest, a search near a known one finds that one, also after
/// a change of a parameter.
#[test]
fn rest_is_searched_near_known_values() {
    let model = single(|c| {
        let push = c.parameter("push", 0.0, "1")?;
        let x = c.variable("x", "1")?;
        // At rest near -1, 0 and 1.
        c.equation(x.der() * Expr::quantity(1.0, "s"), &x - x.pow(3.0) + &push)
    });
    let options = Options { adjustable: vec!["push".to_owned()], ..Options::default() };
    let compiled = Arc::new(compile(&model, &options).unwrap());
    let mut run = Simulator::new(compiled, Settings::default()).unwrap();
    for sign in [1.0, -1.0] {
        run.set_parameter("push", 0.0).unwrap();
        let point = [("x".to_owned(), vec![0.9 * sign])].into_iter().collect();
        run.rest_near(&point).unwrap();
        close(run.value("x").unwrap(), sign, 1e-9);
        run.set_parameter("push", -0.2 * sign).unwrap();
        run.rest_again().unwrap();
        let x = run.value("x").unwrap() * sign;
        close(x - x.powi(3), 0.2, 1e-9);
        assert!(x > 0.5, "{x}");
    }
}

/// The voltages of a loop of three capacitors of 1 fF fall by 5 V within
/// picoseconds. Their slopes of 1e12 V/s and more must not count more than the
/// voltages that are given.
#[test]
fn small_capacitances_in_a_loop_start_where_they_are_told_to() {
    let model = single(|c| {
        let mut between = |name: &str, begin: Option<f64>| {
            let v = c.variable(&format!("v{name}"), "V")?;
            let i = c.variable(&format!("i{name}"), "A")?;
            c.equation(&i, Expr::quantity(1e-15, "F") * v.der())?;
            if let Some(begin) = begin {
                c.initial(&v, volts(begin), Priority::High)?;
            }
            Ok((v, i))
        };
        let (a, ia) = between("a", Some(5.0))?;
        let (b, ib) = between("b", Some(0.0))?;
        let (ab, iab) = between("ab", None)?;
        c.equation(ab, &a - &b)?;
        let conductance = Expr::quantity(1e-3, "S");
        c.equation(&conductance * &a + ia + &iab, 0.0 * &iab)?;
        c.equation(&conductance * &b + ib - &iab, 0.0 * &iab)
    });
    let mut run = simulator(&model, Settings::default());
    run.start(&Start::Targets).unwrap_or_else(|errors| panic!("{}", text(&errors)));
    assert!(run.warnings().is_empty(), "{:?}", run.warnings());
    close(run.value("va").unwrap(), 5.0, 1e-9);
    // From `C a' + C (a' - b') = -5 mA` and `C b' = C (a' - b')`.
    close(run.value("ia").unwrap(), -10.0 / 3.0 * 1e-3, 1e-9);
    close(run.value("ib").unwrap(), -5.0 / 3.0 * 1e-3, 1e-9);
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
