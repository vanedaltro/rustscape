//! What models say about their energy.

use rustscape::Diagnostic;
use rustscape::results::EnergyReport;
use rustscape::session::{CompileOptions, Options, Project};

use crate::{close, precise};

/// A body of 2 kg on a slope that changes, pulled by a constant force of 30 N.
/// `stored` and `lost` are the sections that speak of energy. Without them, it
/// does not know its height either.
fn slope(stored: &str, lost: &str) -> String {
    let climb = if stored.is_empty() { "" } else { "der(climb) == v*sine;" };
    let start = if stored.is_empty() {
        ""
    } else {
        "climb = {value = {0, 'm'}, priority = priority.high};"
    };
    format!(
        "component sledge
           nodes
             H = foundation.mechanical.translational.translational;
           end
           inputs
             sine = 0;
           end
           parameters
             mass = {{2, 'kg'}}; drag = {{0.5, 'N*s/m'}}; weight = {{20, 'N'}};
           end
           variables
             v = {{value = {{0, 'm/s'}}, priority = priority.high}};
             {start}
             f = {{0, 'N'}};
           end
           {stored}
           {lost}
           branches
             f : H.f -> *;
           end
           equations
             v == H.v;
             {climb}
             f == mass*der(v) + weight*sine + drag*v;
           end
         end"
    )
}

const ROAD: &str = "component road
  components
    s = sledge;
    pull = foundation.mechanical.sources.constant_force(f0 = {30, 'N'});
    ground = foundation.mechanical.translational.reference;
    hill = foundation.signal.sources.sine(amp = 0.5, frequency = {0.5, 'Hz'});
  end
  connections
    connect(pull.R, s.H);
    connect(pull.C, ground.V);
    connect(hill.y, s.sine);
  end
end";

const STORED: &str = "intermediates (Energy = stored)
    motion = mass*v^2/2; height = weight*climb;
  end";
const LOST: &str = "intermediates (Energy = lost)
    friction = drag*v^2;
  end";

/// Runs for 3 s. Returns the warnings and what the sledge stores and loses.
fn drive(stored: &str, lost: &str, energy: bool) -> (String, Option<[f64; 3]>) {
    let mut project = Project::from_text("road.scape", ROAD);
    project.add_text("sledge.scape", slope(stored, lost));
    let compiled = project.model(Some("road"), &[]).unwrap();
    let compiled = compiled.compile(&CompileOptions::default()).unwrap();
    let mut run = compiled.simulate(&Options { energy, ..precise(3.0) }).unwrap();
    run.run().unwrap();
    let warnings = run.warnings();
    let brief = |w: &Diagnostic| format!("{}: {w}", w.code.as_deref().unwrap_or("?"));
    let warnings: Vec<String> = warnings.iter().map(brief).collect();
    let account = energy.then(|| {
        let report = run.energy().unwrap();
        let own = report.account("s").unwrap();
        [own.stored, own.dissipated, own.unresolved]
    });
    (warnings.join("\n"), account)
}

/// Runge and Kutta's method of order four for the same motion: speed, height
/// and heat.
fn motion() -> [f64; 3] {
    let slope = |t: f64| 0.5 * (std::f64::consts::PI * t).sin();
    let rate = |t: f64, y: [f64; 3]| {
        let v = y[0];
        [(30.0 - 20.0 * slope(t) - 0.5 * v) / 2.0, v * slope(t), 0.5 * v * v]
    };
    let (count, mut now) = (3000, [0.0; 3]);
    let step = 3.0 / f64::from(count);
    for k in 0..count {
        let time = step * f64::from(k);
        let ahead = |by: f64, rate: [f64; 3]| std::array::from_fn(|n| now[n] + by * rate[n]);
        let a = rate(time, now);
        let b = rate(time + step / 2.0, ahead(step / 2.0, a));
        let c = rate(time + step / 2.0, ahead(step / 2.0, b));
        let d = rate(time + step, ahead(step, c));
        now =
            std::array::from_fn(|n| now[n] + step / 6.0 * (a[n] + 2.0 * b[n] + 2.0 * c[n] + d[n]));
    }
    now
}

