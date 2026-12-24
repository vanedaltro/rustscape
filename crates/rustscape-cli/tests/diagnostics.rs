//! Compares `docs/language/diagnostics.md` with the codes in the source.

mod common;

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

/// What stands before the code of a message.
const MAKERS: [&str; 7] = ["error(", "warning(", "note(", "fail(", "with_code(", "wrong(", "code("];

fn sources(directory: &Path, found: &mut Vec<(String, String)>) {
    for entry in std::fs::read_dir(directory).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            sources(&path, found);
        } else if path.extension().is_some_and(|ending| ending == "rs") {
            found.push((path.display().to_string(), std::fs::read_to_string(&path).unwrap()));
        }
    }
}

/// All crates but that of the conformance suite, which makes no messages.
fn crates() -> BTreeMap<String, Vec<(String, String)>> {
    let mut crates = BTreeMap::new();
    for entry in std::fs::read_dir(common::repository().join("crates")).unwrap() {
        let path = entry.unwrap().path();
        let name = path.file_name().unwrap().to_str().unwrap().to_owned();
        if path.join("src").is_dir() && name != "rustscape-conformance" {
            let mut found = Vec::new();
            sources(&path.join("src"), &mut found);
            crates.insert(name, found);
        }
    }
    crates
}

/// The text at the beginning of `rest`, if it is a literal with the form of a
/// code.
fn code(rest: &str) -> Option<&str> {
    let rest = rest.trim_start();
    let rest = rest.strip_prefix("self,").or(rest.strip_prefix("this,")).unwrap_or(rest);
    let text = rest.trim_start().strip_prefix('"')?.split('"').next()?;
    let fits = |c: char| c.is_ascii_lowercase() || c == '-';
    (!text.is_empty() && text.chars().all(fits)).then_some(text)
}

fn codes_in(text: &str) -> BTreeSet<&str> {
    let mut codes = BTreeSet::new();
    for maker in MAKERS {
        codes.extend(
            text.match_indices(maker).filter_map(|(at, _)| code(&text[at + maker.len()..])),
        );
    }
    codes
}

#[test]
fn every_code_is_documented_and_every_documented_code_exists() {
    let list = common::repository().join("docs/language/diagnostics.md");
    let list = std::fs::read_to_string(list).unwrap();
    let rows = list.lines().filter_map(|line| line.strip_prefix("| `")?.split('`').next());
    let documented: BTreeSet<&str> = rows.collect();
    let crates = crates();
    let mut used = BTreeSet::new();
    for (path, text) in crates.values().flatten() {
        used.extend(codes_in(text));
        // Syntax errors have an enumeration.
        if text.contains("pub enum ErrorCode") {
            assert!(path.ends_with("error.rs"));
            used.extend(text.match_indices("=> ").filter_map(|(at, _)| code(&text[at + 3..])));
        }
    }
    // The front end for Verilog names the place before the code.
    for (_, text) in &crates["rustscape-vams"] {
        for maker in ["error(", "error_help(", "warning(", "failure("] {
            used.extend(text.match_indices(maker).filter_map(|(at, _)| {
                let rest = &text[at + maker.len()..];
                let quote = rest.find('"')?;
                code(&rest[quote..]).filter(|_| !rest[..quote].contains(';'))
            }));
        }
    }
    assert!(used.contains("too-many-equations") && used.contains("unterminated"));
    let missing: Vec<_> = used.difference(&documented).collect();
    assert!(missing.is_empty(), "not in diagnostics.md: {missing:?}");
    let idle: Vec<_> = documented.difference(&used).collect();
    assert!(idle.is_empty(), "only in diagnostics.md: {idle:?}");
}

/// The codes above are found only if they stand where messages are made.
#[test]
fn the_compiler_and_the_solver_give_every_message_a_code() {
    let crates = crates();
    for name in ["rustscape-compile", "rustscape-solve"] {
        for (path, text) in &crates[name] {
            assert!(!text.contains("Diagnostic::new("), "{path} makes a message without a code");
            for maker in ["Diagnostic::error(", "Diagnostic::warning(", "Diagnostic::note("] {
                for (at, _) in text.match_indices(maker) {
                    let rest = &text[at + maker.len()..];
                    let line = text[..at].lines().count();
                    assert!(code(rest).is_some(), "{path}:{line}: the code is not a literal");
                }
            }
        }
    }
}
