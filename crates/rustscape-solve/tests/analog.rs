//! What analog hardware description languages need: filters, events, requests
//! to the simulator, switches, limits and random numbers.
#![allow(clippy::unwrap_used, clippy::many_single_char_names, clippy::float_cmp)]

mod common;

use std::f64::consts::PI;
use std::fmt::Write;

use common::{close, simulator, single, text, tight};
use rustscape_ir::{
    BinaryOp, ComponentBuilder, Crossing, Diagnostic, Direction, Expr, Law, Library, Model, Origin,
    Polynomial, Stop, Table, Trigger, UnaryOp,
};
use rustscape_solve::{Analysis, Complex, Progress, Sampling, Settings, Simulator, Start};

fn seconds(value: f64) -> Expr {
    Expr::quantity(value, "s")
}

fn after(time: f64) -> Expr {
    Expr::time().combine(BinaryOp::Greater, seconds(time))
}

/// A plain number that is `before` up to a time and `later` from then on.
fn step(time: f64, before: f64, later: f64) -> Expr {
    after(time).select(later, before)
}

fn wave(period: f64) -> Expr {
    (Expr::time() * (2.0 * PI) / seconds(period)).apply(UnaryOp::Sin)
}

fn numbers(list: &[f64]) -> Polynomial {
    Polynomial::Coefficients(list.iter().map(|x| Expr::from(*x)).collect())
}

fn roots(list: &[(f64, f64)]) -> Polynomial {
    Polynomial::Roots(list.iter().map(|(a, b)| (Expr::from(*a), Expr::from(*b))).collect())
}

fn from_rest(model: &Model, tolerance: f64) -> Simulator {
    let mut run = simulator(model, tight(tolerance));
    run.start(&Start::Steady).unwrap();
    run
}

fn run(model: &Model, until: f64) -> Simulator {
    let mut run = simulator(model, tight(1e-9));
    run.advance(until).unwrap();
    run
}

fn define_error(define: impl FnOnce(&mut ComponentBuilder) -> Result<(), Diagnostic>) -> String {
    let library = Library::new();
    let mut builder = ComponentBuilder::new(&library, "Test");
    define(&mut builder).unwrap_err().to_string()
}

// --- Integrals

#[test]
fn a_circular_integral_stays_in_its_range() {
    for (rate, offset) in [(3.0, 0.0), (-2.5, -0.25), (0.7, 5.0)] {
        let model = single(|c| {
            let input = Expr::from(1.0) * Expr::quantity(rate, "1/s");
            let start = Expr::from(0.1);
            c.circular_integral("x", &input, Some(&start), &1.0.into(), Some(&offset.into()))?;
            Ok(())
        });
        let mut run = simulator(&model, tight(1e-9));
        run.record(&[], Sampling::Every(0.0137)).unwrap();
        run.advance(5.0).unwrap();
        let trace = run.trace();
        for (time, x) in trace.times.iter().zip(trace.get("x").unwrap()) {
            let whole = 0.1 + rate * time;
            let expected = offset + (whole - offset).rem_euclid(1.0);
            assert!((offset..offset + 1.0).contains(x), "{x} at {time}");
            // Right at the end of a turn, both ends are correct.
            let miss = (x - expected).abs();
            assert!(miss.min(1.0 - miss) < 1e-7, "{x} instead of {expected} at {time}");
        }
    }
}

/// The phase must stay accurate however many turns there were. A plain
/// integral would have an error that grows with its value.
#[test]
fn a_circular_integral_keeps_its_accuracy() {
    let model = single(|c| {
        // The frequency 1 + 0.5 sin(t) has the integral t + 0.5 (1 - cos(t)).
        let slow = (Expr::time() / seconds(1.0)).apply(UnaryOp::Sin);
        let input = (slow * 0.5 + 1.0) * Expr::quantity(1.0, "1/s");
        c.circular_integral("x", &input, None, &1.0.into(), None)?;
        Ok(())
    });
    let mut run = simulator(&model, tight(1e-9));
    run.advance(300.0).unwrap();
    let expected = (300.0 + 0.5 * (1.0 - 300.0_f64.cos())).rem_euclid(1.0);
    close(run.value("x").unwrap(), expected, 2e-6);
}

#[test]
fn a_circular_integral_needs_a_positive_modulus() {
    let mut library = Library::new();
    let mut c = ComponentBuilder::new(&library, "Test");
    let m = c.parameter("m", -1.0, "1").unwrap();
    c.circular_integral("x", &Expr::quantity(1.0, "1/s"), None, &m, None).unwrap();
    let component = c.finish().unwrap();
    let id = library.add(component);
    let model = library.flatten(id).unwrap();
    let errors = rustscape_compile::compile(&model, &rustscape_compile::Options::default());
    let message = text(&errors.unwrap_err());
    assert!(message.contains("modulus of a circular integral must be positive"), "{message}");
}

#[test]
fn an_integral_waits_while_it_is_held() {
    let model = single(|c| {
        let hold = after(1.0).combine(BinaryOp::And, after(2.0).apply(UnaryOp::Not));
        let initial = Expr::from(5.0);
        c.integral("y", &Expr::quantity(1.0, "1/s"), Some(&initial), Some(&hold))?;
        Ok(())
    });
    let mut run = simulator(&model, tight(1e-9));
    for (time, expected) in [(0.0, 5.0), (0.5, 5.5), (1.5, 5.0), (3.0, 6.0)] {
        run.advance(time).unwrap();
        close(run.value("y").unwrap(), expected, 1e-8);
    }
}

/// An operating point has the given initial value or, without one, an input of
/// zero.
#[test]
fn integrals_have_an_operating_point() {
    let model = single(|c| {
        let per_second = Expr::quantity(1.0, "1/s");
        let given = c.integral("given", &per_second, Some(&3.0.into()), None)?;
        let loose = c.variable("loose", "1")?;
        let found = c.integral("found", &((4.0 - &loose) * &per_second), None, None)?;
        c.equation(&loose, found * 2.0)?;
        let seen = c.variable("seen", "1")?;
        c.equation(seen, given * 10.0)
    });
    let mut run = from_rest(&model, 1e-9);
    close(run.value("given").unwrap(), 3.0, 1e-9);
    close(run.value("seen").unwrap(), 30.0, 1e-8);
    close(run.value("found").unwrap(), 2.0, 1e-9);
    // In time, the first grows and the second rests.
    run.advance(1.0).unwrap();
    close(run.value("given").unwrap(), 4.0, 1e-8);
    close(run.value("found").unwrap(), 2.0, 1e-8);
}

// --- Filters

