//! `rustscape run` with SPICE netlists.

mod common;

use common::Directory;

const FILTER: &str = "A filter
.param r=1k
v1 in 0 dc 2 ac 1
r1 in out {r}
c1 out 0 1u
.op
.dc v1 0 2 1
.ac dec 1 10 1k
.tran 10u 5m
.end
";

fn close(found: f64, expected: f64, tolerance: f64) {
    assert!((found - expected).abs() <= tolerance, "{found}, not {expected}");
}

#[test]
fn each_analysis_can_be_chosen() {
    let here = Directory::with(&[("filter.cir", FILTER)]);
    let done = here.run(&["run", "filter.cir", "--analysis", "op"]).with(0);
    close(done.last("out.v [V]"), 2.0, 1e-9);
    let done = here.run(&["run", "filter.cir", "--analysis", "dc", "--record", "v(out)"]).with(0);
    assert_eq!(done.output, "v1 [V],out.v [V]\n0.0,0.0\n1.0,1.0\n2.0,2.0\n");
    let done = here.run(&["run", "filter.cir", "--analysis", "3", "--record", "v(out)"]).with(0);
    let ratio = std::f64::consts::TAU * 1e3 * 1e-3;
    close(done.last("frequency [Hz]"), 1e3, 1e-9);
    close(done.last("out.v.re [V]"), 1.0 / (1.0 + ratio * ratio), 1e-12);
    close(done.last("out.v.im [V]"), -ratio / (1.0 + ratio * ratio), 1e-12);
    let done = here.run(&["run", "filter.cir", "--analysis", ".TRAN", "-o", "run.csv"]).with(0);
    assert_eq!(done.output, "");
    assert!(here.read("run.csv").starts_with("time [s],"));
}

#[test]
fn an_analysis_must_be_clear() {
    let here = Directory::with(&[("filter.cir", FILTER), ("none.sp", "t\nr1 a 0 1\n")]);
    let done = here.run(&["run", "filter.cir"]).with(2);
    assert!(done.errors.contains("1 (`op`), 2 (`dc`), 3 (`ac`), 4 (`tran`)"), "{}", done.errors);
    here.run(&["run", "filter.cir", "--analysis", "5"]).with(2);
    here.run(&["run", "filter.cir", "--analysis", "noise"]).with(2);
    let done = here.run(&["run", "none.sp"]).with(0);
    assert!(done.errors.contains("asks for no analysis"), "{}", done.errors);
}

#[test]
fn parameters_and_dialects_can_be_given() {
    let text = "t\n.param r=1k\nv1 a 0 1\nr1 a 0 {r}\n.op\n";
    let here = Directory::with(&[("a.cir", text), ("b.net", "t\nv1 a 0 1\nr1 a 0 4k7\n.op\n")]);
    let done = here.run(&["run", "a.cir", "--set", "r=2k", "--record", "i(r1)"]).with(0);
    close(done.last("r1.i [A]"), 0.5e-3, 1e-12);
    here.run(&["run", "a.cir", "--set", "q=2k"]).with(1);
    here.run(&["run", "b.net"]).with(1);
    let done = here.run(&["run", "b.net", "--dialect", "ltspice"]).with(0);
    close(done.last("r1.i [A]"), 1.0 / 4700.0, 1e-12);
    here.run(&["run", "b.net", "--dialect", "other"]).with(2);
}

#[test]
fn mistakes_are_shown_with_their_line() {
    let text = "t\nv1 a 0 1\nr1 a 0 {x}\n.plot v(a)\n.op\n";
    let here = Directory::with(&[("a.cir", text), ("rc.scape", common::RC)]);
    let done = here.run(&["run", "a.cir"]).with(1);
    for part in ["warning[unsupported-directive]", "a.cir:4:1", "error[unknown-name]", "a.cir:3:9"]
    {
        assert!(done.errors.contains(part), "{part} is not in\n{}", done.errors);
    }
    assert_eq!(done.output, "");
    here.run(&["run", "missing.cir"]).with(2);
    // Options that belong to the other kind of file.
    here.run(&["run", "a.cir", "--stop", "1"]).with(2);
    here.run(&["run", "a.cir", "component"]).with(2);
    here.run(&["run", "rc.scape", "--stop", "1", "--analysis", "op"]).with(2);
}

#[test]
fn subcircuits_are_parts_of_models() {
    let model = "component use
      components
        source = foundation.electrical.sources.dc_voltage(v0 = {1, 'V'});
        load = parts.load;
        ground = foundation.electrical.elements.reference;
      end
      connections
        connect(source.p, load.a);
        connect(source.n, load.b, ground.V);
      end
    end";
    let netlist = "t\n.subckt load a b\nr1 a b 4k7\n.ends\n.option nothing=1\n";
    let here = Directory::with(&[("m/use.scape", model), ("m/parts.cir", netlist)]);
    let done = here.run(&["check", "m"]).with(1);
    assert!(done.output.replace('\\', "/").contains("m/parts.cir:3:8"), "{}", done.output);
    // Warnings about netlists next to the models are for their author.
    let done = here.run(&["check", "m", "--dialect", "ltspice"]).with(0);
    assert!(done.output.replace('\\', "/").contains("m/parts.cir:5:9"), "{}", done.output);
    let done = here.run(&["run", "m", "--stop", "1", "--dialect", "ltspice"]).with(0);
    close(done.last("load.r1.i [A]"), 1.0 / 4700.0, 1e-12);
    here.run(&["run", "m", "--stop", "1", "--dialect", "other"]).with(2);
}

#[test]
fn files_are_included_only_from_allowed_directories() {
    let here = Directory::with(&[
        ("work/a.cir", "t\nv1 a 0 1\n.include part.inc\n.op\n"),
        ("work/b.cir", "t\nv1 a 0 1\n.include ../parts/part.inc\n.op\n"),
        ("parts/part.inc", "r1 a 0 1\n"),
    ]);
    here.run(&["run", "work/a.cir"]).with(1);
    here.run(&["run", "work/a.cir", "--library", "parts"]).with(0);
    let done = here.run(&["run", "work/b.cir"]).with(1);
    assert!(done.errors.contains("not-allowed"), "{}", done.errors);
}
