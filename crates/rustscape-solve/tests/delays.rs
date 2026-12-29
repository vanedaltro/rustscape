//! Delays, running integrals and shaped signals.
#![allow(
    clippy::unwrap_used,
    clippy::many_single_char_names,
    clippy::float_cmp,
    clippy::needless_pass_by_value
)]

mod common;

use std::sync::Arc;

use common::{close, compiled, simulator, single, text, tight};
use rustscape_compile::{Options, compile};
use rustscape_ir::{
    BinaryOp, ChartBuilder, ComponentBuilder, Direction, Expr, Library, Model, Operator, Priority,
    UnaryOp,
};
use rustscape_solve::{Method, Sampling, Settings, Simulator, Start};

fn q(value: f64, unit: &str) -> Expr {
    Expr::quantity(value, unit)
}

fn seconds(value: f64) -> Expr {
    q(value, "s")
}

fn sin(value: Expr) -> Expr {
    value.apply(UnaryOp::Sin)
}

fn now() -> Expr {
    Expr::time() / seconds(1.0)
}

fn after(time: f64) -> Expr {
    Expr::time().combine(BinaryOp::GreaterEqual, seconds(time))
}

fn delay(input: impl Into<Expr>, delay: Expr, maximum: f64, history: Expr) -> Operator<Expr> {
    let (maximum, history) = (Some(seconds(maximum)), Some(history));
    Operator::Delay { input: input.into(), delay, maximum, history }
}

/// `x' = -x(t - 1)` with `x = 1` before the start.
fn decay() -> Model {
    single(|c| {
        let x = c.variable("x", "1")?;
        c.initial(&x, 1.0, Priority::High)?;
        let late = c.operator(
            "late",
            &Operator::Delay {
                input: x.clone(),
                delay: seconds(1.0),
                maximum: None,
                history: Some(1.0.into()),
            },
        )?;
        c.equation(x.der() * seconds(1.0), -late)
    })
}

/// The solution of [`decay`] by the method of steps: a polynomial of one degree
/// more in each second.
fn steps(time: f64) -> f64 {
    let (mut sum, mut factorial, mut sign) = (0.0, 1.0, 1.0);
    for k in 0..40 {
        let left = time - (f64::from(k) - 1.0);
        if k > 0 && left < 0.0 {
            break;
        }
        factorial *= f64::from(k.max(1));
        sum += sign * if k == 0 { 1.0 } else { left.powi(k) / factorial };
        sign = -sign;
    }
    sum
}

#[test]
fn the_history_counts_until_the_delay_has_passed() {
    let model = single(|c| {
        let x = c.variable("x", "1")?;
        c.equation(&x, 5.0 + sin(now()))?;
        let history = 2.0 + now();
        c.operator("late", &delay(x.clone(), seconds(0.5), 0.5, history))?;
        let input = x;
        c.operator(
            "plain",
            &Operator::Delay { input, delay: seconds(0.5), maximum: None, history: None },
        )?;
        Ok(())
    });
    let mut run = simulator(&model, tight(1e-8));
    run.record(&["late", "plain"], Sampling::Every(0.01)).unwrap();
    run.advance(3.0).unwrap();
    let trace = run.trace();
    for (k, time) in trace.times.iter().enumerate() {
        let (late, plain) = (trace.get("late").unwrap()[k], trace.get("plain").unwrap()[k]);
        if *time < 0.4999 {
            close(late, 2.0 + time, 1e-12);
            close(plain, 5.0, 1e-12);
        } else if *time > 0.5001 {
            close(late, 5.0 + (time - 0.5).sin(), 1e-8);
            close(plain, late, 1e-12);
        }
    }
}

#[test]
fn a_delay_equation_matches_the_method_of_steps() {
    for (time, expected) in [(0.5, 0.5), (1.0, 0.0), (2.0, -0.5), (3.0, -1.0 / 6.0)] {
        close(steps(time), expected, 1e-15);
    }
    for (tolerance, allowed) in [(1e-6, 1e-5), (1e-9, 1e-8)] {
        let mut run = simulator(&decay(), tight(tolerance));
        run.advance(8.0).unwrap();
        let (times, x) = (&run.trace().times, run.trace().get("x").unwrap());
        let error = times.iter().zip(x).map(|(t, x)| (x - steps(*t)).abs()).fold(0.0, f64::max);
        println!("tolerance {tolerance:e}: error {error:e}, {} steps", times.len());
        assert!(error < allowed, "{error:e}");
        // The jump in the first derivative at the start returns in ever higher
        // derivatives, and each is met exactly.
        for time in [1.0, 2.0, 3.0] {
            assert_eq!(times.iter().filter(|t| **t == time).count(), 2, "at {time} s");
        }
    }
}

