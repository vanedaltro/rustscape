//! Models from text, simulated from start to end.

mod support;

use std::sync::Arc;
use std::time::Instant;

use rustscape_compile::{Options, compile};
use rustscape_ir::{ComponentBuilder, Expr, Model};
use rustscape_solve::Simulator;
use support::models::{close, model, model_of, project, text, values};

#[path = "../../rustscape-ir/tests/common/mod.rs"]
mod parts;

const CIRCUIT: &str = "
import foundation.electrical.elements.*;
import foundation.electrical.sources.dc_voltage;

component low_pass
  parameters
    R = {1, 'kOhm'};
    C = {1, 'uF'};
    supply = {5, 'V'};
  end
  components
    source = dc_voltage(v0 = supply);
    series = resistor(R = R);
    store = capacitor(c = C);
    ground = reference;
  end
  connections
    connect(source.p, series.p);
    connect(series.n, store.p);
    connect(source.n, store.n, ground.V);
  end
end
";

/// The same circuit from the builder that Rust programs use.
fn built() -> Model {
    let mut electrical = parts::electrical().unwrap();
    let mut c = ComponentBuilder::new(&electrical.library, "low_pass");
    let source = c.child("source", electrical.source).unwrap();
    let series = c.child("series", electrical.resistor).unwrap();
    let store = c.child("store", electrical.capacitor).unwrap();
    let ground = c.child("ground", electrical.ground).unwrap();
    c.set(series, "R", Expr::quantity(1.0, "kOhm")).unwrap();
    let port = |c: &ComponentBuilder, child, node| c.port(child, node).unwrap();
    let pairs = [
        (port(&c, source, "p"), port(&c, series, "p")),
        (port(&c, series, "n"), port(&c, store, "p")),
        (port(&c, source, "n"), port(&c, store, "n")),
        (port(&c, store, "n"), port(&c, ground, "p")),
    ];
    for (a, b) in pairs {
        c.connect(a, b).unwrap();
    }
    let component = c.finish().unwrap();
    let id = electrical.library.add(component);
    electrical.library.flatten(id).unwrap()
}

#[test]
fn rc_circuit_charges_like_the_closed_form() {
    let model = model_of(&[("low_pass.scape", CIRCUIT)], "low_pass", &[]);
    let other = built();
    for time in [0.2e-3, 1e-3, 3e-3] {
        let expected = 5.0 * (1.0 - f64::exp(-time / 1e-3));
        let text = values(&model, time, &["store.vc", "series.i", "source.i"]);
        close(text[0], expected, 1e-6);
        close(text[1], (5.0 - expected) / 1e3, 1e-9);
        close(text[2], -text[1], 1e-12);
        let rust = values(&other, time, &["store.v", "series.i"]);
        close(text[0], rust[0], 1e-7);
        close(text[1], rust[1], 1e-10);
    }
}

#[test]
fn overrides_change_the_model() {
    let files = [("low_pass.scape", CIRCUIT)];
    let changed = [("R", "4.7 kOhm"), ("C", "{100, 'nF'}*10"), ("supply", "2.5V")];
    let model = model_of(&files, "low_pass", &changed);
    let expected = 2.5 * (1.0 - f64::exp(-1.0 / 4.7));
    close(values(&model, 1e-3, &["store.vc"])[0], expected, 1e-6);
}

#[test]
fn parameters_stay_adjustable_in_a_built_model() {
    let model = model_of(&[("low_pass.scape", CIRCUIT)], "low_pass", &[]);
    assert!(model.parameters.iter().all(|parameter| !parameter.structural));
    let options = Options { adjustable: vec!["supply".into(), "R".into()], ..Options::default() };
    let compiled = Arc::new(compile(&model, &options).unwrap());
    let mut simulator = Simulator::new(compiled, support::models::precise()).unwrap();
    simulator.set_parameter("R", 2e3).unwrap();
    simulator.set_parameter("supply", 10.0).unwrap();
    simulator.advance(1e-3).unwrap();
    close(simulator.value("store.vc").unwrap(), 10.0 * (1.0 - f64::exp(-0.5)), 1e-6);
}

