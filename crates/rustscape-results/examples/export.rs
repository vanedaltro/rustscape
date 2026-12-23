//! Discharges a capacitor through a switch that opens after 2 s, and writes the
//! results as `run.csv`, `run.parquet` and `run.arrow` into a directory.
//!
//! ```text
//! cargo run -p rustscape-results --example export -- <directory>
//! ```

use std::fs::File;
use std::path::PathBuf;

use rustscape_compile::{Options, compile};
use rustscape_ir::{
    BinaryOp, ChartBuilder, ComponentBuilder, ComponentId, Diagnostic, DomainBuilder, Expr,
    Library, Priority, Severity, Shape,
};
use rustscape_results::{EnergyMeter, ExportUnits, Recording, summary};
use rustscape_solve::{Settings, Simulator};

/// A capacitor of 1 mF, a switch and a resistor of 1 kOhm in a loop.
fn circuit(library: &mut Library) -> Result<ComponentId, Diagnostic> {
    let mut domain = DomainBuilder::new(library, "electrical");
    domain.across("v", "V", Shape::SCALAR)?;
    domain.through("i", "A", Shape::SCALAR)?;
    let domain = domain.finish()?;
    let electrical = library.add_domain(domain);

    let mut c = ComponentBuilder::new(library, "Capacitor");
    let p = c.node("p", electrical)?;
    let i = c.branch("i", "i", p, None)?;
    let v = c.variable("v", "mV")?;
    c.initial(&v, Expr::quantity(5.0, "V"), Priority::High)?;
    c.equation(&v, c.across(p, "v")?)?;
    c.equation(i, Expr::quantity(1.0, "mF") * v.der())?;
    let capacitor = c.finish()?;
    let capacitor = library.add(capacitor);

    let mut c = ComponentBuilder::new(library, "SwitchedLoad");
    let p = c.node("p", electrical)?;
    let i = c.branch("i", "i", p, None)?;
    let mut chart = ChartBuilder::new();
    let (closed, open) = (chart.mode("closed"), chart.mode("open"));
    chart.equation(closed, c.across(p, "v")?, Expr::quantity(1.0, "kOhm") * &i);
    chart.equation(open, i, Expr::quantity(0.0, "A"));
    let late = Expr::time().combine(BinaryOp::GreaterEqual, Expr::quantity(2.0, "s"));
    chart.transition(closed, open, late);
    c.chart("switch", &chart)?;
    let load = c.finish()?;
    let load = library.add(load);

    let mut c = ComponentBuilder::new(library, "Discharge");
    let (capacitor, load) = (c.child("capacitor", capacitor)?, c.child("load", load)?);
    c.connect(c.port(capacitor, "p")?, c.port(load, "p")?)?;
    let circuit = c.finish()?;
    Ok(library.add(circuit))
}

fn main() -> Result<(), Vec<Diagnostic>> {
    let one = |problem: Diagnostic| vec![problem];
    let directory = PathBuf::from(std::env::args_os().nth(1).unwrap_or_else(|| ".".into()));
    let mut library = Library::new();
    let circuit = circuit(&mut library).map_err(one)?;
    let model = library.flatten(circuit)?;
    let compiled = compile(&model, &Options::default())?;
    let mut run = Simulator::new(compiled.into(), Settings::default())?;
    let mut results = Recording::default().attach(&mut run)?;
    let meter = EnergyMeter::new(run.model());
    meter.attach(&mut run).map_err(one)?;
    results.advance(&mut run, 3.0)?;

    let create = |name: &str| {
        let path = directory.join(name);
        File::create(&path).map_err(|problem| {
            vec![Diagnostic::new(Severity::Error, format!("{}: {problem}", path.display()))]
        })
    };
    results.write_csv(create("run.csv")?, ExportUnits::Declared).map_err(one)?;
    results.write_parquet(create("run.parquet")?, ExportUnits::Declared).map_err(one)?;
    results.write_arrow(create("run.arrow")?, ExportUnits::Declared).map_err(one)?;
    println!("{}\n{}", summary(&run), meter.report(&run).map_err(one)?);
    Ok(())
}