#[test]
fn delays_have_the_order_of_the_method() {
    let error = |method: Method, steps: f64| {
        let model = single(|c| {
            let x = c.variable("x", "1")?;
            c.initial(&x, 0.0, Priority::High)?;
            let history = sin(now() - 1.0);
            let late = c.operator("late", &delay(&x, seconds(1.0), 1.0, history))?;
            // The solution is sin t.
            let rest = now().apply(UnaryOp::Cos) - sin(now() - 1.0);
            c.equation(x.der() * seconds(1.0), late + rest)
        });
        let settings = Settings { method, fixed_step: Some(1.0 / steps), ..tight(1e-12) };
        let mut run = simulator(&model, settings);
        run.advance(4.0).unwrap();
        (run.value("x").unwrap() - 4.0_f64.sin()).abs()
    };
    let ratio = error(Method::Trapezoidal, 20.0) / error(Method::Trapezoidal, 40.0);
    assert!((ratio.log2() - 2.0).abs() < 0.3, "{ratio}");
    let ratio = error(Method::BackwardEuler, 40.0) / error(Method::BackwardEuler, 80.0);
    assert!((ratio.log2() - 1.0).abs() < 0.2, "{ratio}");
}

#[test]
fn a_varying_delay_is_accurate() {
    let model = single(|c| {
        let (x, tau) = (c.variable("x", "1")?, c.variable("tau", "s")?);
        c.initial(&x, 0.0, Priority::High)?;
        c.equation(x.der() * seconds(1.0), now().apply(UnaryOp::Cos))?;
        c.equation(&tau, seconds(1.0) * (0.5 + 0.3 * sin(3.0 * now())))?;
        c.operator("late", &delay(x, tau, 0.8, 0.0.into()))?;
        Ok(())
    });
    let mut run = simulator(&model, tight(1e-9));
    run.record(&["late"], Sampling::Every(0.05)).unwrap();
    run.advance(10.0).unwrap();
    for (time, late) in run.trace().times.iter().zip(run.trace().get("late").unwrap()) {
        let at = time - (0.5 + 0.3 * (3.0 * time).sin());
        close(*late, if at > 0.0 { at.sin() } else { 0.0 }, 1e-7);
    }
}

#[test]
fn a_delay_can_depend_on_the_solution() {
    let model = single(|c| {
        let x = c.variable("x", "1")?;
        c.initial(&x, 0.0, Priority::High)?;
        let tau = c.variable("tau", "s")?;
        c.equation(&tau, seconds(0.5) + seconds(0.2) * &x)?;
        let late = c.operator("late", &delay(&x, tau.clone(), 1.0, 0.0.into()))?;
        // The solution is sin t.
        let at = (Expr::time() - tau) / seconds(1.0);
        let exact = at.clone().combine(BinaryOp::Greater, 0.0).select(sin(at), 0.0);
        c.equation(x.der() * seconds(1.0), now().apply(UnaryOp::Cos) - 2.0 * (late - exact))
    });
    let mut run = simulator(&model, tight(1e-9));
    run.advance(10.0).unwrap();
    for (time, x) in run.trace().times.iter().zip(run.trace().get("x").unwrap()) {
        close(*x, time.sin(), 1e-7);
    }
}

#[test]
fn a_jump_arrives_exactly_when_the_delay_has_passed() {
    // The delay grows, so the jump at 0.3 s arrives when t - tau = 0.3.
    for (growth, arrival) in [(0.0, 0.8), (0.5, 1.6)] {
        let model = single(|c| {
            let u = c.discrete("u", "1", 0.0)?;
            c.when(after(0.3), &[(&u, 1.0.into())])?;
            let tau = seconds(0.5) + growth * Expr::time();
            let late = c.operator("late", &delay(u, tau, 5.0, 0.0.into()))?;
            let sum = c.variable("sum", "s")?;
            c.initial(&sum, seconds(0.0), Priority::High)?;
            c.equation(sum.der(), late)
        });
        let mut run = simulator(&model, tight(1e-9));
        run.advance(3.0).unwrap();
        let (times, late) = (&run.trace().times, run.trace().get("late").unwrap());
        let at = (1..times.len()).find(|k| late[*k] != late[k - 1]).unwrap();
        assert_eq!((late[at - 1], late[at]), (0.0, 1.0));
        assert_eq!(times[at], times[at - 1]);
        close(times[at], arrival, 1e-9);
        close(run.value("sum").unwrap(), 3.0 - arrival, 1e-8);
    }
}