/// The step response of (1 - s/z) / ((1 - s/p) (1 - s/p*)) by partial fractions:
/// 1 + 2 Re(A exp(p t)) with A the residue of H(s)/s at p.
fn second_order(zero: f64, pole: Complex, time: f64) -> f64 {
    let one = Complex::new(1.0, 0.0);
    let conjugate = Complex::new(pole.re, -pole.im);
    let top = one - pole / Complex::new(zero, 0.0);
    // d/ds (1 - s/p) at p is -1/p, and the other factor is 1 - p/p*.
    let below = pole * (Complex::new(-1.0, 0.0) / pole) * (one - pole / conjugate);
    let factor = top / below;
    let size = (pole.re * time).exp();
    let turned = Complex::new(size * (pole.im * time).cos(), size * (pole.im * time).sin());
    1.0 + 2.0 * (factor * turned).re
}

#[test]
fn laplace_filters_agree_in_all_forms() {
    let pole = Complex::new(-1.0, 2.0);
    // The same polynomials: 1 + s/10 and 1 + 2/5 s + 1/5 s^2.
    let tops = [roots(&[(-10.0, 0.0)]), numbers(&[1.0, 0.1])];
    let bottoms = [roots(&[(-1.0, 2.0), (-1.0, -2.0)]), numbers(&[1.0, 0.4, 0.2, 0.0])];
    let model = single(|c| {
        let u = step(1.0, 0.0, 1.0);
        for (i, top) in tops.iter().enumerate() {
            for (j, bottom) in bottoms.iter().enumerate() {
                c.laplace(&format!("y{i}{j}"), &u, top, bottom)?;
            }
        }
        Ok(())
    });
    let mut run = from_rest(&model, 1e-9);
    for time in [1.3, 2.0, 3.7] {
        run.advance(time).unwrap();
        let expected = second_order(-10.0, pole, time - 1.0);
        for name in ["y00", "y01", "y10", "y11"] {
            close(run.value(name).unwrap(), expected, 1e-7);
        }
    }
}

/// A zero at the origin is a derivative, a pole there an integral.
#[test]
fn roots_at_zero_stand_for_a_plain_power() {
    let model = single(|c| {
        // s / (1 + s) turns a step into exp(-t); 1 / s turns it into a ramp.
        let u = step(1.0, 0.0, 1.0);
        c.laplace("high", &u, &roots(&[(0.0, 0.0)]), &roots(&[(-1.0, 0.0)]))?;
        c.laplace("sum", &u, &roots(&[]), &roots(&[(0.0, 0.0)]))?;
        Ok(())
    });
    let mut run = simulator(&model, tight(1e-9));
    run.advance(2.5).unwrap();
    close(run.value("high").unwrap(), (-1.5_f64).exp(), 1e-7);
    close(run.value("sum").unwrap(), 1.5, 1e-7);
}

#[test]
fn filters_reject_impossible_data() {
    let u = Expr::from(1.0);
    let lonely =
        define_error(|c| c.laplace("y", &u, &numbers(&[1.0]), &roots(&[(-1.0, 2.0)])).map(|_| ()));
    assert!(lonely.contains("needs its conjugate"), "{lonely}");
    let zero =
        define_error(|c| c.laplace("y", &u, &numbers(&[1.0]), &numbers(&[0.0, 0.0])).map(|_| ()));
    assert!(zero.contains("denominator of this filter is zero"), "{zero}");
    let late = define_error(|c| {
        let (n, d) = (numbers(&[1.0]), numbers(&[0.0, 1.0]));
        c.sampled_filter("y", &u, &n, &d, &seconds(1.0), None, None).map(|_| ())
    });
    assert!(late.contains("first coefficient"), "{late}");
    let empty = define_error(|c| c.laplace("y", &u, &numbers(&[]), &numbers(&[1.0])).map(|_| ()));
    assert!(empty.contains("coefficients"), "{empty}");
    let unit = define_error(|c| {
        let one = Polynomial::Coefficients(vec![seconds(1.0)]);
        c.laplace("y", &u, &numbers(&[1.0]), &one).map(|_| ())
    });
    assert!(unit.contains("cannot use in a filter"), "{unit}");
}

/// The odd powers of (1 + (s/a)^2) (1 + (s/b)^2) cancel only up to rounding if
/// the roots are not given in pairs.
#[test]
fn conjugate_roots_may_come_in_any_order() {
    let steps = || (1..12).map(f64::from);
    for (a, b) in steps().flat_map(|a| steps().map(move |b| (0.7 * a, 1.1 * b))) {
        single(|c| {
            let list = roots(&[(0.0, a), (0.0, b), (0.0, -a), (0.0, -b)]);
            c.laplace("y", &1.0.into(), &numbers(&[1.0]), &list).map(|_| ())
        });
    }
    let infinite = define_error(|c| {
        let far = roots(&[(f64::INFINITY, 0.0)]);
        c.laplace("y", &1.0.into(), &numbers(&[1.0]), &far).map(|_| ())
    });
    assert!(infinite.contains("must be finite"), "{infinite}");
}

/// Roots can come from parameters, which are only known later.
#[test]
fn roots_can_be_parameters() {
    let compiled = |define: &dyn Fn(&mut ComponentBuilder)| {
        let mut library = Library::new();
        let mut c = ComponentBuilder::new(&library, "Test");
        define(&mut c);
        let component = c.finish().unwrap();
        let id = library.add(component);
        let model = library.flatten(id).unwrap();
        rustscape_compile::compile(&model, &rustscape_compile::Options::default())
            .map(|_| model)
            .map_err(|errors| text(&errors))
    };
    // 1 / (1 + 2/5 s + 1/5 s^2) as before, without the zero.
    let laplace = |second: f64| {
        compiled(&move |c: &mut ComponentBuilder| {
            let a = c.parameter("a", 2.0, "1").unwrap();
            let b = c.parameter("b", second, "1").unwrap();
            let poles = Polynomial::Roots(vec![((-1.0).into(), a), ((-1.0).into(), b)]);
            c.laplace("y", &step(1.0, 0.0, 1.0), &numbers(&[1.0]), &poles).unwrap();
        })
    };
    let mut run = from_rest(&laplace(-2.0).unwrap(), 1e-9);
    run.advance(2.0).unwrap();
    // 1 - exp(-t) (cos 2t + sin(2t) / 2)
    let expected = 1.0 - (-1.0_f64).exp() * (2.0_f64.cos() + 2.0_f64.sin() / 2.0);
    close(run.value("y").unwrap(), expected, 1e-7);
    let message = laplace(-2.5).unwrap_err();
    assert!(message.contains("needs its conjugate"), "{message}");
    let sampled = compiled(&|c: &mut ComponentBuilder| {
        let p = c.parameter("p", 0.0, "1").unwrap();
        let poles = Polynomial::Roots(vec![(p, 0.0.into())]);
        let period = seconds(0.1);
        c.sampled_filter("y", &1.0.into(), &roots(&[]), &poles, &period, None, None).unwrap();
    });
    let message = sampled.unwrap_err();
    assert!(message.contains("must be written as a number"), "{message}");
}

