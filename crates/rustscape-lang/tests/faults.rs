//! Faults that parts state, chosen ones in results and mistakes in them.
#![allow(clippy::unwrap_used)]

mod support;

use rustscape_ir::{Model, Severity};
use rustscape_solve::Simulator;
use support::models::*;

/// A resistor with faults of every form.
const LAMP: &str = "component bulb < foundation.electrical.branch
% Lamp
  parameters
    R = {4, 'Ohm'}; % Resistance
  end
  intermediates (Access = private, Energy = lost)
    heat = v*i;
  end
  intermediates (Access = private, Energy = stored)
    nothing = {0, 'J'};
  end
  equations
    assert(R > {0, 'Ohm'});
    law : v == i*R;
  end
  faults
    fault burnt
    % The filament breaks
      parameters
        leakage = {1, 'uS'}; % What still conducts
      end
      equations
        law : i == leakage*v;
      end
    end
    fault drift
    % The resistance moves away
      parameters
        factor = 2; % How far
      end
      changes
        R = R*(1 + (factor - 1)*severity);
      end
    end
    fault stuck
    % The current keeps its value
      equations
        law : i == frozen(i);
      end
    end
  end
end";

/// The same without faults.
fn plain_lamp() -> String {
    let start = LAMP.find("  faults\n").unwrap();
    format!("{}end", &LAMP[..start]).replace("law : ", "      ")
}

/// 12 V, a coil of 10 mH and a lamp of 4 Ohm. At the start, the current is that
/// at rest, 3 A.
const LOOP: &str = "component loop
  components
    s = foundation.electrical.sources.dc_voltage(v0 = {12, 'V'});
    coil = foundation.electrical.elements.inductor(l = {10, 'mH'}, i_L = {3, 'A'});
    lamp = bulb;
    g = foundation.electrical.elements.reference;
  end
  connections
    connect(s.p, coil.p);
    connect(coil.n, lamp.p);
    connect(lamp.n, s.n, g.V);
  end
end";

const FILES: [(&str, &str); 2] = [("bulb.scape", LAMP), ("loop.scape", LOOP)];

#[track_caller]
fn faulty_of(files: &[(&str, &str)], name: &str, faults: &[&str]) -> Model {
    match project(files).model_with_faults(name, &[], faults) {
        Ok((model, chosen)) => {
            assert_eq!(chosen.len(), faults.len());
            model
        }
        Err(errors) => panic!("{}", text(&errors)),
    }
}

#[track_caller]
fn faulty(faults: &[&str]) -> Model {
    faulty_of(&FILES, "loop", faults)
}

/// The error of a choice of faults, which must be the only one.
#[track_caller]
fn refused(code: &str, files: &[(&str, &str)], name: &str, faults: &[&str]) -> String {
    let Err(errors) = project(files).model_with_faults(name, &[], faults) else {
        panic!("expected an error with code `{code}`");
    };
    let all = text(&errors);
    let errors: Vec<_> = errors.iter().filter(|e| e.severity == Severity::Error).collect();
    assert_eq!(errors.len(), 1, "{all}");
    assert_eq!(errors[0].code.as_deref(), Some(code), "{all}");
    all
}

#[track_caller]
fn at(run: &Simulator, name: &str, expected: f64, tolerance: f64) {
    close(run.value(name).unwrap_or_else(|| panic!("no `{name}`")), expected, tolerance);
}

fn bytes(model: &Model) -> String {
    serde_json::to_string(model).unwrap()
}

/// Checks when a fault changed its mode. Charts find moments to 1e-10 s.
#[track_caller]
fn moments(run: &Simulator, name: &str, expected: &[(f64, f64)]) {
    let found = changes(run, name);
    assert_eq!(found.len(), expected.len(), "{found:?}");
    for (found, expected) in found.iter().zip(expected) {
        assert!(found.0 >= expected.0 - 1e-15, "{found:?} is before {expected:?}");
        close(found.0, expected.0, 1e-10);
        assert_eq!(found.1, expected.1);
    }
}