#[test]
fn a_part_with_a_signal_says_what_it_stores() {
    let (warnings, account) = drive("", "", true);
    assert_eq!(warnings, "");
    let [stored, lost, unresolved] = account.unwrap();
    assert!(stored == 0.0 && lost == 0.0 && unresolved > 100.0, "{stored} {lost} {unresolved}");

    let (warnings, account) = drive(STORED, LOST, true);
    assert_eq!(warnings, "");
    let [v, climb, heat] = motion();
    let [stored, lost, unresolved] = account.unwrap();
    close(stored, v * v + 20.0 * climb, 1e-5);
    close(lost, heat, 1e-5);
    close(unresolved, 0.0, 0.0);
}

#[test]
fn what_does_not_match_the_equations_is_noticed() {
    let wrong = [
        (STORED.replace("/2", ""), LOST.to_owned()),
        (STORED.replace("height = weight*climb;", ""), LOST.to_owned()),
        (STORED.replace("weight*climb", "-weight*climb"), LOST.to_owned()),
        (STORED.to_owned(), LOST.replace("drag", "0.9*drag")),
        (STORED.to_owned(), LOST.replace("drag", "-drag")),
        (STORED.to_owned(), LOST.replace("friction = drag*v^2", "none = {0, 'W'}")),
        (STORED.to_owned(), LOST.replace("drag*v^2", "drag*v^2/(climb/climb - 1)")),
    ];
    for (stored, lost) in wrong {
        let (warnings, _) = drive(&stored, &lost, true);
        assert!(warnings.contains("energy-mismatch: warning"), "{stored} {lost}: {warnings}");
        assert!(warnings.contains("what `s` says about its energy"), "{warnings}");
        assert!(warnings.contains("sledge.scape:"), "{warnings}");
        let infinite = lost.contains("climb/climb");
        assert_eq!(warnings.contains("infinite or not a number"), infinite, "{warnings}");
        // Without accounts nobody looks at it.
        assert_eq!(drive(&stored, &lost, false).0, "");
    }
}

#[test]
fn a_loss_can_contain_rates_of_signals() {
    // The spring c = 100 N/m * k is wound up from outside, by c' x^2/2.
    let spring = "component spring
        nodes
          R = foundation.mechanical.translational.translational;
        end
        inputs
          c = {100, 'N/m'};
        end
        variables
          x = {value = {0.1, 'm'}, priority = priority.high};
          f = {0, 'N'};
        end
        intermediates (Energy = stored)
          tension = c*x^2/2;
        end
        intermediates (Energy = lost)
          winding = -x^2/2*der(c);
        end
        branches
          f : R.f -> *;
        end
        equations
          der(x) == R.v; f == c*x;
        end
      end";
    let bench = "component bench
        components
          k = spring;
          body = foundation.mechanical.translational.mass(mass = {1, 'kg'});
          stiffness = foundation.signal.sources.sine(amp = {20, 'N/m'}, frequency = {1, 'Hz'},
            offset = {100, 'N/m'});
        end
        connections
          connect(k.R, body.M); connect(stiffness.y, k.c);
        end
      end";
    for (text, fine) in [(spring.to_owned(), true), (spring.replace("= -x^2", "= x^2"), false)] {
        let mut project = Project::from_text("bench.scape", bench);
        project.add_text("spring.scape", text);
        let compiled = project.model(Some("bench"), &[]).unwrap();
        let compiled = compiled.compile(&CompileOptions::default()).unwrap();
        let mut run = compiled.simulate(&Options { energy: true, ..precise(2.0) }).unwrap();
        run.run().unwrap();
        assert_eq!(run.warnings().is_empty(), fine, "{:?}", run.warnings());
        let report = run.energy().unwrap();
        let mismatch = report.account("k").unwrap().mismatch.unwrap();
        assert_eq!(mismatch < 1e-6, fine, "{mismatch}");
    }
}

#[test]
fn a_statement_without_a_port_has_no_effect() {
    let text = "component lonely
        variables
          x = {value = {1, 'm'}, priority = priority.high};
        end
        intermediates (Energy = stored)
          e = {1, 'N/m'}*x^2;
        end
        intermediates (Energy = lost)
          p = {0, 'W'};
        end
        equations
          der(x) == -x*{1, '1/s'};
        end
      end";
    let compiled = Project::from_text("lonely.scape", text).model(None, &[]).unwrap();
    let compiled = compiled.compile(&CompileOptions::default()).unwrap();
    let mut run = compiled.simulate(&Options { energy: true, ..precise(1.0) }).unwrap();
    run.run().unwrap();
    let warnings = run.warnings();
    assert_eq!(warnings.len(), 1);
    assert_eq!(warnings[0].code.as_deref(), Some("energy-unused"), "{}", warnings[0]);
}

