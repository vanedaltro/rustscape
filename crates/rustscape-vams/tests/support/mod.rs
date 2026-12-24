//! Parts that several tests need.
#![allow(dead_code, reason = "no test needs all of them")]

pub mod generate;

use std::fmt::Write;
use std::path::{Path, PathBuf};

use rustscape_compile::Options;
use rustscape_ir::{Diagnostic, Origin, Severity};
use rustscape_solve::{Settings, Simulator, Start};
use rustscape_vams::Project;
use rustscape_vams::model::Value;

/// The programs in a directory of the corpus, sorted by name.
pub fn corpus(directory: &str) -> Vec<(PathBuf, String)> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/corpus").join(directory);
    let entries = std::fs::read_dir(&root).unwrap_or_else(|e| panic!("{}: {e}", root.display()));
    let mut paths: Vec<PathBuf> = entries.map(|entry| entry.unwrap().path()).collect();
    paths.retain(|path| path.extension().is_some_and(|extension| extension == "va"));
    paths.sort();
    assert!(!paths.is_empty(), "{} is empty", root.display());
    paths.into_iter().map(|path| (path.clone(), std::fs::read_to_string(path).unwrap())).collect()
}

pub fn corpus_texts() -> Vec<String> {
    ["valid", "invalid"].into_iter().flat_map(corpus).map(|(_, text)| text).collect()
}

pub fn file_name(path: &Path) -> String {
    path.file_name().unwrap().to_str().unwrap().to_owned()
}

/// The line and code of each message of a program, and all messages as text.
pub fn messages(name: &str, text: &str) -> (Vec<(u32, String)>, String) {
    let list = Project::new().source(name, text).parse().check();
    let mut found = Vec::new();
    let mut texts = String::new();
    for message in &list {
        let line = match message.labels.first() {
            Some((Origin::Source { line, .. }, _)) => *line,
            _ => 0,
        };
        found.push((line, message.code.as_deref().unwrap_or("no code").to_owned()));
        let code = message.code.as_deref().unwrap_or_default();
        writeln!(texts, "{line} [{code}] {message}").unwrap();
    }
    found.sort();
    (found, texts)
}

/// Checks everything that must hold for any input.
pub fn check(text: &str) {
    let program = Project::new().source("input.va", text).parse();
    let tree = program.syntax();
    let file = tree.sources().ids().find(|file| tree.sources().name(*file) == "input.va");
    let file = file.expect("the text is a source");
    assert_eq!(tree.file_text(file), text, "the tree must hold the whole text");
    let complete = |errors: &[Diagnostic]| {
        for error in errors {
            assert!(error.code.is_some(), "no code: {error}");
            let _ = error.to_string();
        }
        errors.iter().filter(|error| error.severity == Severity::Error).count()
    };
    let checked = complete(&program.check());
    if checked == 0
        && let Some(top) = program.modules().last()
    {
        match program.model(top, &[], &rustscape_vams::Conditions::default()) {
            Ok(model) => {
                // Whether it can be solved is another question.
                let compiled = rustscape_compile::compile(&model, &Options::default());
                if let Ok(compiled) = compiled
                    && let Ok(mut run) = Simulator::new(compiled.into(), Settings::default())
                    && run.start(&Start::Steady).is_ok()
                {
                    let _ = run.step(1e-6);
                }
            }
            Err(errors) => assert!(complete(&errors) > 0, "an error without a reason"),
        }
    }
    let modules = program.modules();
    for top in modules.first().into_iter().chain(modules.last()) {
        for overrides in [&[][..], &[("n", vec![Value::Integer(2)]), ("r", vec![Value::Real(0.5)])]]
        {
            if let Err(errors) = program.design(&[top], overrides) {
                assert!(complete(&errors) > 0, "an error without a reason");
                if checked == 0 && overrides.is_empty() {
                    // Only a default value that is out of range can be new, on
                    // which the choice of a paramset may depend, or a name of
                    // an instance that is not there without the others.
                    let known = ["parameter-range", "no-paramset", "unknown-name"];
                    let names: Vec<_> = errors.iter().filter_map(|e| e.code.as_deref()).collect();
                    assert!(
                        names.iter().any(|name| known.contains(name)),
                        "not found before: {names:?}"
                    );
                }
            }
        }
    }
}
