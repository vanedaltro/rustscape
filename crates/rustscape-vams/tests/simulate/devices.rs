//! Elements of circuits.

use rustscape_compile::{Options, compile};
use rustscape_solve::{Settings, Simulator, Start};

use super::{close, model, started};

pub const PARTS: &str = "
module resistor(p, n); inout p, n; electrical p, n; parameter real r = 1k from (0:inf);
  analog I(p, n) <+ V(p, n) / r;
endmodule
module capacitor(p, n); inout p, n; electrical p, n; parameter real c = 1u from [0:inf);
  analog I(p, n) <+ c * ddt(V(p, n));
endmodule
module inductor(p, n); inout p, n; electrical p, n; parameter real l = 1m;
  analog V(p, n) <+ l * ddt(I(p, n));
endmodule
module source(p, n); inout p, n; electrical p, n; parameter real v = 1;
  analog V(p, n) <+ v;
endmodule
";

pub fn with_parts(text: &str) -> String {
    format!("{PARTS}{text}")
}

#[test]
fn a_divider() {
    let run = started(&with_parts(
        "module top; electrical a, b, gnd; ground gnd;
           source #(.v(3)) s(a, gnd); resistor #(.r(2k)) r1(a, b); resistor r2(b, gnd);
         endmodule",
    ));
    close(&run, "b.V", 1.0, 1e-9);
    close(&run, "r1.I(p,n)", 1e-3, 1e-12);
}

#[test]
fn a_capacitor_charges() {
    let mut run = started(&with_parts(
        "module top; electrical a, b, gnd; ground gnd;
           analog V(a, gnd) <+ $abstime > 1m ? 1 : 0;
           resistor r1(a, b); capacitor c1(b, gnd);
         endmodule",
    ));
    close(&run, "b.V", 0.0, 1e-12);
    run.advance(3e-3).unwrap();
    close(&run, "b.V", 1.0 - (-2.0_f64).exp(), 1e-6);
}

#[test]
fn contributions_to_one_branch_add_up() {
    // 2 V/ms on 1 kOhm and 1 uF in one module: v / r + c * 2000.
    let mut run = started(
        "module rc(p, n); inout p, n; electrical p, n; parameter real r = 1k, c = 1u;
           analog begin I(p, n) <+ V(p, n) / r; I(p, n) <+ c * ddt(V(p, n)); end
         endmodule
         module top; electrical a, gnd; ground gnd;
           analog V(a, gnd) <+ 2000 * $abstime; rc x(a, gnd);
         endmodule",
    );
    run.advance(1e-3).unwrap();
    close(&run, "x.I(p,n)", 2.0 / 1e3 + 1e-6 * 2000.0, 1e-9);
    close(&run, "I(a,gnd)", -4e-3, 1e-9);
}

#[test]
fn an_inductor_builds_up_its_current() {
    let mut run = started(&with_parts(
        "module top; electrical a, b, gnd; ground gnd;
           analog V(a, gnd) <+ $abstime > 1u ? 5 : 0;
           resistor #(.r(10)) r1(a, b); inductor l1(b, gnd);
         endmodule",
    ));
    run.advance(101e-6).unwrap();
    // The time constant is 1 mH / 10 Ohm.
    close(&run, "l1.I(p,n)", 0.5 * (1.0 - (-1.0_f64).exp()), 1e-6);
}

#[test]
fn controlled_sources() {
    let run = started(&with_parts(
        "module top; electrical a, b, c, d, e, gnd; ground gnd; branch (a, gnd) in;
           analog begin
             V(in) <+ 0.5;
             V(b, gnd) <+ 4 * V(a);
             I(gnd, c) <+ 2m * V(a);
             V(d, gnd) <+ 100 * I(in);
             I(gnd, e) <+ -3 * I(in);
           end
           resistor r1(a, gnd); resistor r2(b, gnd); resistor r3(c, gnd); resistor r4(d, gnd);
           resistor r5(e, gnd);
         endmodule",
    ));
    close(&run, "b.V", 2.0, 1e-9);
    close(&run, "c.V", 1.0, 1e-9);
    // 0.5 mA flow out of the source, against its direction.
    close(&run, "d.V", -0.05, 1e-9);
    close(&run, "e.V", 1.5, 1e-9);
}