/// A pole of a sampled filter at zero stands for 1 / z, a delay by one sample.
#[test]
fn sampled_roots_at_zero_are_delays() {
    let origin = (0.0, 0.0);
    let model = single(|c| {
        let t = Expr::time() / seconds(1.0);
        let mut add = |name: &str, zeros: &[(f64, f64)], poles: &[(f64, f64)]| {
            c.sampled_filter(name, &t, &roots(zeros), &roots(poles), &seconds(0.1), None, None)
        };
        add("late", &[], &[origin])?;
        add("same", &[origin], &[origin])?;
        // y[n] = 0.5 y[n-1] + x[n-1]
        add("mixed", &[], &[origin, (0.5, 0.0)])?;
        Ok(())
    });
    let run = run(&model, 0.55);
    // 0.4 + 0.3 / 2 + 0.2 / 4 + 0.1 / 8
    for (name, expected) in [("late", 0.4), ("same", 0.5), ("mixed", 0.6125)] {
        close(run.value(name).unwrap(), expected, 1e-9);
    }
    let early = define_error(|c| {
        let (zero, pole) = (roots(&[origin]), roots(&[(0.5, 0.0)]));
        c.sampled_filter("y", &1.0.into(), &zero, &pole, &seconds(0.1), None, None).map(|_| ())
    });
    assert!(early.contains("samples of the future"), "{early}");
}

/// A filter with a pole at z = 1 adds up its input. It has an operating point
/// only where the input is zero.
#[test]
fn a_sampled_filter_can_add_up() {
    let period = seconds(0.1);
    let model = single(|c| {
        let u = step(0.05, 0.0, 1.0);
        c.sampled_filter("sum", &u, &numbers(&[1.0]), &numbers(&[1.0, -1.0]), &period, None, None)?;
        // These cancel only up to rounding: 1, 1.3, 0.3 * 1.3 + 0.7 + 1.
        let slow = numbers(&[1.0, -0.3, -0.7]);
        c.sampled_filter("slow", &u, &numbers(&[1.0]), &slow, &period, None, None)?;
        Ok(())
    });
    for start in [Start::Steady, Start::Targets] {
        let mut run = simulator(&model, tight(1e-9));
        run.start(&start).unwrap();
        run.advance(0.35).unwrap();
        close(run.value("sum").unwrap(), 3.0, 1e-9);
        close(run.value("slow").unwrap(), 2.09, 1e-9);
    }
    // In a loop, 1 - y / 4 has to be zero.
    let model = single(|c| {
        let u = c.variable("u", "1")?;
        let (n, d) = (numbers(&[0.0, 1.0]), numbers(&[1.0, -1.0]));
        let y = c.sampled_filter("y", &u, &n, &d, &period, None, None)?;
        c.equation(u, 1.0 - y / 4.0)
    });
    close(from_rest(&model, 1e-9).value("y").unwrap(), 4.0, 1e-9);
}

/// y[n] = 0.5 y[n-1] + 0.5 x[n] approaches a step by halves.
#[test]
fn a_sampled_filter_works_at_its_samples() {
    let model = single(|c| {
        let u = step(0.38, 0.0, 1.0);
        let (n, d) = (numbers(&[0.5]), numbers(&[1.0, -0.5]));
        let period = seconds(0.1);
        c.sampled_filter("y", &u, &n, &d, &period, None, None)?;
        c.sampled_filter("p", &u, &n, &roots(&[(0.5, 0.0)]), &period, None, None)?;
        let (slow, first) = (seconds(0.02), seconds(0.05));
        c.sampled_filter("ramp", &u, &n, &d, &period, Some(&slow), Some(&first))?;
        // Without memory it only holds the samples of a changing value.
        let t = Expr::time() / seconds(1.0);
        c.sampled_filter("held", &t, &numbers(&[1.0]), &numbers(&[1.0]), &period, None, None)?;
        // A delay by two samples.
        let two = numbers(&[0.0, 0.0, 1.0]);
        c.sampled_filter("late", &t, &two, &numbers(&[1.0]), &period, None, None)?;
        Ok(())
    });
    let mut run = simulator(&model, tight(1e-9));
    for (time, y, held, late) in [
        (0.36, 0.0, 0.3, 0.1),
        (0.41, 0.5, 0.4, 0.2),
        (0.55, 0.75, 0.5, 0.3),
        (0.99, 63.0 / 64.0, 0.9, 0.7),
    ] {
        run.advance(time).unwrap();
        for (name, expected) in [("y", y), ("p", y), ("held", held), ("late", late)] {
            close(run.value(name).unwrap(), expected, 1e-9);
        }
    }
    // The samples of the third are at 0.05, 0.15 and so on.
    let mut run = simulator(&model, tight(1e-9));
    for (time, expected) in [(0.44, 0.0), (0.46, 0.25), (0.48, 0.5), (0.56, 0.625), (0.6, 0.75)] {
        run.advance(time).unwrap();
        close(run.value("ramp").unwrap(), expected, 1e-9);
    }
}

/// Before the first sample, the input was the same for ever.
#[test]
fn a_sampled_filter_starts_at_rest() {
    let model = single(|c| {
        // At z = 1, the gain is (1 + 2) / (1 - 0.25) = 4.
        let (n, d) = (numbers(&[1.0, 2.0]), numbers(&[1.0, -0.25]));
        let u = c.variable("u", "V")?;
        let y = c.sampled_filter("y", &u, &n, &d, &seconds(0.1), None, None)?;
        // The input depends on the output: u = 3 V - y / 8.
        c.equation(u, Expr::quantity(3.0, "V") - y / 8.0)
    });
    let mut run = from_rest(&model, 1e-9);
    // y = 4 u and u = 3 - y / 8 give u = 2.
    close(run.value("u").unwrap(), 2.0, 1e-9);
    close(run.value("y").unwrap(), 8.0, 1e-9);
    run.advance(1.0).unwrap();
    close(run.value("y").unwrap(), 8.0, 1e-8);
}

// --- Delays and ramps

#[test]
fn a_delay_without_a_maximum_keeps_its_first_value() {
    let model = single(|c| {
        let t = Expr::time() / seconds(1.0);
        let varying = seconds(0.5) + Expr::time() * 0.1;
        c.absolute_delay("kept", &t, &varying, None)?;
        c.absolute_delay("varied", &t, &varying, Some(&seconds(0.6)))?;
        c.absolute_delay("fixed", &t, &seconds(0.25), None)?;
        Ok(())
    });
    let mut run = simulator(&model, tight(1e-9));
    run.advance(0.8).unwrap();
    close(run.value("kept").unwrap(), 0.3, 1e-8);
    close(run.value("varied").unwrap(), 0.8 - 0.58, 1e-8);
    run.advance(3.0).unwrap();
    close(run.value("kept").unwrap(), 2.5, 1e-8);
    // The maximum counts from 1 s on.
    close(run.value("varied").unwrap(), 2.4, 1e-8);
    close(run.value("fixed").unwrap(), 2.75, 1e-8);
}