/// A coil whose inductance doubles at 0.5 s keeps its flux and so loses half of
/// its energy to whoever changes it.
#[test]
fn a_store_that_a_signal_changes_suddenly_is_followed() {
    let bench = "component bench
        components
          k = foundation.electrical.elements.variable_inductor(
            i_L = {value = {1, 'A'}, priority = priority.high});
          r = foundation.electrical.elements.resistor(R = {1, 'Ohm'});
          ground = foundation.electrical.elements.reference;
          s = foundation.signal.sources.step(before = {1, 'H'}, after = {2, 'H'},
            t_step = {0.5, 's'});
        end
        connections
          connect(k.p, r.p); connect(r.n, k.n, ground.V); connect(s.y, k.L);
        end
      end";
    let compiled = Project::from_text("bench.scape", bench).model(None, &[]).unwrap();
    let compiled = compiled.compile(&CompileOptions::default()).unwrap();
    let mut run = compiled.simulate(&Options { energy: true, ..precise(1.0) }).unwrap();
    run.run().unwrap();
    assert!(run.warnings().is_empty(), "{:?}", run.warnings());
    // The flux falls by e^(-1/2) with 1 H, then by e^(-1/4) with 2 H.
    let at_step = f64::exp(-1.0) / 2.0;
    let at_end = f64::exp(-1.5) / 4.0;
    let report = run.energy().unwrap();
    let coil = report.account("k").unwrap();
    close(coil.stored, at_end - 0.5, 1e-6);
    close(coil.dissipated, at_step / 2.0, 1e-6);
    close(report.account("r").unwrap().dissipated, 0.5 - at_step / 2.0 - at_end, 1e-6);
}

/// A table that ends at its data is an error also where only the energy needs
/// it.
#[test]
fn a_table_that_only_the_energy_uses_ends_the_run() {
    let run = |end: f64, energy: bool| {
        let text = format!(
            "component cools
               variables
                 x = {{value = {{1, 'V'}}, priority = priority.high}};
               end
               intermediates (Energy = stored)
                 none = {{0, 'J'}};
               end
               intermediates (Energy = lost)
                 warmth = tablelookup({{[{end}, 1], 'V'}}, {{[0, 0], 'W'}}, x, extrapolation = error);
               end
               equations
                 der(x) == -x/{{1, 's'}};
               end
             end"
        );
        let model = Project::from_text("cools.scape", &text).model(None, &[]).unwrap();
        let model = model.compile(&CompileOptions::default()).unwrap();
        model.simulate(&Options { energy, ..precise(1.0) }).unwrap().run().map(|_| ())
    };
    for energy in [false, true] {
        // exp(-1) = 0.368
        run(0.3, energy).unwrap();
        let error = run(0.5, energy).unwrap_err().to_string();
        // exp(-t) = 0.5 at 0.693 s
        assert!(error.contains("outside its data") && error.contains("0.693"), "{error}");
    }
}

const MU0: f64 = 4e-7 * std::f64::consts::PI;

fn accounts(bench: &str, until: f64) -> EnergyReport {
    accounts_of(&Project::from_text("bench.scape", bench), until)
}

fn accounts_of(project: &Project, until: f64) -> EnergyReport {
    let compiled = project.model(Some("bench"), &[]).unwrap();
    let compiled = compiled.compile(&CompileOptions::default()).unwrap();
    let mut run = compiled.simulate(&Options { energy: true, ..precise(until) }).unwrap();
    run.run().unwrap();
    assert!(run.warnings().is_empty(), "{:?}", run.warnings());
    run.energy().unwrap().clone()
}

/// The ideal of the example with an air gap: n^2 over the reluctance is its inductance.
#[test]
fn a_core_with_a_gap_has_the_energy_of_its_inductance() {
    let text =
        include_str!("../../../rustscape-lang/library/examples/magnetic/core_with_gap.scape");
    let report = accounts(&text.replace("component core_with_gap", "component bench"), 1e-3);
    let [iron, gap] = [0.2 / 1000.0, 1e-3].map(|length| length / (MU0 * 1e-4));
    let inductance = 500.0 * 500.0 / (iron + gap);
    let decay = f64::exp(-1e-3 * 50.0 / inductance);
    let current = 0.2 * (1.0 - decay);
    let flux = inductance * current / 500.0;
    assert!(decay > 0.1 && decay < 0.9, "{decay}");
    close(report.account("iron").unwrap().stored, iron * flux * flux / 2.0, 1e-9);
    close(report.account("gap").unwrap().stored, gap * flux * flux / 2.0, 1e-9);
    let winding = report.account("winding").unwrap();
    assert!(winding.resolved && winding.exchanged > 1e-4, "{report}");
    close(winding.stored + winding.dissipated + winding.supplied, 0.0, 1e-9);
    assert!(report.left_out.is_empty() && !report.to_string().contains("heat/J"), "{report}");
}

