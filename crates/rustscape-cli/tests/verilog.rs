//! `rustscape run` and `rustscape check` with programs in Verilog-A.

mod common;

use common::Directory;

const RC: &str = "`include \"disciplines.vams\"
`include \"parts.va\"
module rc;
  electrical a, b, gnd; ground gnd;
  parameter real step = 1;
  analog begin
    V(a, gnd) <+ $abstime > 1m ? step : 0;
    @(initial_step) $display(\"starts with %g V\", step);
  end
  resistor r1(a, b);
  analog I(b, gnd) <+ 1u * ddt(V(b, gnd));
endmodule
";

const PARTS: &str = "module resistor(p, n);
  inout p, n; electrical p, n;
  parameter real r = 1k from (0:inf);
  analog I(p, n) <+ V(p, n) / r;
endmodule
";

fn files() -> Directory {
    Directory::with(&[("rc.va", RC), ("library/parts.va", PARTS)])
}

#[test]
fn a_program_is_simulated() {
    let here = files();
    let base = ["run", "rc.va", "--library", "library", "--stop", "3 ms", "--record", "b.V"];
    let done = here.run(&base).with(0);
    let expected = 1.0 - (-2.0_f64).exp();
    assert!((done.last("b.V [V]") - expected).abs() < 1e-5, "{done:?}");
    assert_eq!(done.errors, "starts with 1 V\n");
    // The table begins at rest and at the start.
    assert!(done.output.lines().nth(1).unwrap().starts_with("0.0,0.0"), "{done:?}");
    let more = ["--set", "r1.r=2k", "--set", "step=-3"];
    let done = here.run(&[&base[..], &more].concat()).with(0);
    let expected = -3.0 * (1.0 - (-1.0_f64).exp());
    assert!((done.last("b.V [V]") - expected).abs() < 3e-5, "{done:?}");
}

#[test]
fn mistakes_have_their_line() {
    let here = files();
    let base = ["run", "rc.va", "--library", "library"];
    let done = here.run(&[&base[..], &["--set", "r1.r=0"]].concat()).with(1);
    for part in ["`r`", "r1", "(0:inf)"] {
        assert!(done.errors.contains(part), "{part}: {}", done.errors);
    }
    // Without the library, a file is missing.
    let done = here.run(&["check", "rc.va"]).with(1);
    assert!(done.output.contains("error[unknown-file]"), "{done:?}");
    assert!(done.output.contains("rc.va:2:"), "{done:?}");
    here.run(&["run", "other.va"]).with(2);
    // At rest, x^2 + x + 5 = 0 has no solution, and the message shows the line.
    here.write("open.va", RC.replace("1u * ddt(V(b, gnd))", "1m * V(b, gnd) * V(b, gnd) + 5m"));
    let done = here.run(&["run", "open.va", "rc", "--library", "library"]).with(1);
    assert!(done.errors.contains("error["), "{done:?}");
}

#[test]
fn programs_are_checked() {
    let here = files();
    let done = here.run(&["check", "rc.va", "--library", "library", "--model", "rc"]).with(0);
    assert_eq!(done.errors, "1 file, 0 errors, 0 warnings or notes\n");
    here.write("two.va", "module a; endmodule module b; endmodule");
    let done = here.run(&["run", "two.va"]).with(2);
    assert!(done.errors.contains("several modules"), "{done:?}");
    // The formatter does not know the language.
    let done = here.run(&["fmt", "rc.va"]).with(2);
    assert!(done.errors.contains("not a model file"), "{done:?}");
}
