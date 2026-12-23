//! Shared models and helpers for tests of analyses.
#![allow(dead_code, clippy::unwrap_used, clippy::missing_panics_doc)]

use std::sync::Arc;

use rustscape_analysis::Experiment;
use rustscape_compile::{CompiledModel, Options, compile};
use rustscape_ir::{ComponentBuilder, Diagnostic, Expr, Library, Model, Priority};
use rustscape_solve::Settings;

#[path = "../../../rustscape-ir/tests/common/mod.rs"]
pub mod parts;

pub fn q(value: f64, unit: &str) -> Expr {
    Expr::quantity(value, unit)
}

/// A model made of one component.
pub fn single(define: impl FnOnce(&mut ComponentBuilder) -> Result<(), Diagnostic>) -> Model {
    let mut library = Library::new();
    let mut builder = ComponentBuilder::new(&library, "Test");
    define(&mut builder).unwrap();
    let component = builder.finish().unwrap();
    let id = library.add(component);
    library.flatten(id).unwrap()
}

pub fn compiled(model: &Model, adjustable: &[&str]) -> Arc<CompiledModel> {
    let adjustable = adjustable.iter().map(|name| (*name).to_owned()).collect();
    let result = compile(model, &Options { adjustable, ..Options::default() });
    Arc::new(result.unwrap_or_else(|errors| panic!("{}", text(&errors))))
}

pub fn experiment(model: &Model, adjustable: &[&str]) -> Experiment {
    Experiment::new(compiled(model, adjustable))
}

pub fn tight(relative_tolerance: f64) -> Settings {
    Settings { relative_tolerance, absolute_tolerance: relative_tolerance, ..Settings::default() }
}

pub fn text(errors: &[Diagnostic]) -> String {
    errors.iter().map(ToString::to_string).collect::<Vec<_>>().join("\n")
}

#[track_caller]
pub fn close(actual: f64, expected: f64, tolerance: f64) {
    let error = (actual - expected).abs();
    assert!(error <= tolerance, "{actual} instead of {expected}, off by {error:e}");
}

#[track_caller]
pub fn near(actual: f64, expected: f64, relative: f64) {
    close(actual, expected, relative * expected.abs());
}

/// A motor with constants R = 1.2 Ohm, L = 3 mH, K = 0.05, J = 2e-4 and
/// B = 1e-4, all in SI units.
pub fn motor() -> Model {
    single(|c| {
        let u = c.input("u", "V", q(0.0, "V"))?;
        let load = c.parameter("load", 0.0, "N*m")?;
        let (i, w) = (c.variable("i", "A")?, c.variable("w", "rad/s")?);
        let (torque, back) = (c.variable("torque", "N*m")?, c.variable("back", "V")?);
        c.initial(&i, q(0.0, "A"), Priority::High)?;
        c.initial(&w, q(0.0, "rad/s"), Priority::High)?;
        let rad = q(1.0, "rad");
        c.equation(u, q(1.2, "Ohm") * &i + q(3.0, "mH") * i.der() + &back)?;
        c.equation(back, q(0.05, "V*s") * &w / &rad)?;
        c.equation(&torque, q(0.05, "N*m/A") * i)?;
        let inertia = q(2e-4, "kg*m^2");
        c.equation(inertia * w.der() / &rad, torque - q(1e-4, "N*m*s") * w / rad - load)
    })
}

/// A vehicle with rolling and air resistance, driven by a force.
pub fn vehicle() -> Model {
    single(|c| {
        let force = c.input("force", "N", q(0.0, "N"))?;
        let mass = c.parameter("m", 1200.0, "kg")?;
        let (x, v) = (c.variable("x", "m")?, c.variable("v", "m/s")?);
        c.initial(&x, q(0.0, "m"), Priority::High)?;
        c.initial(&v, q(10.0, "m/s"), Priority::High)?;
        c.equation(x.der(), &v)?;
        c.equation(mass * v.der(), force - q(150.0, "N") - q(0.4, "kg/m") * v.pow(2.0))
    })
}
