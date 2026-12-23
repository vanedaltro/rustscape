//! Runs cases whose model is written with the Rust API.
//!
//! The `model.rs` of such a case is part of this program, so a new case must
//! also be listed in `builder`.

use std::path::Path;
use std::sync::Arc;

use rustscape::compiler::{Options, compile};
use rustscape::solver::{Sampling, Settings, Simulator, Start};
use rustscape::{
    Component, ComponentBuilder, Diagnostic, DomainBuilder, DomainId, Expr, Library, Model,
    NodeRef, Shape,
};

use crate::manifest::Case;
use crate::suite::Runner;
use crate::trajectory::Trajectories;

#[path = "../../../conformance/cases/mass-spring-damper/model.rs"]
mod mass_spring_damper;
#[path = "../../../conformance/cases/rc-charging/model.rs"]
mod rc_charging;
#[path = "../../../conformance/cases/rlc-steady/model.rs"]
mod rlc_steady;
#[path = "../../../conformance/cases/rlc-step/model.rs"]
mod rlc_step;

/// A model and how to start it.
type Built = Result<(Model, Start), Vec<Diagnostic>>;

fn builder(case: &str) -> Option<fn() -> Built> {
    Some(match case {
        "mass-spring-damper" => mass_spring_damper::build,
        "rc-charging" => rc_charging::build,
        "rlc-steady" => rlc_steady::build,
        "rlc-step" => rlc_step::build,
        _ => return None,
    })
}

/// The simulation engine of this repository, with its default settings.
pub struct Engine;

/// Intervals between recorded times.
const INTERVALS: u32 = 2000;

impl Runner for Engine {
    fn supports(&self, model: &Path) -> bool {
        model.file_name().is_some_and(|name| name == "model.rs")
    }

    fn run(&self, case: &Case) -> Result<Trajectories, String> {
        let build = builder(&case.name).ok_or("this case is not listed in engine.rs")?;
        let (model, start) = build().map_err(text)?;
        let stimulus = &case.manifest.stimulus;
        if stimulus.inputs.is_some() {
            return Err("input signals are not supported for this kind of model".to_owned());
        }
        let adjustable = stimulus.parameters.keys().cloned().collect();
        let options = Options { adjustable, ..Options::default() };
        let compiled = compile(&model, &options).map_err(text)?;
        let mut run = Simulator::new(Arc::new(compiled), Settings::default()).map_err(text)?;
        for (name, value) in &stimulus.parameters {
            run.set_parameter(name, *value).map_err(|error| error.to_string())?;
        }
        let interval = stimulus.stop_time / f64::from(INTERVALS);
        run.record(&[], Sampling::Every(interval)).map_err(text)?;
        run.start(&start).map_err(text)?;
        run.advance(stimulus.stop_time).map_err(text)?;
        let trace = run.trace();
        let (mut times, mut values) = (trace.times.clone(), trace.values.clone());
        // Rounding can leave the last sample just beyond the end.
        if times.last().is_some_and(|last| *last < stimulus.stop_time) {
            times.push(run.time());
            for (name, list) in trace.names.iter().zip(&mut values) {
                list.push(run.value(name).unwrap_or(f64::NAN));
            }
        }
        Trajectories::new(times, trace.names.iter().cloned().zip(values).collect())
    }
}

#[allow(clippy::needless_pass_by_value)]
fn text(errors: Vec<Diagnostic>) -> String {
    errors.iter().map(ToString::to_string).collect::<Vec<_>>().join("\n")
}

/// A domain with one across and one through variable.
fn domain(library: &mut Library, name: &str, across: [&str; 2], through: [&str; 2]) -> Domain {
    let mut domain = DomainBuilder::new(library, name);
    domain.across(across[0], across[1], Shape::SCALAR)?;
    domain.through(through[0], through[1], Shape::SCALAR)?;
    let domain = domain.finish()?;
    Ok(library.add_domain(domain))
}

type Domain = Result<DomainId, Diagnostic>;

/// Voltage and current.
fn electrical(library: &mut Library) -> Domain {
    domain(library, "electrical", ["v", "V"], ["i", "A"])
}

/// Adds a part of a circuit between two nodes of the component being built and
/// returns the voltage across it and the current through it.
fn part(
    c: &mut ComponentBuilder,
    name: &str,
    from: NodeRef,
    to: Option<NodeRef>,
) -> Result<(Expr, Expr), Diagnostic> {
    let current = c.branch(name, "i", from, to)?;
    let voltage = c.across(from, "v")?;
    let voltage = match to {
        Some(to) => voltage - c.across(to, "v")?,
        None => voltage,
    };
    Ok((voltage, current))
}

/// Expands the only component of a model.
fn finish(mut library: Library, component: Component) -> Result<Model, Vec<Diagnostic>> {
    let id = library.add(component);
    library.flatten(id)
}