#[test]
fn stated_faults_leave_the_model_as_it_was() {
    let plain = plain_lamp();
    let mut before = model_of(&[("bulb.scape", &plain), FILES[1]], "loop", &[]);
    let mut after = model_of(&FILES, "loop", &[]);
    // The coil is from the library, which states faults too.
    let paths = |model: &Model| model.faults.iter().map(|own| own.path.clone()).collect::<Vec<_>>();
    assert_eq!(paths(&before), ["coil"]);
    assert_eq!(paths(&after), ["coil", "lamp"]);
    let names: Vec<_> = after.faults[1].faults.iter().map(|own| own.name.as_str()).collect();
    assert_eq!(names, ["burnt", "drift", "stuck"]);
    let drift = &after.faults[1].faults[1];
    assert_eq!((drift.description.as_str(), drift.grows), ("The resistance moves away", true));
    let factor = &drift.parameters[0];
    assert_eq!((&*factor.name, &*factor.default, &*factor.description), ("factor", "2", "How far"));
    // Places in the text and all values are the same; only the list is not.
    before.faults.clear();
    after.faults.clear();
    let (before, after) = (bytes(&before), bytes(&after));
    let same = before.bytes().zip(after.bytes()).take_while(|(a, b)| a == b).count();
    let from = same.saturating_sub(200);
    assert!(before == after, "{:.400}\n{:.400}", &before[from..], &after[from..]);
    let nothing = faulty(&[]);
    assert_eq!(bytes(&nothing), after);
}

#[test]
fn a_parameter_moves_at_a_time() {
    // i(t) = 1.5 + 1.5 exp(-(t - 2 ms) 8 Ohm/10 mH)
    let run = run(&faulty(&["lamp.drift(from = 2 ms)"]), 4e-3);
    at(&run, "coil.i", 1.5 + 1.5 * (-1.6_f64).exp(), 1e-6);
    moments(&run, "lamp.drift", &[(2e-3, 1.0)]);
}

#[test]
fn a_fault_has_parameters_and_an_end() {
    let run = run(&faulty(&["lamp.drift(factor = 3, from = 1 ms, until = 2 ms)"]), 3e-3);
    let middle = 1.0 + 2.0 * (-1.2_f64).exp();
    at(&run, "coil.i", 3.0 + (middle - 3.0) * (-0.4_f64).exp(), 1e-6);
    moments(&run, "lamp.drift", &[(1e-3, 1.0), (2e-3, 2.0)]);
}

#[test]
fn a_fault_holds_from_the_start_without_a_time() {
    let run = run(&faulty(&["lamp.drift"]), 1e-3);
    at(&run, "coil.i", 1.5 + 1.5 * (-0.8_f64).exp(), 1e-6);
}

#[test]
fn a_fault_grows_slowly() {
    // Without the coil, the current follows the resistance: 12 V/(4 Ohm (1 + s)).
    let circuit = LOOP.replace("connect(s.p, coil.p);", "connect(s.p, coil.p, coil.n);");
    let files = [FILES[0], ("loop.scape", circuit.as_str())];
    let model = faulty_of(&files, "loop", &["lamp.drift(from = 1 ms, growth = 4 ms)"]);
    for (time, size) in [(1e-3, 0.0), (2e-3, 0.25), (4e-3, 0.75), (5e-3, 1.0), (7e-3, 1.0)] {
        at(&run(&model, time), "lamp.i", 3.0 / (1.0 + size), 3.0 / 4e-3 * 1e-10);
    }
}

