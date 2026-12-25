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

/// The texts for the first numbers one after the other.
fn joined(count: usize, text: impl Fn(usize) -> String) -> String {
    (0..count).map(text).collect::<Vec<_>>().concat()
}

/// Small programs that would need very much time or memory.
#[test]
fn endless_work_is_an_error() {
    let function = |statement: &str| {
        format!(
            "module m; parameter real r = f(1); analog function real f; input a; real a; \
             integer i; string s; {statement} endfunction endmodule"
        )
    };
    let calls = |count: usize, times: usize| {
        let functions = joined(count, |index| {
            let call = format!("f{}(a)", index + 1);
            let value = if index + 1 == count { "a".into() } else { vec![call; times].join("+") };
            format!(
                "analog function real f{index}; input a; real a; f{index} = {value}; endfunction\n"
            )
        });
        format!("module m; parameter real r = f0(1);\n{functions}endmodule")
    };
    let doubled =
        joined(23, |index| format!("parameter string s{} = {{s{index}, s{index}}};", index + 1));
    let arrays = joined(9, |index| format!("real x{index}[1:1000000];"));
    let paramsets = joined(300, |index| format!("paramset p{index} p{}; endparamset\n", index + 1));
    for (text, code) in [
        (function("while (1) ;"), "endless-loop"),
        (function("repeat (2000000000) ;"), "endless-loop"),
        // Each pass takes little by itself but copies much.
        (function("begin s = {1000000{\"a\"}}; while (1) s = {s, \"\"}; end"), "endless-loop"),
        (calls(201, 1), "too-deep"),
        // Without memory for what is known this takes 2^60 steps.
        (calls(60, 2), "endless-loop"),
        (format!("module m; parameter string s0 = \"ab\"; {doubled} endmodule"), "too-large"),
        (format!("module m; {arrays} endmodule"), "too-large"),
        (
            "module m; real x[1:1000000], y[1:1000000]; analog begin x = y; x = y; end endmodule"
                .into(),
            "too-large",
        ),
        (
            "module b(p); inout [1:1000000] p; wire [1:1000000] p; endmodule \
             module m; b x[1:9](); endmodule"
                .into(),
            "too-large",
        ),
        (format!("{paramsets} paramset p300 m; endparamset module m; endmodule"), "too-deep"),
    ] {
        let (codes, texts) = support::messages("input.va", &text);
        assert!(codes.iter().any(|(_, found)| found == code), "no {code}: {texts}");
    }
    // What is within the limits works.
    for text in [calls(200, 1), calls(12, 2)] {
        let (codes, texts) = support::messages("input.va", &text);
        assert!(codes.is_empty(), "{texts}");
    }
}

/// Finding the place of an error takes time in proportion to its line, so
/// only errors that are shown may do so.
#[test]
fn many_errors_in_one_line_take_little_time() {
    let names = joined(60_000, |index| format!("x = missing{index};"));
    let text = format!("module m; real x; analog begin {names} end endmodule");
    let start = std::time::Instant::now();
    let (codes, _) = support::messages("input.va", &text);
    assert_eq!(codes.len(), 501);
    // A few seconds are needed, and a minute if each error is located.
    assert!(start.elapsed().as_secs() < 20, "{:?}", start.elapsed());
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

/// Such a file would otherwise take all memory.
#[cfg(unix)]
#[test]
fn a_file_without_end_is_an_error() {
    let messages = rustscape_vams::Project::new().file("/dev/zero").parse().syntax_messages();
    assert_eq!(messages[0].code.as_deref(), Some("unreadable-file"));
    assert!(messages[0].message.contains("256 MiB"), "{}", messages[0].message);
}
