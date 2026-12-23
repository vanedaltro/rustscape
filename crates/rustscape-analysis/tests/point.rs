//! Operating points and trimming.
#![allow(clippy::unwrap_used, clippy::many_single_char_names)]

mod common;

use common::{close, experiment, q, single, text};
use rustscape_analysis::{Trim, operating_point, report, trim};
use rustscape_ir::{Expr, Model, Origin, UnaryOp};

/// 5 V, 1 kOhm and a diode in series.
fn diode() -> Model {
    let mut parts = common::parts::electrical().unwrap();
    let mut c = rustscape_ir::ComponentBuilder::new(&parts.library, "Diode");
    let (p, n) = (c.node("p", parts.domain).unwrap(), c.node("n", parts.domain).unwrap());
    let i = c.branch("i", "i", p, Some(n)).unwrap();
    let v = c.variable("v", "V").unwrap();
    c.equation(&v, c.across(p, "v").unwrap() - c.across(n, "v").unwrap()).unwrap();
    let exponent = (v / q(0.025, "V")).apply(UnaryOp::Exp);
    c.equation(i, q(1e-14, "A") * (exponent - 1.0)).unwrap();
    let diode = parts.library.add(c.finish().unwrap());

    let mut c = rustscape_ir::ComponentBuilder::new(&parts.library, "Clamp");
    let source = c.child("source", parts.source).unwrap();
    let r = c.child("r", parts.resistor).unwrap();
    let d = c.child("d", diode).unwrap();
    let ground = c.child("ground", parts.ground).unwrap();
    let mut join = |a, b, d, e| {
        let (a, b) = (c.port(a, b).unwrap(), c.port(d, e).unwrap());
        c.connect(a, b).unwrap();
    };
    join(source, "p", r, "p");
    join(r, "n", d, "p");
    join(d, "n", source, "n");
    join(source, "n", ground, "p");
    let circuit = parts.library.add(c.finish().unwrap());
    parts.library.flatten(circuit).unwrap()
}

#[test]
fn a_biased_diode_circuit_balances_its_currents() {
    let point = operating_point(&experiment(&diode(), &["r.R"])).unwrap();
    let (i, v) = (point.value("d.i").unwrap(), point.value("d.v").unwrap());
    close(i, point.value("r.i").unwrap(), 1e-12);
    close(i, (5.0 - v) / 1000.0, 1e-12);
    close(i / (1e-14 * ((v / 0.025).exp() - 1.0)), 1.0, 1e-6);
    assert!(point.report.is_satisfied(), "{}", point.report);
    assert!(point.report.equations.len() >= 6);
    // Everything can be found again in the source.
    let line = |origin: &Origin| matches!(origin, Origin::Source { .. } | Origin::Generated { .. });
    assert!(point.report.equations.iter().all(|e| line(&e.origin) && !e.text.is_empty()));
    let mut own = point.report.equations.iter().filter(|e| e.component == "d");
    assert!(own.any(|e| e.text.contains("exp") && e.text.contains("d.i")), "{}", point.report);
    assert_eq!(point.value("r.R"), Some(1000.0));
    assert_eq!(point.value("nothing"), None);
}

#[test]
fn a_motor_is_held_at_a_speed() {
    let load = 0.02;
    let base = experiment(&common::motor(), &["load"]).with("load", load);
    let point = trim(&base, &Trim::default().fix("w", 100.0).free("u")).unwrap();
    // Torque balance gives the current, then the voltage follows.
    let current = (1e-4 * 100.0 + load) / 0.05;
    close(point.value("i").unwrap(), current, 1e-10);
    close(point.value("u").unwrap(), 1.2 * current + 0.05 * 100.0, 1e-9);
    assert!(point.report.is_satisfied(), "{}", point.report);
    assert!(point.report.rates.iter().all(|rate| rate.rate.abs() < 1e-9), "{}", point.report);
    assert_eq!(point.report.rates.len(), 2);
}

#[test]
fn a_vehicle_has_zero_acceleration() {
    let request = Trim::default().fix("v", 25.0).free("force").moving("x");
    let mut point = trim(&experiment(&common::vehicle(), &[]), &request).unwrap();
    close(point.value("force").unwrap(), 150.0 + 0.4 * 625.0, 1e-7);
    let rate = |name: &str| point.report.rates.iter().find(|r| r.name == name).unwrap().rate;
    close(rate("v"), 0.0, 1e-12);
    close(rate("x"), 25.0, 1e-12);
    // The run goes on from there.
    point.run.advance(10.0).unwrap();
    close(point.run.value("v").unwrap(), 25.0, 1e-8);
}