#[test]
fn a_delay_that_shrinks_quickly_goes_back() {
    // The time that is read turns back between 1 s and 2 s.
    let read = |t: f64| if t < 1.0 { t - 0.5 } else { (1.5 - t).max(t - 2.6) };
    let model = single(|c| {
        let u = c.discrete("u", "1", 0.0)?;
        c.when(after(0.3), &[(&u, 1.0.into())])?;
        let falling = seconds(1.5) - Expr::time();
        let rising = Expr::time() - seconds(2.6);
        let later = falling.combine(BinaryOp::Greater, &rising).select(falling, rising);
        let at = after(1.0).select(later, Expr::time() - seconds(0.5));
        c.operator("late", &delay(u, Expr::time() - at, 3.0, 0.0.into()))?;
        Ok(())
    });
    let mut run = simulator(&model, tight(1e-9));
    run.record(&["late"], Sampling::Every(0.01)).unwrap();
    run.advance(4.0).unwrap();
    for (time, late) in run.trace().times.iter().zip(run.trace().get("late").unwrap()) {
        let at = read(*time);
        if (at - 0.3).abs() > 1e-6 {
            assert_eq!(*late, f64::from(at > 0.3), "at {time} s");
        }
    }
}

#[test]
fn delays_out_of_range_stop_the_run() {
    let fail = |tau: Expr, maximum: f64| {
        let model = single(|c| {
            let x = c.variable("x", "1")?;
            c.equation(&x, now())?;
            c.operator("late", &delay(x, tau, maximum, 0.0.into()))?;
            Ok(())
        });
        let mut run = simulator(&model, Settings::default());
        let message = text(&run.advance(10.0).unwrap_err());
        // What was reached before can be used.
        assert_eq!(run.trace().times.last().copied().unwrap_or(0.0), run.time());
        (message, run.time())
    };
    let (message, time) = fail(0.1 * Expr::time() + seconds(0.1), 0.5);
    for part in ["`late`", "maximum of 0.5 s", "delays.rs"] {
        assert!(message.contains(part), "{part} is missing in {message}");
    }
    assert!(time > 3.5 && time <= 4.0, "{time}");
    let (message, _) = fail(seconds(0.0), 0.5);
    assert!(message.contains("`late`") && message.contains("positive"), "{message}");

    // A varying delay needs a maximum, and the history cannot use variables.
    let library = Library::new();
    let mut c = ComponentBuilder::new(&library, "Test");
    let x = c.variable("x", "1").unwrap();
    let (tau, history) = (Expr::time(), Some(x.clone()));
    let open = Operator::Delay { input: x.clone(), delay: tau, maximum: None, history: None };
    let message = c.operator("open", &open).unwrap_err().to_string();
    assert!(message.contains("maximum") && message.contains("`time`"), "{message}");
    let own = Operator::Delay { input: x, delay: seconds(1.0), maximum: None, history };
    let message = c.operator("own", &own).unwrap_err().to_string();
    assert!(message.contains("history") && message.contains("`x`"), "{message}");
}

#[test]
fn the_derivative_of_a_delayed_signal_is_refused() {
    let model = single(|c| {
        let (x, y) = (c.variable("x", "1")?, c.variable("y", "1/s")?);
        c.equation(&x, now())?;
        let late = c.operator("late", &delay(x, seconds(0.5), 0.5, 0.0.into()))?;
        c.equation(y, late.der())
    });
    let message = text(&compile(&model, &Options::default()).err().unwrap());
    assert!(message.contains("derivative of a delayed"), "{message}");
    assert!(message.contains("delays.rs:"), "{message}");
}

