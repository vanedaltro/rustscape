//! A constant source, a resistor and a capacitor in series.

use super::{Built, electrical, finish, part};
use rustscape::solver::Start;
use rustscape::{Component, ComponentBuilder, Diagnostic, Expr, Library, Priority};

pub fn build() -> Built {
    let mut library = Library::new();
    let model = circuit(&mut library).map_err(|error| vec![error])?;
    Ok((finish(library, model)?, Start::Targets))
}

fn circuit(library: &mut Library) -> Result<Component, Diagnostic> {
    let domain = electrical(library)?;
    let mut c = ComponentBuilder::new(library, "RC");
    let source = c.parameter("V", 1.0, "V")?;
    let resistance = c.parameter("R", 1.0, "Ohm")?;
    let capacitance = c.parameter("C", 1.0, "F")?;
    let (top, middle) = (c.node("top", domain)?, c.node("middle", domain)?);
    let (v, _) = part(&mut c, "s_i", top, None)?;
    c.equation(v, source)?;
    let (v, i) = part(&mut c, "r_i", top, Some(middle))?;
    c.equation(v, resistance * i)?;
    let (v, i) = part(&mut c, "c_i", middle, None)?;
    let stored = c.variable("vc", "V")?;
    c.initial(&stored, Expr::quantity(0.0, "V"), Priority::High)?;
    c.equation(&stored, v)?;
    c.equation(i, capacitance * stored.der())?;
    c.finish()
}
