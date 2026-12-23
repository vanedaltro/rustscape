//! Operating points with chosen values.
#![allow(clippy::unwrap_used)]

mod common;

use std::sync::Arc;

use common::{close, single, text};
use rustscape_compile::{Options, compile};
use rustscape_ir::{BinaryOp, ChartBuilder, Expr, Model, Priority};
use rustscape_solve::{Settings, Simulator, Trim};

fn q(value: f64, unit: &str) -> Expr {
    Expr::quantity(value, unit)
}

fn run(model: &Model, names: &[&str]) -> Simulator {
    let adjustable = names.iter().map(|name| (*name).to_owned()).collect();
    let model = compile(model, &Options { adjustable, ..Options::default() }).unwrap();
    Simulator::new(Arc::new(model), Settings::default()).unwrap()
}

fn failure(run: &mut Simulator, request: &Trim) -> String {
    text(&run.trim(request).unwrap_err())
}

/// A vehicle with rolling and air resistance, driven by a force.
fn vehicle() -> Model {
    single(|c| {
        let force = c.input("force", "N", q(0.0, "N"))?;
        let other = c.input("other", "V", q(0.0, "V"))?;
        let mass = c.parameter("m", 1200.0, "kg")?;
        let drag = c.parameter("k", 0.4, "kg/m")?;
        let slope = c.parameter("slope", 0.0, "1")?;
        let (x, v) = (c.variable("x", "m")?, c.variable("v", "m/s")?);
        let y = c.variable("y", "V")?;
        let double = c.variable("double", "m/s")?;
        c.initial(&x, q(5.0, "m"), Priority::High)?;
        c.initial(&v, q(0.0, "m/s"), Priority::High)?;
        let g = q(9.81, "m/s^2");
        c.equation(x.der(), &v)?;
        c.equation(
            &mass * v.der(),
            force - drag * &v * v.apply(rustscape_ir::UnaryOp::Abs) - mass * g * slope,
        )?;
        c.equation(double, 2.0 * v)?;
        c.equation(y, other)
    })
}

#[test]
fn a_vehicle_keeps_its_speed() {
    let mut run = run(&vehicle(), &["slope", "k"]);
    let request = Trim::default().fix("v", 30.0).free("force").moving("x");
    run.trim(&request).unwrap();
    close(run.value("force").unwrap(), 0.4 * 900.0, 1e-7);
    close(run.value("der(v)").unwrap(), 0.0, 1e-12);
    assert_eq!(run.value("x"), Some(5.0));
    run.advance(100.0).unwrap();
    close(run.value("v").unwrap(), 30.0, 1e-9);
    close(run.value("x").unwrap(), 3005.0, 1e-3);

    // The slope that holds the vehicle at 20 m/s without any force.
    let request = Trim::default().fix("double", 40.0).free("slope").moving("x");
    run.set_input("force", 0.0).unwrap();
    run.trim(&request).unwrap();
    close(run.parameter("slope").unwrap(), -0.4 * 400.0 / (1200.0 * 9.81), 1e-12);

    // A given acceleration at a given speed and place.
    let request = Trim::default().fix("v", 10.0).fix("x", 7.0).fix("der(v)", 1.5).free("force");
    let request = request.moving("x").moving("v");
    run.set_parameter("slope", 0.0).unwrap();
    run.trim(&request).unwrap();
    close(run.value("force").unwrap(), 1200.0 * 1.5 + 40.0, 1e-8);
    close(run.value("x").unwrap(), 7.0, 1e-12);
}

#[test]
fn requests_that_cannot_be_met_are_explained() {
    let mut run = run(&vehicle(), &["k"]);
    let message = failure(&mut run, &Trim::default().fix("v", 30.0).free("force"));
    assert!(message.contains("`v` cannot be held while `x` rests"), "{message}");
    assert!(message.contains("name states that keep moving"), "{message}");
    let message = failure(&mut run, &Trim::default().fix("v", 30.0).free("other").moving("x"));
    assert!(message.contains("`v` cannot be held"), "{message}");
    let message = failure(&mut run, &Trim::default().fix("v", 30.0).moving("x"));
    assert!(message.contains("1 fixed and 0 free"), "{message}");
    let request = Trim::default().fix("v", 30.0).free("force").free("other").moving("x");
    let message = failure(&mut run, &request);
    assert!(message.contains("fixed: `v`; free: `force`, `other`"), "{message}");
    let request = Trim::default().fix("v", 30.0).free_within("force", -50.0, 200.0).moving("x");
    let message = failure(&mut run, &request);
    assert!(message.contains("no operating point with `v` = 30"), "{message}");
    assert!(message.contains("`force` at 200"), "{message}");
    // Nothing was changed.
    assert_eq!(run.parameter("k"), Some(0.4));
    let request = Trim::default().fix("w", 1.0).fix("force", 1.0).free("m").moving("force");
    let message = failure(&mut run, &request);
    assert!(message.contains("there is no variable `w`"), "{message}");
    assert!(message.contains("`force` is an input"), "{message}");
    assert!(message.contains("`m` is neither an input nor an adjustable parameter"), "{message}");
    let message = failure(&mut run, &Trim::default().moving("y"));
    assert!(message.contains("`y` is not a state") && message.contains("`x`"), "{message}");
    let request = Trim::default().fix("v", f64::NAN).free_within("force", 1.0, 0.0);
    let message = failure(&mut run, &request);
    assert!(message.contains("exclude every value") && message.contains("NaN"), "{message}");
}

#[test]
fn a_mode_that_depends_on_a_free_parameter_is_found() {
    // The gain is larger above the level, which is what is solved for.
    let model = single(|c| {
        let u = c.parameter("u", 0.0, "1")?;
        let y = c.variable("y", "1")?;
        let mut chart = ChartBuilder::new();
        let (low, high) = (chart.mode("low"), chart.mode("high"));
        chart.equation(low, &y, &u);
        chart.equation(high, &y, 10.0 * &u - 9.0);
        chart.initial(high, u.clone().combine(BinaryOp::Greater, 1.0));
        chart.transition(low, high, u.combine(BinaryOp::Greater, 1.0));
        c.chart("chart", &chart).map(|_| ())
    });
    let mut run = run(&model, &["u"]);
    run.trim(&Trim::default().fix("y", 11.0).free("u")).unwrap();
    close(run.parameter("u").unwrap(), 2.0, 1e-12);
    close(run.value("y").unwrap(), 11.0, 1e-9);
}

#[test]
fn a_poor_first_value_of_a_parameter_does_not_spoil_the_result() {
    let model = |first: f64| {
        single(move |c| {
            let p = c.parameter("p", first, "1")?;
            let (x, y) = (c.variable("x", "1")?, c.variable("y", "1")?);
            c.equation(&x, p.clone().apply(rustscape_ir::UnaryOp::Exp) + 0.01 * &y)?;
            c.equation(y, 3.0 * p + x.pow(2.0))
        })
    };
    // The values that belong to p = 2, by iterating y = 6 + (e^2 + y / 100)^2.
    let mut y: f64 = 6.0;
    for _ in 0..200 {
        y = 6.0 + (2.0_f64.exp() + 0.01 * y).powi(2);
    }
    let x = 2.0_f64.exp() + 0.01 * y;
    for first in [1e-12, 1e-9, 1e-6, 1.0, 5.0] {
        let mut run = run(&model(first), &["p"]);
        run.trim(&Trim::default().fix("x", x).free("p")).unwrap();
        close(run.parameter("p").unwrap(), 2.0, 1e-8);
        close(run.value("y").unwrap(), y, 1e-6);
    }
}