#[test]
fn an_adjustable_delay_can_change_during_a_run() {
    let model = single(|c| {
        let tau = c.parameter("tau", 0.5, "s")?;
        let x = c.variable("x", "1")?;
        c.equation(&x, now())?;
        c.operator(
            "late",
            &Operator::Delay { input: x, delay: tau, maximum: None, history: None },
        )?;
        Ok(())
    });
    let options = Options { adjustable: vec!["tau".into()], ..Options::default() };
    let shared = Arc::new(compile(&model, &options).unwrap());
    let mut run = Simulator::new(shared, tight(1e-9)).unwrap();
    run.advance(2.0).unwrap();
    close(run.value("late").unwrap(), 1.5, 1e-9);
    run.set_parameter("tau", 0.2).unwrap();
    run.advance(5.0).unwrap();
    close(run.value("late").unwrap(), 4.8, 1e-9);
    // Values from so long ago are not kept.
    run.set_parameter("tau", 4.0).unwrap();
    let message = text(&run.advance(6.0).unwrap_err());
    assert!(message.contains("`late`") && message.contains("not known"), "{message}");
}

#[test]
fn delays_can_follow_each_other() {
    let model = single(|c| {
        let x = c.variable("x", "1")?;
        c.equation(&x, sin(now()))?;
        let first = c.operator("first", &delay(x, seconds(0.3), 0.3, sin(now() - 0.3)))?;
        let second = delay(2.0 * &first, seconds(0.4), 0.4, 2.0 * sin(now() - 0.7));
        c.operator("second", &second)?;
        Ok(())
    });
    let mut run = simulator(&model, tight(1e-9));
    run.advance(5.0).unwrap();
    for (time, value) in run.trace().times.iter().zip(run.trace().get("second").unwrap()) {
        close(*value, 2.0 * (time - 0.7).sin(), 1e-7);
    }
}

/// Averages over one second.
fn average(input: impl Fn() -> Expr) -> Model {
    single(|c| {
        let u = c.variable("u", "1")?;
        c.equation(&u, input())?;
        let window = seconds(1.0);
        let sum = c.operator("sum", &Operator::MovingIntegral { input: u.clone(), window })?;
        let mean = c.variable("mean", "1")?;
        c.equation(mean, sum / seconds(1.0))?;
        let all = Operator::Integral { input: u, initial: seconds(0.0), reset: None };
        c.operator("all", &all)?;
        Ok(())
    })
}

#[test]
fn a_moving_average_matches_its_closed_form() {
    let mut run = simulator(&average(|| 2.0.into()), Settings::default());
    run.record(&["mean", "all"], Sampling::Every(0.05)).unwrap();
    run.advance(4.0).unwrap();
    for (k, time) in run.trace().times.iter().enumerate() {
        close(run.trace().get("mean").unwrap()[k], 2.0 * time.min(1.0), 1e-6);
        close(run.trace().get("all").unwrap()[k], 2.0 * time, 1e-5);
    }

    let mut run = simulator(&average(|| 1.0 + sin(5.0 * now())), tight(1e-9));
    run.record(&["mean"], Sampling::Every(0.05)).unwrap();
    run.advance(4.0).unwrap();
    let whole = |t: f64| if t < 0.0 { 0.0 } else { t + (1.0 - (5.0 * t).cos()) / 5.0 };
    for (time, mean) in run.trace().times.iter().zip(run.trace().get("mean").unwrap()) {
        close(*mean, whole(*time) - whole(time - 1.0), 1e-7);
    }
}

#[test]
fn a_moving_average_stays_accurate_in_a_long_run() {
    let mut run = simulator(&average(|| 1000.0.into()), Settings::default());
    run.record(&["mean"], Sampling::Every(100.0)).unwrap();
    run.advance(5000.0).unwrap();
    let mean = run.trace().get("mean").unwrap();
    assert!(mean[1..].iter().all(|mean| (mean / 1000.0 - 1.0).abs() < 1e-5), "{mean:?}");
}

#[test]
fn a_moving_average_starts_from_zero_at_rest_too() {
    let mut run = simulator(&average(|| 2.0.into()), Settings::default());
    // The plain integral has no state of rest, so look at the average alone.
    assert!(run.start(&Start::Steady).is_err());
    let model = single(|c| {
        let window = seconds(1.0);
        c.operator("sum", &Operator::MovingIntegral { input: 2.0.into(), window })?;
        let x = c.variable("x", "1")?;
        c.equation(x.der() * seconds(1.0), 3.0 - x)
    });
    let mut run = simulator(&model, Settings::default());
    run.start(&Start::Steady).unwrap();
    assert_eq!(run.value("sum"), Some(0.0));
    close(run.value("x").unwrap(), 3.0, 1e-9);
    run.advance(2.0).unwrap();
    close(run.value("sum").unwrap(), 2.0, 1e-6);
}

// --- Shaped signals