#[test]
fn an_interrupted_ramp_keeps_the_slope_of_a_whole_one() {
    let model = single(|c| {
        let one = seconds(1.0);
        // Up at 1 s, back at 1.5 s.
        let back = after(1.0).select(after(1.5).select(0.0, 1.0), 0.0);
        c.proportional_transition("back", &back, None, Some(&one), None)?;
        // Up at 1 s, further up at 1.5 s: from the first origin to 2 in 1 s.
        let on = after(1.0).select(after(1.5).select(2.0, 1.0), 0.0);
        c.proportional_transition("on", &on, None, Some(&one), None)?;
        // Not interrupted.
        c.proportional_transition(
            "whole",
            &step(1.0, 0.0, 1.0),
            None,
            Some(&one),
            Some(&seconds(3.0)),
        )?;
        Ok(())
    });
    let mut run = simulator(&model, tight(1e-9));
    for (time, back, on, whole) in [
        (1.25, 0.25, 0.25, 0.25),
        (1.75, 0.25, 1.0, 0.75),
        (2.0, 0.0, 1.5, 1.0),
        (2.3, 0.0, 2.0, 1.0),
    ] {
        run.advance(time).unwrap();
        for (name, expected) in [("back", back), ("on", on), ("whole", whole)] {
            close(run.value(name).unwrap(), expected, 1e-8);
        }
    }
}

/// The time of one ramp depends on a condition that no input has. The start of
/// the other must not depend on that, nor on their order.
#[test]
fn ramps_with_different_conditions_start_right() {
    for order in [["z", "q"], ["q", "z"]] {
        let model = single(|c| {
            for name in order {
                let (input, delay) = if name == "z" {
                    let input = after(1.0).select(after(1.1).select(3.0, 1.0), 0.0);
                    (input, after(1.05).select(seconds(0.1), seconds(1.0)))
                } else {
                    let up = after(1.5).select(after(1.75).select(0.0, 1.0), 0.0);
                    (after(1.0).select(up, 1.0), seconds(0.0))
                };
                let (rise, fall) = (seconds(1.0), seconds(2.0));
                c.proportional_transition(name, &input, Some(&delay), Some(&rise), Some(&fall))?;
            }
            Ok(())
        });
        let mut run = simulator(&model, tight(1e-9));
        // From 1 s, q falls by 1/2 per second, from 1.5 s it rises by 1, and
        // from 1.75 s it falls again. The step to 3 comes at 1.2 s and replaces
        // the one to 1, which would come later.
        for (time, z, q) in
            [(0.0, 0.0, 1.0), (1.5, 0.9, 0.75), (1.75, 1.65, 1.0), (2.0, 2.4, 0.875)]
        {
            run.advance(time).unwrap();
            close(run.value("z").unwrap(), z, 1e-7);
            close(run.value("q").unwrap(), q, 1e-7);
        }
    }
}

/// A sine leaves a limit of half its largest slope at 1/3 s, where its own slope
/// is as steep, and is behind until then from the start.
#[test]
fn a_limited_slope_does_not_disturb_another() {
    let model = single(|c| {
        let per_second = |rate| Expr::quantity(rate, "1/s");
        c.limited_slope("wave", &wave(1.0), &per_second(PI), None)?;
        let fall = per_second(-0.5);
        let pulse = after(1.0).select(after(3.0).select(0.0, 1.0), 0.0);
        c.limited_slope("pulse", &pulse, &per_second(2.0), Some(&fall))?;
        Ok(())
    });
    let mut run = simulator(&model, tight(1e-8));
    for (time, expected) in
        [(0.2, 0.2 * PI), (0.32, (0.64 * PI).sin()), (0.5, (2.0 * PI / 3.0).sin() - PI / 6.0)]
    {
        run.advance(time).unwrap();
        close(run.value("wave").unwrap(), expected, 1e-6);
    }
    for (time, expected) in [(0.9, 0.0), (1.25, 0.5), (2.0, 1.0), (4.0, 0.5), (5.5, 0.0)] {
        run.advance(time).unwrap();
        close(run.value("pulse").unwrap(), expected, 1e-7);
    }
}

#[test]
fn a_ramp_of_one_nanosecond_has_its_shape() {
    let model = single(|c| {
        let u = after(1e-8).select(5.0, 0.0);
        c.proportional_transition("y", &u, None, Some(&seconds(1e-9)), None)?;
        Ok(())
    });
    // The event itself must be found much closer than the ramp is long.
    let mut run = simulator(&model, Settings { event_tolerance: 1e-14, ..tight(1e-9) });
    for part in [0.25, 0.5, 0.9] {
        run.advance(1e-8 + part * 1e-9).unwrap();
        close(run.value("y").unwrap(), 5.0 * part, 1e-4);
    }
}

// --- Events

/// Adds a count of an event.
fn count(c: &mut ComponentBuilder, name: &str, trigger: Trigger<Expr>) -> Result<Expr, Diagnostic> {
    let n = c.discrete(name, "1", 0.0)?;
    let last = c.discrete(&format!("{name}_at"), "s", seconds(-1.0))?;
    c.clause(&[(trigger, &[(&n, n.previous() + 1.0), (&last, Expr::time())])])?;
    Ok(n)
}

#[test]
fn crossings_have_a_direction() {
    let model = single(|c| {
        let v = c.variable("v", "V")?;
        c.equation(&v, wave(1e-3) * Expr::quantity(1.0, "V"))?;
        let of = || Crossing::of(&v);
        count(c, "up", of().direction(Direction::Rising).trigger())?;
        count(c, "down", of().direction(Direction::Falling).trigger())?;
        count(c, "both", of().trigger())?;
        count(c, "toward", of().toward(&step(5.25e-3, 1.0, -1.0)).trigger())?;
        count(c, "none", of().toward(&2.0.into()).trigger())?;
        count(c, "gated", of().direction(Direction::Rising).enabled(&after(4.5e-3)).trigger())?;
        c.last_crossing("last", &of().direction(Direction::Rising))?;
        Ok(())
    });
    let mut run = simulator(&model, tight(1e-7));
    run.advance(0.9e-3).unwrap();
    close(run.value("last").unwrap(), -1.0, 0.0);
    run.advance(10.25e-3).unwrap();
    // The zero at the start is no crossing. Rising zeros are at whole
    // milliseconds, falling ones between them.
    let expected = [
        ("up", 10.0),
        ("down", 10.0),
        ("both", 20.0),
        ("toward", 5.0 + 5.0),
        ("none", 0.0),
        ("gated", 6.0),
    ];
    for (name, expected) in expected {
        assert_eq!(run.value(name), Some(expected), "{name}");
    }
    close(run.value("last").unwrap(), 10e-3, 1e-8);
}

