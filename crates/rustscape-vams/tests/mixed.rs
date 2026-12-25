//! Programs with a digital and an analog part: mistakes and damaged texts.
//! Runs of such programs are tests of the facade, which couples both engines.

mod support;

use std::path::Path;

use rustscape_ir::Severity;
use rustscape_vams::{MixedOptions, Project};
use support::generate::{Random, any_text};

/// The codes of the errors of a program, and all messages.
fn errors(text: &str, detailed: bool) -> (Vec<String>, String) {
    let program = Project::new().source("test.vams", text).parse();
    assert!(program.is_mixed());
    let options = MixedOptions { detailed, ..MixedOptions::default() };
    let list = match program.mixed(&[], &[], &options) {
        Ok(design) => design.warnings,
        Err(errors) => {
            let some = errors.iter().any(|one| one.severity == Severity::Error);
            assert!(some, "an error without a reason: {text}");
            errors
        }
    };
    let texts: Vec<String> = list.iter().map(ToString::to_string).collect();
    let errors = list.into_iter().filter(|one| one.severity == Severity::Error);
    (errors.map(|one| one.code.unwrap_or_default().into_owned()).collect(), texts.join("\n"))
}

/// The programs of the conformance suite.
fn programs() -> Vec<String> {
    let directory = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../conformance/mixed");
    let entries = std::fs::read_dir(directory).unwrap().map(|entry| entry.unwrap().path());
    let mut paths: Vec<_> = entries.collect();
    paths.sort();
    paths.into_iter().map(|path| std::fs::read_to_string(path).unwrap()).collect()
}

const HEAD: &str = "`include \"connect.vams\"\n`timescale 1ns/1ps\n";

#[test]
fn mistakes_have_codes_that_say_what_is_wrong() {
    let two = "connectrules a; connect logic_to_electrical; connect logic_to_electrical; \
        endconnectrules module d(output q); logic q; assign q = 1; endmodule \
        module top; electrical x; d u(x); endmodule";
    for (body, code) in [
        ("connectrules b; endconnectrules module top; endmodule", "ambiguous-rule"),
        ("module top; electrical e; reg d; analog d = 1; endmodule", "invalid-target"),
        (
            "module top; electrical e; real r; analog r = 1; initial r = 2; endmodule",
            "invalid-target",
        ),
        ("module top; electrical e; assign e = 1; endmodule", "type-mismatch"),
        ("module top; electrical e; reg d; initial d = e; endmodule", "type-mismatch"),
        ("module top; electrical e; wire w; assign w = V(e) > 1; endmodule", "misplaced"),
        ("module top; electrical e; reg [39:0] d; analog V(e) <+ d; endmodule", "wrong-size"),
        (
            "module top; electrical e; wreal a; real r; assign a = r; assign a = 1; endmodule",
            "several-drivers",
        ),
        ("module top; electrical e; logic e; endmodule", "duplicate-name"),
        (
            "module top; electrical x; defparam x__nothing__logic.rout = 1; endmodule",
            "unused-override",
        ),
        (
            "module top; electrical e; analog V(e) <+ 1; initial #1 @(initial_step) ; endmodule",
            "unsupported",
        ),
        ("module top; electrical e; analog V(e) <+ missing; endmodule", "unknown-name"),
        ("module top; electrical e; always @(posedge missing) ; endmodule", "unknown-name"),
    ] {
        let (codes, texts) = errors(&format!("{HEAD}{body}\n"), false);
        assert!(codes.iter().any(|own| own == code), "no `{code}` for {body}\n{texts}");
    }
    let head = "`include \"connect_modules.vams\"\n";
    let (codes, texts) = errors(&format!("{head}{two}\n"), false);
    assert_eq!(codes, ["ambiguous-rule"], "{texts}");
}

/// A damaged program gives errors or a design, but no panic and no loop
/// without an end.
#[test]
fn damaged_programs_do_no_harm() {
    let programs = programs();
    let mut works = 0;
    for seed in 0..1500 {
        let text = any_text(&mut Random(seed), &programs);
        works += u32::from(errors(&text, seed % 2 == 0).0.is_empty());
    }
    // It would show little if all of them had mistakes.
    assert!(works >= 30, "only {works} programs can be built");
}

#[test]
fn deep_and_wide_programs_end() {
    let many = |count: usize, text: &str| text.repeat(count);
    for body in [
        format!("module top; electrical e; reg d; analog V(e) <+ {}d; endmodule", many(3000, "~")),
        format!("module top; electrical e; reg [31:0] d; analog V(e) <+ {}; endmodule", vec!["^d"; 3000].join("+")),
        format!("module top; electrical e; reg d; analog V(e) <+ {{{}d}}; endmodule", many(3000, "d,")),
        "module m(inout p); m u(p); endmodule module top; electrical e; m u(e); endmodule".to_owned(),
        "module d(input q); logic q; endmodule module top; electrical x; d u[1:200000](x); endmodule"
            .to_owned(),
    ] {
        let _ = errors(&format!("{HEAD}{body}\n"), false);
    }
}