#[test]
fn a_condition_over_the_whole_model_starts_a_fault() {
    // From 0 A, the current is 3 (1 - exp(-t 400/s)) and crosses 2 A at ln(3)/400 s.
    let circuit = LOOP.replace("i_L = {3, 'A'}", "i_L = {0, 'A'}");
    let files = [FILES[0], ("loop.scape", circuit.as_str())];
    let fault = "lamp.drift(from = coil.i > {2, 'A'}, until = coil.i < 1700 mA)";
    let fault = fault.replace("1700 mA", "{1700, 'mA'}");
    let run = run(&faulty_of(&files, "loop", &[&fault]), 5e-3);
    let start = 3.0_f64.ln() / 400.0;
    // It falls towards 1.5 A with 800/s, and reaches 1.7 A after ln(0.5/0.2)/800 s.
    let end = start + 2.5_f64.ln() / 800.0;
    let found = changes(&run, "lamp.drift");
    close(found[0].0, start, 1e-8);
    close(found[1].0, end, 1e-8);
    assert_eq!((found[0].1, found[1].1), (1.0, 2.0));
    // It rises above 2 A again, but a fault begins once.
    assert_eq!(found.len(), 2, "{found:?}");
}

#[test]
fn a_condition_ends_a_fault_for_good() {
    // From 3 A, the current falls to 2 A after ln(3)/800 s. Without the fault it
    // rises again at once, so the condition for the end does not last.
    let end = 1e-3 + 3.0_f64.ln() / 800.0;
    for start in ["1 ms", "time >= {1, 'ms'}"] {
        let fault = format!("lamp.drift(from = {start}, until = coil.i < {{2, 'A'}})");
        let run = run(&faulty(&[&fault]), 5e-3);
        let found = changes(&run, "lamp.drift");
        assert_eq!(found.len(), 2, "{found:?}");
        close(found[1].0, end, 1e-8);
        at(&run, "coil.i", 3.0 - (-(5e-3 - end) * 400.0).exp(), 1e-6);
    }
    // The same for a wire: with 104 Ohm the current tends to 12/104 A.
    let fault = "open(lamp.p, from = 1 ms, until = coil.i < {2, 'A'}, leakage = 0.01 S)";
    let found = changes(&run(&faulty(&[fault]), 5e-3), "open(lamp.p)");
    let rest: f64 = 12.0 / 104.0;
    assert_eq!(found.len(), 2, "{found:?}");
    close(found[1].0, 1e-3 + ((3.0 - rest) / (2.0 - rest)).ln() / 10_400.0, 1e-8);
}

#[test]
fn a_short_fault_is_not_missed() {
    // At rest, the steps are much longer than the fault.
    for (fault, name) in [
        ("lamp.drift(", "lamp.drift"),
        ("touch(lamp.p, lamp.n, ", "touch(lamp.p,lamp.n)"),
        ("open(lamp.p, leakage = 1 mS, ", "open(lamp.p)"),
    ] {
        let run = run(&faulty(&[&format!("{fault}from = 0.5 s, until = 0.500001 s)")]), 1.0);
        moments(&run, name, &[(0.5, 1.0), (0.500_001, 2.0)]);
    }
    // One that ends at the moment at which it begins is known too.
    let run = run(&faulty(&["lamp.drift(from = 1 ms, until = coil.i > {1, 'A'})"]), 2e-3);
    moments(&run, "lamp.drift", &[(1e-3, 1.0), (1e-3, 2.0)]);
    at(&run, "coil.i", 3.0, 1e-6);
}

#[test]
fn a_called_fault_that_ends_itself_waits_for_another_call() {
    let end = 3.0_f64.ln() / 800.0;
    let faults = [
        ("lamp.drift(from = call, until = coil.i < {2, 'A'})", "lamp.drift", end),
        (
            "open(lamp.p, from = call, until = coil.i < {2, 'A'}, leakage = 0.25 S)",
            "open(lamp.p)",
            end,
        ),
    ];
    for (fault, name, end) in faults {
        let mut run = started(&faulty(&[fault]));
        let call = format!("{name}.call");
        run.set_input(&call, 1.0).unwrap();
        run.advance(10e-3).unwrap();
        // It ended by itself and has not begun again.
        let found = changes(&run, name);
        assert_eq!(found.iter().map(|own| own.1).collect::<Vec<_>>(), [1.0, 3.0], "{found:?}");
        close(found[1].0, end, 1e-8);
        run.set_input(&call, 0.0).unwrap();
        run.advance(20e-3).unwrap();
        run.set_input(&call, 1.0).unwrap();
        run.advance(30e-3).unwrap();
        let found: Vec<_> = changes(&run, name).iter().map(|own| own.1).collect();
        assert_eq!(found, [1.0, 3.0, 2.0, 1.0, 3.0]);
    }
}