/// A signal of 1 between 1 s and 2 s.
fn pulse(c: &mut ComponentBuilder, end: f64) -> Result<Expr, rustscape_ir::Diagnostic> {
    let u = c.discrete("u", "1", 0.0)?;
    let on = after(1.0).combine(BinaryOp::And, after(end).apply(UnaryOp::Not));
    let off = after(end);
    c.clause(&[
        (rustscape_ir::Trigger::BecomesTrue(on), &[(&u, 1.0.into())]),
        (rustscape_ir::Trigger::BecomesTrue(off), &[(&u, 0.0.into())]),
    ])?;
    Ok(u)
}

fn sampled(model: &Model, name: &str, until: f64) -> Vec<(f64, f64)> {
    let mut run = simulator(model, tight(1e-9));
    run.record(&[name], Sampling::Every(0.05)).unwrap();
    run.advance(until).unwrap();
    assert!(run.warnings().is_empty(), "{}", text(run.warnings()));
    run.trace().times.iter().copied().zip(run.trace().get(name).unwrap().iter().copied()).collect()
}

#[test]
fn steps_become_ramps() {
    let build = |end: f64| {
        single(|c| {
            let input = pulse(c, end)?;
            let (delay, rise, fall) = (seconds(0.2), seconds(0.5), seconds(0.25));
            let y = c.operator("y", &Operator::Transition { input, delay, rise, fall })?;
            let area = c.variable("area", "s")?;
            c.initial(&area, seconds(0.0), Priority::High)?;
            c.equation(area.der(), y)
        })
    };
    for (time, y) in sampled(&build(2.0), "y", 4.0) {
        let expected = if time < 2.2 { (time - 1.2) / 0.5 } else { 1.0 - (time - 2.2) / 0.25 };
        close(y, expected.clamp(0.0, 1.0), 1e-9);
    }
    // The input returns before the ramp is complete.
    for (time, y) in sampled(&build(1.3), "y", 4.0) {
        let expected =
            if time < 1.5 { (time - 1.2) / 0.5 } else { 0.6 * (1.0 - (time - 1.5) / 0.25) };
        close(y, expected.clamp(0.0, 1.0), 1e-9);
    }
    let area = sampled(&build(2.0), "area", 4.0).last().unwrap().1;
    close(area, 0.5 / 2.0 + 0.5 + 0.25 / 2.0, 1e-8);
}

#[test]
fn ramps_without_duration_are_delayed_steps() {
    let model = single(|c| {
        let input = pulse(c, 2.0)?;
        let none = || seconds(0.0);
        c.operator(
            "y",
            &Operator::Transition { input, delay: none(), rise: none(), fall: seconds(0.5) },
        )?;
        Ok(())
    });
    for (time, y) in sampled(&model, "y", 3.0) {
        if (time - 1.0).abs() > 1e-6 {
            let falling = 1.0 - ((time - 2.0) / 0.5).clamp(0.0, 1.0);
            close(y, if time < 1.0 { 0.0 } else { falling }, 1e-9);
        }
    }
}

#[test]
fn a_ramp_of_a_gradual_signal_gives_a_warning() {
    let model = single(|c| {
        let (delay, rise, fall) = (seconds(0.0), seconds(0.1), seconds(0.1));
        c.operator("y", &Operator::Transition { input: sin(now()), delay, rise, fall })?;
        Ok(())
    });
    let mut run = simulator(&model, Settings::default());
    run.advance(1.0).unwrap();
    let message = text(run.warnings());
    assert!(message.contains("`y`") && message.contains("gradually"), "{message}");
}

#[test]
fn a_limited_rate_follows_steps_and_curves() {
    let model = single(|c| {
        let input = pulse(c, 2.0)?;
        let (rise, fall) = (q(2.0, "1/s"), q(4.0, "1/s"));
        c.operator("y", &Operator::Slew { input, rise, fall })?;
        Ok(())
    });
    for (time, y) in sampled(&model, "y", 3.0) {
        let expected = if time < 2.0 { 2.0 * (time - 1.0) } else { 1.0 - 4.0 * (time - 2.0) };
        close(y, expected.clamp(0.0, 1.0), 1e-8);
    }

    // A sine whose slope is limited to one half. It leaves the sine where its
    // slope is one half, and follows a straight line until it meets it again.
    let model = single(|c| {
        let (rise, fall) = (q(0.5, "1/s"), q(0.5, "1/s"));
        let input = now().apply(UnaryOp::Cos);
        c.operator("y", &Operator::Slew { input, rise, fall })?;
        Ok(())
    });
    let leave = std::f64::consts::PI / 6.0;
    let line = |time: f64| leave.cos() - 0.5 * (time - leave);
    let meet = {
        let (mut low, mut high) = (2.0, 4.0);
        for _ in 0..60 {
            let middle = f64::midpoint(low, high);
            if line(middle) > f64::cos(middle) { low = middle } else { high = middle }
        }
        low
    };
    for (time, y) in sampled(&model, "y", 3.9) {
        let expected = if time < leave {
            time.cos()
        } else if time < meet {
            line(time)
        } else {
            // The sine rises more slowly than the limit until 3.67 s.
            if time > 3.66 {
                continue;
            }
            time.cos()
        };
        close(y, expected, 1e-6);
    }
}