/// Sources of force and flux, a gap that a signal opens and iron that saturates. A flux
/// that a source changes suddenly brings its energy at once.
#[test]
fn every_magnetic_part_accounts_for_its_field() {
    let report = accounts(
        "component bench
  components
    step = foundation.signal.sources.step(before = {0, 'A'}, after = {40, 'A'}, t_step = {0.5, 's'});
    pushed = foundation.magnetic.sources.controlled_mmf;
    r1 = foundation.magnetic.elements.fundamental_reluctance(R = {2e6, 'A/Wb'});
    ramp = foundation.signal.sources.ramp(slope = {0.3, 'mWb/s'});
    driven = foundation.magnetic.sources.controlled_flux;
    iron = foundation.magnetic.elements.saturating_reluctance;
    hold = foundation.magnetic.sources.flux(phi0 = {0.1, 'mWb'});
    opens = foundation.signal.sources.ramp(slope = {2, 'mm/s'}, start = {1, 'mm'});
    gap = foundation.magnetic.elements.variable_reluctance;
    flow = foundation.magnetic.sensors.flux;
    drop = foundation.magnetic.sensors.mmf;
    fixed = foundation.magnetic.sources.mmf(mmf0 = {10, 'A'});
    r2 = foundation.magnetic.elements.reluctance;
    zero = foundation.magnetic.elements.reference;
  end
  connections
    connect(step.y, pushed.mmfT);
    connect(pushed.N, r1.N, drop.N);
    connect(pushed.S, r1.S, drop.S, zero.N, driven.S, hold.S, gap.S, fixed.S, r2.S);
    connect(ramp.y, driven.phiT);
    connect(driven.N, flow.N);
    connect(flow.S, iron.N);
    connect(iron.S, zero.N);
    connect(hold.N, gap.N);
    connect(opens.y, gap.x);
    connect(fixed.N, r2.N);
  end
end",
        1.0,
    );
    let part = |name: &str| report.account(name).unwrap();
    // The force and the flux rise together from nothing, so half of their product enters.
    let field = 40.0 * 40.0 / 2e6 / 2.0;
    close(part("r1").stored, field, 1e-9);
    close(part("pushed").supplied, field, 1e-9);
    // The integral of H dB up to 3 T with the table of the iron, 200 A/m to each tesla
    // and so on, times 1e-5 m^3. Beyond 2 T the last line goes on.
    let table =
        [(0.0, 0.0), (100.0, 0.6), (200.0, 1.0), (400.0, 1.3), (1000.0, 1.5), (4000.0, 1.7)];
    let mut points = table.to_vec();
    points.push((20_000.0 + 16_000.0 / 0.3, 3.0));
    let area = |pair: &[(f64, f64)]| f64::midpoint(pair[0].0, pair[1].0) * (pair[1].1 - pair[0].1);
    let field: f64 = points.windows(2).map(area).sum::<f64>() * 1e-5;
    close(part("iron").stored, field, 1e-6 * field);
    close(part("driven").supplied, field, 1e-6 * field);
    // The flux stays, so the source gives nothing. Whoever opens the gap from 1 to 3 mm does.
    let opened = 2e-3 / (MU0 * 1e-4) * 1e-4 * 1e-4 / 2.0;
    close(part("gap").stored, opened, 1e-8);
    close(part("gap").supplied, opened, 1e-8);
    close(part("hold").exchanged, 0.0, 1e-12);
    for name in ["flow", "drop", "fixed", "r2"] {
        close(part(name).supplied + part(name).dissipated + part(name).stored, 0.0, 1e-9);
    }
    assert!(report.left_out.is_empty(), "{report}");
}

