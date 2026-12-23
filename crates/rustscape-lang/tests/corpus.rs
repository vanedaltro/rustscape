//! Parses and formats the files in `tests/corpus`.
//!
//! Set `UPDATE_CORPUS=1` to write the expected results after a deliberate
//! change, and read the difference before committing it.

mod support;

use std::path::Path;

use rustscape_lang::syntax::format;
use support::{check, corpus, file_name, parse_file};

/// Compares a result with the file that holds the expected one.
fn compare(path: &Path, actual: &str) {
    if std::env::var_os("UPDATE_CORPUS").is_some() {
        std::fs::write(path, actual).unwrap();
        return;
    }
    let expected = std::fs::read_to_string(path)
        .unwrap_or_else(|error| panic!("{}: {error}; set UPDATE_CORPUS=1", path.display()));
    assert_eq!(actual, expected, "{} differs", path.display());
}

#[test]
fn valid_files_have_no_errors() {
    for (path, text) in corpus("valid") {
        let file = parse_file(&path, &text);
        let messages: Vec<_> = file.diagnostics().iter().map(ToString::to_string).collect();
        assert!(file.is_valid(), "{}", messages.join("\n"));
        let name = path.file_stem().unwrap().to_str().unwrap();
        assert_eq!(file.ast().definition.unwrap().name().text, name);
    }
}

#[test]
fn all_files_are_reprinted_and_formatted_consistently() {
    for directory in ["valid", "invalid", "format"] {
        for (_, text) in corpus(directory) {
            check(&text);
            check(&text.replace('\n', "\r\n"));
        }
    }
}

#[test]
fn invalid_files_give_the_expected_messages() {
    for (path, text) in corpus("invalid") {
        let file = parse_file(&path, &text);
        assert!(!file.is_valid(), "{} has no errors", path.display());
        let messages = file.errors().iter().map(|error| {
            let diagnostic = file.diagnostic(error);
            format!("[{}] {diagnostic}\n", error.code)
        });
        compare(&path.with_extension("txt"), &messages.collect::<String>());
    }
}

#[test]
fn formatting_gives_the_expected_text() {
    for (path, text) in corpus("format") {
        let formatted = format(&parse_file(&path, &text)).unwrap_or_else(|e| panic!("{e}"));
        compare(&path.with_file_name(format!("{}.expected", file_name(&path))), &formatted);
    }
}