#[test]
fn rlc_circuit_rings_like_the_closed_form() {
    let text = "
component ring
  parameters
    L = {10, 'mH'};
    C = {1, 'uF'};
    R = {20, 'Ohm'};
  end
  nodes
    top = foundation.electrical.electrical;
    middle = foundation.electrical.electrical;
  end
  components
    coil = foundation.electrical.elements.inductor(l = L, r = R);
    store = foundation.electrical.elements.capacitor(c = C, vc.value = {1, 'V'});
  end
  connections
    connect(coil.p, store.p, top);
    connect(coil.n, middle);
    connect(store.n, middle, *);
  end
end";
    let model = model_of(&[("ring.scape", text)], "ring", &[]);
    let decay = 20.0 / (2.0 * 10e-3);
    let omega = f64::sqrt(1.0 / (10e-3 * 1e-6) - decay * decay);
    for time in [1e-4, 5e-4, 2e-3] {
        let (sin, cos) = f64::sin_cos(omega * time);
        let expected = f64::exp(-decay * time) * (cos + decay / omega * sin);
        close(values(&model, time, &["store.vc"])[0], expected, 1e-5);
    }
}

const RATTLE: [(&str, &str); 4] = [
    (
        "rattle/mass.scape",
        "component mass
           parameters
             m = {2, 'kg'};
           end
           nodes
             R = foundation.mechanical.translational.translational;
           end
           variables
             f = {0, 'N'};
             v = {value = {0, 'm/s'}, priority = priority.high};
           end
           branches
             f : R.f -> *;
           end
           equations
             v == R.v;
             f == m*der(v);
           end
         end",
    ),
    (
        "rattle/spring.ssc",
        "component spring < foundation.mechanical.translational.branch
           parameters
             k = {50, 'N/m'};
           end
           variables
             x = {value = {10, 'cm'}, priority = priority.high};
           end
           equations
             der(x) == v;
             f == k*x;
           end
         end",
    ),
    (
        "rattle/damper.scape",
        "component damper < foundation.mechanical.translational.branch
           parameters
             b = {4, 'N*s/m'};
           end
           equations
             f == b*v;
           end
         end",
    ),
    (
        "system.scape",
        "import rattle.*;
         component system
           components
             body = mass;
             bounce = spring;
             brake = damper;
           end
           connections
             connect(body.R, bounce.R, brake.R);
             connect(bounce.C, brake.C, *);
           end
         end",
    ),
];

#[test]
fn mass_spring_damper_follows_the_closed_form() {
    let model = model_of(&RATTLE, "system", &[]);
    let (mass, stiffness, damping) = (2.0, 50.0, 4.0);
    let decay = damping / (2.0 * mass);
    let omega = f64::sqrt(stiffness / mass - decay * decay);
    for time in [0.1, 0.7, 2.0] {
        let (sin, cos) = f64::sin_cos(omega * time);
        let envelope = 0.1 * f64::exp(-decay * time);
        let position = envelope * (cos + decay / omega * sin);
        let velocity = -envelope * (omega + decay * decay / omega) * sin;
        let actual = values(&model, time, &["bounce.x", "body.v"]);
        close(actual[0], position, 1e-6);
        close(actual[1], velocity, 1e-6);
    }
}

#[test]
fn a_rearranged_equation_gives_the_same_result() {
    let run = |law: &str| {
        let resistor = format!(
            "component load < foundation.electrical.branch
               parameters
                 R = {{1, 'kOhm'}};
               end
               equations
                 {law};
               end
             end"
        );
        let circuit = CIRCUIT.replace("resistor(R = R)", "load(R = R)").replace(
            "import foundation.electrical.elements.*;",
            "import foundation.electrical.elements.*;\nimport load;",
        );
        let files = [("load.scape", resistor.as_str()), ("low_pass.scape", circuit.as_str())];
        let model = model_of(&files, "low_pass", &[]);
        values(&model, 1e-3, &["store.vc", "series.i"])
    };
    let (left, right) = (run("v == i*R"), run("i == v/R"));
    close(left[0], right[0], 1e-7);
    close(left[1], right[1], 1e-10);
    close(left[0], 5.0 * (1.0 - f64::exp(-1.0)), 1e-6);
}

