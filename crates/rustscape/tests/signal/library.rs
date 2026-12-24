//! Rules that every block must follow.

use std::path::{Path, PathBuf};

use rustscape::language::model::Project;

use crate::bench::text;

fn collect(directory: &Path, found: &mut Vec<PathBuf>) {
    for entry in std::fs::read_dir(directory).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() { collect(&path, found) } else { found.push(path) }
    }
}

#[test]
fn a_copy_of_every_block_compiles_in_a_project() {
    let library = "../rustscape-lang/library/foundation/signal";
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join(library);
    let mut paths = Vec::new();
    collect(&root, &mut paths);
    paths.sort();
    assert!(paths.len() > 50, "{}", paths.len());
    let mut copies = Project::new();
    for path in &paths {
        let names: Vec<_> =
            path.strip_prefix(&root).unwrap().iter().map(|name| name.to_str().unwrap()).collect();
        let body = std::fs::read_to_string(path).unwrap();
        copies = copies
            .source(format!("mine/{}", names.join("/")), body.replace("foundation.signal", "mine"));
        // The original is there, and works alone.
        if !body.contains("Hidden = true") {
            let name = names.join(".").replace(".scape", "");
            let found = Project::new().model(&format!("foundation.signal.{name}"), &[]);
            let model = found.unwrap_or_else(|errors| panic!("{name}: {}", text(&errors)));
            assert!(model.warnings.is_empty(), "{name}: {}", text(&model.warnings));
        }
    }
    let messages = copies.check();
    assert!(messages.is_empty(), "{}", text(&messages));
}
