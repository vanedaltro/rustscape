//! Runs mechanisms with the solver, and without it.
// Formulas are easier to compare with a book with names of one letter.
#![allow(dead_code, clippy::many_single_char_names)]

use std::sync::Arc;

use rustscape_compile::{Options, compile};
use rustscape_ir::{ComponentBuilder, Diagnostic, Expr, Library};
use rustscape_multibody::{Assembled, Curve, Domains, Joint, Mechanism, State};
use rustscape_solve::{Settings, Simulator};

pub fn assembled(mechanism: &Mechanism) -> Assembled {
    mechanism.assemble().unwrap_or_else(|errors| panic!("{}", text(&errors)))
}

pub fn text(errors: &[Diagnostic]) -> String {
    errors.iter().map(ToString::to_string).collect::<Vec<_>>().join("\n")
}

/// A mechanism `m` in a model that pushes some of its ports with constant
/// efforts in SI units.
pub fn pushed(own: &Assembled, efforts: &[(&str, f64)], settings: Settings) -> Simulator {
    let mut library = Library::new();
    let domains = Domains::define(&mut library).unwrap();
    let component = own.component(&library, &domains).unwrap();
    let mechanism = library.add(component);
    let sources = [(domains.rotational, "t", "N*m"), (domains.translational, "f", "N")];
    let sources = sources.map(|(domain, flow, unit)| {
        let mut c = ComponentBuilder::new(&library, "source");
        let node = c.node("p", domain).unwrap();
        let level = c.parameter("level", 0.0, unit).unwrap();
        let out = c.branch(flow, flow, node, None).unwrap();
        c.equation(out, -level).unwrap();
        (c.finish().unwrap(), unit)
    });
    let sources = sources.map(|(component, unit)| (library.add(component), unit));
    let mut c = ComponentBuilder::new(&library, "top");
    let m = c.child("m", mechanism).unwrap();
    for (name, value) in efforts {
        let port = c.port(m, name).unwrap();
        // Only a source of the same kind can be connected.
        let kinds = sources.iter().enumerate();
        let mut fitting = kinds.filter(|(k, _)| {
            let mut c = ComponentBuilder::new(&library, "trial");
            let (m, source) =
                (c.child("m", mechanism).unwrap(), c.child("s", sources[*k].0).unwrap());
            let ports = [c.port(m, name).unwrap(), c.port(source, "p").unwrap()];
            c.connect(ports[0], ports[1]).is_ok() && c.finish().is_ok()
        });
        let (_, (source, unit)) = fitting.next_back().unwrap();
        let child = c.child(&format!("{name}_source"), *source).unwrap();
        c.set(child, "level", Expr::quantity(*value, unit)).unwrap();
        let end = c.port(child, "p").unwrap();
        c.connect(port, end).unwrap();
    }
    let id = c.finish().unwrap();
    let id = library.add(id);
    let model = library.flatten(id).unwrap_or_else(|errors| panic!("{}", text(&errors)));
    let compiled = compile(&model, &Options::default());
    let compiled = compiled.unwrap_or_else(|errors| panic!("{}", text(&errors)));
    Simulator::new(Arc::new(compiled), settings).unwrap_or_else(|e| panic!("{}", text(&e)))
}

pub fn simulator(own: &Assembled, settings: Settings) -> Simulator {
    pushed(own, &[], settings)
}

pub fn precise(tolerance: f64) -> Settings {
    Settings {
        relative_tolerance: tolerance,
        absolute_tolerance: tolerance * 1e-2,
        ..Settings::default()
    }
}

pub fn advance(run: &mut Simulator, time: f64) {
    run.advance(time).unwrap_or_else(|errors| panic!("{}", text(&errors)));
}

pub fn value(run: &Simulator, name: &str) -> f64 {
    run.value(&format!("m.{name}")).unwrap_or_else(|| panic!("there is no {name}"))
}

/// The state of the mechanism in a running simulation.
pub fn state(own: &Assembled, run: &Simulator) -> State {
    own.state_with(|name| run.value(&format!("m.{name}"))).unwrap()
}

pub fn near(actual: f64, expected: f64, tolerance: f64) {
    assert!((actual - expected).abs() <= tolerance, "{actual} is not {expected}");
}

pub fn all_near(actual: &[f64], expected: &[f64], tolerance: f64) {
    assert_eq!(actual.len(), expected.len());
    for (a, e) in actual.iter().zip(expected) {
        assert!((a - e).abs() <= tolerance, "{actual:?} is not {expected:?}");
    }
}

/// How fast the positions change. Balls are recognised by their names.
pub fn rates(own: &Assembled, state: &State) -> Vec<f64> {
    let names = own.position_names();
    let (q, v) = (&state.positions, &state.velocities);
    let (mut found, mut k, mut n) = (Vec::new(), 0, 0);
    while k < names.len() {
        if names[k].split('.').next_back() == Some("Q0") {
            let [w, x, y, z] = [q[k], q[k + 1], q[k + 2], q[k + 3]];
            let [a, b, c] = [v[n] / 2.0, v[n + 1] / 2.0, v[n + 2] / 2.0];
            found.push(-x * a - y * b - z * c);
            found.push(w * a + y * c - z * b);
            found.push(w * b + z * a - x * c);
            found.push(w * c + x * b - y * a);
            (k, n) = (k + 4, n + 3);
        } else {
            found.push(v[n]);
            (k, n) = (k + 1, n + 1);
        }
    }
    found
}

/// Integrates the forward dynamics with the classical method of Runge and
/// Kutta, without the equations and the solver.
pub fn march(own: &Assembled, efforts: &[f64], time: f64, steps: u32) -> State {
    let h = time / f64::from(steps);
    let mut now = own.start();
    let moved = |from: &State, slope: &(Vec<f64>, Vec<f64>), by: f64| {
        let add = |x: &[f64], y: &[f64]| x.iter().zip(y).map(|(x, y)| x + by * y).collect();
        State {
            positions: add(&from.positions, &slope.0),
            velocities: add(&from.velocities, &slope.1),
        }
    };
    let slope = |at: &State| (rates(own, at), own.forward_dynamics(at, efforts).unwrap());
    for _ in 0..steps {
        let a = slope(&now);
        let b = slope(&moved(&now, &a, h / 2.0));
        let c = slope(&moved(&now, &b, h / 2.0));
        let d = slope(&moved(&now, &c, h));
        for (part, weight) in [(a, 1.0), (b, 2.0), (c, 2.0), (d, 1.0)] {
            now = moved(&now, &part, weight * h / 6.0);
        }
    }
    now
}

pub type Kind = (&'static str, Joint, usize);

/// All kinds of joints with the number of motions each allows.
pub fn kinds() -> Vec<Kind> {
    let (x, z) = ([1.0, 0.0, 0.0], [0.0, 0.0, 1.0]);
    vec![
        ("fixed", Joint::fixed(), 0),
        ("revolute", Joint::revolute(z), 1),
        ("prismatic", Joint::prismatic(z), 1),
        ("cylindrical", Joint::cylindrical(z), 2),
        ("universal", Joint::universal(x, [0.0, 1.0, 0.0]), 2),
        ("planar", Joint::planar(z), 3),
        ("spherical", Joint::spherical(), 3),
        ("free", Joint::free(), 6),
        ("curve", Joint::curve(Curve::around(&[x, [0.0, 1.0, 0.3], [-0.8, -0.2, 0.0]])), 1),
    ]
}
