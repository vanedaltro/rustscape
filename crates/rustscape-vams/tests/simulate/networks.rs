//! Disciplines, collapsed nodes and connections.

use std::sync::Arc;

use rustscape_compile::{Options, compile};
use rustscape_solve::{Settings, Simulator, Start};

use super::devices::with_parts;
use super::{close, errors, model, ready, show, started};

/// Heat from a resistor flows through a thermal resistance to the ambient,
/// which changes the resistor.
#[test]
fn a_resistor_heats_itself() {
    let run = started(
        "module hot(p, n, t); inout p, n, t; electrical p, n; thermal t; real r;
           analog begin
             r = 100 * (1 + 0.01 * Temp(t));
             I(p, n) <+ V(p, n) / r;
             Pwr(t) <+ -V(p, n) * I(p, n);
           end endmodule
         module cooler(t); inout t; thermal t; analog Pwr(t) <+ Temp(t) / 50; endmodule
         module top; electrical a, gnd; ground gnd; thermal t;
           analog V(a, gnd) <+ 10; hot x(a, gnd, t); cooler y(t); endmodule",
    );
    // T = 50 * 100 / (100 (1 + T / 100)), so T^2 + 100 T - 5000 = 0.
    let rise = -50.0 + 7500.0_f64.sqrt();
    close(&run, "t.Temp", rise, 1e-6);
    close(&run, "x.I(p,n)", 10.0 / (100.0 + rise), 1e-9);
}

/// A mass on a spring and a damper.
#[test]
fn mechanical_nodes() {
    let mut run = started(
        "module top; kinematic x, wall; ground wall; kinematic_v v;
           analog begin
             F(x, wall) <+ 200 * Pos(x, wall);
             F(x, wall) <+ 2 * ddt(ddt(Pos(x, wall)));
             F(x, wall) <+ -($abstime > 10m ? 4 : 0);
             Vel(v) <+ ddt(Pos(x, wall));
           end endmodule",
    );
    let late = 0.2;
    run.advance(0.01 + late).unwrap();
    close(&run, "x.Pos", 0.02 * (1.0 - (10.0 * late).cos()), 1e-6);
    close(&run, "v.Vel", 0.2 * (10.0 * late).sin(), 1e-5);
}

#[test]
fn signal_flow_blocks() {
    let run = started(
        "module gain(i, o); input i; output o; voltage i, o; parameter real k = 2;
           analog V(o) <+ k * V(i); endmodule
         module top; voltage a, b, c;
           analog V(a) <+ 1.5; gain g1(a, b); gain #(.k(-4)) g2(b, c); endmodule",
    );
    close(&run, "c.V", -12.0, 1e-9);
}

/// Whether a node inside of a device exists depends on a parameter.
#[test]
fn a_short_removes_a_node() {
    let device = |rs: &str| {
        with_parts(&format!(
            "module device(p, n); inout p, n; electrical p, n, i; parameter real rs = {rs};
               analog begin
                 if (rs > 0) I(p, i) <+ V(p, i) / rs; else V(p, i) <+ 0;
                 I(i, n) <+ V(i, n) / 1k;
               end endmodule
             module top; electrical a, gnd; ground gnd;
               source #(.v(2)) s(a, gnd); device d(a, gnd); endmodule"
        ))
    };
    let run = started(&device("1k"));
    close(&run, "d.i.V", 1.0, 1e-9);
    close(&run, "s.I(p,n)", -1e-3, 1e-12);
    let short = model(&device("0"), &[]);
    let run = ready(&short);
    close(&run, "d.i.V", 2.0, 1e-9);
    close(&run, "s.I(p,n)", -2e-3, 1e-12);
    // The solver has no more to do than without the node.
    let plain = with_parts(
        "module top; electrical a, gnd; ground gnd;
           source #(.v(2)) s(a, gnd); resistor d(a, gnd); endmodule",
    );
    let size = |model| {
        let compiled =
            rustscape_compile::compile(model, &rustscape_compile::Options::default()).unwrap();
        let system = compiled.system(&compiled.mode(|_, _| true)).unwrap();
        system.unknowns().len()
    };
    assert_eq!(size(&short), size(&model(&plain, &[])));
}

/// The last kind of contribution counts and drops what came before.
#[test]
fn a_branch_changes_its_kind() {
    let mut run = started(
        "module top; electrical a, gnd; ground gnd;
           analog begin
             I(a, gnd) <+ V(a, gnd) / 1k - 2m;
             if ($abstime > 1m) V(a, gnd) <+ 5;
             if ($abstime > 2m) I(a, gnd) <+ V(a, gnd) / 1k - 3m;
           end endmodule",
    );
    close(&run, "a.V", 2.0, 1e-9);
    run.advance(1.5e-3).unwrap();
    close(&run, "a.V", 5.0, 1e-9);
    run.advance(2.5e-3).unwrap();
    close(&run, "a.V", 3.0, 1e-9);
}

