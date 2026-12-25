//! Oscillations about as small as the tolerance do not keep the steps short.
#![allow(clippy::unwrap_used)]

mod common;

use common::{close, simulator, single, tight};
use rustscape_ir::{Expr, Model, Priority};

/// `y = e^-t` beside an oscillation without damping, which has a thousand
/// radians in each second.
fn beside_an_oscillation(size: f64) -> Model {
    single(|c| {
        let second = || Expr::quantity(1.0, "s");
        let mut state = |name: &str, start: f64| {
            let own = c.variable(name, "1")?;
            c.initial(&own, start, Priority::High)?;
            Ok::<Expr, rustscape_ir::Diagnostic>(own)
        };
        let (x, v, y) = (state("x", size)?, state("v", 0.0)?, state("y", 1.0)?);
        c.equation(x.der() * second(), &v * 1000.0)?;
        c.equation(v.der() * second(), &x * -1000.0)?;
        c.equation(y.der() * second(), 0.0 - y)
    })
}

/// Six steps in each radian would be 60000. Without the oscillation, some 100
/// are enough.
#[test]
fn an_oscillation_below_the_tolerance_dies_out() {
    let mut run = simulator(&beside_an_oscillation(1e-7), tight(1e-6));
    run.advance(10.0).unwrap();
    close(run.value("x").unwrap(), 0.0, 1.1e-7);
    close(run.value("y").unwrap(), (-10.0_f64).exp(), 1e-6);
    let steps = run.statistics().steps;
    assert!(steps < 2000, "{steps} steps");
}

/// One that is much larger than the tolerance stays. After 0.1 s it is at
/// cos 100.
#[test]
fn an_oscillation_above_the_tolerance_stays() {
    let mut run = simulator(&beside_an_oscillation(1e-2), tight(1e-8));
    run.advance(0.1).unwrap();
    close(run.value("x").unwrap(), 1e-2 * 100.0_f64.cos(), 1e-5);
}