/// Gaps that jump from 1 to 3 mm, at a constant flux and at a constant force, beside iron
/// whose bends end steps elsewhere.
#[test]
fn a_gap_that_opens_at_once_is_followed() {
    let report = accounts(
        "component bench
  components
    hold = foundation.magnetic.sources.flux(phi0 = {0.1, 'mWb'});
    push = foundation.magnetic.sources.mmf(mmf0 = {100, 'A'});
    ramp = foundation.signal.sources.ramp(slope = {0.3, 'mWb/s'});
    driven = foundation.magnetic.sources.controlled_flux;
    iron = foundation.magnetic.elements.saturating_reluctance;
    opens = foundation.signal.sources.step(before = {1, 'mm'}, after = {3, 'mm'}, t_step = {0.5, 's'});
    gap = foundation.magnetic.elements.variable_reluctance;
    gap2 = foundation.magnetic.elements.variable_reluctance;
    zero = foundation.magnetic.elements.reference;
  end
  connections
    connect(hold.N, gap.N);
    connect(push.N, gap2.N);
    connect(ramp.y, driven.phiT);
    connect(driven.N, iron.N);
    connect(iron.S, driven.S, hold.S, gap.S, push.S, gap2.S, zero.N);
    connect(opens.y, gap.x, gap2.x);
  end
end",
        1.0,
    );
    let part = |name: &str| report.account(name).unwrap();
    let per_metre = 1.0 / (MU0 * 1e-4);
    // At a constant flux whoever opens the gap brings all of the energy.
    let opened = per_metre * 2e-3 * 1e-8 / 2.0;
    close(part("gap").stored, opened, 1e-9);
    close(part("gap").supplied, opened, 1e-9);
    // At a constant force the source takes back twice what the field loses.
    let [before, after] = [1e-3, 3e-3].map(|length| 100.0 * 100.0 / (per_metre * length) / 2.0);
    close(part("gap2").stored, after - before, 1e-9);
    close(part("gap2").supplied, before - after, 1e-9);
    close(part("push").dissipated, 2.0 * (before - after), 1e-9);
}

/// Heat from a resistance of the library into a body and a room.
#[test]
fn heat_is_lost_only_where_it_leaves_the_model() {
    let mut project = Project::from_text(
        "bench.scape",
        "component bench
  components
    s = foundation.electrical.sources.dc_voltage(v0 = {10, 'V'});
    r = warm;
    body = foundation.thermal.elements.mass(mass = {0.1, 'kg'}, sp_heat = {500, 'J/(kg*K)'});
    wall = foundation.thermal.elements.resistance(resistance = {0.02, 'K/W'});
    room = foundation.thermal.sources.constant_temperature(T0 = {300, 'K'});
    zero = foundation.thermal.elements.reference;
    ground = foundation.electrical.elements.reference;
  end
  connections
    connect(s.p, r.p);
    connect(s.n, r.n, ground.V);
    connect(r.H, body.M, wall.A);
    connect(wall.B, room.B);
    connect(room.A, zero.H);
  end
end",
    );
    project.add_text(
        "warm.scape",
        "component warm < foundation.electrical.branch
  nodes
    H = foundation.thermal.thermal;
  end
  variables
    Q = {0, 'W'};
  end
  intermediates (Energy = stored)
    nothing = {0, 'J'};
  end
  intermediates (Energy = lost)
    warmth = v*i;
  end
  branches
    Q : H.Q -> *;
  end
  equations
    v == {2, 'Ohm'}*i;
    Q == -v*i;
  end
end",
    );
    let report = accounts_of(&project, 2.0);
    // 50 W into a lag of 50 J/K * 0.02 K/W = 1 s
    let kept = 50.0 * (1.0 - f64::exp(-2.0));
    let part = |name: &str| report.account(name).unwrap();
    let all = [
        ("s", [100.0, 0.0, 0.0, 0.0]),
        ("r", [0.0, 0.0, 0.0, 100.0]),
        ("body", [0.0, kept, 0.0, -kept]),
        ("wall", [0.0; 4]),
        ("room", [0.0; 4]),
        ("zero", [0.0, 0.0, 100.0 - kept, kept - 100.0]),
    ];
    for (name, [supplied, stored, dissipated, heat]) in all {
        let own = part(name);
        close(own.supplied, supplied, 1e-5);
        close(own.stored, stored, 1e-5);
        close(own.dissipated, dissipated, 1e-5);
        close(own.heat, heat, 1e-5);
    }
    assert!(report.to_string().contains("heat/J"), "{report}");
}

