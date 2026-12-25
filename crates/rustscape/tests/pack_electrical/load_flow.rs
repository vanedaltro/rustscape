//! The IEEE network with 14 buses: the simulation of its waves against the
//! published solution, and against a load flow that is calculated here.
//!
//! Data and solution: IEEE 14 Bus Test Case, Power Systems Test Case Archive,
//! copyright 1999 by R. D. Christie, University of Washington, CC BY 4.0. See
//! `docs/references.md`.

use std::path::Path;

use rustscape::compiler::{Options, compile};
use rustscape::language::model::Project;
use rustscape::results::{EnergyMeter, EnergyReport};
use rustscape::solver::{Settings, Simulator};

use crate::bench::text;
use crate::phasor::Complex;

/// Load in MW and Mvar, voltage relative to the nominal one, and angle in
/// degrees of each bus.
const BUSES: [(f64, f64, f64, f64); 14] = [
    (0.0, 0.0, 1.060, 0.0),
    (21.7, 12.7, 1.045, -4.98),
    (94.2, 19.0, 1.010, -12.72),
    (47.8, -3.9, 1.019, -10.33),
    (7.6, 1.6, 1.020, -8.78),
    (11.2, 7.5, 1.070, -14.22),
    (0.0, 0.0, 1.062, -13.37),
    (0.0, 0.0, 1.090, -13.36),
    (29.5, 16.6, 1.056, -14.94),
    (9.0, 5.8, 1.051, -15.10),
    (3.5, 1.8, 1.057, -14.79),
    (6.1, 1.6, 1.055, -15.07),
    (13.5, 5.8, 1.050, -15.16),
    (14.9, 5.0, 1.036, -16.04),
];

/// Buses with a generator besides the first one, and its power in MW.
const GENERATORS: [(usize, f64); 4] = [(2, 40.0), (3, 0.0), (6, 0.0), (8, 0.0)];

/// Ends, resistance, reactance and susceptance of each branch relative to
/// 100 MV A, and the ratio of a transformer at the first end.
const BRANCHES: [(usize, usize, f64, f64, f64, f64); 20] = [
    (1, 2, 0.01938, 0.05917, 0.0528, 1.0),
    (1, 5, 0.05403, 0.22304, 0.0492, 1.0),
    (2, 3, 0.04699, 0.19797, 0.0438, 1.0),
    (2, 4, 0.05811, 0.17632, 0.034, 1.0),
    (2, 5, 0.05695, 0.17388, 0.0346, 1.0),
    (3, 4, 0.06701, 0.17103, 0.0128, 1.0),
    (4, 5, 0.01335, 0.04211, 0.0, 1.0),
    (4, 7, 0.0, 0.20912, 0.0, 0.978),
    (4, 9, 0.0, 0.55618, 0.0, 0.969),
    (5, 6, 0.0, 0.25202, 0.0, 0.932),
    (6, 11, 0.09498, 0.1989, 0.0, 1.0),
    (6, 12, 0.12291, 0.25581, 0.0, 1.0),
    (6, 13, 0.06615, 0.13027, 0.0, 1.0),
    (7, 8, 0.0, 0.17615, 0.0, 1.0),
    (7, 9, 0.0, 0.11001, 0.0, 1.0),
    (9, 10, 0.03181, 0.0845, 0.0, 1.0),
    (9, 14, 0.12711, 0.27038, 0.0, 1.0),
    (10, 11, 0.08205, 0.19207, 0.0, 1.0),
    (12, 13, 0.22092, 0.19988, 0.0, 1.0),
    (13, 14, 0.17093, 0.34802, 0.0, 1.0),
];

/// Currents into all buses per voltage at each of them.
fn admittances() -> Vec<Vec<Complex>> {
    let mut y = vec![vec![Complex::default(); 14]; 14];
    for (from, to, r, x, b, ratio) in BRANCHES {
        let (from, to) = (from - 1, to - 1);
        let series = Complex(1.0, 0.0) / Complex(r, x);
        let own = series + Complex(0.0, b / 2.0);
        y[from][from] = y[from][from] + own / Complex(ratio * ratio, 0.0);
        y[to][to] = y[to][to] + own;
        y[from][to] = y[from][to] - series / Complex(ratio, 0.0);
        y[to][from] = y[to][from] - series / Complex(ratio, 0.0);
    }
    // The capacitors at bus 9 with 19 Mvar.
    y[8][8] = y[8][8] + Complex(0.0, 0.19);
    y
}

