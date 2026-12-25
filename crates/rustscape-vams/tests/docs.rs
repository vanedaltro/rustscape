//! Compares the documentation with the front end.

mod support;

use std::collections::BTreeSet;
use std::path::Path;

fn page(name: &str) -> String {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/language").join(name);
    std::fs::read_to_string(path).unwrap().replace("\r\n", "\n")
}

fn documented() -> BTreeSet<String> {
    let page = page("diagnostics.md");
    let table = page.split("## Verilog-A\n").nth(1).unwrap();
    let table = table.split("\n## ").next().unwrap();
    let rows = table.lines().filter_map(|line| line.strip_prefix("| `")?.split('`').next());
    rows.map(str::to_owned).collect()
}

fn sources(directory: &Path, text: &mut String) {
    for entry in std::fs::read_dir(directory).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            sources(&path, text);
        } else if path.file_name().unwrap() != "tests.rs" {
            *text += &std::fs::read_to_string(path).unwrap();
        }
    }
}

#[test]
fn examples_are_right() {
    for (name, file) in [
        ("verilog-a.md", "example.va"),
        ("verilog.md", "example.v"),
        ("mixed-signal.md", "example.vams"),
    ] {
        let page = page(name);
        let blocks = page.split("```verilog\n").skip(1);
        let blocks: Vec<&str> = blocks.map(|rest| rest.split("```").next().unwrap()).collect();
        assert_ne!(blocks, [] as [&str; 0]);
        for block in blocks {
            let (codes, texts) = support::messages(file, block);
            assert!(codes.is_empty(), "{texts}");
        }
    }
}

#[test]
fn every_code_is_documented_and_tested() {
    let documented = documented();
    let mut text = String::new();
    sources(&Path::new(env!("CARGO_MANIFEST_DIR")).join("src"), &mut text);
    for code in &documented {
        assert!(text.contains(&format!("\"{code}\"")), "`{code}` is not used");
    }
    let mut found = BTreeSet::new();
    for text in support::corpus_texts() {
        found.extend(support::messages("corpus.va", &text).0.into_iter().map(|(_, code)| code));
    }
    let missing: Vec<_> = found.difference(&documented).collect();
    assert!(missing.is_empty(), "not documented: {missing:?}");
    // These need files, more text than belongs into the corpus, a line that
    // cannot end in a comment, components in Scape or from a netlist, or a model
    // that is built. Other tests of the crate have them.
    let elsewhere = [
        "continued-text",
        "domain-mismatch",
        "floating-node",
        "hidden-part",
        "invalid-encoding",
        "invalid-format",
        "lost-assignment",
        "more-messages",
        "no-domain",
        "too-deep",
        "unknown-limiter",
        "unreadable-file",
    ];
    let idle = documented.difference(&found).filter(|code| !elsewhere.contains(&code.as_str()));
    let idle: Vec<_> = idle.collect();
    assert!(idle.is_empty(), "not in the corpus: {idle:?}");
}

/// The limits in the page are those of the crate.
#[test]
fn limits_are_right() {
    let page = page("verilog-a.md");
    for (what, limit) in [
        ("Included files", rustscape_vams::MAX_INCLUDE_DEPTH),
        ("Macros", rustscape_vams::MAX_MACRO_DEPTH),
        ("Blocks and brackets", rustscape_vams::syntax::MAX_NESTING),
    ] {
        let row = format!("| {what} within each other | {limit} |");
        assert!(page.contains(&row), "{row}");
    }
}
