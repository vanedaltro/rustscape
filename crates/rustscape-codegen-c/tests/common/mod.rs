//! Models and helpers shared by the tests.
#![allow(dead_code, clippy::unwrap_used, clippy::missing_panics_doc)]

pub mod compiler;
pub mod models;

use std::path::{Path, PathBuf};
use std::sync::Arc;

use rustscape_compile::{CompiledModel, Options, compile};
use rustscape_ir::Diagnostic;
use rustscape_lang::model::Project;

// Under names that `compiler` finds in other programs too.
pub use rustscape_codegen_c as generator;
pub use rustscape_realtime as realtime;

/// The component in a text.
pub fn model(text: &str) -> Arc<CompiledModel> {
    adjustable(text, &[])
}

/// The same with parameters that can be changed while it runs.
pub fn adjustable(text: &str, parameters: &[&str]) -> Arc<CompiledModel> {
    let line = text.lines().find(|line| line.trim().starts_with("component ")).unwrap();
    let name = line.split_whitespace().nth(1).unwrap();
    let project = Project::new().source(format!("{name}.scape"), text);
    let model = project.model(name, &[]).unwrap_or_else(|e| panic!("{}", messages(&e)));
    let options = Options {
        adjustable: parameters.iter().map(ToString::to_string).collect(),
        ..Options::default()
    };
    Arc::new(compile(&model, &options).unwrap_or_else(|e| panic!("{}", messages(&e))))
}

pub fn messages(errors: &[Diagnostic]) -> String {
    errors.iter().map(ToString::to_string).collect::<Vec<_>>().join("\n")
}

/// A new directory for the files of a test.
pub fn directory(name: &str) -> PathBuf {
    let path = Path::new(env!("CARGO_TARGET_TMPDIR")).join(name);
    let _ = std::fs::remove_dir_all(&path);
    std::fs::create_dir_all(&path).unwrap();
    path
}

/// The examples of the library: name, text and how long each runs.
pub fn examples() -> Vec<(String, String, f64)> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../rustscape-lang/library/examples");
    let list = |path: &Path| std::fs::read_dir(path).unwrap().map(|entry| entry.unwrap().path());
    let mut files: Vec<PathBuf> = list(&root).flat_map(|path| list(&path)).collect();
    files.sort();
    let read = |file: PathBuf| {
        let text = std::fs::read_to_string(&file).unwrap();
        let line = text.lines().find_map(|line| line.trim().strip_prefix("% Run:")).unwrap();
        let (number, unit) = line.trim().split_once(' ').unwrap();
        let factor = match unit {
            "s" => 1.0,
            "ms" => 1e-3,
            "us" => 1e-6,
            "min" => 60.0,
            "h" => 3600.0,
            other => panic!("unknown unit {other}"),
        };
        let duration = number.parse::<f64>().unwrap() * factor;
        (file.file_stem().unwrap().to_string_lossy().into_owned(), text, duration)
    };
    files.into_iter().map(read).collect()
}
