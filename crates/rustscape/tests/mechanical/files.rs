//! Every file of this part of the library is documented and tested.

use std::path::{Path, PathBuf};

use rustscape::language::model::Project;

/// Files of other parts of the library, which have tests of their own.
const OTHERS: [&str; 2] = ["electrical", "magnetic"];

fn collect(directory: &Path, found: &mut Vec<PathBuf>) {
    let mut entries: Vec<PathBuf> =
        std::fs::read_dir(directory).unwrap().map(|entry| entry.unwrap().path()).collect();
    entries.sort();
    for path in entries {
        if path.is_dir() {
            collect(&path, found);
        } else {
            found.push(path);
        }
    }
}

/// The names below `foundation` with the texts of the files.
fn library() -> Vec<(String, String)> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../rustscape-lang/library/foundation");
    let mut files = Vec::new();
    for entry in ["enum", "mechanical", "rotational", "thermal", "translational"] {
        assert!(!OTHERS.contains(&entry));
        collect(&root.join(entry), &mut files);
    }
    let named = files.into_iter().map(|path| {
        let name = path.strip_prefix(&root).unwrap().with_extension("");
        let parts: Vec<_> = name.iter().map(|part| part.to_str().unwrap()).collect();
        (parts.join("."), std::fs::read_to_string(&path).unwrap())
    });
    named.collect()
}

fn components() -> impl Iterator<Item = (String, String)> {
    library().into_iter().filter(|(_, text)| {
        text.starts_with("component ") && !text.starts_with("component (Hidden = true)")
    })
}

#[test]
fn every_component_is_documented() {
    let mut count = 0;
    for (name, text) in components() {
        count += 1;
        for heading in ["% Assumptions: ", "% Equations: "] {
            assert!(text.contains(heading), "`{name}` lacks `{heading}`");
        }
        assert!(text.contains("% Energy: ") || text.contains("% Heat: "), "{name}");
        // Members carry the name that tools show, except where two lines
        // belong together.
        let mut section = "";
        for line in text.lines().map(str::trim) {
            let start = line.split([' ', '(']).next().unwrap_or_default();
            if ["nodes", "parameters", "inputs", "outputs", "equations"].contains(&start) {
                section = if start == "equations" { "" } else { line };
            } else if line == "end" {
                section = "";
            } else if !section.is_empty() && !line.is_empty() {
                assert!(line.contains('%'), "`{name}` does not describe `{line}`");
            }
        }
    }
    assert!(count > 60, "{count}");
}

#[test]
fn every_component_is_built_with_its_default_values() {
    for (name, _) in components() {
        // A network of one part may lack a reference, but nothing else.
        if let Err(errors) = Project::new().model(&format!("foundation.{name}"), &[]) {
            for error in errors {
                let text = error.to_string();
                assert!(text.contains("no reference"), "`{name}`: {text}");
            }
        }
    }
}

/// Library files use nothing that is closed to users.
#[test]
fn a_copy_of_every_component_works_in_a_project() {
    for (name, text) in components() {
        let short = name.rsplit('.').next().unwrap();
        let project = Project::new().source(format!("own/{short}.scape"), text);
        if let Err(errors) = project.model(&format!("own.{short}"), &[]) {
            for error in errors {
                let text = error.to_string();
                assert!(text.contains("no reference"), "copy of `{name}`: {text}");
            }
        }
    }
}

#[test]
fn every_component_has_a_test() {
    let tests = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/mechanical");
    let mut files = Vec::new();
    collect(&tests, &mut files);
    // Range checks alone are not enough.
    files.retain(|path| !path.ends_with("ranges.rs") && !path.ends_with("files.rs"));
    let sources: Vec<String> =
        files.iter().map(|path| std::fs::read_to_string(path).unwrap()).collect();
    for (name, _) in components() {
        let full = format!("foundation.{name}");
        let (space, short) = full.rsplit_once('.').unwrap();
        // Used by its whole name, or by a short one after an import.
        let used = |text: &String| {
            let import = format!("\"{space}.*\"");
            let bare = [format!("= {short}("), format!("= {short};")];
            let nested = space.rsplit_once('.').is_some_and(|(outer, inner)| {
                let bare = [format!("= {inner}.{short}("), format!("= {inner}.{short};")];
                text.contains(&format!("\"{outer}.*\"")) && bare.iter().any(|b| text.contains(b))
            });
            let whole = [format!("= {full}("), format!("= {full};")];
            whole.iter().any(|whole| text.contains(whole))
                || nested
                || (text.contains(&import) || text.contains(&format!("import {space}.*;")))
                    && bare.iter().any(|bare| text.contains(bare))
        };
        // Paths of cooling bodies stand in a list.
        let listed = sources.iter().any(|text| text.contains(&format!("\"{short}(")));
        assert!(listed || sources.iter().any(used), "no test uses `{full}`");
    }
}