#[test]
fn indirect_contributions_solve_an_equation() {
    // The voltage whose cube is 27, and one whose derivative is given.
    let mut run = started(
        "module top; electrical a, b, c, gnd; ground gnd;
           analog begin
             V(c, gnd) <+ V(a, gnd) * V(a, gnd) * V(a, gnd) + V(a, gnd);
             V(a, gnd) : V(c, gnd) == 30;
             V(b, gnd) : ddt(V(b, gnd)) == 3 * $abstime;
           end endmodule",
    );
    close(&run, "a.V", 3.0, 1e-8);
    let before = run.value("b.V").unwrap();
    run.advance(2.0).unwrap();
    close(&run, "b.V", before + 6.0, 1e-5);
}

#[test]
fn arrays_of_nodes_and_instances() {
    let run = started(&with_parts(
        "module top; electrical [0:4] n; electrical gnd; ground gnd; genvar k;
           source #(.v(8)) s(n[0], gnd);
           for (k = 0; k < 4; k = k + 1) begin : chain resistor r(n[k], n[k + 1]); end
           resistor last(n[4], gnd);
           analog begin for (k = 1; k < 4; k = k + 1) I(n[k], gnd) <+ 0 * V(n[k], gnd); end
         endmodule",
    ));
    for k in 0..5_u32 {
        close(&run, &format!("n[{k}].V"), 8.0 * f64::from(5 - k) / 5.0, 1e-9);
    }
}

#[test]
fn mistakes_in_networks_name_their_place() {
    let text = "module top; electrical a, b, gnd; ground gnd;
analog begin
V(a, gnd) <+ 1;
V(a, gnd) : V(b, gnd) == 0;
end endmodule";
    let list = errors(text);
    assert!(list.iter().any(|one| one.code.as_deref() == Some("conflicting-contributions")));
    let shown = list[0].to_string();
    assert!(shown.contains("test.va:6"), "{shown}");
}

#[test]
fn a_branch_measures_either_its_potential_or_its_flow() {
    let circuit = |body: &str| {
        format!(
            "module top; electrical a, b, gnd; ground gnd; (* desc = \"\" *) real x;
               analog begin V(a, gnd) <+ 1; I(b, gnd) <+ V(b, gnd); {body} end endmodule"
        )
    };
    let found = errors(&circuit("x = V(a, b) + I(a, b);"));
    assert_eq!(found.len(), 1, "{found:?}");
    assert_eq!(found[0].code.as_deref(), Some("wrong-access"));
    assert!(found[0].message.contains("`a,b`"), "{}", found[0].message);
    // One of them is a probe, and with a contribution both can be read.
    for (body, x) in [
        ("x = I(a, b);", 1.0),
        ("x = V(a, b);", 1.0),
        ("I(a, b) <+ V(a, b); x = V(a, b) + I(a, b);", 1.0),
    ] {
        close(&started(&circuit(body)), "x", x, 1e-9);
    }
}

#[test]
fn nodes_without_a_connection_are_reported() {
    let model = model(
        "module top; electrical a, b, gnd; ground gnd; analog V(a, gnd) <+ V(b, gnd); endmodule",
        &[],
    );
    let codes: Vec<_> = model.warnings.iter().filter_map(|one| one.code.as_deref()).collect();
    assert_eq!(codes, ["floating-node"]);
}

/// While the switch is closed, its equation has no solution. The message shows
/// the program, not the source of the simulator.
#[test]
fn a_switch_without_a_solution_shows_its_line() {
    let text = "module top; electrical a, b, gnd; ground gnd;
           analog begin
             I(a, gnd) <+ V(a, gnd) - 1;
             if (V(a) > 0.5) V(b, gnd) <+ 1 + V(b, gnd) * V(b, gnd);
             else I(b, gnd) <+ 0;
           end endmodule";
    let compiled = compile(&model(text, &[]), &Options::default());
    let result = compiled.and_then(|compiled| {
        let mut run = Simulator::new(Arc::new(compiled), Settings::default())?;
        run.start(&Start::Steady)
    });
    let message = show(&result.unwrap_err());
    // Two lines are in front of the text.
    assert!(message.contains("test.va:6:"), "{message}");
    assert!(!message.contains(".rs:"), "{message}");
}