#[test]
fn a_call_starts_and_ends_a_fault() {
    let mut run = started(&faulty(&["lamp.drift(from = call)"]));
    run.advance(1e-3).unwrap();
    at(&run, "coil.i", 3.0, 1e-9);
    run.set_input("lamp.drift.call", 1.0).unwrap();
    run.advance(2e-3).unwrap();
    let middle = 1.5 + 1.5 * (-0.8_f64).exp();
    at(&run, "coil.i", middle, 1e-6);
    run.set_input("lamp.drift.call", 0.0).unwrap();
    run.advance(3e-3).unwrap();
    at(&run, "coil.i", 3.0 + (middle - 3.0) * (-0.4_f64).exp(), 1e-6);
}

#[test]
fn a_value_stays_as_it_was_when_the_fault_began() {
    let circuit = LOOP.replace("i_L = {3, 'A'}", "i_L = {0, 'A'}").replace(
        "connect(coil.n, lamp.p);",
        "connect(coil.n, lamp.p, other.p); connect(other.n, g.V);",
    );
    let circuit = circuit.replace("    lamp = bulb;", "    lamp = bulb; other = bulb;");
    let files = [FILES[0], ("loop.scape", circuit.as_str())];
    let run = run(&faulty_of(&files, "loop", &["lamp.stuck(from = 5 ms)"]), 12e-3);
    // Both lamps have 2 Ohm together, so the current rises with 200/s.
    let held = 3.0 * (1.0 - (-1.0_f64).exp());
    at(&run, "lamp.i", held, 1e-6);
    // The other lamp carries the rest, which tends to 3 A with 400/s.
    let rest = 3.0 + (held - 3.0) * (-2.8_f64).exp();
    at(&run, "other.i", rest, 1e-6);
}

#[test]
fn a_burnt_lamp_leaks_and_equations_change() {
    let run = run(&faulty(&["lamp.burnt(leakage = 0.05 S, from = 1 ms)"]), 2e-3);
    // 20 Ohm: 0.6 A at rest.
    at(&run, "coil.i", 0.6 + 2.4 * (-2.0_f64).exp(), 1e-6);
}

#[test]
fn several_faults_act_together() {
    // Both change the same value in the order of the text, whatever begins first.
    let two = LAMP.replace(
        "    fault stuck",
        "    fault warm
      changes
        R = R + {4, 'Ohm'};
      end
    end
    fault stuck",
    );
    let files = [("bulb.scape", two.as_str()), FILES[1]];
    for faults in [["lamp.warm", "lamp.drift"], ["lamp.drift", "lamp.warm"]] {
        let model = faulty_of(&files, "loop", &faults);
        let first = if faults[0] == "lamp.warm" { 16.0 } else { 12.0 };
        at(&started(&model), "lamp.v", 3.0 * first, 1e-9);
    }
    // Both replace the same equation: the first that is chosen wins while it lasts.
    let faults =
        ["lamp.burnt(leakage = 0.05 S, from = 1 ms, until = 2 ms)", "lamp.stuck(from = 1.5 ms)"];
    let model = faulty(&faults);
    let burnt = 0.6 + 2.4 * (-2.0_f64).exp();
    at(&run(&model, 2e-3 - 1e-9), "coil.i", burnt, 1e-5);
}

