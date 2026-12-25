//! Verilog-A modules as parts of Scape components, and the reverse. The
//! expected values come from closed forms.
#![allow(clippy::unwrap_used)]

use std::sync::Arc;

use rustscape_compile::{Options, compile};
use rustscape_ir::{Diagnostic, Model, Severity};
use rustscape_lang::model::Project as Scape;
use rustscape_solve::{Settings, Simulator, Start};
use rustscape_vams::{Conditions, Modules, Project};

const HEAD: &str = "`include \"disciplines.vams\"\n`include \"constants.vams\"\n";

const DEVICES: &str = "
module vres(p, n);
    inout p, n;
    electrical p, n;
    (* desc = \"resistance\", units = \"kOhm\" *) parameter real r = 1 from (0:inf);
    analog V(p, n) <+ 1e3 * r * I(p, n);
endmodule
module vcap(p, n);
    inout p, n;
    electrical p, n;
    (* units = \"F\" *) parameter real c = 1u from (0:inf);
    analog begin
        @(initial_step) ;
        I(p, n) <+ c * ddt(V(p, n));
    end
endmodule
module vsrc(p, n);
    inout p, n;
    electrical p, n;
    parameter real v0 = 5;
    analog V(p, n) <+ $abstime > 0 ? v0 : 0;
endmodule
";

fn modules(text: &str) -> Modules {
    Modules::new(Project::new().source("devices.va", format!("{HEAD}{text}")))
}

fn both(scape: &[(&str, &str)], verilog: &str) -> Scape {
    let start = Scape::new().foreign(modules(verilog));
    scape.iter().fold(start, |project, (path, text)| project.source(*path, *text))
}

fn show(list: &[Diagnostic]) -> String {
    list.iter().map(ToString::to_string).collect::<Vec<_>>().join("\n")
}

#[track_caller]
fn built(project: &Scape, name: &str, overrides: &[(&str, &str)]) -> Model {
    project.model(name, overrides).unwrap_or_else(|list| panic!("{}", show(&list)))
}

#[track_caller]
fn started(model: &Model) -> Simulator {
    let compiled =
        compile(model, &Options::default()).unwrap_or_else(|list| panic!("{}", show(&list)));
    let settings = Settings { relative_tolerance: 1e-8, ..Settings::default() };
    let mut run = Simulator::new(Arc::new(compiled), settings).unwrap();
    run.start(&Start::Targets).unwrap_or_else(|error| panic!("{}", show(&error)));
    run
}

#[track_caller]
fn close(run: &Simulator, name: &str, expected: f64, within: f64) {
    let value = run.value(name).unwrap_or_else(|| {
        let names: Vec<_> = run.model().model().variables.iter().map(|v| &v.name).collect();
        panic!("no `{name}` in {names:?}")
    });
    assert!((value - expected).abs() <= within, "{name} = {value}, not {expected}");
}

/// The text of the errors, which all have this code.
#[track_caller]
fn failure(result: Result<Model, Vec<Diagnostic>>, code: &str) -> String {
    let mut list = result.err().unwrap_or_else(|| panic!("no error `{code}`"));
    list.retain(|message| message.severity == Severity::Error);
    let same = !list.is_empty() && list.iter().all(|e| e.code.as_deref() == Some(code));
    assert!(same, "expected `{code}`: {}", show(&list));
    show(&list)
}

/// A supply that rises to 5 V within 1 us, after 1 ms, and charges 2 uF through
/// 3 kOhm, with the definitions of these two parts.
fn network(resistor: &str, capacitor: &str) -> String {
    format!(
        "component rc
           components
             s = foundation.electrical.sources.pulse_voltage(v_high = {{5, 'V'}},
               t_delay = {{1, 'ms'}}, t_width = {{1, 's'}}, t_period = {{2, 's'}});
             r = {resistor};
             c = {capacitor};
             g = foundation.electrical.elements.reference;
           end
           connections
             connect(s.p, r.p);
             connect(r.n, c.p);
             connect(s.n, c.n, g.V);
           end
         end"
    )
}

/// The voltage after two time constants of 6 ms.
fn charged(project: &Scape, voltage: &str) -> f64 {
    let mut run = started(&built(project, "rc", &[]));
    close(&run, voltage, 0.0, 1e-9);
    run.advance(13e-3).unwrap_or_else(|e| panic!("{}", show(&e)));
    // The answer to a ramp: from its end on, what is missing decays.
    let (rise, tau) = (1e-6_f64, 6e-3);
    let missing = tau / rise * (rise / tau).exp_m1() * (-2.0_f64).exp();
    close(&run, voltage, 5.0 * (1.0 - missing), 1e-6);
    run.value(voltage).unwrap()
}

const OWN_R: &str = "foundation.electrical.elements.resistor(R = {3, 'kOhm'})";
const OWN_C: &str = "foundation.electrical.elements.capacitor(c = {2, 'uF'})";

#[test]
fn an_rc_network_split_between_the_languages_equals_that_in_one() {
    let mut values = Vec::new();
    for (r, c) in [
        (OWN_R, OWN_C),
        ("vres(r = {3000, 'Ohm'})", OWN_C),
        (OWN_R, "vcap(c = {2, 'uF'})"),
        ("vres(r = {3, 'kOhm'})", "vcap(c = 2e-6)"),
    ] {
        let project = both(&[("rc.scape", &network(r, c))], DEVICES);
        values.push(charged(&project, "r.n.v"));
    }
    for value in &values {
        assert!((value - values[0]).abs() < 1e-6, "{values:?}");
    }
}

#[test]
fn a_verilog_circuit_can_have_scape_parts() {
    // The library's resistor and capacitor in a module, driven by a module.
    let text = "
module rc(out);
    output out;
    electrical out, in, gnd;
    ground gnd;
    \\foundation.electrical.sources.pulse_voltage #(.v_high(5), .t_delay(1m), .t_width(1),
        .t_period(2)) s(.p(in), .n(gnd));
    \\foundation.electrical.elements.resistor #(.R(3e3)) r(.p(in), .n(out));
    \\foundation.electrical.elements.capacitor #(.c(2u)) c(.p(out), .n(gnd));
endmodule
";
    let project = both(&[], text);
    let whole = charged(&project, "out.v");
    // The same circuit in one language.
    let scape = both(&[("rc.scape", &network(OWN_R, OWN_C))], "");
    assert!((charged(&scape, "r.n.v") - whole).abs() < 1e-6);
}

#[test]
fn languages_can_alternate_at_any_depth() {
    // Scape in Verilog in Scape in Verilog: four resistors in series.
    let scape = [
        (
            "outer.scape",
            "component outer
               nodes a = foundation.electrical.electrical; b = foundation.electrical.electrical; end
               parameters each = {250, 'Ohm'}; end
               components
                 own = foundation.electrical.elements.resistor(R = each);
                 more = middle(value = 2*each);
               end
               connections connect(a, own.p); connect(own.n, more.p); connect(more.n, b); end
             end",
        ),
        (
            "inner.scape",
            "component inner
               nodes a = foundation.electrical.electrical; b = foundation.electrical.electrical; end
               parameters R0 = {1, 'kOhm'}; end
               components
                 r = foundation.electrical.elements.resistor(R = R0);
                 last = vres(r = R0);
               end
               connections connect(a, r.p); connect(r.n, last.p); connect(last.n, b); end
             end",
        ),
    ];
    let text = format!(
        "{DEVICES}
module middle(p, n);
    inout p, n;
    electrical p, n, m;
    (* units = \"Ohm\" *) parameter real value = 1;
    vres #(.r(value / 1e3)) r(p, m);
    inner #(.R0(value / 2)) x(m, n);
endmodule
module top(p);
    inout p;
    electrical p, gnd;
    ground gnd;
    analog V(p) <+ 10;
    outer #(.each(250)) o(p, gnd);
endmodule"
    );
    let project = both(&scape, &text);
    let run = started(&built(&project, "top", &[]));
    // 250 + 500 + 250 + 250 Ohm.
    close(&run, "o.more.x.last.I(p,n)", 8e-3, 1e-12);
    close(&run, "o.own.i", 8e-3, 1e-12);
    assert_eq!(show(&project.check()), "");
}

/// A Scape model with a constant source of 1 V over one part.
fn bench(part: &str) -> String {
    format!(
        "component bench
           parameters k = {{2, 'kOhm'}}; end
           components
             s = foundation.electrical.sources.dc_voltage(v0 = {{1, 'V'}});
             u = {part};
             g = foundation.electrical.elements.reference;
           end
           connections connect(s.p, u.p); connect(s.n, u.n, g.V); end
         end"
    )
}

#[track_caller]
fn benched(part: &str) -> Model {
    built(&both(&[("bench.scape", &bench(part))], DEVICES), "bench", &[])
}

#[test]
fn parameters_are_converted_to_the_unit_of_their_declaration() {
    for (part, current) in [
        ("vres", 1e-3),
        ("vres(r = {500, 'Ohm'})", 2e-3),
        ("vres(r = {2, 'kOhm'})", 0.5e-3),
        ("vres(r = {0.001, 'MOhm'})", 1e-3),
        // A plain number is in the unit of the declaration.
        ("vres(r = 4)", 0.25e-3),
        // A parameter of the component around it.
        ("vres(r = 2*k)", 0.25e-3),
    ] {
        close(&started(&benched(part)), "u.I(p,n)", current, 1e-15);
    }
    let project = both(&[("bench.scape", &bench("vres(r = k)"))], DEVICES);
    // The value of the outer parameter decides what is built.
    let run = started(&built(&project, "bench", &[("k", "8 kOhm")]));
    close(&run, "u.I(p,n)", 0.125e-3, 1e-15);
    let run = started(&built(&project, "bench", &[("u.r", "500 Ohm")]));
    close(&run, "u.I(p,n)", 2e-3, 1e-15);
}

#[test]
fn wrong_values_for_parameters_show_both_places() {
    let failed = |part: &str, code: &str| {
        let project = both(&[("bench.scape", &bench(part))], DEVICES);
        failure(project.model("bench", &[]), code)
    };
    let text = failed("vres(r = {2, 'V'})", "unit-mismatch");
    assert!(text.contains("cannot set `r` in `kOhm` to a value in `V`"), "{text}");
    assert!(text.contains("bench.scape:5:") && text.contains("devices.va:"), "{text}");
    let text = failed("vres(r = {-2, 'kOhm'})", "parameter-range");
    assert!(text.contains("`r`") && text.contains("(0:inf)"), "{text}");
    assert!(text.contains("bench.scape:5:") && text.contains("devices.va:"), "{text}");
    let text = failed("vres(r = 'two')", "type-mismatch");
    assert!(text.contains("`r` must be a number"), "{text}");
    let text = failed("vres(r = [1 2])", "size-mismatch");
    assert!(text.contains("`r` has size 1x1, not 1x2"), "{text}");
    let text = failed("vres(R = 2)", "unknown-name");
    assert!(text.contains("did you mean `r`?"), "{text}");
    let text = failed("vsrc(v0 = {2, 'V'})", "unit-mismatch");
    assert!(text.contains("no unit"), "{text}");
}

#[test]
fn a_wrong_value_in_verilog_for_a_scape_part_names_the_instance() {
    let scape = "component load
           nodes p = foundation.electrical.electrical; n = foundation.electrical.electrical; end
           parameters turns = 3; way = true; label = 'none'; list = {[1 2 3], 'V'}; end
           components r = foundation.electrical.elements.resistor(R = {turns, 'Ohm'}); end
           connections connect(p, r.p); connect(r.n, n); end
         end";
    let text = |values: &str| {
        format!(
            "module top; electrical a, g; ground g; analog V(a) <+ 6;
             load #({values}) x(a, g);
             endmodule"
        )
    };
    let project = both(&[("load.scape", scape)], &text(""));
    close(&started(&built(&project, "top", &[])), "x.r.i", 2.0, 1e-12);
    let every = ".turns(2), .way(0), .label(\"some\"), .list('{4, 5, 6})";
    let project = both(&[("load.scape", scape)], &text(every));
    close(&started(&built(&project, "top", &[])), "x.r.i", 3.0, 1e-12);
    for (values, code, part) in [
        (".turns(\"two\")", "type-mismatch", "cannot be \"two\""),
        (".turn(2)", "unknown-parameter", "did you mean `turns`?"),
        (".list('{1, 2})", "wrong-size", "3 values, not 2 values"),
    ] {
        let project = both(&[("load.scape", scape)], &text(values));
        let message = failure(project.model("top", &[]), code);
        assert!(message.contains(part), "{message}");
        assert!(message.contains("devices.va:4:"), "{message}");
        assert!(!message.contains("<components>"), "{message}");
    }
}

#[test]
fn every_mapped_discipline_meets_its_domain() {
    // The flow access of each discipline, a part of the library whose
    // potential is a factor times the flow, its ports, and the potential for a
    // flow of 2 in SI units.
    let vacuum = 4e-7 * std::f64::consts::PI;
    let cases = [
        ("electrical", "I", "electrical.elements.resistor", "#(.R(5))", ["p", "n"], "v", 10.0),
        (
            "magnetic",
            "Phi",
            "magnetic.elements.reluctance",
            "#(.len(1), .area(1), .mu_r(1e6))",
            ["N", "S"],
            "mmf",
            2.0 / (vacuum * 1e6),
        ),
        (
            "thermal",
            "Pwr",
            "thermal.elements.conduction",
            "#(.area(1), .thickness(1), .th_cond(4))",
            ["A", "B"],
            "T",
            0.5,
        ),
        ("kinematic_v", "F", "mechanical.translational.damper", "#(.D(4))", ["R", "C"], "v", 0.5),
        (
            "rotational_omega",
            "Tau",
            "mechanical.rotational.damper",
            "#(.D(4))",
            ["R", "C"],
            "w",
            0.5,
        ),
        ("kinematic", "F", "translational.spring", "#(.spr_rate(4))", ["F", "B"], "x", 0.5),
        ("rotational", "Tau", "rotational.spring", "#(.spr_rate(4))", ["F", "B"], "theta", 0.5),
    ];
    for (discipline, flow, part, values, [p, n], potential, expected) in cases {
        let text = format!(
            "module top;
                {discipline} a, g;
                ground g;
                source s(a, g);
                \\foundation.{part} {values} u(.{p} (a), .{n} (g));
            endmodule
            module source(p, n);
                inout p, n;
                {discipline} p, n;
                analog {flow}(n, p) <+ 2;
            endmodule"
        );
        let run = started(&built(&both(&[], &text), "top", &[]));
        close(&run, &format!("a.{potential}"), expected, expected * 1e-9);
        close(&run, &format!("s.{flow}(n,p)"), 2.0, 1e-12);
    }
}

#[test]
fn other_disciplines_get_a_domain_and_their_units_are_converted() {
    let scape = [
        (
            "flow/fluid.scape",
            "domain fluid
               variables p = {0, 'Pa'}; end
               variables (Balancing = true) q = {0, 'm^3/s'}; end
             end",
        ),
        (
            "flow/pipe.scape",
            "component pipe
               nodes a = flow.fluid; b = flow.fluid; end
               parameters k = {1e5, 'Pa*s/m^3'}; end
               variables q = {0, 'm^3/s'}; end
               branches q : a.q -> b.q; end
               equations a.p - b.p == k*q; end
             end",
        ),
    ];
    // Pressures in kPa and flows in litres per second.
    let text = "
nature Pressure; units = \"kPa\"; access = Press; abstol = 1e-6; endnature
nature Volume; units = \"l/s\"; access = Flow; abstol = 1e-6; endnature
discipline hydraulic; potential Pressure; flow Volume; enddiscipline
module top;
    hydraulic a, g;
    ground g;
    (* desc = \"measured\" *) real pressure;
    pump s(a, g);
    \\flow.pipe #(.k(2e5)) u(.a(a), .b(g));
    analog pressure = Press(a);
endmodule
module pump(p, n);
    inout p, n;
    hydraulic p, n;
    analog Flow(n, p) <+ 3;
endmodule
";
    let project = scape.iter().fold(
        Scape::new().foreign(modules(text).discipline("hydraulic", "flow.fluid")),
        |project, (path, text)| project.source(*path, *text),
    );
    let run = started(&built(&project, "top", &[]));
    // 3 l/s through 2e5 Pa*s/m^3 need 600 Pa, which are 0.6 kPa.
    close(&run, "a.p", 600.0, 1e-9);
    close(&run, "u.q", 3e-3, 1e-15);
    close(&run, "pressure", 0.6, 1e-12);
    let wrong = scape.iter().fold(
        Scape::new().foreign(
            modules(text)
                .discipline("hydraulic", "flow.fluid")
                .discipline("hydralic", "flow.fluid"),
        ),
        |project, (path, text)| project.source(*path, *text),
    );
    let message = failure(wrong.model("top", &[]), "unknown-discipline");
    assert!(message.contains("`hydralic`"), "{message}");
    let without = both(&scape, text);
    let message = failure(without.model("top", &[]), "no-domain");
    assert!(message.contains("the discipline `hydraulic` of `top.a`"), "{message}");
    assert!(message.contains("--discipline"), "{message}");
}

#[test]
fn a_discipline_without_a_flow_has_no_domain() {
    let text = "module probe(p); input p; voltage p; endmodule";
    let scape = "component bench
          components u = probe; end
        end";
    let project = both(&[("bench.scape", scape)], text);
    let message = failure(project.model("bench", &[]), "no-domain");
    assert!(message.contains("`voltage`") && message.contains("devices.va:3:"), "{message}");
}

const MASS: &str =
    "module body(p); inout p; kinematic p; analog F(p) <+ 2 * ddt(ddt(Pos(p))); endmodule";

#[test]
fn positions_and_speeds_need_a_converter() {
    let bench = |connections: &str, more: &str| {
        format!(
            "component bench
               components
                 u = body;
                 d = foundation.mechanical.translational.damper(D = {{4, 'N*s/m'}});
                 r = foundation.mechanical.translational.reference;
                 {more}
               end
               connections {connections}; connect(d.C, r.V); end
             end"
        )
    };
    let project = both(&[("bench.scape", &bench("connect(u.p, d.R)", ""))], MASS);
    let message = failure(project.model("bench", &[]), "domain-mismatch");
    assert!(message.contains("`foundation.translational.interface`"), "{message}");
    let joined = "connect(u.p, x.P); connect(x.R, d.R)";
    let more = "x = foundation.translational.interface;";
    let project = both(&[("bench.scape", &bench(joined, more))], MASS);
    built(&project, "bench", &[]);
    // The other way round.
    let text = "module top; kinematic a, g; ground g;
        \\foundation.mechanical.translational.damper d(.R(a), .C(g)); endmodule";
    let message = failure(both(&[], text).model("top", &[]), "domain-mismatch");
    assert!(message.contains("`foundation.translational.interface`"), "{message}");
    assert!(message.contains("`d.R`") || message.contains("`top.d.R`"), "{message}");
    let text = "module top; electrical a, g; ground g;
        \\foundation.thermal.elements.conduction d(.A(a), .B(g)); endmodule";
    let message = failure(both(&[], text).model("top", &[]), "domain-mismatch");
    assert!(!message.contains("help"), "{message}");
}

#[test]
fn buses_are_rows_of_nodes() {
    let text = "
module ladder(p, taps);
    parameter integer n = 2 from [1:8];
    inout p;
    inout [n:1] taps;
    electrical p;
    electrical [n:1] taps;
    genvar i;
    for (i = 1; i <= n; i = i + 1)
        analog I(taps[i]) <+ (V(taps[i]) - V(p)) / i;
endmodule";
    // Row elements are numbered from one, in the order of the declaration.
    let scape = "component bench
      components
        u = ladder(n = 3);
        s = foundation.electrical.sources.dc_voltage(v0 = {6, 'V'});
        g = foundation.electrical.elements.reference;
        r = foundation.electrical.elements.resistor(R = {1, 'Ohm'});
      end
      connections
        connect(s.p, u.p); connect(s.n, g.V, r.n);
        connect(u.taps(1), r.p); connect(u.taps(3), g.V); connect(u.taps(2), g.V);
      end
    end";
    let run = started(&built(&both(&[("bench.scape", scape)], text), "bench", &[]));
    // The first is `taps[3]`, whose resistance is 3 Ohm.
    close(&run, "r.i", 1.5, 1e-9);
    // And a row of nodes of a component in a module.
    let scape = "component star
      nodes a = repmat(foundation.electrical.electrical, 1, 2); end
      components r = foundation.electrical.elements.resistor(R = {2, 'Ohm'}); end
      connections connect(a(1), r.p); connect(a(2), r.n); end
    end";
    let text = "module top; electrical [0:1] b; electrical g; ground g;
        analog begin V(b[0]) <+ 6; V(b[1], g) <+ 2; end
        star x(.a(b)); endmodule";
    let run = started(&built(&both(&[("star.scape", scape)], text), "top", &[]));
    close(&run, "x.r.i", 2.0, 1e-12);
}

#[test]
fn definitions_that_contain_themselves_are_errors() {
    let scape = "component outer
      nodes p = foundation.electrical.electrical; end
      components u = middle; end
      connections connect(p, u.p); end
    end";
    let text = "module middle(p); inout p; electrical p; outer x(p); endmodule";
    let project = both(&[("outer.scape", scape)], text);
    for name in ["outer", "middle"] {
        let message = failure(project.model(name, &[]), "cyclic-composition");
        assert!(message.contains("`outer`") && message.contains("`middle`"), "{message}");
    }
}

#[test]
fn values_reach_parts_of_modules_in_components() {
    let text = format!(
        "{DEVICES}
module two(p, n);
    inout p, n;
    electrical p, n, m;
    vres #(.r(1)) a(p, m);
    vres b(m, n);
endmodule"
    );
    let project = both(&[("bench.scape", &bench("two"))], &text);
    close(&started(&built(&project, "bench", &[])), "u.a.I(p,n)", 0.5e-3, 1e-15);
    let run = started(&built(&project, "bench", &[("u.a.r", "3"), ("u.b.r", "2")]));
    close(&run, "u.a.I(p,n)", 0.2e-3, 1e-15);
    let message = failure(project.model("bench", &[("u.c.r", "3")]), "unused-override");
    assert!(message.contains("c.r"), "{message}");
    let message = failure(project.model("bench", &[("u.q", "3")]), "unknown-name");
    assert!(message.contains("`q`"), "{message}");
}

#[test]
fn messages_have_the_whole_path() {
    let text = "
module noisy(p, n);
    inout p, n;
    electrical p, n;
    inner x(p, n);
endmodule
module inner(p, n);
    inout p, n;
    electrical p, n;
    analog begin
        @(initial_step) $strobe(\"here: %m\");
        I(p, n) <+ V(p, n);
    end
endmodule";
    let project = both(&[("bench.scape", &bench("noisy"))], text);
    let model = built(&project, "bench", &[]);
    let texts: Vec<String> =
        model.events.iter().flat_map(|e| &e.messages).map(|m| m.text(&[])).collect();
    assert_eq!(texts, ["here: u.x\n"]);
    let model = built(&project, "noisy", &[]);
    let texts: Vec<String> =
        model.events.iter().flat_map(|e| &e.messages).map(|m| m.text(&[])).collect();
    assert_eq!(texts, ["here: noisy.x\n"]);
}

#[test]
fn a_failed_start_names_the_path_and_the_line() {
    // exp(v) = -1 has no solution.
    let text = "
module broken(p, n);
    inout p, n;
    electrical p, n, m;
    analog begin
        V(p, m) <+ I(p, m);
        I(m, n) <+ 0;
        V(m, n) <+ 0;
        V(m, n) <+ exp(V(m, n)) + V(m, n) + 1;
    end
endmodule";
    let project = both(&[("bench.scape", &bench("broken"))], text);
    let compiled = compile(&built(&project, "bench", &[]), &Options::default());
    let errors = compiled.and_then(|compiled| {
        let mut run = Simulator::new(Arc::new(compiled), Settings::default())?;
        run.start(&Start::Targets).map(drop)
    });
    let errors = errors.expect_err("there is no solution");
    let text: Vec<String> =
        errors.into_iter().map(|error| project.with_line(error).to_string()).collect();
    let text = text.join("\n");
    assert!(text.contains("u.") || text.contains("`u`"), "{text}");
    assert!(text.contains("devices.va:"), "{text}");
}

#[test]
fn what_cannot_be_combined_is_an_error() {
    let load = "foundation.electrical.elements.resistor";
    let cases = [
        // Several devices in one.
        (
            format!("electrical a, g; ground g; analog V(a) <+ 1; \\{load} #(.$mfactor(2)) x(.p(a), .n(g));"),
            "unsupported",
            "$mfactor",
        ),
        // Names of ports that do not exist.
        (format!("electrical a, g; ground g; \\{load} x(.q(a), .n(g));"), "unknown-port", "`q`"),
        // A component whose input nobody supplies.
        (
            "electrical a, g; ground g; \\foundation.electrical.sources.controlled_voltage x(.p(a));"
                .to_owned(),
            "unsupported",
            "input",
        ),
        // A name that nothing has.
        ("electrical a; \\foundation.nothing x(a);".to_owned(), "unknown-module", "foundation"),
    ];
    for (body, code, part) in cases {
        let project = both(&[], &format!("module top; {body} endmodule"));
        let message = failure(project.model("top", &[]), code);
        assert!(message.contains(part), "{message}");
    }
    // The flow through a port into a component.
    let text = format!(
        "module top; electrical a, g; ground g; analog V(a) <+ 1; middle m(a, g); endmodule
         module middle(p, n); inout p, n; electrical p, n; real x; analog x = I(<p>);
         \\{load} r(.p(p), .n(n)); endmodule"
    );
    let message = failure(both(&[], &text).model("top", &[]), "unsupported");
    assert!(message.contains("another language"), "{message}");
    // A module is no base.
    let scape = "component more < vres
    end";
    let project = both(&[("more.scape", scape)], DEVICES);
    let message = failure(project.model("more", &[]), "type-mismatch");
    assert!(message.contains("another language"), "{message}");
    // One name for two things.
    let project = both(&[("vres.scape", "component vres\nend")], DEVICES);
    failure(project.model("vres", &[]), "ambiguous-name");
}

#[test]
fn mistakes_in_a_program_are_found_by_the_check_of_the_project() {
    let project = both(&[("bench.scape", &bench("vres"))], &format!("{DEVICES} module"));
    let found = project.check();
    assert!(found.iter().any(|m| m.to_string().contains("devices.va:")), "{}", show(&found));
    assert!(project.model("bench", &[]).is_err());
    let text = "module top; electrical a; \\foundation.electrical.elements.reference g(a); \
                analog x = 1; endmodule";
    let found = both(&[], text).check();
    assert_eq!(found.len(), 1, "{}", show(&found));
    assert_eq!(found[0].code.as_deref(), Some("unknown-name"));
}

#[test]
fn the_temperature_belongs_to_the_modules() {
    let text = "module warm(p, n); inout p, n; electrical p, n;
        analog I(p, n) <+ V(p, n) * $temperature / 1000; endmodule";
    let at = modules(text).conditions(Conditions { temperature: 400.0 });
    let project = Scape::new().foreign(at).source("bench.scape", bench("warm"));
    close(&started(&built(&project, "bench", &[])), "u.I(p,n)", 0.4, 1e-12);
    let at = modules(text).conditions(Conditions { temperature: -1.0 });
    let project = Scape::new().foreign(at).source("bench.scape", bench("warm"));
    failure(project.model("bench", &[]), "invalid-value");
}

#[test]
fn ports_can_be_grounded_joined_or_left_open() {
    let text = "
module odd(a, .b(x), .c(x), nc);
    inout a, x, nc;
    electrical a, x, nc;
    ground a;
    analog V(x, a) <+ 3;
endmodule";
    let scape = "component bench
      components
        u = odd;
        r = foundation.electrical.elements.resistor(R = {1, 'Ohm'});
        q = foundation.electrical.elements.resistor(R = {2, 'Ohm'});
      end
      connections connect(u.b, r.p); connect(u.c, q.p); connect(u.a, r.n, q.n);
        connect(u.nc, *); end
    end";
    let run = started(&built(&both(&[("bench.scape", scape)], text), "bench", &[]));
    close(&run, "r.i", 3.0, 1e-9);
    close(&run, "q.i", 1.5, 1e-9);
}

/// The modules of one project can be parts of those of another, but no module
/// can be a part of itself that way.
#[test]
fn modules_of_two_projects_can_contain_each_other_once() {
    let outer = "module outer(p, n); inout p, n; electrical p, n; inner #(.r(3)) x(p, n);
        endmodule\n";
    let inner = "module inner(p, n); inout p, n; electrical p, n; parameter real r = 1;
        analog V(p, n) <+ r * I(p, n); endmodule\n";
    let bench = "component bench\ncomponents\n
        s = foundation.electrical.sources.dc_voltage(v0 = {6, 'V'}); x = outer();
        g = foundation.electrical.elements.reference;\nend\nconnections\n
        connect(s.p, x.p); connect(s.n, x.n, g.V);\nend\nend\n";
    let project = |inner: &str| {
        Scape::new().foreign(modules(outer)).foreign(modules(inner)).source("bench.scape", bench)
    };
    let run = started(&built(&project(inner), "bench", &[]));
    assert!((run.value("s.i").unwrap() + 2.0).abs() < 1e-9);
    let circle = "module inner(p, n); inout p, n; electrical p, n; parameter real r = 1;
        outer x(p, n); endmodule\n";
    let errors = show(&project(circle).model("bench", &[]).err().unwrap());
    assert!(errors.contains("`outer` -> `inner` -> `outer`"), "{errors}");
}
