//! Input that asks for too much, or for something strange.

use std::fmt::Write as _;

use super::{close, errors, project, started};

fn codes(text: &str) -> Vec<String> {
    errors(text).into_iter().map(|one| one.code.expect("a code").into_owned()).collect()
}

fn analog(declarations: &str, body: &str) -> String {
    format!(
        "module top; electrical a, gnd; ground gnd; {declarations}
           analog begin {body} end endmodule"
    )
}

#[test]
fn programs_that_need_too_much_are_errors() {
    for (declarations, body, code) in [
        ("integer i;", "for (i = 0; i < 2000000000; i = i + 1) ;", "too-large"),
        ("integer i;", "while (1) i = i + 1;", "too-large"),
        ("integer i;", "i = 0; while (V(a, gnd) > i) i = i + 1;", "endless-loop"),
        ("real x;", "repeat (2147483647) x = x * V(a, gnd) + 1;", "too-large"),
        (
            "real x[0:999999]; integer i;",
            "i = V(a, gnd); repeat (1000) x[i] = x[i + 1] + i;",
            "too-large",
        ),
        // Texts and messages need more memory than numbers.
        (
            "string s; integer i;",
            "s = \"0123456789abcdef\"; repeat (10) s = {s, s};
             for (i = 0; i < 20000; i = i + 1) s = {s, \"b\"};",
            "too-large",
        ),
        (
            "string s; integer i;",
            "for (i = 0; i < 3000; i = i + 1) begin
               if (V(a, gnd) > i) s = \"a\"; else s = \"b\";
               $strobe(\"%s\", s); $sformat(s, \"%d\", i);
             end",
            "too-large",
        ),
        ("", "repeat (500000) $strobe(\"x\");", "too-large"),
    ] {
        let found = codes(&analog(declarations, body));
        assert!(found.contains(&code.to_owned()), "{body}: {found:?}");
    }
}

#[test]
fn functions_that_call_each_other_grow_only_so_far() {
    // Each calls the one before twice.
    let mut text = String::from(
        "module top; electrical a, gnd; ground gnd;
         analog function real f0; input x; real x; f0 = sin(x); endfunction\n",
    );
    for k in 1..60 {
        let before = k - 1;
        _ = writeln!(
            text,
            "analog function real f{k}; input x; real x;
               f{k} = f{before}(x) + f{before}(x + {k}); endfunction"
        );
    }
    text += "analog V(a, gnd) <+ f59(V(a, gnd)); endmodule";
    assert_eq!(codes(&text), ["too-large"]);
}

#[test]
fn long_and_deep_programs_work() {
    let body = "x = x * 0.5 + V(a, gnd);".repeat(3000) + "I(a, gnd) <+ x / 2 - 1;";
    let run = started(&analog("real x;", &body));
    // x = 2 V at the end of the series.
    super::close(&run, "a.V", 1.0, 1e-9);
    let mut body = String::from("x = 1;");
    for _ in 0..40 {
        body = format!("if (V(a, gnd) > 0) begin {body} end else x = 2;");
    }
    let run = started(&analog("real x;", &format!("{body} I(a, gnd) <+ V(a, gnd) - x;")));
    super::close(&run, "a.V", 1.0, 1e-9);
}

#[test]
fn a_program_without_an_operating_point_says_so() {
    let model = project(&analog("", "I(a, gnd) <+ exp(V(a, gnd)) + 1;")).model("top", &[]);
    let compiled =
        rustscape_compile::compile(&model.unwrap(), &rustscape_compile::Options::default());
    let settings = rustscape_solve::Settings::default();
    let run = rustscape_solve::Simulator::new(std::sync::Arc::new(compiled.unwrap()), settings);
    let errors = run.unwrap().start(&rustscape_solve::Start::Steady).unwrap_err();
    assert_ne!(errors, []);
}

#[test]
fn odd_requests_are_errors() {
    let text = analog("", "V(a, gnd) <+ 1;");
    for (top, overrides) in [
        ("nothing", &[][..]),
        ("", &[]),
        ("top", &[("missing", "1")]),
        ("top", &[("", "1")]),
        ("top", &[("a.b.c", "1")]),
        ("top", &[("x; endmodule", "1")]),
        ("top; endmodule", &[]),
    ] {
        let errors = project(&text).model(top, overrides).unwrap_err();
        assert!(errors.iter().all(|one| one.code.is_some()), "{top} {overrides:?}: {}", errors[0]);
    }
    let cold = rustscape_vams::Conditions { temperature: -5.0 };
    let result = project(&text).model_at("top", &[], &cold);
    assert!(result.is_err());
}

/// Variables of a model that only say something about its state, such as a gain,
/// jump and grow without bounds near rest. They must not hinder the search for
/// the operating point, which the cubic equation gives.
#[test]
fn outputs_do_not_hinder_the_search_for_the_start() {
    for supply in [0.0, 1e-3, 1.2, 40.0] {
        let text = format!(
            "module top; electrical a, b, gnd; ground gnd;
               (* desc = \"direction\" *) real direction; (* desc = \"slope\" *) real slope;
               (* desc = \"gain\" *) real gain; (* desc = \"both\" *) real both; real v;
               analog begin
                 v = V(b, gnd);
                 V(a, gnd) <+ {supply};
                 I(a, b) <+ V(a, b) / 2k;
                 I(b, gnd) <+ 1m * v * v * v + 1n * v + 1p * ddt(v);
                 direction = v > {supply} / 1.0001 ? -1e6 : 1e6;
                 slope = 3m * v * v + 1n;
                 gain = direction / slope;
                 both = gain * direction;
               end endmodule"
        );
        let run = started(&text);
        // b + 2 b^3 + 2u b = supply
        let v = run.value("b.V").unwrap();
        let error = v * (1.0 + 2e-6) + 2.0 * v.powi(3) - supply;
        assert!(error.abs() <= 1e-9 * (1.0 + supply), "{supply}: {v}");
        let direction = if v > supply / 1.0001 { -1e6 } else { 1e6 };
        close(&run, "direction", direction, 0.0);
        let gain = direction / (3e-3 * v * v + 1e-9);
        close(&run, "gain", gain, 1e-6 * gain.abs());
        close(&run, "both", gain * direction, 1e-6 * (gain * direction).abs());
    }
}

/// `|V(a)| = 1 - t` has no solution after one second. The integral lies exactly
/// at the limit of a condition, so its last digit decides about a jump. That is
/// no reason to take whatever the search has reached for a solution.
#[test]
fn a_condition_at_its_limit_does_not_hide_a_missing_solution() {
    let mut run = started(
        "module top; electrical a, gnd; ground gnd; real held;
           analog begin
             held = idt(0 * V(a), 3);
             I(a, gnd) <+ abs(V(a)) - (1 - $abstime) + ((held >= 3 && V(a) < 9) ? 0 : 1);
           end endmodule",
    );
    run.advance(0.5).unwrap();
    assert!((run.value("a.V").unwrap().abs() - 0.5).abs() < 1e-6);
    let message = super::show(&run.advance(2.0).unwrap_err());
    assert!(run.time() < 1.0 + 1e-6, "{}: {message}", run.time());
}