const RELAY: &str = "
module relay(p, n, cp, cn); inout p, n, cp, cn; electrical p, n, cp, cn;
  analog if (V(cp, cn) > 0.5) V(p, n) <+ 0; else I(p, n) <+ 0;
endmodule
module top; electrical a, b, c, gnd; ground gnd;
  source #(.v(6)) s(a, gnd); resistor r1(a, b); resistor r2(b, gnd);
  relay k(b, gnd, c, gnd);
  analog V(c, gnd) <+ 1000 * $abstime;
endmodule";

#[test]
fn a_relay_switches_between_a_short_and_an_open_circuit() {
    let mut run = started(&with_parts(RELAY));
    close(&run, "b.V", 3.0, 1e-9);
    close(&run, "k.I(p,n)", 0.0, 1e-15);
    run.advance(0.4e-3).unwrap();
    close(&run, "b.V", 3.0, 1e-9);
    run.advance(0.6e-3).unwrap();
    close(&run, "b.V", 0.0, 1e-9);
    close(&run, "k.I(p,n)", 6e-3, 1e-9);
}

#[test]
fn an_ideal_amplifier_finds_its_output() {
    let run = started(&with_parts(
        "module opamp(out, p, n); inout out, p, n; electrical out, p, n;
           analog V(out): V(p, n) == 0;
         endmodule
         module top; electrical in, x, out, gnd; ground gnd;
           source #(.v(0.2)) s(in, gnd); resistor r1(in, x); resistor #(.r(5k)) r2(x, out);
           opamp a(out, gnd, x);
         endmodule",
    ));
    close(&run, "out.V", -1.0, 1e-9);
    close(&run, "x.V", 0.0, 1e-9);
}

fn diode(law: &str) -> f64 {
    let run = started(&with_parts(&format!(
        "module diode(p, n); inout p, n; electrical p, n; parameter real is = 1e-14;
           real vd;
           analog begin {law} end
         endmodule
         module top; electrical a, b, gnd; ground gnd;
           source #(.v(5)) s(a, gnd); resistor r1(a, b); diode d(b, gnd);
         endmodule"
    )));
    run.value("b.V").unwrap()
}

/// The voltage of a diode behind 1 kOhm at 5 V, from Newton's method on the
/// logarithm of its law.
fn diode_voltage() -> f64 {
    let vt = 300.15 * 1.380_649e-23 / 1.602_176_634e-19;
    let mut v = 0.6;
    for _ in 0..50 {
        v = vt * f64::ln_1p((5.0 - v) / 1e3 / 1e-14);
    }
    v
}

#[test]
fn a_diode_is_the_same_with_and_without_limits() {
    let expected = diode_voltage();
    for law in [
        "I(p, n) <+ is * (exp(V(p, n) / $vt) - 1);",
        "I(p, n) <+ is * (limexp(V(p, n) / $vt) - 1);",
        "vd = $limit(V(p, n), \"pnjlim\", $vt, 0.7); I(p, n) <+ is * (exp(vd / $vt) - 1);",
    ] {
        let value = diode(law);
        assert!((value - expected).abs() < 1e-7, "{law}: {value}, not {expected}");
    }
    let limiter = "vd = $limit(V(p, n), limiter, $vt); I(p, n) <+ is * (exp(vd / $vt) - 1); end
        analog function real limiter; input new, old, vt; real new, old, vt;
          limiter = new > old + 4 * vt ? old + 4 * vt : new;
        endfunction
        analog begin";
    let value = diode(limiter);
    assert!((value - expected).abs() < 1e-7, "own limiter: {value}, not {expected}");
}

#[test]
fn parallel_devices_share_the_flow() {
    let run = started(&with_parts(
        "module top; electrical a, b, gnd; ground gnd;
           source #(.v(3)) s(a, gnd); resistor r1(a, b);
           resistor #(.r(4k), .$mfactor(8)) r2(b, gnd);
         endmodule",
    ));
    close(&run, "b.V", 1.0, 1e-9);
    close(&run, "r2.I(p,n)", 2e-3, 1e-12);
}

