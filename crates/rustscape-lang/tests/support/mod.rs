//! Helpers shared by the tests.
#![allow(dead_code, reason = "each test file uses some of them")]

pub mod generate;
pub mod models;

use std::path::{Path, PathBuf};

use rustscape_lang::syntax::{Parse, Profile, Span, format, parse};

/// Files of the corpus in a directory, in alphabetical order.
pub fn corpus(directory: &str) -> Vec<(PathBuf, String)> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/corpus").join(directory);
    let mut paths: Vec<_> = std::fs::read_dir(&root)
        .unwrap_or_else(|error| panic!("{}: {error}", root.display()))
        .map(|entry| entry.unwrap().path())
        .filter(|path| Profile::of_file(path).is_some())
        .collect();
    paths.sort();
    assert!(!paths.is_empty(), "no files in {}", root.display());
    let read = |path: PathBuf| {
        let text = std::fs::read_to_string(&path).unwrap();
        (path, text)
    };
    paths.into_iter().map(read).collect()
}

/// The text of every file of the corpus.
pub fn corpus_texts() -> Vec<String> {
    let files = ["valid", "invalid", "format"].into_iter().flat_map(corpus);
    files.map(|(_, text)| text).collect()
}

pub fn file_name(path: &Path) -> String {
    path.file_name().unwrap().to_string_lossy().into_owned()
}

pub fn parse_file(path: &Path, text: &str) -> Parse {
    parse(&file_name(path), text, Profile::of_file(path).unwrap())
}

/// Checks a file that must be accepted.
pub fn check_valid(text: &str) {
    let file = parse("input.ssc", text, Profile::Compatible);
    let messages: Vec<_> = file.diagnostics().iter().map(ToString::to_string).collect();
    assert!(file.is_valid(), "{text}\n{}", messages.join("\n"));
    check(text);
}

/// The debug form of a typed tree without the positions in it.
fn without_spans(tree: &str) -> String {
    let mut parts = tree.split("Span { start: ");
    let first = parts.next().unwrap_or_default().to_owned();
    parts.fold(first, |text, part| text + part.split_once('}').map_or("", |(_, rest)| rest))
}

/// Checks everything that must hold for any input.
pub fn check(text: &str) {
    for profile in [Profile::Compatible, Profile::Native] {
        let file = parse("input", text, profile);
        assert_eq!(file.tree().to_string(), text, "the tree must hold the whole text");
        let within = |span: Span| {
            assert!(span.start <= span.end && span.end <= text.len());
            assert!(text.is_char_boundary(span.start) && text.is_char_boundary(span.end));
        };
        let mut last = 0;
        for error in file.errors() {
            within(error.span);
            error.related.iter().for_each(|(span, _)| within(*span));
            assert!(error.span.start >= last, "errors must be in order");
            last = error.span.start;
        }
        assert_eq!(file.diagnostics().len(), file.errors().len());
        within(file.ast().span);
        if !file.is_valid() {
            assert!(format(&file).is_err());
            continue;
        }
        // What the tree cannot express must be an error, not a gap.
        let tree = format!("{:?}", file.ast());
        for gap in ["kind: Missing", "Name { text: \"\"", "names: []"] {
            assert!(!tree.contains(gap), "`{gap}` in the tree of a valid file:\n{text}");
        }
        let formatted = format(&file).unwrap_or_else(|error| panic!("{error}"));
        let again = parse("input", &formatted, profile);
        // Labels and descriptions are comments, so they are compared too.
        let expected = without_spans(&tree);
        assert_eq!(without_spans(&format!("{:?}", again.ast())), expected, "{text}");
        assert_eq!(format(&again).as_deref(), Ok(formatted.as_str()), "must be stable");
    }
}
