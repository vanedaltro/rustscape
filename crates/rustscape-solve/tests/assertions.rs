//! Conditions that are checked while a model runs.
#![allow(clippy::unwrap_used)]

mod common;

use std::sync::Arc;

use common::{close, compiled, simulator, single, text, tight};
use rustscape_compile::{Options, compile};
use rustscape_ir::{Action, BinaryOp, ComponentBuilder, Expr, Library, Model, Priority, UnaryOp};
use rustscape_solve::{Settings, Simulator, Start};

fn second() -> Expr {
    Expr::quantity(1.0, "s")
}

fn metres(value: f64) -> Expr {
    Expr::quantity(value, "m")
}

fn above(a: impl Into<Expr>, b: impl Into<Expr>) -> Expr {
    b.into().combine(BinaryOp::Less, a)
}

/// A plant with a tank that drains at 0.1 m/s from 1 m.
fn draining(action: Action) -> Model {
    let mut library = Library::new();
    let mut c = ComponentBuilder::new(&library, "Tank");
    let level = c.variable("level", "m").unwrap();
    // Equal to the level, so that the compiler removes one of them.
    let gauge = c.variable("gauge", "m").unwrap();
    c.initial(&level, metres(1.0), Priority::High).unwrap();
    c.equation(level.der(), Expr::quantity(-0.1, "m/s")).unwrap();
    c.equation(&gauge, &level).unwrap();
    c.assert(above(&gauge, metres(0.3)), "the tank runs dry", action).unwrap();
    let tank = c.finish().unwrap();
    let tank = library.add(tank);
    let mut c = ComponentBuilder::new(&library, "Plant");
    c.child("tank", tank).unwrap();
    let plant = c.finish().unwrap();
    let plant = library.add(plant);
    library.flatten(plant).unwrap()
}

#[test]
fn a_tank_below_its_minimum_stops_the_run() {
    let model = draining(Action::Error);
    assert!(model.dump().contains("tank: 0.3 < tank.gauge else error \"the tank runs dry\""));
    let mut run = simulator(&model, Settings::default());
    run.advance(6.9).unwrap();
    let errors = run.advance(20.0).unwrap_err();
    let message = text(&errors);
    println!("{message}");
    assert_eq!(errors.len(), 1);
    for part in
        ["error: assertion violated at 7", ": the tank runs dry", "`tank`", "assertions.rs:"]
    {
        assert!(message.contains(part), "{part} is not in {message}");
    }
    let reached = "`tank.gauge` reached 0.3 m, and the limit is 0.3 m";
    assert!(message.contains(reached), "{message}");
    // The results reach up to the violation.
    close(run.time(), 7.0, 1e-6);
    close(run.value("tank.level").unwrap(), 0.3, 1e-6);
    assert!(run.value("tank.gauge").unwrap() > 0.3);
    close(*run.trace().times.last().unwrap(), 7.0, 1e-6);
    assert_eq!(text(&run.advance(20.0).unwrap_err()), message);
}

/// `(level > 5 or level > 0.1) and gauge > 0.3` fails because of the last part
/// alone, so the limit of 5 m is not to blame.
#[test]
fn only_the_part_that_failed_is_blamed() {
    let mut library = Library::new();
    let mut c = ComponentBuilder::new(&library, "Tank");
    let level = c.variable("level", "m").unwrap();
    c.initial(&level, metres(1.0), Priority::High).unwrap();
    c.equation(level.der(), Expr::quantity(-0.1, "m/s")).unwrap();
    let either = above(&level, metres(5.0)).combine(BinaryOp::Or, above(&level, metres(0.1)));
    let both = either.combine(BinaryOp::And, above(&level, metres(0.3)));
    c.assert(both, "the tank runs dry", Action::Error).unwrap();
    let tank = c.finish().unwrap();
    let tank = library.add(tank);
    let mut run = simulator(&library.flatten(tank).unwrap(), Settings::default());
    let message = text(&run.advance(20.0).unwrap_err());
    assert!(message.contains("`level` reached 0.3 m, and the limit is 0.3 m"), "{message}");
    assert!(!message.contains("limit is 5 m"), "{message}");
}

#[test]
fn a_warning_lets_the_run_go_on() {
    let mut run = simulator(&draining(Action::Warn), Settings::default());
    run.advance(9.0).unwrap();
    let message = text(run.warnings());
    assert!(message.starts_with("warning: assertion violated at 7"), "{message}");
    assert_eq!(run.warnings().len(), 1);

    let mut other = simulator(&draining(Action::Ignore), Settings::default());
    other.advance(9.0).unwrap();
    assert_eq!(other.warnings(), []);
    // Watching has no influence on the steps.
    assert_eq!(run.trace().times, other.trace().times);
}

