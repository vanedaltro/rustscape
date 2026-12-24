//! No input may bring the front end down.

mod support;

use std::sync::LazyLock;

use proptest::prelude::*;
use support::generate::{Random, any_text};

static CORPUS: LazyLock<Vec<String>> = LazyLock::new(support::corpus_texts);

#[test]
fn corpus_programs_give_messages_and_no_panic() {
    for text in CORPUS.iter() {
        support::check(text);
        support::check(&text.replace('\n', "\r\n"));
    }
}

/// Constructs that contain themselves, far deeper than any limit.
#[test]
fn deep_nesting_is_an_error_or_works() {
    const DEPTH: usize = 20_000;
    let wrap = |inner: String| format!("module m; real x; analog begin {inner} end endmodule");
    let twice = |open: &str, middle: &str, close: &str| {
        format!("{}{middle}{}", open.repeat(DEPTH), close.repeat(DEPTH))
    };
    for text in [
        wrap(format!("x = {};", twice("(", "1", ")"))),
        wrap(format!("x = {}1;", "-".repeat(DEPTH).replace("--", "- -"))),
        wrap(format!("x = {}1;", "!".repeat(DEPTH))),
        wrap(format!("x = 1{};", "+1".repeat(DEPTH))),
        wrap(format!("x = {}1;", "1?1:".repeat(DEPTH))),
        wrap(format!("x = {};", twice("1?", "1", ":1"))),
        wrap(format!("x = {};", twice("sin(", "1", ")"))),
        wrap(format!("x = {};", twice("'{", "1", "}"))),
        wrap(format!("x = x{};", "[1]".repeat(DEPTH))),
        wrap(format!("x = x{};", ".x".repeat(DEPTH))),
        wrap(twice("begin ", "x = 1;", " end")),
        wrap(format!("{}x = 1;", "if (1) ".repeat(DEPTH))),
        wrap(format!("if (1) x = 1; {}", "else if (0) x = 2; ".repeat(DEPTH))),
        wrap("x = 1;".repeat(DEPTH)),
        format!("module m; {} endmodule", twice("if (1) begin ", "", " end")),
        format!("module m; {} endmodule", "generate ".repeat(DEPTH)),
        "module ".repeat(DEPTH),
        "`ifdef A\n".repeat(DEPTH),
        format!("`define A {}\n`A", "(".repeat(DEPTH)),
        format!("`define F(x) {}x\n{}", "", twice("`F(", "1", ")")),
    ] {
        support::check(&text);
    }
}

proptest! {
    #![proptest_config(ProptestConfig { cases: 1500, failure_persistence: None, ..ProptestConfig::default() })]

    #[test]
    fn changed_programs_never_panic(seed in any::<u64>()) {
        support::check(&any_text(&mut Random(seed), &CORPUS));
    }

    #[test]
    fn any_characters_never_panic(text in "\\PC{0,60}") {
        support::check(&text);
    }
}

/// Random programs are of use only if many of them get past the grammar.
#[test]
fn changed_programs_reach_the_meaning() {
    let mut reached = 0;
    for seed in 0..200 {
        let text = any_text(&mut Random(seed), &CORPUS);
        let (codes, _) = support::messages("input.va", &text);
        let later = ["needs-mixed-signal", "unknown-name", "type-mismatch", "misplaced"];
        let meaning = codes.iter().any(|(_, code)| later.contains(&code.as_str()));
        reached += usize::from(meaning || codes.is_empty());
    }
    assert!(reached >= 40, "only {reached} of 200 programs reach the meaning");
}