#[test]
fn the_last_crossing_is_known() {
    let model = single(|c| {
        let x = c.variable("x", "1")?;
        c.equation(&x, sin(now()))?;
        for (name, direction) in
            [("up", Direction::Rising), ("down", Direction::Falling), ("any", Direction::Either)]
        {
            c.operator(name, &Operator::LastCrossing { input: x.clone(), direction })?;
        }
        Ok(())
    });
    let pi = std::f64::consts::PI;
    let mut run = simulator(&model, tight(1e-9));
    run.advance(3.0).unwrap();
    assert_eq!(run.value("down"), Some(-1.0));
    run.advance(4.0).unwrap();
    close(run.value("down").unwrap(), pi, 1e-8);
    close(run.value("any").unwrap(), pi, 1e-8);
    run.advance(7.0).unwrap();
    for (name, time) in [("up", 2.0 * pi), ("down", pi), ("any", 2.0 * pi)] {
        close(run.value(name).unwrap(), time, 1e-8);
    }
}

// --- Control of a run

/// A model with every operator that remembers something.
fn everything() -> Model {
    single(|c| {
        let x = c.variable("x", "1")?;
        c.initial(&x, 1.0, Priority::High)?;
        let drive = c.input("drive", "1", 0.0)?;
        let late = delay(&x, seconds(0.7), 0.7, 1.0.into());
        let late = c.operator("late", &late)?;
        c.equation(x.der() * seconds(1.0), -late + &drive)?;
        let window = seconds(0.4);
        c.operator("sum", &Operator::MovingIntegral { input: x, window })?;
        let part = || seconds(0.3);
        let (delay, rise, fall) = (part(), part(), part());
        let ramp = Operator::Transition { input: drive.clone(), delay, rise, fall };
        c.operator("ramp", &ramp)?;
        let rate = || q(1.5, "1/s");
        c.operator("slew", &Operator::Slew { input: drive, rise: rate(), fall: rate() })?;
        Ok(())
    })
}

#[test]
fn snapshots_include_the_past() {
    let names = ["x", "late", "sum", "ramp", "slew"];
    let shared = compiled(&everything());
    let mut run = Simulator::new(shared.clone(), tight(1e-9)).unwrap();
    run.record(&names, Sampling::Every(0.05)).unwrap();
    run.advance(1.0).unwrap();
    run.set_input("drive", 1.0).unwrap();
    // In the middle of the delay, the ramp and the limited rise.
    run.advance(1.4).unwrap();
    let saved = run.snapshot();
    run.advance(4.0).unwrap();
    let expected = run.trace().clone();
    let slew = |time: f64| (1.5 * (time - 1.0)).clamp(0.0, 1.0);
    let ramp = |time: f64| ((time - 1.3) / 0.3).clamp(0.0, 1.0);
    for (k, time) in expected.times.iter().enumerate() {
        close(expected.get("slew").unwrap()[k], slew(*time), 1e-8);
        close(expected.get("ramp").unwrap()[k], ramp(*time), 1e-8);
    }

    run.restore(&saved).unwrap();
    run.advance(4.0).unwrap();
    assert_eq!(run.trace(), &expected);
    let mut other = Simulator::new(shared, tight(1e-9)).unwrap();
    other.restore(&saved).unwrap();
    other.advance(4.0).unwrap();
    for name in names {
        assert_eq!(other.value(name), run.value(name), "{name}");
    }
}