#[test]
fn flows_of_ports_and_of_other_instances() {
    let run = started(&with_parts(
        "module two(p, n); inout p, n; electrical p, n; (* desc = \"in\" *) real i;
           resistor a(p, n); resistor b(p, n);
           analog i = I(<p>);
         endmodule
         module top; electrical a, gnd; ground gnd; (* desc = \"x\" *) real other;
           source #(.v(2)) s(a, gnd); two x(a, gnd); resistor r(a, gnd);
           analog other = -1000 * I(x.a.branch(n, p)) + V(x.p);
         endmodule",
    ));
    close(&run, "x.i", 4e-3, 1e-12);
    close(&run, "other", 4.0, 1e-9);
}

#[test]
fn a_probe_of_a_flow_is_a_short_circuit() {
    let run = started(&with_parts(
        "module top; electrical a, b, gnd; ground gnd; branch (a, b) sense;
           electrical out;
           source #(.v(2)) s(a, gnd); resistor r(b, gnd);
           analog V(out, gnd) <+ 100 * I(sense);
         endmodule",
    ));
    close(&run, "b.V", 2.0, 1e-9);
    close(&run, "out.V", 0.2, 1e-9);
}

#[test]
fn a_step_passes_a_coupling_capacitor() {
    // The time constant is 1 ms, and the step comes at 1 ms.
    let mut run = started(
        "module top; electrical a, b, gnd; ground gnd; real u;
           analog begin
             @(timer(1m)) u = 1;
             V(a, gnd) <+ u;
             I(a, b) <+ 1u * ddt(V(a, b));
             I(b, gnd) <+ V(b, gnd) / 1k;
           end
         endmodule",
    );
    run.advance(1.1e-3).unwrap();
    close(&run, "b.V", (-0.1_f64).exp(), 1e-5);
}

/// The potential between two capacitors in series after a step of 1 V, just
/// after 1 ms.
fn divided(source: &str, charges: [&str; 2]) -> f64 {
    let [first, second] = charges;
    let model = model(
        &format!(
            "module top; electrical a, b, gnd; ground gnd; real u;
               analog begin
                 @(timer(1m)) u = 1;
                 V(a, gnd) <+ {source};
                 I(a, b) <+ ddt({first});
                 I(b, gnd) <+ ddt({second});
                 I(b, gnd) <+ V(b) / 1k;
               end
             endmodule"
        ),
        &[],
    );
    let compiled = compile(&model, &Options::default()).unwrap();
    let settings = Settings { conserve_impulses: true, ..Settings::default() };
    let mut run = Simulator::new(std::sync::Arc::new(compiled), settings).unwrap();
    run.start(&Start::Steady).unwrap();
    run.advance(1.01e-3).unwrap();
    assert!(run.warnings().is_empty(), "{:?}", run.warnings());
    run.value("b.V").unwrap()
}

#[test]
fn capacitors_in_series_share_a_step() {
    // Equal charges on 1 uF and 3 uF: a quarter of the step is across the second.
    // It then leaks away with 4 ms, a quarter of a percent in 10 us.
    let linear = ["1u * V(a, b)", "3u * V(b)"];
    let quarter = 0.25 * (-0.01e-3_f64 / 4e-3).exp();
    for source in ["u", "($abstime > 1m ? 1 : 0)"] {
        let value = divided(source, linear);
        assert!((value - quarter).abs() < 1e-5, "{source}: {value}");
    }
    // With v + v^2 for both charges, each has half of it.
    let bent = ["1u * V(a, b) * (1 + V(a, b))", "1u * V(b) * (1 + V(b))"];
    let value = divided("u", bent);
    // At a half the slope of a charge is 2 uF, so 0.5 V leak with 4 uF.
    let half = 0.5 * (-0.01e-3_f64 / 4e-3).exp();
    assert!((value - half).abs() < 1e-5, "{value}");
    // Charges of 1 uF and 3 uF with a very small bend are like the first two.
    let bent = ["1u * V(a, b) * (1 + 1e-9 * V(a, b))", "3u * V(b) * (1 + 1e-9 * V(b))"];
    let value = divided("u", bent);
    assert!((value - quarter).abs() < 1e-5, "{value}");
}