#[test]
fn faults_of_parts_in_parts_and_arrays_have_paths() {
    let row = "component row
      nodes
        p = foundation.electrical.electrical;
        n = foundation.electrical.electrical;
      end
      for i = 1:2
        components
          cell(i) = bulb;
        end
      end
      connections
        connect(p, cell(1).p);
        connect(cell(1).n, cell(2).p);
        connect(cell(2).n, n);
      end
    end";
    let circuit = LOOP.replace("    lamp = bulb;", "    lamp = row;");
    let files = [FILES[0], ("row.scape", row), ("loop.scape", circuit.as_str())];
    let model = faulty_of(&files, "loop", &["lamp.cell(2).drift"]);
    let run = started(&model);
    at(&run, "lamp.cell(2).v", 24.0, 1e-9);
    at(&run, "lamp.cell(1).v", 12.0, 1e-9);
    let all = refused("unknown-name", &files, "loop", &["lamp.cell.drift"]);
    assert!(all.contains("cell(1)"), "{all}");
    let all = refused("unknown-fault", &files, "loop", &["lamp.cell(2).dirft"]);
    assert!(all.contains("lamp.cell(2)") && all.contains("`drift`"), "{all}");
}

#[test]
fn a_wire_opens_in_series_with_a_coil() {
    // The rest of the current flows through the gap: G L di/dt = -i + G (12 V - ...).
    let model = faulty(&["open(lamp.p, from = 1 ms, leakage = 0.01 S)"]);
    let run = run(&model, 1.1e-3);
    // 104 Ohm in total, so i = 12/104 + (3 - 12/104) exp(-104/10e-3 t).
    let rest: f64 = 12.0 / 104.0;
    at(&run, "coil.i", rest + (3.0 - rest) * (-1.04_f64).exp(), 1e-6);
    moments(&run, "open(lamp.p)", &[(1e-3, 1.0)]);
}

#[test]
fn a_wire_opens_with_the_usual_leakage() {
    let run = run(&faulty(&["open(lamp.p, from = 1 ms)"]), 2e-3);
    at(&run, "coil.i", 12e-9, 1e-9);
    at(&run, "lamp.i", 12e-9, 1e-9);
}

#[test]
fn a_wire_opens_and_closes_again() {
    let faults = ["open(lamp.p, from = 1 ms, until = 2 ms)"];
    let run = run(&faulty(&faults), 4e-3);
    // The wire is whole again, but as a contact of 1 mOhm.
    at(&run, "coil.i", 12.0 / 4.001 * (1.0 - (-0.8002_f64).exp()), 1e-6);
}

#[test]
fn nodes_touch() {
    let run = run(&faulty(&["touch(lamp.p, lamp.n, from = 1 ms, resistance = 0.5 Ohm)"]), 2e-3);
    let total = 2.0 / 4.5;
    let rest = 12.0 / total;
    at(&run, "coil.i", rest + (3.0 - rest) * (-total * 0.1_f64).exp(), 1e-6);
}

#[test]
fn a_loose_part_has_a_path_to_the_reference() {
    // Without the wire at the reference, only the leakage holds its voltage.
    let run = run(&faulty(&["open(g.V, from = 1 ms)"]), 2e-3);
    at(&run, "coil.i", 3.0, 1e-9);
    at(&run, "lamp.v", 12.0, 1e-9);
}

#[test]
fn a_part_can_lose_both_wires() {
    let run = run(&faulty(&["open(lamp.p, from = 1 ms)", "open(lamp.n, from = 1.2 ms)"]), 2e-3);
    // Two gaps of 1 GOhm in series.
    at(&run, "lamp.i", 6e-9, 1e-10);
}