/// A part that is itself the reference, and a model that connects a node to it. Each has one
/// account, and that of a part has nothing of what the model gives.
#[test]
fn a_reference_shares_the_account_of_its_component() {
    let sink = "component sink
  nodes
    H = foundation.thermal.thermal;
  end
  variables
    Q = {0, 'W'};
  end
  branches
    Q : H.Q -> *;
  end
  connections
    connect(H, *);
  end
  equations
    Q == {60, 'W'};
  end
end";
    let bench = |connections: &str| {
        let mut project = Project::from_text(
            "bench.scape",
            &format!(
                "component bench
  components
    burner = foundation.thermal.sources.constant_heat_flow(Q0 = {{100, 'W'}});
    s = sink;
    wall = foundation.thermal.elements.resistance;
  end
  connections
    connect(burner.B, wall.A);
{connections}
  end
end"
            ),
        );
        project.add_text("sink.scape", sink);
        accounts_of(&project, 2.0)
    };
    // What the burner gives comes from the same reference, so nothing is left over.
    let report = bench("    connect(wall.B, s.H, burner.A);");
    let names: Vec<&str> = report.accounts.iter().map(|own| own.component.as_str()).collect();
    assert_eq!(names, ["burner", "s", "wall"], "{report}");
    let own = report.account("s").unwrap();
    for found in [own.absorbed, own.supplied, own.stored, own.dissipated, own.heat] {
        close(found, 0.0, 1e-9);
    }
    // Two references: 100 J come from the model for each second, and go to the sink.
    let report = bench("    connect(wall.B, s.H);\n    connect(burner.A, *);");
    let names: Vec<&str> = report.accounts.iter().map(|own| own.component.as_str()).collect();
    assert_eq!(names, ["bench", "burner", "s", "wall"], "{report}");
    for (name, supplied, dissipated) in
        [("bench", 200.0, 0.0), ("s", 0.0, 200.0), ("burner", 0.0, 0.0), ("wall", 0.0, 0.0)]
    {
        let own = report.account(name).unwrap();
        close(own.supplied, supplied, 1e-9);
        close(own.dissipated, dissipated, 1e-9);
        close(own.heat, supplied - dissipated, 1e-9);
    }
    close(report.within("burner").unwrap().heat, 0.0, 1e-9);
}

/// Iron of 100 mm and 100 mm^2 at 100 A holds 3.2 mJ, by the area beside its table:
/// 30 + 60 + 90 + 140 J/m^3 up to 1000 A/m. Whoever makes it jump gives just that, and gets
/// it back: a source of force, or one of current through a winding.
#[test]
fn iron_that_saturates_gives_nothing_when_it_jumps() {
    const FIELD: f64 = 3.2e-3;
    let force = "component bench
        components
          pulse = foundation.signal.sources.pulse_train(high = {100, 'A'}, low = {0, 'A'},
            t_delay = {1, 'ms'}, t_width = {5, 'ms'}, t_period = {10, 'ms'});
          source = foundation.magnetic.sources.controlled_mmf;
          iron = foundation.magnetic.elements.saturating_reluctance;
          zero = foundation.magnetic.elements.reference;
        end
        connections
          connect(pulse.y, source.mmfT); connect(source.N, iron.N);
          connect(source.S, iron.S, zero.N);
        end
      end";
    let current = "component bench
        components
          pulse = foundation.signal.sources.pulse_train(high = {1, 'A'}, low = {0, 'A'},
            t_delay = {1, 'ms'}, t_width = {5, 'ms'}, t_period = {10, 'ms'});
          source = foundation.electrical.sources.controlled_current;
          winding = foundation.magnetic.elements.electromagnetic_converter;
          iron = foundation.magnetic.elements.saturating_reluctance;
          zero = foundation.magnetic.elements.reference;
          ground = foundation.electrical.elements.reference;
        end
        connections
          connect(pulse.y, source.iT); connect(source.n, winding.p);
          connect(source.p, winding.n, ground.V);
          connect(winding.N, iron.N); connect(iron.S, winding.S, zero.N);
        end
      end";
    for text in [force, current] {
        // In the first pulse, after it, and in the third one.
        for (until, held, passed) in [(5e-3, 1.0, 1.0), (9e-3, 0.0, 2.0), (24e-3, 1.0, 5.0)] {
            let report = accounts(text, until);
            let [iron, source] = ["iron", "source"].map(|name| report.account(name).unwrap());
            close(iron.stored, held * FIELD, 1e-9);
            close(iron.gained + iron.lost, 0.0, 1e-9);
            close(iron.exchanged, passed * FIELD, 1e-9);
            close(iron.lowest, 0.0, 1e-9);
            close(source.supplied - source.dissipated, held * FIELD, 1e-9);
            close(report.imbalance(), 0.0, 1e-12);
        }
    }
}
