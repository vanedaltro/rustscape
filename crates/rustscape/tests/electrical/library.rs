//! Rules that every part of the library must follow.

use std::path::{Path, PathBuf};

use rustscape::language::model::Project;

use crate::bench::text;

/// The files of the electrical and magnetic library, with their paths below it.
fn files() -> Vec<(String, String)> {
    fn collect(directory: &Path, found: &mut Vec<PathBuf>) {
        for entry in std::fs::read_dir(directory).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() { collect(&path, found) } else { found.push(path) }
        }
    }
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../rustscape-lang/library/foundation");
    let mut paths = Vec::new();
    for part in ["electrical", "magnetic"] {
        collect(&root.join(part), &mut paths);
    }
    paths.sort();
    let name = |path: &Path| {
        let names: Vec<_> =
            path.strip_prefix(&root).unwrap().iter().map(|name| name.to_str().unwrap()).collect();
        names.join("/")
    };
    paths.iter().map(|path| (name(path), std::fs::read_to_string(path).unwrap())).collect()
}

#[test]
fn a_copy_of_every_part_compiles_in_a_project() {
    let files = files();
    assert!(files.len() > 40, "{}", files.len());
    let copies = files.iter().fold(Project::new(), |project, (path, body)| {
        // The originals are there, and under the names of the user the copies.
        project.source(
            format!("mine/{path}"),
            body.replace("foundation.", "mine.")
                .replace("mine.mechanical", "foundation.mechanical"),
        )
    });
    let messages = copies.check();
    assert!(messages.is_empty(), "{}", text(&messages));
    // Everything that is embedded can be found by its name.
    for (path, body) in &files {
        if body.contains("Hidden = true") || body.starts_with("domain") {
            continue;
        }
        let name = path.trim_end_matches(".scape").replace('/', ".");
        if let Err(errors) = Project::new().model(&format!("foundation.{name}"), &[]) {
            // Alone, some parts lack only a reference.
            let message = text(&errors);
            assert!(message.contains("has no reference"), "{name}: {message}");
        }
    }
}

#[test]
fn every_part_is_in_the_guide() {
    let guide = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/library/electrical.md");
    let guide = std::fs::read_to_string(guide).unwrap();
    for (path, body) in files() {
        if !body.contains("Hidden = true") && !body.starts_with("domain") {
            let (_, name) = path.trim_end_matches(".scape").rsplit_once('/').unwrap();
            assert!(guide.contains(&format!("| `{name}` |")), "{path} is not in the guide");
        }
    }
    let example = guide.split("```scape\n").nth(1).and_then(|rest| rest.split("```").next());
    let project = Project::new().source("lamp_dimmer.scape", example.unwrap());
    project.model("lamp_dimmer", &[]).unwrap_or_else(|errors| panic!("{}", text(&errors)));
}

#[test]
fn every_part_says_what_it_assumes_and_computes() {
    for (path, body) in files() {
        let comment: Vec<&str> = body.lines().filter(|line| line.starts_with('%')).collect();
        assert!(comment.len() > 1, "{path} has no description");
        assert!(comment.iter().all(|line| line.len() <= 80), "{path} has long lines");
        if body.starts_with("domain") || body.contains("Hidden = true") {
            continue;
        }
        for title in ["% Assumptions: ", "% Equations: "] {
            assert!(comment.iter().any(|line| line.starts_with(title)), "{path} lacks {title}");
        }
        let mut section = "";
        for line in body.lines() {
            if line.starts_with("  ") && !line.starts_with("   ") {
                section = line.trim().split(' ').next().unwrap_or_default();
            }
            let member = line.starts_with("    ") && line.contains(" = ");
            let public = !line.trim_end().ends_with(';');
            if member && ["parameters", "nodes", "inputs", "outputs"].contains(&section) {
                let hidden = body.contains(&format!("{section} (Access = protected)"));
                assert!(public && line.contains('%') || hidden, "{path}: {line}");
            }
        }
    }
}