#[test]
fn a_spring_breaks() {
    let spring = "component band < foundation.mechanical.translational.branch
      parameters
        k = {100, 'N/m'};
      end
      variables
        x = {value = {0.1, 'm'}, priority = priority.high};
      end
      intermediates (Access = private, Energy = lost)
        nothing = {0, 'W'};
      end
      intermediates (Access = private, Energy = stored)
        tension = if torn == 0, k*x^2/2 else {0, 'J'} end;
      end
      equations
        der(x) == v;
        pull : f == k*x;
      end
      faults
        fault torn
        % It tears
          equations
            pull : f == {0, 'N'};
          end
        end
      end
    end";
    let spring =
        spring.replace("tension = if torn == 0, k*x^2/2 else {0, 'J'} end;", "tension = k*x^2/2;");
    let spring = spring.replace(
        "          equations
            pull",
        "          changes
            tension = {0, 'J'};
          end
          equations
            pull",
    );
    let system = "component loop
      components
        m = foundation.mechanical.translational.mass(mass = {1, 'kg'});
        b = band;
        g = foundation.mechanical.translational.reference;
      end
      connections
        connect(m.M, b.R);
        connect(b.C, g.V);
      end
    end";
    let mass = include_str!("../library/foundation/mechanical/translational/mass.scape");
    let branch = include_str!("../library/foundation/mechanical/translational/branch.scape");
    assert!(mass.contains("nodes") && branch.contains("nodes"), "{mass}{branch}");
    let files = [("band.scape", spring.as_str()), ("loop.scape", system)];
    // Without a fault, the mass swings with 10 rad/s from 0.1 m: v = -1 m/s sin(10/s t).
    let quarter = std::f64::consts::PI / 20.0;
    let fault = format!("b.torn(from = {quarter} s)");
    let run = run(&faulty_of(&files, "loop", &[&fault]), 1.0);
    at(&run, "b.v", -1.0, 1e-6);
    at(&run, "b.x", -(1.0 - quarter), 1e-6);
}

#[test]
fn a_ratio_of_a_wire_must_be_positive() {
    for fault in ["touch(lamp.p, lamp.n, resistance = 0 Ohm)", "open(lamp.p, leakage = -1 S)"] {
        let model = faulty(&[fault]);
        let compiled = rustscape_compile::compile(&model, &rustscape_compile::Options::default());
        let all = text(&compiled.unwrap_err());
        assert!(all.contains("must be positive") && !all.contains(".rs:"), "{all}");
    }
}

#[test]
fn a_gas_flows_out_where_nodes_touch() {
    // Much more than the usual flow passes, and the energy that it carries.
    let text = "component loop
      components
        a = foundation.gas.elements.constant_volume_chamber(p = {value = {2, 'bar'}, \
                priority = priority.high}, T = {value = {350, 'K'}, priority = priority.high});
        b = foundation.gas.elements.reservoir;
        c = foundation.gas.elements.reservoir;
        h = foundation.thermal.elements.perfect_insulator;
        r = foundation.gas.elements.flow_resistance;
      end
      connections
        connect(b.A, r.A);
        connect(r.B, c.A);
        connect(a.H, h.H);
      end
    end";
    let model = faulty_of(&[("loop.scape", text)], "loop", &["touch(a.A, b.A, from = 1 ms)"]);
    let run = run(&model, 1.0);
    at(&run, "a.p", 101_325.0, 1.0);
    at(&run, "a.T", 293.15, 0.1);
}

#[test]
fn what_a_gap_lets_pass_follows_from_the_usual_sizes_of_its_domain() {
    let text = "component loop
      components
        a = foundation.gas.elements.reservoir;
        b = foundation.gas.elements.reservoir;
        r = foundation.gas.elements.flow_resistance;
      end
      connections
        connect(a.A, r.A);
        connect(r.B, b.A);
      end
    end";
    let model = faulty_of(&[("loop.scape", text)], "loop", &["open(b.A)"]);
    // The domain gas has 1e-3 kg/s at 1e5 Pa, and 300 W at 300 K.
    for (name, expected) in [
        ("leakage_mdot", 1e-9 * 1e-3 / 1e5),
        ("resistance_mdot", 1e-3 * 1e5 / 1e-3),
        ("leakage_Phi", 1e-9),
        ("resistance_Phi", 1e-6),
    ] {
        let id = model.parameter(&format!("open(b.A).{name}")).unwrap();
        let value = model.parameters[id.index()].value.unwrap();
        close(model.graph.as_constant(value).unwrap(), expected, 1e-12 * expected);
    }
}