const LADDER: &str = "
import foundation.electrical.elements.*;
component ladder
  parameters
    N = 3;
    R = {10, 'Ohm'};
    C = {2, 'nF'};
  end
  nodes
    input = foundation.electrical.electrical;
  end
  for k = 1:N
    components
      series(k) = resistor(R = R*(1 + k/N));
      shunt(k) = capacitor(c = C);
    end
    connections
      connect(series(k).n, shunt(k).p);
      connect(shunt(k).n, *);
    end
  end
  for k = 1:N-1
    connections
      connect(series(k).n, series(k + 1).p);
    end
  end
  components
    source = foundation.electrical.sources.dc_voltage;
  end
  connections
    connect(source.p, series(1).p, input);
    connect(source.n, *);
  end
end";

#[test]
fn a_ladder_has_as_many_sections_as_wanted() {
    let files = [("ladder.scape", LADDER)];
    let model = model_of(&files, "ladder", &[("N", "100")]);
    assert_eq!(model.balance(), 0);
    let voltages = model.variables.iter().filter(|v| v.name.contains(").vc")).count();
    assert_eq!(voltages, 100);
    assert!(model.variable("shunt(100).vc").is_some());
    let structural: Vec<_> =
        model.parameters.iter().filter(|p| p.structural).map(|p| p.name.as_str()).collect();
    assert_eq!(structural, ["N"], "only what decides the structure is fixed");
    // Everything is charged in the end.
    close(values(&model, 1.0, &["shunt(100).vc"])[0], 1.0, 1e-6);
}

#[test]
fn time_to_build_a_ladder_grows_about_linearly() {
    let ladder = project(&[("ladder.scape", LADDER)]);
    let mut times = Vec::new();
    for sections in ["100", "1000"] {
        let build = || {
            let start = Instant::now();
            let model = ladder.model("ladder", &[("N", sections)]);
            let model = model.unwrap_or_else(|errors| panic!("{}", text(&errors)));
            assert_eq!(model.balance(), 0);
            let built = start.elapsed().as_secs_f64();
            compile(&model, &Options::default())
                .unwrap_or_else(|errors| panic!("{}", text(&errors)));
            (built, start.elapsed().as_secs_f64())
        };
        // The fastest of several is least disturbed by other programs.
        let runs: Vec<(f64, f64)> = (0..3).map(|_| build()).collect();
        let fastest =
            |time: fn(&(f64, f64)) -> f64| runs.iter().map(time).fold(f64::INFINITY, f64::min);
        times.push((fastest(|run| run.0), fastest(|run| run.1)));
        println!("{sections} sections, built and also compiled: {:.4?} s", times.last().unwrap());
    }
    assert!(times[1].0 < 40.0 * times[0].0.max(1e-3), "{times:?}");
    assert!(times[1].1 < 40.0 * times[0].1.max(1e-3), "{times:?}");
}

#[test]
fn values_that_are_used_twice_do_not_double_the_work() {
    // Each link uses the one before twice. Following every use would take
    // 2^100 steps.
    let links: Vec<String> =
        (1..=100).map(|k| format!("p{k} = (p{} + p{0})/2;\n", k - 1)).collect();
    let links = links.concat();
    let model = model(&format!(
        "variables\n x = 0;\n y = 0;\n end
         intermediates\n p0 = x;\n {links} end
         equations\n x == time/{{1, 's'}};\n y == p100;\n end"
    ));
    close(values(&model, 2.0, &["y"])[0], 2.0, 1e-9);
}