#[test]
fn requests_that_make_no_sense_are_explained() {
    let base = experiment(&common::vehicle(), &[]);
    let message = text(&trim(&base, &Trim::default().fix("v", 1.0)).err().unwrap());
    assert!(message.contains("1 fixed and 0 free"), "{message}");
    let message = text(&trim(&base.clone().with("nothing", 1.0), &Trim::default()).err().unwrap());
    assert!(message.contains("neither an adjustable parameter nor an input"), "{message}");
    let message = text(&operating_point(&base.with("m", 1.0)).err().unwrap());
    assert!(message.contains("list it in the compiler options"), "{message}");
}

#[test]
fn equations_of_a_running_model_are_checked() {
    let mut run = experiment(&common::motor(), &[]).with("u", 3.0).simulator().unwrap();
    assert!(text(&report(&run).unwrap_err()).contains("has not started"));
    run.advance(0.05).unwrap();
    let report = report(&run).unwrap();
    assert!(report.is_satisfied(), "{report}");
    assert!(report.worst().unwrap().relative_error < 1e-6);
    assert!(report.rates.iter().any(|rate| rate.rate.abs() > 0.01));
}

#[test]
fn a_model_without_rest_is_explained() {
    let model = single(|c| {
        let x = c.variable("x", "m")?;
        c.equation(x.der(), Expr::quantity(1.0, "m/s"))
    });
    let message = text(&operating_point(&experiment(&model, &[])).err().unwrap());
    assert!(message.contains("no consistent values were found"), "{message}");
}

#[test]
fn equations_that_do_not_hold_are_marked() {
    let base = experiment(&common::motor(), &["load"]).with("u", 6.0);
    let mut point = operating_point(&base).unwrap();
    // The values are still those of the motor without a load.
    point.run.set_parameter("load", 0.02).unwrap();
    let report = report(&point.run).unwrap();
    assert!(!report.is_satisfied(), "{report}");
    let wrong: Vec<_> = report.equations.iter().filter(|e| !e.satisfied).collect();
    assert_eq!(wrong.len(), 1, "{report}");
    close(wrong[0].error.abs(), 0.02, 1e-9);
    assert_eq!(report.worst(), Some(wrong[0]));
    assert!(wrong[0].text.contains("load") && report.to_string().contains("NOT satisfied"));
}

#[test]
fn values_far_below_their_typical_size_are_not_missed_quietly() {
    // v = u^2 / 1 nA, to be held at 1 pA while its typical size is 1 A.
    let model = |typical: Option<f64>| {
        single(|c| {
            let u = c.input("u", "A", q(0.0, "A"))?;
            let (v, double) = (c.variable("v", "A")?, c.variable("double", "A")?);
            if let Some(size) = typical {
                c.nominal(&v, size)?;
                c.nominal(&u, 1e-10)?;
            }
            c.equation(double, 2.0 * &v)?;
            c.equation(q(1.0, "s") * v.der(), u.pow(2.0) / q(1.0, "nA") - &v)
        })
    };
    let held = |typical, name: &str, value| {
        trim(&experiment(&model(typical), &[]), &Trim::default().fix(name, value).free("u"))
    };
    let point = held(None, "v", 1e-12).unwrap();
    assert_eq!(point.value("v"), Some(1e-12));
    let message = text(point.run.warnings());
    assert!(message.contains("`v` is held at") && message.contains("typical size is 1"));
    // The variable was replaced by an expression, which cannot be held better.
    let message = text(&held(None, "double", 1e-12).err().unwrap());
    assert!(message.contains("`double` ended at") && message.contains("typical size"));
    let point = held(Some(1e-12), "v", 1e-12).unwrap();
    close(point.value("u").unwrap().abs(), 1e-21_f64.sqrt(), 1e-15);
    assert_eq!(point.run.warnings(), []);
}

#[test]
fn a_node_with_many_branches_is_analysed_quickly() {
    // Each branch adds a term to one balance.
    let model = single(|c| {
        let u = c.input("u", "V", q(1.0, "V"))?;
        let v = c.variable("v", "V")?;
        let mut sum = q(1.0, "uF") * v.der();
        for k in 0..1500 {
            let i = c.variable(&format!("i{k}"), "A")?;
            c.equation(q(1000.0, "Ohm") * &i, &v - &u)?;
            sum = sum + i;
        }
        c.equation(sum, q(0.0, "A"))
    });
    let mut run = experiment(&model, &[]).simulator().unwrap();
    run.start(&rustscape_solve::Start::Targets).unwrap();
    let begin = std::time::Instant::now();
    let linear = rustscape_analysis::linearise(&run, &["u"], &["v"]).unwrap();
    assert!(report(&run).unwrap().is_satisfied());
    // It took seconds while the balance was differentiated as a whole.
    assert!(begin.elapsed().as_secs_f64() < 1.0, "{:?}", begin.elapsed());
    common::near(linear.state_space().unwrap().a[(0, 0)], -1.5e6, 1e-9);
}
