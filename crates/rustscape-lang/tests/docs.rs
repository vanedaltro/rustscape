//! Parses the examples in `docs/language` and compares its tables with the code.

mod support;

use std::path::{Path, PathBuf};

use rustscape_lang::syntax::{ErrorCode, Profile, parse};
use support::{check, corpus, parse_file};

fn pages() -> Vec<(PathBuf, String)> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/language");
    let mut paths: Vec<_> =
        std::fs::read_dir(root).unwrap().map(|entry| entry.unwrap().path()).collect();
    paths.retain(|path| path.extension().is_some_and(|extension| extension == "md"));
    paths.sort();
    paths.into_iter().map(|path| (path.clone(), std::fs::read_to_string(path).unwrap())).collect()
}

/// The fenced blocks of a page with their first line and their tag.
fn blocks(page: &str) -> Vec<(usize, String, String)> {
    let mut blocks = Vec::new();
    let mut open: Option<(usize, String, String)> = None;
    for (index, line) in page.lines().enumerate() {
        match (line.trim_start().strip_prefix("```"), &mut open) {
            (Some(tag), None) => open = Some((index + 2, tag.trim().to_owned(), String::new())),
            (Some(_), Some(_)) => blocks.extend(open.take()),
            (None, Some((_, _, text))) => {
                text.push_str(line);
                text.push('\n');
            }
            (None, None) => {}
        }
    }
    assert!(open.is_none(), "a fenced block does not end");
    blocks
}

#[test]
fn examples_in_the_documentation_parse() {
    let mut count = 0;
    for (path, page) in pages() {
        for (line, tag, text) in blocks(&page) {
            let profile = match tag.as_str() {
                "ssc" => Profile::Compatible,
                "scape" => Profile::Native,
                _ => continue,
            };
            let place = format!("{}:{line}", path.display());
            let file = parse(&place, &text, profile);
            let messages: Vec<_> = file.diagnostics().iter().map(ToString::to_string).collect();
            assert!(file.is_valid(), "block at {place}:\n{}", messages.join("\n"));
            check(&text);
            count += 1;
        }
    }
    assert!(count > 10, "only {count} examples were found");
}

#[test]
fn every_error_code_in_the_corpus_is_documented() {
    let grammar = pages().into_iter().find(|(path, _)| path.ends_with("grammar.md")).unwrap().1;
    let mut codes: Vec<ErrorCode> = Vec::new();
    for (path, text) in corpus("invalid") {
        codes.extend(parse_file(&path, &text).errors().iter().map(|error| error.code));
    }
    for code in codes {
        assert!(grammar.contains(&format!("| `{code}` |")), "`{code}` is not documented");
    }
}
