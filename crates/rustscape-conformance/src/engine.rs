//! Runs cases with the simulation engine of this repository.
//!
//! Most models are text. The `model.rs` of the others is part of this program,
//! so such a case must also be listed in `builder`.

use std::path::Path;
use std::sync::Arc;

use rustscape::compiler::{CompiledModel, Options, compile};
use rustscape::language::model::Project;
use rustscape::solver::{Sampling, Settings, Simulator, Start};
use rustscape::{
    Component, ComponentBuilder, Diagnostic, DomainBuilder, DomainId, Expr, Library, Model,
    NodeRef, Origin, Severity, Shape,
};

use crate::manifest::{self, Case, Manifest, Stimulus};
use crate::suite::{End, Message, Observed, Runner};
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

/// Models written with the Rust API.
pub struct RustModels;

/// Models written in Scape or as `.ssc` files.
pub struct TextModels;

/// Intervals between recorded times.
const INTERVALS: u32 = 2000;

impl Runner for RustModels {
    fn supports(&self, manifest: &Manifest) -> bool {
        manifest.model.as_deref() == Some(Path::new("model.rs"))
    }

    fn run(&self, case: &Case) -> Result<Observed, String> {
        simulate(case, built(case)?)
    }
}

impl Runner for TextModels {
    fn supports(&self, manifest: &Manifest) -> bool {
        manifest.component.is_some()
    }

    fn run(&self, case: &Case) -> Result<Observed, String> {
        simulate(case, built(case)?)
    }
}

/// Builds the model of a case, whatever kind it is. Fails if the case itself
/// cannot be used.
fn built(case: &Case) -> Result<Built, String> {
    let manifest = &case.manifest;
    let Some(name) = manifest.component.as_deref() else {
        let build = builder(&case.name).ok_or("this case is not listed in engine.rs")?;
        if !manifest.stimulus.overrides.is_empty() {
            return Err("this kind of model has only `parameters`".to_owned());
        }
        return Ok(build());
    };
    let project = Project::new().root(&case.directory);
    let project = manifest.stand_ins.iter().fold(project, |all, path| all.source(path, ""));
    let overrides = manifest.stimulus.overrides.iter();
    let overrides: Vec<(&str, &str)> = overrides.map(|(n, v)| (n.as_str(), v.as_str())).collect();
    Ok(project.model(name, &overrides).map(|model| (model, Start::Targets)))
}

/// The compiled model of a case and how it starts, for other ways to run it.
///
/// # Errors
///
/// Fails with the messages of the compiler, or if the case itself cannot be
/// used.
pub fn compiled(case: &Case) -> Result<(Arc<CompiledModel>, Start), Vec<Diagnostic>> {
    let one = |text| vec![Diagnostic::new(Severity::Error, text)];
    let (model, start) = built(case).map_err(one)??;
    let adjustable = case.manifest.stimulus.parameters.keys().cloned().collect();
    let compiled = compile(&model, &Options { adjustable, ..Options::default() })?;
    let start = if case.manifest.solver.steady_start { Start::Steady } else { start };
    Ok((Arc::new(compiled), start))
}

fn simulate(case: &Case, built: Built) -> Result<Observed, String> {
    let stimulus = &case.manifest.stimulus;
    if stimulus.inputs.is_some() {
        return Err("input signals from files are not supported yet".to_owned());
    }
    let list = |found: &[Diagnostic]| found.iter().map(|d| message(d, &case.directory)).collect();
    let failed = |errors: &[Diagnostic]| Observed { messages: list(errors), end: End::NotBuilt };
    let (model, start) = match built {
        Ok(built) => built,
        Err(errors) => return Ok(failed(&errors)),
    };
    let adjustable = stimulus.parameters.keys().cloned().collect();
    let compiled = match compile(&model, &Options { adjustable, ..Options::default() }) {
        Ok(compiled) => compiled,
        Err(errors) => return Ok(failed(&errors)),
    };
    let mut run = match Simulator::new(Arc::new(compiled), settings(&case.manifest)) {
        Ok(run) => run,
        Err(errors) => return Ok(failed(&errors)),
    };
    if stimulus.stop_time == 0.0 {
        // An error was expected, so the case does not say how to run.
        return Ok(Observed { messages: list(&model.warnings), end: End::Stopped(0.0) });
    }
    for (name, value) in &stimulus.parameters {
        run.set_parameter(name, *value).map_err(|error| error.to_string())?;
    }
    let start = if case.manifest.solver.steady_start { Start::Steady } else { start };
    let result = advance(&mut run, &start, stimulus);
    let mut messages: Vec<Message> = list(run.warnings());
    let end = match result {
        Ok(()) => End::Reached(recorded(&run, stimulus.stop_time)?),
        Err(errors) => {
            messages.extend::<Vec<Message>>(list(&errors));
            End::Stopped(run.time())
        }
    };
    Ok(Observed { messages, end })
}

fn settings(manifest: &Manifest) -> Settings {
    let (given, usual) = (&manifest.solver, Settings::default());
    Settings {
        relative_tolerance: given.relative_tolerance.unwrap_or(usual.relative_tolerance),
        absolute_tolerance: given.absolute_tolerance.unwrap_or(usual.absolute_tolerance),
        max_step: given.max_step,
        micro_step_limit: given.micro_step_limit.unwrap_or(usual.micro_step_limit),
        conserve_impulses: given.conserve_impulses,
        ..usual
    }
}

fn advance(run: &mut Simulator, start: &Start, with: &Stimulus) -> Result<(), Vec<Diagnostic>> {
    let interval = with.stop_time / f64::from(INTERVALS);
    run.record(&[], Sampling::EveryAndEvents(interval))?;
    run.start(start)?;
    run.advance(with.stop_time).map(drop)
}

fn recorded(run: &Simulator, stop_time: f64) -> Result<Trajectories, String> {
    let trace = run.trace();
    let (mut times, mut values) = (trace.times.clone(), trace.values.clone());
    // Rounding can leave the last sample just beyond the end.
    if times.last().is_some_and(|last| *last < stop_time) {
        times.push(run.time());
        for (name, list) in trace.names.iter().zip(&mut values) {
            list.push(run.value(name).unwrap_or(f64::NAN));
        }
    }
    Trajectories::new(times, trace.names.iter().cloned().zip(values).collect())
}

/// A message with places relative to the directory of the case.
fn message(diagnostic: &Diagnostic, directory: &Path) -> Message {
    let relative = |file: &str| {
        let path = Path::new(file);
        let short = path.strip_prefix(directory).unwrap_or(path);
        short.to_string_lossy().replace('\\', "/")
    };
    let mut shown = diagnostic.clone();
    let mut places = Vec::new();
    for (origin, _) in &mut shown.labels {
        if let Origin::Source { file, line, .. } = origin {
            *file = relative(file).into();
            places.push(format!("{file}:{line}"));
        }
    }
    Message {
        severity: match diagnostic.severity {
            Severity::Error => manifest::Severity::Error,
            Severity::Warning => manifest::Severity::Warning,
            Severity::Note => manifest::Severity::Note,
        },
        code: diagnostic.code.as_deref().map(str::to_owned),
        places,
        text: shown.to_string(),
    }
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