fn wave() -> Expr {
    (Expr::time() / second()).apply(UnaryOp::Sin)
}

#[test]
fn each_violation_is_reported_once() {
    let model = single(|c| {
        let x = c.variable("x", "1")?;
        c.equation(&x, wave())?;
        c.assert(above(0.5, &x), "too high", Action::Warn)
    });
    let mut run = simulator(&model, Settings { max_step: Some(0.2), ..tight(1e-9) });
    run.advance(14.0).unwrap();
    let expected = [0.0, 2.0, 4.0].map(|k| k * std::f64::consts::PI + 0.5_f64.asin());
    println!("{}", text(run.warnings()));
    assert_eq!(run.warnings().len(), 3);
    for (warning, expected) in run.warnings().iter().zip(expected) {
        let words: Vec<&str> = warning.message.split(' ').collect();
        let at = words.iter().position(|word| *word == "at").unwrap();
        close(words[at + 1].parse().unwrap(), expected, 1e-6);
    }
}

#[test]
fn the_start_is_checked() {
    let model = |only_at_start: bool, action| {
        single(|c| {
            let x = c.variable("x", "m")?;
            c.initial(&x, metres(-1.0), Priority::High)?;
            c.equation(x.der(), Expr::quantity(1.0, "m/s"))?;
            let positive = above(&x, metres(0.0));
            if only_at_start {
                c.assert_at_start(positive, "starts below zero", action)
            } else {
                c.assert(positive, "is below zero", action)
            }
        })
    };
    let mut run = simulator(&model(true, Action::Error), Settings::default());
    let message = text(&run.start(&Start::Targets).unwrap_err());
    assert!(message.contains("violated at 0 s: starts below zero"), "{message}");
    let mut run = simulator(&model(false, Action::Error), Settings::default());
    let message = text(&run.advance(1.0).unwrap_err());
    assert!(message.contains("violated at 0 s: is below zero"), "{message}");
    let mut run = simulator(&model(false, Action::Warn), Settings::default());
    run.advance(3.0).unwrap();
    assert_eq!(run.warnings().len(), 1);
    // Later only the start counts.
    let falling = single(|c| {
        let x = c.variable("x", "m")?;
        c.initial(&x, metres(1.0), Priority::High)?;
        c.equation(x.der(), Expr::quantity(-1.0, "m/s"))?;
        c.assert_at_start(above(&x, metres(0.0)), "", Action::Error)
    });
    let mut run = simulator(&falling, Settings::default());
    run.advance(3.0).unwrap();
}

#[test]
fn parameters_are_checked_before_anything_is_solved() {
    let model = single(|c| {
        let r = c.parameter("r", 2.0, "Ohm")?;
        let x = c.variable("x", "1")?;
        // Has no solution, which would be noticed later.
        let square = x.pow(2.0);
        c.equation(square, &r / Expr::quantity(1.0, "Ohm"))?;
        c.assert(above(r, Expr::quantity(0.0, "Ohm")), "r must be positive", Action::Error)
    });
    let options = Options { adjustable: vec!["r".to_owned()], ..Options::default() };
    let model = Arc::new(compile(&model, &options).unwrap());
    let mut run = Simulator::new(model, Settings::default()).unwrap();
    run.advance(1.0).unwrap();
    run.set_parameter("r", -1.0).unwrap();
    let message = text(&run.advance(2.0).unwrap_err());
    assert!(message.contains("violated at 1 s: r must be positive"), "{message}");
    run.set_parameter("r", 4.0).unwrap();
    run.advance(2.0).unwrap();
    close(run.value("x").unwrap(), 2.0, 1e-6);
    run.set_parameter("r", -1.0).unwrap();
    let message = text(&run.start(&Start::Targets).unwrap_err());
    assert!(message.contains("violated before the start: r must be positive"), "{message}");
}

#[test]
fn a_fixed_parameter_out_of_range_is_found_by_the_compiler() {
    let model = |action| {
        single(|c| {
            let r = c.parameter("r", -2.0, "Ohm")?;
            let x = c.variable("x", "Ohm")?;
            c.equation(x, &r)?;
            c.assert(above(r, Expr::quantity(0.0, "Ohm")), "r must be positive", action)
        })
    };
    let message = text(&compile(&model(Action::Error), &Options::default()).err().unwrap());
    assert!(message.contains("assertion violated: r must be positive"), "{message}");
    assert!(message.contains("assertions.rs:"), "{message}");
    // A warning belongs to a run, and an adjustable parameter can be corrected.
    assert!(compile(&model(Action::Warn), &Options::default()).is_ok());
    let options = Options { adjustable: vec!["r".to_owned()], ..Options::default() };
    assert!(compile(&model(Action::Error), &options).is_ok());
}