#[test]
fn a_default_of_a_fault_can_follow_from_what_it_changes() {
    let text = "component loop
      parameters
        k = 2;
        c = 3*k;
        a = 1;
        b = 1;
      end
      variables
        x = 0;
        y = 0;
      end
      equations
        x == k + 1000*c;
        y == 100*a + b;
      end
      faults
        fault moved
          parameters
            to = 5*c;
          end
          changes
            k = k + to;
          end
        end
        fault first
          changes
            a = 2*b;
          end
        end
        fault second
          changes
            b = 3*a;
          end
        end
      end
    end";
    let files = [("loop.scape", text)];
    // The change sees healthy values, so k is 2 + 30, and c follows from it.
    at(&started(&faulty_of(&files, "loop", &["moved"])), "x", 96_032.0, 1e-9);
    at(&started(&faulty_of(&files, "loop", &["second"])), "y", 103.0, 1e-12);
    // Two that need each other have no order.
    let all = refused("cyclic-value", &files, "loop", &["first", "second"]);
    assert!(all.contains("`a` -> `b`"), "{all}");
}

const HEAD: &str = "  faults\n    fault f\n";

#[test]
fn mistakes_in_faults_are_named() {
    let base = "variables\nx = 0;\ny = 0;\nend\nequations\nlaw : x == 1;\nother : y == 1;\nend";
    let cases = [
        ("empty-fault", ""),
        ("unknown-name", "equations lwa : x == 2; end"),
        ("unnamed-equation", "equations x == 2; end"),
        ("equation-count", "equations law : [x; x] == [2; 2]; end"),
        ("duplicate-name", "equations law : x == 2; law : x == 3; end"),
        ("misplaced", "equations (Initial = true) law : x == 2; end"),
        ("unknown-name", "changes z = 2; end"),
        ("not-a-parameter", "changes x = 2; end"),
        ("invalid-name", "parameters from = 2; end equations law : x == from; end"),
        ("missing-expression", "parameters k; end equations law : x == k; end"),
        ("unknown-name", "equations law : x == nothing; end"),
    ];
    for (code, body) in cases {
        let mut body =
            body.replace("; ", ";\n").replace("end ", "end\n").replace("true) ", "true)\n");
        for word in ["equations ", "changes ", "parameters "] {
            if !body.contains("(Initial") {
                body = body.replace(word, &format!("{word}\n"));
            }
        }
        let text = component(&format!("{base}\n{HEAD}{body}\nend\nend"));
        let found = project(&[("m.scape", &text)]).check();
        let codes: Vec<_> = found.iter().filter_map(|own| own.code.as_deref()).collect();
        assert_eq!(codes, [code], "{body}: {}", support::models::text(&found));
    }
}

#[test]
fn choices_that_do_not_fit_are_refused() {
    let cases = [
        ("unknown-fault", "coil.drift"),
        ("unknown-fault", "lamp.dritf"),
        ("unknown-name", "lapm.drift"),
        ("unknown-name", "lamp.drift(facto = 3)"),
        ("unit-mismatch", "lamp.drift(factor = 3 V)"),
        ("invalid-fault", "lamp.stuck(growth = 1 ms)"),
        ("fault-place", "open(lamp.q)"),
    ];
    for (code, fault) in cases {
        refused(code, &FILES, "loop", &[fault]);
    }
}

#[test]
fn faults_are_an_addition_of_scape() {
    let files = [("bulb.ssc", LAMP), FILES[1]];
    let errors = errors_of(&files, "loop", &[]);
    assert!(errors.iter().any(|own| own.contains("fault")), "{errors:?}");
}