#[test]
fn a_delayed_run_starts_from_saved_values() {
    // At rest without a history: the delayed signal equals its input.
    let model = single(|c| {
        let x = c.variable("x", "1")?;
        let u = c.input("u", "1", 4.0)?;
        let input = x.clone();
        let hold = Operator::Delay { input, delay: seconds(0.5), maximum: None, history: None };
        let late = c.operator("late", &hold)?;
        c.equation(x.der() * seconds(1.0), u - x - late)
    });
    let mut run = simulator(&model, tight(1e-9));
    run.start(&Start::Steady).unwrap();
    close(run.value("x").unwrap(), 2.0, 1e-9);
    run.advance(3.0).unwrap();
    close(run.value("x").unwrap(), 2.0, 1e-8);
    let point = run.operating_point();
    let mut other = simulator(&model, tight(1e-9));
    other.start(&Start::From(point)).unwrap();
    close(other.value("late").unwrap(), 2.0, 1e-8);
    other.advance(3.0).unwrap();
    close(other.value("x").unwrap(), 2.0, 1e-8);
}

#[test]
fn a_chart_reacts_to_a_delayed_signal() {
    let model = single(|c| {
        let x = c.variable("x", "1")?;
        c.initial(&x, 0.0, Priority::High)?;
        let late = c.operator("late", &delay(&x, seconds(0.25), 0.25, 0.0.into()))?;
        let mut chart = ChartBuilder::new();
        let (up, down) = (chart.mode("up"), chart.mode("down"));
        chart.equation(up, x.der(), q(1.0, "1/s"));
        chart.equation(down, x.der(), q(-1.0, "1/s"));
        chart.transition(up, down, late.combine(BinaryOp::Greater, 1.0));
        chart.transition(down, up, late.combine(BinaryOp::Less, -1.0));
        c.chart("direction", &chart).map(|_| ())
    });
    let mut run = simulator(&model, tight(1e-9));
    run.advance(10.0).unwrap();
    // x turns 0.25 s after it passes +1 and -1, so it moves by 2.5 each time.
    let mut expected = 1.25;
    for change in &run.trace().changes[1..] {
        close(change.time, expected, 1e-7);
        expected += 2.5;
    }
    assert_eq!(run.trace().changes.len(), 5);
}

// --- Jumps

/// How a model can make a delay jump.
#[derive(Debug, Clone, Copy)]
enum Jump {
    Event,
    Variable,
    Expression,
    Chart,
}

#[test]
fn a_delay_can_jump() {
    let model = |way: Jump, from: f64, to: f64| {
        single(|c| {
            let u = c.discrete("u", "1", 0.0)?;
            c.when(after(0.6), &[(&u, 1.0.into())])?;
            let (from, to, change) = (seconds(from), seconds(to), after(1.0));
            let tau = match way {
                Jump::Event => {
                    let tau = c.discrete("tau", "s", from)?;
                    c.when(change, &[(&tau, to)])?;
                    tau
                }
                Jump::Variable => {
                    let tau = c.variable("tau", "s")?;
                    c.equation(&tau, change.select(to, from))?;
                    tau
                }
                Jump::Expression => change.select(to, from),
                Jump::Chart => {
                    let tau = c.variable("tau", "s")?;
                    let mut chart = ChartBuilder::new();
                    let (before, later) = (chart.mode("before"), chart.mode("later"));
                    chart.equation(before, &tau, from);
                    chart.equation(later, &tau, to);
                    chart.transition(before, later, change);
                    c.chart("chart", &chart)?;
                    tau
                }
            };
            c.operator("late", &delay(u + now(), tau, 1.0, 0.0.into()))?;
            Ok(())
        })
    };
    let input = |at: f64| if at < 0.0 { 0.0 } else { at + f64::from(at > 0.6) };
    for way in [Jump::Event, Jump::Variable, Jump::Expression, Jump::Chart] {
        // The jump of the input at 0.6 s is skipped, or passed twice.
        for (from, to) in [(0.5, 0.2), (0.2, 0.8)] {
            let mut run = simulator(&model(way, from, to), tight(1e-9));
            run.record(&["late"], Sampling::Every(0.03)).unwrap();
            run.advance(2.0).unwrap();
            for (time, late) in run.trace().times.iter().zip(run.trace().get("late").unwrap()) {
                let at = time - if *time < 1.0 { from } else { to };
                if (at - 0.6).abs() > 1e-6 && at.abs() > 1e-6 {
                    close(*late, input(at), 1e-8);
                }
            }
        }
    }
}

