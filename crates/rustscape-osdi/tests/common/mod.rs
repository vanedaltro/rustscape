//! Compiles the libraries of the tests and runs models with them.
#![allow(dead_code, reason = "not every test needs all")]

pub mod agree;

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::{Arc, Mutex};

use rustscape_analysis::Experiment;
use rustscape_compile::{Options, compile};
use rustscape_ir::{Diagnostic, Model};
use rustscape_lang::model::Project;
use rustscape_osdi::{Devices, Library, Parts};
use rustscape_solve::{Settings, Simulator};
use rustscape_vams::Modules;

pub fn source(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/library").join(name)
}

/// Compiles a file in C as a library, with some definitions and other
/// arguments.
pub fn compiled(name: &str, file: &str, arguments: &[String]) -> PathBuf {
    let output =
        Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("{name}-{}.osdi", std::process::id()));
    let compiler = std::env::var_os("CC").unwrap_or_else(|| "cc".into());
    let done = Command::new(compiler)
        .args(["-std=c11", "-O1", "-shared", "-fPIC", "-w", "-o"])
        .arg(&output)
        .args(arguments)
        .arg(source(file))
        .args(["-lm"])
        .output()
        .unwrap();
    assert!(done.status.success(), "{}", String::from_utf8_lossy(&done.stderr));
    output
}

/// The library with the models of `models.c` in a version 0.`minor`. Each is
/// compiled once.
pub fn path(minor: u32, more: &[&str]) -> PathBuf {
    static KNOWN: Mutex<Option<HashMap<String, PathBuf>>> = Mutex::new(None);
    let mut known = KNOWN.lock().unwrap();
    let key = format!("{minor} {}", more.join(" "));
    let known = known.get_or_insert_default();
    let count = known.len();
    let make = || {
        let mut arguments = vec![format!("-DMINOR={minor}")];
        arguments.extend(more.iter().map(ToString::to_string));
        compiled(&format!("models-{count}"), "models.c", &arguments)
    };
    known.entry(key).or_insert_with(make).clone()
}

pub fn library(minor: u32) -> Arc<Library> {
    Devices::load(path(minor, &[])).unwrap()
}

pub fn devices(minor: u32) -> Devices {
    Devices::new(vec![library(minor)])
}

pub fn show(list: &[Diagnostic]) -> String {
    list.iter().map(ToString::to_string).collect::<Vec<_>>().join("\n")
}

pub fn good<T>(result: Result<T, Vec<Diagnostic>>) -> T {
    result.unwrap_or_else(|list| panic!("{}", show(&list)))
}

pub fn close(found: f64, expected: f64, relative: f64) {
    let error = (found - expected).abs();
    assert!(error <= relative * expected.abs(), "{found:e}, not {expected:e}");
}

/// A model with the devices in it.
#[derive(Clone)]
pub struct Circuit {
    pub model: Arc<rustscape_compile::CompiledModel>,
    pub parts: Parts,
    pub warnings: Vec<Diagnostic>,
}

/// A line such as `r = resistor(5)` with an element of the built-in library.
fn element(line: &str) -> String {
    let known = [
        ("source", "sources.dc_voltage", "v0", "V"),
        ("resistor", "elements.resistor", "R", "Ohm"),
        ("capacitor", "elements.capacitor", "c", "F"),
        ("inductor", "elements.inductor", "l", "H"),
    ];
    let (name, kind) = line.split_once(" = ").unwrap();
    if kind == "ground" {
        return format!("{name} = foundation.electrical.elements.reference");
    }
    for (short, long, parameter, unit) in known {
        let value = kind.strip_prefix(short).and_then(|rest| rest.strip_prefix('('));
        if let Some(value) = value.and_then(|rest| rest.strip_suffix(')')) {
            return format!(
                "{name} = foundation.electrical.{long}({parameter} = {{{value}, '{unit}'}})"
            );
        }
    }
    line.to_owned()
}

/// A circuit. Between semicolons, `parts` has lines as for `element`, and
/// `connections` pairs of nodes.
pub fn scape(parts: &str, connections: &str) -> String {
    let lines = |text: &str, write: &dyn Fn(&str) -> String| -> String {
        let lines = text.split(';').map(str::trim).filter(|line| !line.is_empty());
        lines.map(|line| write(line) + ";\n").collect()
    };
    let parts = lines(parts, &element);
    let connections = lines(connections, &|line| format!("connect({line})"));
    format!("component bench\ncomponents\n{parts}end\nconnections\n{connections}end\nend\n")
}

pub fn project(devices: &Devices, text: &str) -> Project {
    project_with(devices, text, Some(&source("models.va")))
}

/// A project with devices and modules in Verilog-A.
pub fn project_with(devices: &Devices, text: &str, modules: Option<&Path>) -> Project {
    // Files of one project see each other's text, so each has its own.
    let own = source("drive.va");
    let files = modules.into_iter().chain([own.as_path()]);
    files
        .map(|file| rustscape_vams::Project::new().file(file).simulator_value("gmin", 1e-12))
        .fold(Project::new().foreign(devices.clone()), |project, files| {
            project.foreign(Modules::new(files))
        })
        .source("bench.scape", text)
}

pub fn prepared(mut model: Model, devices: &Devices, adjustable: &[&str]) -> Circuit {
    let parts = Parts::find(&mut model, devices);
    let warnings = model.warnings.clone();
    let adjustable = adjustable.iter().map(ToString::to_string).collect();
    let model = Arc::new(good(compile(&model, &Options { adjustable, ..Options::default() })));
    Circuit { model, parts, warnings }
}

pub fn circuit(devices: &Devices, text: &str, adjustable: &[&str]) -> Circuit {
    prepared(good(project(devices, text).model("bench", &[])), devices, adjustable)
}

impl Circuit {
    pub fn run(&self) -> Simulator {
        self.run_with(settings())
    }

    pub fn run_with(&self, settings: Settings) -> Simulator {
        let mut run = good(Simulator::new(Arc::clone(&self.model), settings));
        self.parts.attach(&mut run, None);
        run
    }

    pub fn experiment(&self) -> Experiment {
        let mut experiment = Experiment::new(Arc::clone(&self.model)).with_settings(settings());
        let parts = self.parts.clone();
        experiment.prepare = Some(Arc::new(move |run| {
            parts.attach(run, None);
            Ok(())
        }));
        experiment
    }
}

pub fn settings() -> Settings {
    Settings { relative_tolerance: 1e-6, ..Settings::default() }
}