/// Touching zero from one side is no crossing.
#[test]
fn a_value_keeps_the_side_that_it_came_from() {
    let model = single(|c| {
        // 1, then exactly 0, then 1, then 0, then -1.
        let stairs = after(1.0).select(
            after(2.0).select(after(3.0).select(after(4.0).select(-1.0, 0.0), 1.0), 0.0),
            1.0,
        );
        count(c, "up", Crossing::of(&stairs).direction(Direction::Rising).trigger())?;
        count(c, "down", Crossing::of(&stairs).direction(Direction::Falling).trigger())?;
        Ok(())
    });
    let mut run = run(&model, 5.0);
    assert_eq!(run.value("up"), Some(0.0));
    assert_eq!(run.value("down"), Some(1.0));
    close(run.value("down_at").unwrap(), 4.0, 1e-9);
    assert_eq!(run.advance(6.0).unwrap(), Progress::Reached);
}

#[test]
fn a_crossing_is_as_close_as_it_asks_for() {
    let coarse = Settings { event_tolerance: 1e-3, ..tight(1e-9) };
    let lateness = |refine: &dyn Fn(Crossing<Expr>) -> Crossing<Expr>| {
        let model = single(|c| {
            // Crosses at 1/3 s with a slope of 300 per second.
            let value = Expr::time() / seconds(1.0) * 300.0 - 100.0;
            count(c, "n", refine(Crossing::of(&value)).trigger())?;
            Ok(())
        });
        let mut run = simulator(&model, coarse.clone());
        run.advance(1.0).unwrap();
        assert_eq!(run.value("n"), Some(1.0));
        run.value("n_at").unwrap() - 1.0 / 3.0
    };
    let free = lateness(&|crossing| crossing);
    let timely = lateness(&|crossing| crossing.within(&seconds(1e-9)));
    let small = lateness(&|crossing| crossing.closer_than(&1e-6.into()));
    assert!(free > 1e-8 && free < 1e-3, "{free}");
    assert!((0.0..=1e-9).contains(&timely), "{timely}");
    assert!((0.0..=1e-6 / 300.0).contains(&small), "{small}");
}

#[test]
fn a_threshold_counts_at_the_start() {
    let model = single(|c| {
        let one = Expr::from(1.0);
        count(c, "above", Crossing::of(&one).or_above_at_start())?;
        count(c, "crossed", Crossing::of(&one).trigger())?;
        let later = Expr::time() / seconds(1.0) - 0.5;
        count(c, "later", Crossing::of(&later).or_above_at_start())?;
        let falling = 0.5 - Expr::time() / seconds(1.0);
        count(c, "falling", Crossing::of(&falling).or_above_at_start())?;
        Ok(())
    });
    let run = run(&model, 1.0);
    for (name, expected) in [("above", 1.0), ("crossed", 0.0), ("later", 1.0), ("falling", 1.0)] {
        assert_eq!(run.value(name), Some(expected), "{name}");
    }
    assert_eq!(run.value("above_at"), Some(0.0));
    assert_eq!(run.value("falling_at"), Some(0.0));
    close(run.value("later_at").unwrap(), 0.5, 1e-9);
}

/// Steps end exactly at timers, although they are long otherwise.
#[test]
fn timers_are_exact() {
    let model = single(|c| {
        count(c, "often", Trigger::Timer(seconds(0.0), Some(seconds(0.1))))?;
        count(c, "once", Trigger::Timer(seconds(0.33), None))?;
        count(c, "never", Trigger::Timer(seconds(-1.0), None))?;
        let gate = after(0.45);
        let slow = Trigger::Timer(seconds(0.2), Some(seconds(0.2)));
        count(c, "gated", Trigger::While(Box::new(slow), gate))?;
        Ok(())
    });
    let mut run = simulator(&model, tight(1e-6));
    run.advance(0.95).unwrap();
    for (name, expected) in [("often", 10.0), ("once", 1.0), ("never", 0.0), ("gated", 2.0)] {
        assert_eq!(run.value(name), Some(expected), "{name}");
    }
    assert_eq!(run.value("once_at"), Some(0.33));
    assert_eq!(run.value("often_at"), Some(9.0 * 0.1));
}

/// A timer that cannot be followed is an error, not silence.
#[test]
fn impossible_timers_are_reported() {
    let failure = |first: Expr, period: f64| {
        let model = single(|c| {
            let timer = Trigger::Timer(first, Some(seconds(period)));
            count(c, "n", timer)?;
            Ok(())
        });
        text(&simulator(&model, tight(1e-6)).advance(2.0).unwrap_err())
    };
    let short = failure(seconds(1.0), 1e-18);
    assert!(short.contains("with a period of 0.000000000000000001 s cannot go on"), "{short}");
    let unknown =
        failure((Expr::time() / seconds(1.0) - 9.0).apply(UnaryOp::Sqrt) * seconds(1.0), 1.0);
    assert!(unknown.contains("begins at NaN s"), "{unknown}");
}

/// A model can set the time of its next event itself.
#[test]
fn a_timer_follows_its_latest_time() {
    let model = single(|c| {
        // Each event comes twice as late as the one before.
        let next = c.discrete("next", "s", seconds(0.1))?;
        let n = c.discrete("n", "1", 0.0)?;
        let timer = Trigger::Timer(next.clone(), None);
        c.clause(&[(timer, &[(&next, Expr::time() * 2.0), (&n, n.previous() + 1.0)])])
    });
    let run = run(&model, 1.0);
    // At 0.1, 0.2, 0.4 and 0.8 s.
    assert_eq!(run.value("n"), Some(4.0));
    close(run.value("next").unwrap(), 1.6, 1e-12);
}

#[test]
fn a_sequence_sees_what_was_assigned_before() {
    let tick = |time: f64| Trigger::Timer(seconds(time), None);
    let model = single(|c| {
        let x = c.discrete("x", "1", 1.0)?;
        // Both happen at 1 s, only the second at 2 s.
        c.sequence(&[
            (Trigger::Start, &[(&x, 10.0.into())]),
            (tick(1.0), &[(&x, x.previous() + 5.0)]),
            (Trigger::Any(vec![tick(1.0), tick(2.0)]), &[(&x, x.previous() * 2.0)]),
        ])?;
        // Of a clause, only the first case happens.
        let y = c.discrete("y", "1", 1.0)?;
        c.clause(&[
            (tick(1.0), &[(&y, y.previous() + 5.0)]),
            (tick(1.0), &[(&y, y.previous() * 2.0)]),
        ])
    });
    let mut run = simulator(&model, tight(1e-6));
    run.advance(0.5).unwrap();
    assert_eq!(run.value("x"), Some(10.0));
    run.advance(1.5).unwrap();
    assert_eq!((run.value("x"), run.value("y")), (Some(30.0), Some(6.0)));
    run.advance(2.5).unwrap();
    assert_eq!(run.value("x"), Some(60.0));
}

