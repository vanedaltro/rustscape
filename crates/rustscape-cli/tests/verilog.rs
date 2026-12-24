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
    @(final_step) $display(\"ends\");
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
    assert_eq!(done.errors, "starts with 1 V\nends\n");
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

const BENCH: &str = "component bench
    components
        s = foundation.electrical.sources.dc_voltage(v0 = {6, 'V'});
        r = resistor(r = 2000);
        g = foundation.electrical.elements.reference;
    end
    connections
        connect(s.p, r.p);
        connect(s.n, r.n, g.V);
    end
end
";

#[test]
fn modules_are_parts_of_a_project() {
    let here = files();
    here.write("models/bench.scape", BENCH);
    let parts = ["--verilog", "library/parts.va"];
    // The standard files are included by the program itself.
    here.write("library/parts.va", format!("`include \"disciplines.vams\"\n{PARTS}"));
    let base = ["run", "models", "bench", "--stop", "1 ms", "--record", "s.i"];
    let done = here.run(&[&base[..], &parts].concat()).with(0);
    assert!((done.last("s.i [A]") + 3e-3).abs() < 1e-9, "{done:?}");
    let done = here.run(&[&["check", "models", "--model", "bench"][..], &parts].concat()).with(0);
    assert_eq!(done.errors, "2 files, 0 errors, 0 warnings or notes\n");
    here.run(&["check", "models", "--model", "bench"]).with(1);
    let wrong = here.run(&[&base[..], &parts, &["--set", "r.r=-1"]].concat()).with(1);
    assert!(wrong.errors.contains("library/parts.va:"), "{wrong:?}");
}

#[test]
fn disciplines_have_a_domain() {
    let here = files();
    let own = "nature Pressure; units = \"kPa\"; access = P; abstol = 1u; endnature
nature Flow; units = \"m^3/s\"; access = Q; abstol = 1u; endnature
discipline hydraulic; potential Pressure; flow Flow; enddiscipline
module tank(p); inout p; hydraulic p; analog P(p) <+ 3; endmodule";
    here.write("tank.va", own);
    let domain = "domain fluid
    variables
        p = {0, 'Pa'};
    end
    variables(Balancing = true)
        q = {0, 'm^3/s'};
    end
end
";
    here.write("models/fluid.scape", domain);
    let gauge = "component gauge
    components
        t = tank;
    end
    nodes
        n = fluid;
    end
    connections
        connect(t.p, n);
    end
end
";
    here.write("models/gauge.scape", gauge);
    let base = ["run", "models", "gauge", "--verilog", "tank.va", "--stop", "1 ms"];
    let done = here.run(&base).with(1);
    assert!(done.errors.contains("error[no-domain]"), "{done:?}");
    let done = here.run(&[&base[..], &["--discipline", "hydraulic=fluid"]].concat()).with(0);
    assert!((done.last("n.p [Pa]") - 3000.0).abs() < 1e-6, "{done:?}");
    for wrong in [
        &["run", "models", "--verilog", "models/fluid.scape"][..],
        &["run", "models", "--verilog", "missing.va"],
        &["run", "models", "gauge", "--discipline", "hydraulic=fluid"],
        &["run", "models", "gauge", "--verilog", "tank.va", "--discipline", "hydraulic"],
        &["run", "tank.va", "--verilog", "tank.va"],
    ] {
        here.run(wrong).with(2);
    }
}