#[test]
fn a_jump_of_a_replaced_variable_is_located() {
    // Nothing but the operators uses `u`, so that no equation is left for it.
    let model = single(|c| {
        let u = c.variable("u", "1")?;
        c.equation(&u, after(1.0).select(now() + 3.0, now()))?;
        let (rise, fall) = (q(2.0, "1/s"), q(1.0, "1/s"));
        c.operator("slew", &Operator::Slew { input: u.clone(), rise, fall })?;
        c.operator("late", &delay(u, seconds(0.5), 0.5, 0.0.into()))?;
        Ok(())
    });
    let mut run = simulator(&model, tight(1e-9));
    run.record(&["slew", "late"], Sampling::Every(0.07)).unwrap();
    run.advance(5.0).unwrap();
    for (k, time) in run.trace().times.iter().enumerate() {
        let slew = if *time < 1.0 { *time } else { (2.0 * time - 1.0).min(time + 3.0) };
        close(run.trace().get("slew").unwrap()[k], slew, 1e-8);
        let at = time - 0.5;
        let late = if at < 0.0 { 0.0 } else { at + if at < 1.0 { 0.0 } else { 3.0 } };
        close(run.trace().get("late").unwrap()[k], late, 1e-8);
    }
}

#[test]
fn a_swinging_delay_takes_few_steps() {
    // The time that is read passes the jump of the input again and again. The
    // input does not depend on the result, so these passages leave no trace.
    let model = single(|c| {
        let u = c.discrete("u", "1", 1.0)?;
        c.when(after(0.5), &[(&u, 3.0.into())])?;
        let tau = seconds(1.0) + seconds(0.9) * sin(5.0 * now());
        c.operator("late", &delay(u, tau, 2.0, 0.0.into()))?;
        Ok(())
    });
    let mut run = simulator(&model, Settings::default());
    run.advance(5.0).unwrap();
    for (time, late) in run.trace().times.iter().zip(run.trace().get("late").unwrap()) {
        let at = time - 1.0 - 0.9 * (5.0 * time).sin();
        if at.abs() > 1e-6 && (at - 0.5).abs() > 1e-6 {
            assert_eq!(
                *late,
                if at < 0.0 {
                    0.0
                } else if at < 0.5 {
                    1.0
                } else {
                    3.0
                }
            );
        }
    }
    let steps = run.trace().times.len();
    assert!(steps < 500, "{steps}");
}

#[test]
fn echoes_of_two_delays_die_out() {
    // A jump comes back after each sum of both delays. Once the echoes are smaller than
    // the tolerance, their number must not grow any more.
    let model = single(|c| {
        let x = c.variable("x", "1")?;
        let first = c.operator("first", &delay(&x, seconds(1.0), 1.0, 0.0.into()))?;
        let second = c.operator("second", &delay(&x, seconds(0.8716), 1.0, 0.0.into()))?;
        let jump = after(0.3).select(Expr::from(1.0), Expr::from(0.0));
        c.equation(&x, jump - 0.4 * first - 0.3 * second)
    });
    let events = |end: f64| {
        let mut run = simulator(&model, Settings::default());
        run.advance(end).unwrap();
        close(run.value("x").unwrap(), 1.0 / 1.7, 1e-6);
        run.statistics().events
    };
    let (first, second) = (events(100.0), events(200.0));
    println!("{first} {second}");
    assert!(second < 2 * first + 100 && second < 10_000, "{first} {second}");
}

#[test]
fn small_echoes_are_as_exact_as_large_ones() {
    // The equation is linear, so a jump of 1e-5 has 1e-5 of the answer. Its echoes are
    // small beside the typical size of one, but not beside the absolute tolerance, and
    // may not pass as kinks.
    let model = |size: f64| {
        single(|c| {
            let x = c.variable("x", "1")?;
            let first = c.operator("first", &delay(&x, seconds(1.0), 1.0, 0.0.into()))?;
            let second = c.operator("second", &delay(&x, seconds(0.8716), 1.0, 0.0.into()))?;
            let jump = after(0.3).select(Expr::from(size), Expr::from(0.0));
            c.equation(&x, jump - 0.5 * first - 0.4 * second)
        })
    };
    let (large, small) = (model(1.0), model(1e-5));
    let mut runs = [&large, &small].map(|own| simulator(own, Settings::default()));
    for k in 1..60 {
        // Away from all sums of both delays.
        let end = f64::from(k) + 0.3507;
        let [large, small] = runs.each_mut().map(|run| {
            run.advance(end).unwrap();
            run.value("x").unwrap()
        });
        assert!((small * 1e5 - large).abs() < 2e-4, "{end}: {small} {large}");
    }
}