/// What an assignment needs is checked with the values that it gets, not with
/// those before the sequence.
#[test]
fn a_sequence_checks_what_it_uses() {
    let origin = Origin::Source { file: "line.tbl".into(), line: 1, column: 1 };
    let columns = [vec![0.0, 1.0], vec![0.0, 1.0]];
    let units = Library::new().units;
    let table = Table::from_columns(&units, &columns, 1, "1E", &origin).unwrap();
    let result = |before: f64, later: f64| {
        let model = single(|c| {
            let (x, y) = (c.discrete("x", "1", before)?, c.discrete("y", "1", 0.0)?);
            let tick = || Trigger::Timer(seconds(0.5), None);
            let found = Expr::lookup(&table, vec![x.previous()]);
            c.sequence(&[(tick(), &[(&x, later.into())]), (tick(), &[(&y, found)])])
        });
        let mut run = simulator(&model, tight(1e-6));
        run.advance(1.0).map(|_| run.value("y")).map_err(|errors| text(&errors))
    };
    assert_eq!(result(5.0, 0.5), Ok(Some(0.5)));
    let outside = result(0.5, 5.0).unwrap_err();
    assert!(outside.contains("used outside its data"), "{outside}");
}

#[test]
fn a_model_knows_its_analysis() {
    let model = single(|c| {
        for (name, names) in [
            ("dc", &["dc"][..]),
            ("tran", &["tran"]),
            ("ic", &["ic"]),
            ("ac", &["ac"]),
            ("noise", &["noise"]),
            ("fixed", &["static"]),
            ("either", &["ac", "noise"]),
            ("other", &["unheard"]),
        ] {
            let is = c.analysis(names);
            let v = c.variable(name, "1")?;
            c.equation(v, is.select(1.0, 0.0))?;
        }
        let first = c.discrete("first", "1", 0.0)?;
        let only = Trigger::While(Box::new(Trigger::Start), c.analysis(&["tran"]));
        c.clause(&[(only, &[(&first, 1.0.into())])])
    });
    let holds = |run: &Simulator| -> Vec<&'static str> {
        ["dc", "tran", "ic", "ac", "noise", "fixed", "either", "other", "first"]
            .into_iter()
            .filter(|name| run.value(name) == Some(1.0))
            .collect()
    };
    let start = |analysis| {
        let mut run = simulator(&model, tight(1e-6));
        run.set_analysis(analysis);
        run.start(&Start::Steady).unwrap();
        run
    };
    assert_eq!(holds(&start(Analysis::OperatingPoint)), ["dc", "fixed"]);
    let mut run = start(Analysis::Transient);
    assert_eq!(holds(&run), ["tran", "ic", "fixed", "first"]);
    run.advance(1.0).unwrap();
    assert_eq!(holds(&run), ["tran", "first"]);
    let mut run = start(Analysis::Frequency);
    assert_eq!(holds(&run), ["ac", "fixed", "either"]);
    run.enter_small_signals().unwrap();
    assert_eq!(holds(&run), ["ac", "either"]);
    let mut run = start(Analysis::Noise);
    assert_eq!(holds(&run), ["noise", "fixed", "either"]);
    run.enter_small_signals().unwrap();
    assert_eq!(holds(&run), ["noise", "either"]);
}

/// A condition of the operating point releases its state in time.
#[test]
fn an_initial_condition_can_hold_only_at_the_start() {
    let model = single(|c| {
        let x = c.variable("x", "1")?;
        let start = c.analysis(&["ic"]);
        let falls = x.der() * seconds(1.0) + &x;
        c.either(start, (&x, &2.0.into()), (&falls, &0.0.into()))
    });
    let mut run = simulator(&model, tight(1e-9));
    run.start(&Start::Steady).unwrap();
    close(run.value("x").unwrap(), 2.0, 1e-9);
    run.advance(1.0).unwrap();
    close(run.value("x").unwrap(), 2.0 * (-1.0_f64).exp(), 1e-7);
}

#[test]
fn a_model_can_end_or_pause_the_run() {
    let model = single(|c| {
        let x = c.discrete("x", "1", 0.0)?;
        c.clause(&[(Trigger::End, &[(&x, Expr::time() / seconds(1.0))])])?;
        let t = Expr::time() / seconds(1.0);
        c.stop_on(&Crossing::of(&(&t - 1.0)).trigger(), Stop::Pause)?;
        c.stop_on(&Crossing::of(&(t - 2.0)).trigger(), Stop::Finish)
    });
    let mut run = simulator(&model, tight(1e-9));
    assert_eq!(run.advance(5.0).unwrap(), Progress::Paused);
    close(run.time(), 1.0, 1e-9);
    assert_eq!(run.value("x"), Some(0.0));
    assert!(!run.is_finished());
    assert_eq!(run.advance(5.0).unwrap(), Progress::Finished);
    close(run.time(), 2.0, 1e-9);
    close(run.value("x").unwrap(), 2.0, 1e-9);
    // It stays there.
    assert_eq!(run.advance(5.0).unwrap(), Progress::Finished);
    close(run.time(), 2.0, 1e-9);
    // A new start goes on from there.
    run.start(&Start::Targets).unwrap();
    assert_eq!(run.advance(2.5).unwrap(), Progress::Reached);
    run.finish().unwrap();
    assert_eq!(run.value("x"), Some(2.5));
    run.finish().unwrap();
    assert!(run.is_finished());
}

/// Whoever makes steps alone sees the end as well.
#[test]
fn single_steps_end_with_the_run() {
    let model = single(|c| {
        let x = c.discrete("x", "1", 0.0)?;
        c.clause(&[(Trigger::End, &[(&x, Expr::time() / seconds(1.0))])])?;
        c.stop_on(&Trigger::Timer(seconds(0.5), None), Stop::Finish)?;
        // Too late to matter.
        c.stop_on(&Trigger::End, Stop::Pause)
    });
    let mut run = simulator(&model, tight(1e-6));
    for _ in 0..1000 {
        run.step(1.0).unwrap();
    }
    assert!(run.is_finished());
    assert_eq!((run.time(), run.value("x")), (0.5, Some(0.5)));
    let mut run = simulator(&model, tight(1e-6));
    for _ in 0..3 {
        assert_eq!(run.advance(1.0).unwrap(), Progress::Finished);
    }
}

#[test]
fn a_model_can_stop_at_the_start() {
    let model = single(|c| c.stop_on(&Trigger::Start, Stop::Finish));
    let mut run = simulator(&model, tight(1e-9));
    assert_eq!(run.advance(5.0).unwrap(), Progress::Finished);
    assert_eq!(run.time(), 0.0);
}

#[test]
fn a_model_bounds_the_next_step() {
    let model = single(|c| {
        // Short steps only in the first half.
        let bound = after(0.5).select(seconds(f64::INFINITY), seconds(0.01));
        c.bound_step(bound)
    });
    let run = run(&model, 1.0);
    let trace = run.trace();
    let steps: Vec<(f64, f64)> =
        trace.times.windows(2).map(|pair| (pair[0], pair[1] - pair[0])).collect();
    assert!(steps.iter().filter(|(at, _)| *at < 0.49).all(|(_, step)| *step <= 0.01 + 1e-12));
    assert!(steps.iter().any(|(at, step)| *at > 0.5 && *step > 0.015), "{steps:?}");
    let bad = single(|c| c.bound_step(seconds(0.5) - Expr::time()));
    let message = text(&simulator(&bad, tight(1e-6)).advance(1.0).unwrap_err());
    assert!(message.contains("bound on the step is -"), "{message}");
}

