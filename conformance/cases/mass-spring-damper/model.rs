//! A mass held by a spring and a damper side by side.

use super::{Built, domain, finish};
use rustscape::solver::Start;
use rustscape::{Component, ComponentBuilder, Diagnostic, Expr, Library, Priority};

pub fn build() -> Built {
    let mut library = Library::new();
    let model = oscillator(&mut library).map_err(|error| vec![error])?;
    Ok((finish(library, model)?, Start::Targets))
}

fn oscillator(library: &mut Library) -> Result<Component, Diagnostic> {
    let translational = domain(library, "translational", ["v", "m/s"], ["f", "N"])?;
    let mut c = ComponentBuilder::new(library, "Oscillator");
    let mass = c.parameter("m", 1.0, "kg")?;
    let damping = c.parameter("d", 1.0, "N*s/m")?;
    let stiffness = c.parameter("k", 1.0, "N/m")?;
    let release = c.parameter("x0", 1.0, "m")?;
    let node = c.node("body", translational)?;
    let v = c.across(node, "v")?;

    let force = c.branch("mass_f", "f", node, None)?;
    let speed = c.variable("speed", "m/s")?;
    c.initial(&speed, Expr::quantity(0.0, "m/s"), Priority::High)?;
    c.equation(&speed, &v)?;
    c.equation(force, mass * speed.der())?;

    let force = c.branch("damper_f", "f", node, None)?;
    c.equation(force, damping * &v)?;

    let force = c.branch("spring_f", "f", node, None)?;
    let x = c.variable("x", "m")?;
    c.initial(&x, release, Priority::High)?;
    c.equation(x.der(), v)?;
    c.equation(force, stiffness * x)?;
    c.finish()
}
