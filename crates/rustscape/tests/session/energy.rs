//! What models say about their energy.

use rustscape::Diagnostic;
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