/// Voltages of all buses by the method of Gauss and Seidel.
fn load_flow() -> Vec<Complex> {
    let y = admittances();
    let mut power: Vec<Complex> =
        BUSES.iter().map(|(p, q, ..)| Complex(-p / 100.0, -q / 100.0)).collect();
    let mut held = [None; 14];
    for (bus, p) in GENERATORS {
        power[bus - 1].0 += p / 100.0;
        held[bus - 1] = Some(BUSES[bus - 1].2);
    }
    let mut v = vec![Complex(1.0, 0.0); 14];
    v[0] = Complex(BUSES[0].2, 0.0);
    for _ in 0..5000 {
        for k in 1..14 {
            let others = (0..14).filter(|j| *j != k).map(|j| y[k][j] * v[j]);
            let others = others.fold(Complex::default(), |sum, i| sum + i);
            if held[k].is_some() {
                power[k].1 = (v[k] * (others + y[k][k] * v[k]).conjugate()).1;
            }
            let next = (power[k].conjugate() / v[k].conjugate() - others) / y[k][k];
            v[k] = held[k].map_or(next, |size| Complex::polar(size, next.angle()));
        }
    }
    v
}

#[test]
fn the_ieee_network_settles_at_the_published_load_flow() {
    let package = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../packs/electrical");
    let file = std::fs::read_to_string(package.join("examples/ieee_14_bus.scape")).unwrap();
    let project = Project::new().root(package.join("models")).source("ieee_14_bus.scape", file);
    let model = project.model("ieee_14_bus", &[]).unwrap_or_else(|e| panic!("{}", text(&e)));
    let compiled = compile(&model, &Options::default()).unwrap_or_else(|e| panic!("{}", text(&e)));
    let settings = Settings { relative_tolerance: 1e-5, ..Settings::default() };
    let mut run = Simulator::new(compiled.into(), settings).unwrap();
    let meter = EnergyMeter::new(run.model());
    meter.attach(&mut run).unwrap();
    let mut advance = |time: f64| {
        run.advance(time).unwrap_or_else(|e| panic!("{}", text(&e)));
        meter.report(&run).unwrap()
    };
    let period = 1.0 / 60.0;
    let (start, end) = (advance(0.5 - period), advance(0.5));
    assert!(run.warnings().is_empty(), "{}", text(run.warnings()));
    // Twice as many are a sign of wrong values between the steps: refined values
    // that were far from a solution once took 30000 steps.
    let steps = run.statistics().steps;
    assert!(steps < 20_000, "{steps}");
    let calculated = load_flow();
    for (k, ((.., v, angle), own)) in (1..).zip(BUSES.iter().zip(&calculated)) {
        let found_v = run.value(&format!("V({k})")).unwrap();
        let found = run.value(&format!("angle({k})")).unwrap().to_degrees();
        // The archive rounds to 0.001 and 0.01 degrees; its voltages
        // differ by up to 0.0014 from the load flow of its own data.
        assert!((found_v - v).abs() < 0.0015, "bus {k}: {found_v} instead of {v}");
        assert!((found - angle).abs() < 0.03, "bus {k}: {found} instead of {angle}");
        let own_angle = own.angle().to_degrees();
        assert!((found_v - own.size()).abs() < 1e-4, "bus {k}: {found_v}, not {}", own.size());
        assert!((found - own_angle).abs() < 0.01, "bus {k}: {found}, not {own_angle}");
    }
    // Every part knows what it stores, and agrees with its equations.
    assert!(end.total().resolved, "{end}");
    assert!(meter.doubts(&run).is_empty(), "{}", text(&meter.doubts(&run)));
    // The mean power in MW that parts took in the last period.
    let taken = |kind: &str| -> f64 {
        let sum = |report: &EnergyReport| -> f64 {
            let own = report.accounts.iter().filter(|own| own.component.starts_with(kind));
            own.map(|own| own.dissipated - own.supplied).sum()
        };
        (sum(&end) - sum(&start)) / period / 1e6
    };
    let loads: f64 = BUSES.iter().map(|bus| bus.0).sum();
    assert!((taken("load_") - loads).abs() < 1e-3 * loads, "{} MW", taken("load_"));
    // The losses of the lines from the voltages of the load flow, R |I|^2.
    let lost = |&(a, b, r, x, _, ratio): &(usize, usize, f64, f64, f64, f64)| {
        let across = calculated[a - 1] / Complex(ratio, 0.0) - calculated[b - 1];
        100.0 * r * (across / Complex(r, x)).size().powi(2)
    };
    let losses: f64 = BRANCHES.iter().map(lost).sum();
    assert!((taken("line_") - losses).abs() < 2e-3 * losses, "{}, not {losses}", taken("line_"));
}