/// The announced moment is a point of the results, and the run goes on.
#[test]
fn an_announced_discontinuity_is_an_event() {
    let model = single(|c| {
        let x = c.variable("x", "1")?;
        c.equation(x.der(), Expr::quantity(1.0, "1/s"))?;
        c.discontinuity(&Trigger::Timer(seconds(0.123), None))
    });
    let mut run = simulator(&model, tight(1e-9));
    run.record(&[], Sampling::Steps).unwrap();
    run.advance(1.0).unwrap();
    assert!(run.trace().times.contains(&0.123), "{:?}", run.trace().times);
    close(run.value("x").unwrap(), 1.0, 1e-9);
}

// --- Branches

/// A source of 10 V with 100 ohm feeds a contact with a load of 100 ohm: the
/// contact has either no voltage or no current.
#[test]
fn a_switch_has_no_voltage_or_no_current() {
    let model = single(|c| {
        let (v, i) = (c.variable("v", "V")?, c.variable("i", "A")?);
        let closed = after(1.0).combine(BinaryOp::And, after(2.0).apply(UnaryOp::Not));
        let none = (Expr::quantity(0.0, "V"), Expr::quantity(0.0, "A"));
        c.either(closed, (&v, &none.0), (&i, &none.1))?;
        c.equation(Expr::quantity(10.0, "V"), &i * Expr::quantity(200.0, "Ohm") + v)
    });
    let mut run = simulator(&model, tight(1e-9));
    for (time, v, i) in [(0.5, 10.0, 0.0), (1.5, 0.0, 0.05), (2.5, 10.0, 0.0)] {
        run.advance(time).unwrap();
        close(run.value("v").unwrap(), v, 1e-9);
        close(run.value("i").unwrap(), i, 1e-12);
    }
}

/// The output of an ideal amplifier is whatever makes its input zero.
#[test]
fn an_ideal_amplifier_is_an_indirect_equation() {
    let model = single(|c| {
        let ohm = |x| Expr::quantity(x, "Ohm");
        let volts = Expr::quantity(1.0, "V");
        let (minus, out) = (c.variable("minus", "V")?, c.variable("out", "V")?);
        // 1 kohm from the source and 5 kohm from the output.
        let source = wave(1.0) * volts;
        c.equation((source - &minus) / ohm(1e3), (&minus - &out) / ohm(5e3))?;
        c.equation(minus, Expr::quantity(0.0, "V"))
    });
    let run = run(&model, 0.3);
    close(run.value("out").unwrap(), -5.0 * (0.6 * PI).sin(), 1e-9);
}

/// A diode with a resistance inside: i = Is (exp((v - i r) / Vt) - 1). The
/// voltage for a wanted current is known in closed form.
fn diode_with_resistance(source: f64, limit: bool) -> Model {
    single(move |c| {
        let i = c.variable("i", "A")?;
        let u = c.variable("u", "V")?;
        let thermal = Expr::quantity(0.025, "V");
        c.equation(&u, Expr::quantity(source, "V") - &i * Expr::quantity(2.0, "Ohm"))?;
        let saturation = Expr::quantity(1e-14, "A");
        c.equation(&i, saturation * ((&u / &thermal).apply(UnaryOp::Exp) - 1.0))?;
        if limit {
            let critical = 0.025 * (0.025 / (std::f64::consts::SQRT_2 * 1e-14)).ln();
            c.limit_junction(&u, &thermal, &Expr::quantity(critical, "V"))?;
        }
        Ok(())
    })
}

#[test]
fn limits_do_not_change_a_solution() {
    for current in [1e-12_f64, 1e-3, 0.5, 40.0] {
        let source = 2.0 * current + 0.025 * (current / 1e-14).ln_1p();
        for limit in [false, true] {
            let run = from_rest(&diode_with_resistance(source, limit), 1e-9);
            let found = run.value("i").unwrap();
            // Far below the tolerance of 1 nA, only that counts.
            close(found, current, 1e-6 * current + 1e-17);
        }
    }
}

/// With limits, a stiff diode follows a fast source as without them.
#[test]
fn limits_do_not_change_a_simulation() {
    let rectifier = |limit: bool| {
        single(move |c| {
            let (v, i) = (c.variable("v", "V")?, c.variable("i", "A")?);
            let u = c.variable("u", "V")?;
            let thermal = Expr::quantity(0.025, "V");
            c.equation(&u, wave(1e-3) * Expr::quantity(10.0, "V") - &v)?;
            let growth = if limit {
                c.limited_exponential(&(&u / &thermal))?
            } else {
                (&u / &thermal).apply(UnaryOp::Exp)
            };
            c.equation(&i, Expr::quantity(1e-14, "A") * (growth - 1.0))?;
            let leak = &v / Expr::quantity(1e4, "Ohm");
            c.equation(v.der() * Expr::quantity(1e-6, "F"), &i - leak)?;
            c.initial(&v, Expr::quantity(0.0, "V"), rustscape_ir::Priority::High)
        })
    };
    let [plain, limited] = [false, true].map(|limit| {
        let mut run = simulator(&rectifier(limit), tight(1e-7));
        run.advance(3.3e-3).unwrap();
        run.value("v").unwrap()
    });
    close(limited, plain, 1e-5);
    assert!(plain > 8.0 && plain < 10.0, "{plain}");
}

/// A limiter of the model itself: at most 0.1 in each iteration.
#[test]
fn a_model_can_bring_its_own_limiter() {
    let model = single(|c| {
        let x = c.variable("x", "1")?;
        c.equation(&x * &x * &x, step(1.0, 1.0, 27.0))?;
        c.initial(&x, 1.0, rustscape_ir::Priority::None)?;
        c.limit(&x, |new, old| {
            let most = old + 0.1;
            new.combine(BinaryOp::Greater, &most).select(&most, new)
        })
    });
    let mut run = from_rest(&model, 1e-9);
    close(run.value("x").unwrap(), 1.0, 1e-9);
    run.advance(2.0).unwrap();
    close(run.value("x").unwrap(), 3.0, 1e-9);
    // From 1 to 3, it takes 20 iterations at least.
    assert!(run.statistics().newton_iterations >= 20, "{:?}", run.statistics());
}

#[test]
fn the_gate_limiter_leaves_the_solution_alone() {
    // A transistor in saturation: i = k/2 (vg - vt)^2, with feedback by a
    // resistor at the source: 10 V - i R = vg, so that with x = vg - 1 V:
    // 1e-3 x^2 = (9 - x) / 1e3, x^2 + x - 9 = 0.
    let model = single(|c| {
        let v = c.variable("v", "V")?;
        let volt = Expr::quantity(1.0, "V");
        let over = (&v - &volt) / &volt;
        let on = over.combine(BinaryOp::Greater, 0.0);
        let square = on.quiet().select(&over * &over, 0.0);
        c.equation(square, 10.0 - &v / &volt)?;
        c.limit_gate(&v, &volt)
    });
    let run = from_rest(&model, 1e-9);
    close(run.value("v").unwrap(), 1.0 + (37.0_f64.sqrt() - 1.0) / 2.0, 1e-8);
}

