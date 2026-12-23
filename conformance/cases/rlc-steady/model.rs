//! A series RLC circuit whose capacitor leaks.

use super::{Built, electrical, finish, part};
use rustscape::solver::Start;
use rustscape::{Component, ComponentBuilder, Diagnostic, Library};

pub fn build() -> Built {
    let mut library = Library::new();
    let model = circuit(&mut library).map_err(|error| vec![error])?;
    Ok((finish(library, model)?, Start::Steady))
}

fn circuit(library: &mut Library) -> Result<Component, Diagnostic> {
    let domain = electrical(library)?;
    let mut c = ComponentBuilder::new(library, "RLC");
    let source = c.parameter("V", 1.0, "V")?;
    let resistance = c.parameter("R", 1.0, "Ohm")?;
    let inductance = c.parameter("L", 1.0, "H")?;
    let capacitance = c.parameter("C", 1.0, "F")?;
    let leak = c.parameter("G", 1.0, "S")?;
    let (supply, middle, output) =
        (c.node("supply", domain)?, c.node("middle", domain)?, c.node("output", domain)?);
    let (v, _) = part(&mut c, "s_i", supply, None)?;
    c.equation(v, source)?;
    let (v, i) = part(&mut c, "r_i", supply, Some(middle))?;
    c.equation(v, resistance * i)?;
    let (v, i) = part(&mut c, "l_i", middle, Some(output))?;
    c.equation(v, inductance * i.der())?;
    let (v, i) = part(&mut c, "c_i", output, None)?;
    let stored = c.variable("vc", "V")?;
    c.equation(&stored, v)?;
    c.equation(i, capacitance * stored.der())?;
    let (v, i) = part(&mut c, "g_i", output, None)?;
    c.equation(i, leak * v)?;
    c.finish()
}
