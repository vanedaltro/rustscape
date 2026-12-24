//! Checks the programs in `tests/corpus`.
//!
//! Programs in `valid` have no mistakes. Those in `invalid` name the code of
//! every mistake in a comment `//~ code` on its line, so the expected result
//! was written before the front end saw the program.

mod support;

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