// --- Tables on isolines

/// A load line on a table of a curve: the spline through data of i = v^2
/// between 0 and 3 with the right slopes at both ends is v^2 itself.
#[test]
fn a_table_on_isolines_takes_part_in_equations() {
    let origin = Origin::Source { file: "curve.tbl".into(), line: 1, column: 1 };
    // Lines at 1 and 3 with the values w v^2.
    let mut rows = String::from("# w v i\n");
    for (w, v) in [(1.0, 0.0), (1.0, 1.0), (1.0, 2.5), (3.0, 0.0), (3.0, 2.0), (3.0, 4.0)] {
        writeln!(rows, "{w} {v} {}", w * v * v).unwrap();
    }
    let columns = Table::read_columns(&rows, &origin).unwrap();
    let units = Library::new().units;
    let table = Table::from_columns(&units, &columns, 2, "1E,2CL", &origin).unwrap();
    let model = single(|c| {
        let v = c.variable("v", "1")?;
        let w = c.variable("w", "1")?;
        c.equation(&w, 2.0 + Expr::time() / seconds(1.0) * 0.5)?;
        // w v^2 = 10 - v.
        c.equation(Expr::lookup(&table, vec![w, v.clone()]), 10.0 - v)
    });
    let mut run = simulator(&model, tight(1e-9));
    for time in [0.0, 1.0] {
        run.advance(time).unwrap();
        let w = 2.0 + 0.5 * time;
        close(run.value("v").unwrap(), ((1.0_f64 + 40.0 * w).sqrt() - 1.0) / (2.0 * w), 1e-8);
    }
    // At 2 s, w leaves the table.
    let message = text(&run.advance(3.0).unwrap_err());
    assert!(message.contains("coordinate 1 is 3"), "{message}");
}

/// A run that is taken up again repeats itself, with timers, crossings and
/// samples.
#[test]
fn a_restored_run_repeats_itself() {
    let model = single(|c| {
        let n = c.discrete("n", "1", 0.0)?;
        let timer = Trigger::Timer(seconds(0.03), Some(seconds(0.1)));
        let edge = Crossing::of(&wave(0.17)).trigger();
        c.clause(&[(Trigger::Any(vec![timer, edge]), &[(&n, n.previous() * 1.5 + 1.0)])])?;
        let one = numbers(&[1.0]);
        let decay = numbers(&[1.0, -0.5]);
        c.sampled_filter("y", &wave(0.3), &one, &decay, &seconds(0.07), None, None)?;
        Ok(())
    });
    let mut run = simulator(&model, tight(1e-7));
    run.advance(0.4).unwrap();
    let saved = run.snapshot();
    let mut ends = Vec::new();
    for _ in 0..2 {
        run.advance(1.0).unwrap();
        ends.push((run.value("n"), run.value("y")));
        run.restore(&saved).unwrap();
    }
    assert_eq!(ends[0], ends[1]);
}

// --- Random numbers

/// The numbers follow from the published recurrence alone.
#[test]
fn draws_at_events_repeat() {
    let model = single(|c| {
        let seed = c.discrete("seed", "1", 7.0)?;
        let x = c.discrete("x", "1", 0.0)?;
        let (value, next) = c.draw(Law::Uniform, &seed.previous(), &[2.0.into(), 6.0.into()])?;
        let timer = Trigger::Timer(seconds(0.1), Some(seconds(0.1)));
        c.clause(&[(timer, &[(&x, value), (&seed, next)])])
    });
    let mut run = simulator(&model, tight(1e-6));
    let mut state = 7_u32;
    for k in 1..=5 {
        run.advance(0.1 * f64::from(k) + 0.05).unwrap();
        state = state.wrapping_mul(69069).wrapping_add(1);
        let part = f64::from(state >> 9) / 8_388_608.0;
        let raised = (1.0 + part) * (1.0 + 1.0 / 8_388_608.0) - 1.0;
        close(run.value("x").unwrap(), 2.0 + 4.0 * raised, 1e-14);
        assert_eq!(run.value("seed"), Some(f64::from(state.cast_signed())));
    }
    let wrong = define_error(|c| c.draw(Law::Normal, &1.0.into(), &[]).map(|_| ()));
    assert!(wrong.contains("a draw needs 3 values, not 1"), "{wrong}");
}

/// Two instances of one component have separate pasts.
#[test]
fn instances_do_not_share_their_past() {
    let mut library = Library::new();
    let mut c = ComponentBuilder::new(&library, "Part");
    let rate = c.parameter("rate", 1.0, "1/s").unwrap();
    let x = c.circular_integral("x", &rate, None, &1.0.into(), None).unwrap();
    let period = seconds(0.1);
    let (n, d) = (numbers(&[1.0]), numbers(&[1.0]));
    c.sampled_filter("held", &(Expr::time() * &rate), &n, &d, &period, None, None).unwrap();
    c.last_crossing("last", &Crossing::of(&(x - 0.5)).direction(Direction::Rising)).unwrap();
    let part = c.finish().unwrap();
    let part = library.add(part);
    let mut c = ComponentBuilder::new(&library, "Whole");
    c.child("a", part).unwrap();
    let b = c.child("b", part).unwrap();
    c.set(b, "rate", Expr::quantity(0.3, "1/s")).unwrap();
    let whole = c.finish().unwrap();
    let whole = library.add(whole);
    let run = run(&library.flatten(whole).unwrap(), 1.75);
    for (name, expected) in [
        ("a.x", 0.75),
        ("b.x", 0.525),
        ("a.held", 1.7),
        ("b.held", 0.51),
        ("a.last", 1.5),
        ("b.last", 0.5 / 0.3),
    ] {
        close(run.value(name).unwrap(), expected, 1e-7);
    }
}

/// A steep limit passes its goal by more than the tolerance until the moment is
/// found. It must not turn back for that again and again.
#[test]
fn a_steep_slope_ends_where_its_input_is() {
    let model = single(|c| {
        let per_second = |rate| Expr::quantity(rate, "1/s");
        let pulse = after(1e-4).select(after(1.3e-3).select(0.0, 1.0), 0.0);
        c.limited_slope("y", &pulse, &per_second(1e3), Some(&per_second(-4e3)))?;
        Ok(())
    });
    let mut run = simulator(&model, tight(1e-9));
    for (time, expected) in [(0.6e-3, 0.5), (1.2e-3, 1.0), (1.4e-3, 0.6), (1.7e-3, 0.0)] {
        run.advance(time).unwrap();
        close(run.value("y").unwrap(), expected, 1e-5);
    }
}
