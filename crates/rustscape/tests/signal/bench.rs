//! Diagrams from text, and values at the end of a run.

use rustscape::Diagnostic;
use rustscape::Model;
use rustscape::compiler::{Options, compile};
use rustscape::language::model::Project;
use rustscape::solver::{Settings, Simulator};

const IMPORTS: &str = "
import foundation.electrical.elements.*;
import foundation.electrical.sources.*;
import foundation.electrical.sensors.*;
import foundation.signal.arithmetic.*;
import foundation.signal.continuous.*;
import foundation.signal.delays.*;
import foundation.signal.discrete.*;
import foundation.signal.functions.*;
import foundation.signal.logic.*;
import foundation.signal.lookup.*;
import foundation.signal.nonlinear.*;
import foundation.signal.periodic_operators.*;
import foundation.signal.sources.*;
";

/// Joins messages for comparisons.
pub fn text(errors: &[Diagnostic]) -> String {
    errors.iter().map(ToString::to_string).collect::<Vec<_>>().join("\n")
}

/// Builds and prepares a diagram from the sections of its component.
pub fn attempt(sections: &str) -> Result<Simulator, String> {
    let main = format!("{IMPORTS}component bench\n{sections}\nend\n");
    let model = Project::new().source("bench.scape", main).model("bench", &[]);
    let model = model.map_err(|errors| text(&errors))?;
    assert!(model.warnings.is_empty(), "{}", text(&model.warnings));
    simulator(&model)
}

pub fn simulator(model: &Model) -> Result<Simulator, String> {
    let settings =
        Settings { relative_tolerance: 1e-9, absolute_tolerance: 1e-11, ..Settings::default() };
    let compiled = compile(model, &Options::default()).map_err(|errors| text(&errors))?;
    Simulator::new(compiled.into(), settings).map_err(|errors| text(&errors))
}

/// The sections of a diagram from parts, such as `a = gain`, and connections,
/// such as `a.y, b.u`.
pub fn diagram(parts: &[&str], wires: &[&str]) -> String {
    let parts: Vec<String> = parts.iter().map(|part| format!("    {part};\n")).collect();
    let wires: Vec<String> = wires.iter().map(|wire| format!("    connect({wire});\n")).collect();
    format!("  components\n{}  end\n  connections\n{}  end", parts.concat(), wires.concat())
}

#[track_caller]
pub fn build(parts: &[&str], wires: &[&str]) -> Simulator {
    attempt(&diagram(parts, wires)).unwrap_or_else(|errors| panic!("{errors}"))
}

/// The value of a variable at each of the given times, which must rise.
#[track_caller]
pub fn course(parts: &[&str], wires: &[&str], name: &str, times: &[f64]) -> Vec<f64> {
    let mut run = build(parts, wires);
    let value = |time: &f64| {
        run.advance(*time).unwrap_or_else(|errors| panic!("{}", text(&errors)));
        run.value(name).unwrap_or_else(|| panic!("there is no `{name}`"))
    };
    times.iter().map(value).collect()
}

/// Compares values at several times with a function of the time.
#[track_caller]
pub fn follows(
    parts: &[&str],
    wires: &[&str],
    name: &str,
    times: &[f64],
    wanted: impl Fn(f64) -> f64,
) {
    let found = course(parts, wires, name, times);
    for (found, time) in found.into_iter().zip(times) {
        let wanted = wanted(*time);
        let near = (found - wanted).abs() <= 1e-6 * wanted.abs().max(1.0);
        assert!(near, "{name} at {time} s: {found} instead of {wanted}");
    }
}

/// The unit of a variable.
pub fn unit(run: &Simulator, name: &str) -> String {
    let model = run.model().model();
    let id = model.variable(name).unwrap_or_else(|| panic!("there is no `{name}`"));
    model.variables[id.index()].unit.to_string()
}

/// Why a diagram cannot be built or run.
#[track_caller]
pub fn refusal(sections: &str, until: f64) -> String {
    let mut run = match attempt(sections) {
        Ok(run) => run,
        Err(message) => return message,
    };
    match run.advance(until) {
        Ok(_) => panic!("nothing was refused in\n{sections}"),
        Err(errors) => text(&errors),
    }
}
