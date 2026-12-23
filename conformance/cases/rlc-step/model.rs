//! A constant source, a resistor, an inductor and a capacitor in series.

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
    let mut c = ComponentBuilder::new(library, "RLC");
    let source = c.parameter("V", 1.0, "V")?;
    let resistance = c.parameter("R", 1.0, "Ohm")?;
    let inductance = c.parameter("L", 1.0, "H")?;
    let capacitance = c.parameter("C", 1.0, "F")?;
    let (supply, middle, output) =
        (c.node("supply", domain)?, c.node("middle", domain)?, c.node("output", domain)?);
    let (v, _) = part(&mut c, "s_i", supply, None)?;
    c.equation(v, source)?;
    let (v, i) = part(&mut c, "r_i", supply, Some(middle))?;
    c.equation(v, resistance * i)?;
    let (v, i) = part(&mut c, "l_i", middle, Some(output))?;
    c.initial(&i, Expr::quantity(0.0, "A"), Priority::High)?;
    c.equation(v, inductance * i.der())?;
    let (v, i) = part(&mut c, "c_i", output, None)?;
    let stored = c.variable("vc", "V")?;
    c.initial(&stored, Expr::quantity(0.0, "V"), Priority::High)?;
    c.equation(&stored, v)?;
    c.equation(i, capacitance * stored.der())?;
    c.finish()
}
