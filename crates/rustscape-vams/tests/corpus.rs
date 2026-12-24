//! Checks the programs in `tests/corpus`.
//!
//! Programs in `valid` have no mistakes. Those in `invalid` name the code of
//! every message in a comment `//~ code` on its line.

mod support;

use std::collections::BTreeSet;

use std::fmt::Write;

use support::{corpus, file_name, messages};

/// The codes after `//~` with their lines.
fn expected(text: &str) -> Vec<(u32, String)> {
    let mut result = Vec::new();
    for (line, content) in (1..).zip(text.lines()) {
        if let Some((_, codes)) = content.split_once("//~") {
            result.extend(codes.split_whitespace().map(|code| (line, code.to_owned())));
        }
    }
    result.sort();
    result
}

#[test]
fn programs_give_exactly_the_marked_messages() {
    let mut wrong = String::new();
    for directory in ["valid", "invalid"] {
        for (path, text) in corpus(directory) {
            let (found, texts) = messages(&file_name(&path), &text);
            let expected = expected(&text);
            assert_eq!(expected.is_empty(), directory == "valid", "{}", path.display());
            if found != expected {
                let missing: Vec<_> = expected.iter().filter(|e| !found.contains(e)).collect();
                writeln!(wrong, "\n{}\nmissing: {missing:?}\n{texts}", path.display()).unwrap();
            }
        }
    }
    assert!(wrong.is_empty(), "{wrong}");
}

/// Where a program is a design, building it finds the same mistakes.
#[test]
fn valid_programs_are_designs() {
    for (path, text) in corpus("valid") {
        let program =
            rustscape_vams::Project::new().source(file_name(&path), text.as_str()).parse();
        let modules = program.modules();
        let Some(top) = modules.last() else { continue };
        if let Err(errors) = program.design(&[top], &[]) {
            let texts: Vec<String> = errors.iter().map(ToString::to_string).collect();
            panic!("{}: {}", path.display(), texts.join("\n"));
        }
    }
}

/// Which valid programs cannot be simulated, and why. They use what needs a
/// file, a text that depends on the simulation, or another top.
#[test]
fn valid_programs_become_models() {
    let mut refused = Vec::new();
    for (_, text) in support::corpus("valid") {
        let program = rustscape_vams::Project::new().source("test.va", text).parse();
        for top in program.modules() {
            let model = program.model(top, &[], &rustscape_vams::Conditions::default());
            let codes: BTreeSet<_> =
                model.err().into_iter().flatten().filter_map(|error| error.code).collect();
            refused.extend(codes.into_iter().map(|code| format!("{top}: {code}")));
        }
    }
    let expected = [
        "types: not-constant",
        "expressions: not-constant",
        "operators: invalid-filter",
        "operators: unknown-file",
        "statements: endless-loop",
        "watcher: unknown-name",
        "system: unsupported",
    ];
    assert_eq!(refused, expected);
}