#[test]
fn an_event_can_violate_an_assertion() {
    let model = |action| {
        single(|c| {
            let count = c.discrete("count", "1", 0.0)?;
            let x = c.variable("x", "1")?;
            c.initial(&x, 0.0, Priority::High)?;
            c.equation(x.der() * second(), &count)?;
            let late = above(Expr::time(), second());
            c.when(late, &[(&count, &count + 1.0)])?;
            c.assert(above(0.5, &count), "counted", action)
        })
    };
    let mut run = simulator(&model(Action::Error), Settings::default());
    let message = text(&run.advance(2.0).unwrap_err());
    assert!(message.contains("counted"), "{message}");
    close(run.time(), 1.0, 1e-6);
    let mut run = simulator(&model(Action::Warn), Settings::default());
    run.advance(2.0).unwrap();
    assert_eq!(run.warnings().len(), 1);
    close(run.value("x").unwrap(), 1.0, 1e-6);
}

#[test]
fn violations_are_reported_in_the_order_of_time() {
    let model = single(|c| {
        let x = c.variable("x", "1")?;
        c.equation(&x, Expr::time() / second())?;
        c.assert(above(3.0, &x), "third", Action::Error)?;
        c.assert(above(2.0, &x), "second", Action::Warn)?;
        c.assert(above(1.0, &x), "first", Action::Warn)?;
        c.assert(above(3.0, &x), "also third", Action::Error)?;
        c.assert(above(4.0, &x), "never", Action::Warn)
    });
    let mut run = simulator(&model, Settings::default());
    let errors = run.advance(10.0).unwrap_err();
    assert_eq!(errors.len(), 2, "{}", text(&errors));
    assert!(errors[0].message.ends_with("third") && errors[1].message.ends_with("also third"));
    let warnings = run.warnings();
    assert_eq!(warnings.len(), 2, "{}", text(warnings));
    assert!(warnings[0].message.ends_with("first") && warnings[1].message.ends_with("second"));
}

#[test]
fn a_restored_run_finds_the_same_violation() {
    let model = compiled(&draining(Action::Error));
    let mut run = Simulator::new(model, Settings::default()).unwrap();
    run.advance(5.0).unwrap();
    let snapshot = run.snapshot();
    let first = text(&run.advance(9.0).unwrap_err());
    run.restore(&snapshot).unwrap();
    close(run.time(), 5.0, 0.0);
    assert_eq!(text(&run.advance(9.0).unwrap_err()), first);
}

#[test]
fn a_condition_must_be_true_or_false() {
    let library = Library::new();
    let mut c = ComponentBuilder::new(&library, "Wrong");
    let x = c.variable("x", "m").unwrap();
    let error = c.assert(&x, "no condition", Action::Error).unwrap_err().to_string();
    assert!(error.contains("assertions.rs:"), "{error}");
    assert!(c.assert(above(&x, second()), "wrong unit", Action::Error).is_err());
}

#[test]
fn a_domain_can_check_every_connection_point() {
    use rustscape_ir::{DomainBuilder, Shape};
    let mut library = Library::new();
    let mut d = DomainBuilder::new(&library, "gas");
    let p = d.across("p", "Pa", Shape::SCALAR).unwrap();
    d.through("q", "kg/s", Shape::SCALAR).unwrap();
    d.assert(above(p, Expr::quantity(0.0, "Pa")), "vacuum", Action::Error).unwrap();
    let gas = d.finish().unwrap();
    let gas = library.add_domain(gas);
    let mut c = ComponentBuilder::new(&library, "Leak");
    let port = c.node("port", gas).unwrap();
    let p = c.across(port, "p").unwrap();
    c.equation(p, Expr::quantity(1.0, "Pa") * (1.0 - Expr::time() / second())).unwrap();
    c.branch("flow", "q", port, None).unwrap();
    let leak = c.finish().unwrap();
    let leak = library.add(leak);
    let mut run = simulator(&library.flatten(leak).unwrap(), Settings::default());
    let message = text(&run.advance(3.0).unwrap_err());
    println!("{message}");
    assert!(message.contains("vacuum") && message.contains("port"), "{message}");
    close(run.time(), 1.0, 1e-6);
}
