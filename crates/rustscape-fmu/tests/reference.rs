//! Runs the Reference FMUs of the Modelica Association. They are not part of
//! this repository. `RUSTSCAPE_REFERENCE_FMUS` names the directory into which a
//! release of them was extracted, with the directories `2.0` and `3.0` inside:
//!
//! ```text
//! RUSTSCAPE_REFERENCE_FMUS=... cargo test -p rustscape-fmu --test reference -- --ignored
//! ```

use std::io::Read;
use std::path::PathBuf;

use rustscape::session::{CompileOptions, Options, Project, Simulation, UnitKind, UnitOptions};

const KINDS: [UnitKind; 2] = [UnitKind::ModelExchange, UnitKind::CoSimulation];

fn file(version: &str, name: &str) -> PathBuf {
    let place = std::env::var_os("RUSTSCAPE_REFERENCE_FMUS").expect("it names the directory");
    PathBuf::from(place).join(version).join(format!("{name}.fmu"))
}

fn begin(version: &str, name: &str, kind: UnitKind) -> Simulation {
    let mut project = Project::new();
    let own = UnitOptions { kind: Some(kind), ..UnitOptions::default() };
    project.add_unit(file(version, name), None, own).unwrap();
    let compiled = project.model(None, &[]).unwrap().compile(&CompileOptions::default()).unwrap();
    let options = Options { rtol: 1e-9, atol: 1e-12, ..Options::default() };
    compiled.simulate(&options).unwrap()
}

#[track_caller]
fn near(run: &Simulation, name: &str, expected: f64, tolerance: f64) {
    let (found, time) = (run.value(name, None).unwrap(), run.time());
    assert!((found - expected).abs() <= tolerance, "{name} at {time} s: {found} for {expected}");
}

/// The results that come with a unit: names, and rows that begin with the time.
fn supplied(version: &str, name: &str) -> (Vec<String>, Vec<Vec<f64>>) {
    let archive = std::fs::File::open(file(version, name)).unwrap();
    let mut archive = zip::ZipArchive::new(archive).unwrap();
    let place = format!("extra/org.fmi-standard.fmi-ls-ref/{name}_out.csv");
    let mut text = String::new();
    archive.by_name(&place).unwrap().read_to_string(&mut text).unwrap();
    let mut lines = text.lines();
    let names = lines.next().unwrap().split(',').skip(1).map(str::to_owned).collect();
    let row = |line: &str| line.split([',', ' ']).map(|own| own.parse().unwrap()).collect();
    (names, lines.map(row).collect())
}

/// In Co-Simulation the solver inside of a unit is that of the reference, so
/// the results differ only by rounding.
#[test]
#[ignore = "needs the Reference FMUs"]
fn co_simulation_gives_the_supplied_results() {
    for (version, name, end) in [
        ("2.0", "BouncingBall", 3.0),
        ("3.0", "BouncingBall", 3.0),
        ("2.0", "Dahlquist", 10.0),
        ("3.0", "Dahlquist", 10.0),
        ("2.0", "Stair", 8.0),
        ("3.0", "Stair", 8.0),
        ("3.0", "StateSpace", 10.0),
        ("2.0", "VanDerPol", 20.0),
        ("3.0", "VanDerPol", 20.0),
    ] {
        let (mut names, rows) = supplied(version, name);
        if name == "StateSpace" {
            names = (1..=3).map(|k| format!("y_{k}")).collect();
        }
        let mut run = begin(version, name, UnitKind::CoSimulation);
        assert!(rows.len() > 5);
        for row in rows.iter().filter(|row| row[0] > 0.0 && row[0] <= end) {
            run.advance_to(row[0]).unwrap();
            for (name, value) in names.iter().zip(&row[1..]) {
                near(&run, name, *value, 1e-12 * value.abs().max(1.0));
            }
        }
    }
}

/// The height and speed of a ball that is dropped from 1 m, with the gravity
/// and the restitution of the unit.
fn ball(time: f64) -> (f64, f64) {
    let (g, keep) = (9.81_f64, 0.7);
    let mut speed = (2.0 * g).sqrt();
    let mut begin = speed / g;
    if time < begin {
        return (1.0 - g * time * time / 2.0, -g * time);
    }
    loop {
        speed *= keep;
        let flight = 2.0 * speed / g;
        if time < begin + flight {
            let own = time - begin;
            return (speed * own - g * own * own / 2.0, speed - g * own);
        }
        begin += flight;
    }
}

/// The solution of `x' = slope(x)` at the end of a time, by the classical method
/// of Runge and Kutta. Its error is far below the tolerances here.
fn solved(
    slope: impl Fn([f64; 2]) -> [f64; 2],
    mut at: [f64; 2],
    time: f64,
    steps: u32,
) -> [f64; 2] {
    let h = time / f64::from(steps);
    for _ in 0..steps {
        let moved = |by: f64, k: [f64; 2]| [at[0] + by * k[0], at[1] + by * k[1]];
        let one = slope(at);
        let two = slope(moved(h / 2.0, one));
        let three = slope(moved(h / 2.0, two));
        let four = slope(moved(h, three));
        for i in 0..2 {
            at[i] += h / 6.0 * (one[i] + 2.0 * (two[i] + three[i]) + four[i]);
        }
    }
    at
}

/// The equation of van der Pol.
fn oscillator(time: f64) -> [f64; 2] {
    solved(|[x, v]| [v, (1.0 - x * x) * v - x], [2.0, 0.0], time, 5000)
}

/// The kinetics of Robertson.
fn kinetics(time: f64) -> [f64; 2] {
    let slope = |[a, b]: [f64; 2]| {
        let (one, two) = (0.04 * a, 1e4 * b * (1.0 - a - b));
        [two - one, one - two - 3e7 * b * b]
    };
    solved(slope, [1.0, 0.0], time, 10_000)
}

#[test]
#[ignore = "needs the Reference FMUs"]
fn model_exchange_gives_the_solutions_of_the_equations() {
    for version in ["2.0", "3.0"] {
        let mut run = begin(version, "BouncingBall", UnitKind::ModelExchange);
        for time in [0.25, 0.75, 1.25, 1.75, 2.0] {
            run.advance_to(time).unwrap();
            let (height, speed) = ball(time);
            near(&run, "h", height, 1e-6);
            near(&run, "v", speed, 1e-6);
        }
        let mut run = begin(version, "Dahlquist", UnitKind::ModelExchange);
        run.advance_to(2.0).unwrap();
        near(&run, "x", (-2.0_f64).exp(), 1e-7);
        let mut run = begin(version, "Stair", UnitKind::ModelExchange);
        for (time, count) in [(0.5, 1.0), (1.5, 2.0), (4.25, 5.0)] {
            run.advance_to(time).unwrap();
            near(&run, "counter", count, 0.0);
        }
        let mut run = begin(version, "VanDerPol", UnitKind::ModelExchange);
        for time in [1.0, 5.0] {
            run.advance_to(time).unwrap();
            let [x0, x1] = oscillator(time);
            near(&run, "x0", x0, 1e-6);
            near(&run, "x1", x1, 1e-6);
        }
    }
    // The supplied results were made with a larger tolerance.
    let (names, rows) = supplied("3.0", "Roberts");
    let mut run = begin("3.0", "Roberts", UnitKind::ModelExchange);
    run.advance_to(0.4).unwrap();
    let [y1, y2] = kinetics(0.4);
    near(&run, "y1", y1, 1e-7);
    near(&run, "y2", y2, 1e-10);
    let rows: Vec<_> = rows.iter().filter(|row| row[0] > 0.4 && row[0] < 1e4).collect();
    assert!(rows.len() > 3);
    for row in rows {
        run.advance_to(row[0]).unwrap();
        for (name, value) in names.iter().zip(&row[1..]) {
            near(&run, name, *value, 5e-3 * value.abs());
        }
        let rest = 1.0 - run.value("y1", None).unwrap() - run.value("y2", None).unwrap();
        near(&run, "y3", rest, 1e-12);
    }
    // x' = x + u from 0 and y = x + u, so y = u e^t.
    let mut run = begin("3.0", "StateSpace", UnitKind::ModelExchange);
    run.advance_to(1.0).unwrap();
    for (name, input) in [("y_1", 1.0), ("y_2", 2.0), ("y_3", 3.0)] {
        near(&run, name, input * 1.0_f64.exp(), 1e-6);
    }
}

#[test]
#[ignore = "needs the Reference FMUs"]
fn inputs_of_every_type_arrive() {
    for version in ["2.0", "3.0"] {
        for kind in KINDS {
            let mut run = begin(version, "Feedthrough", kind);
            run.advance_to(0.1).unwrap();
            let mut pairs = vec![
                ("Float64_continuous", 1.5),
                ("Float64_discrete", -2.25),
                ("Int32", -70_000.0),
                ("Boolean", 1.0),
                ("Enumeration", 2.0),
            ];
            if version == "3.0" {
                pairs.extend([
                    ("Float32_continuous", 0.5),
                    ("Float32_discrete", -0.75),
                    ("Int8", -100.0),
                    ("UInt8", 200.0),
                    ("Int16", -30_000.0),
                    ("UInt16", 60_000.0),
                    ("UInt32", 4_000_000_000.0),
                    ("Int64", -9_007_199_254_740_992.0),
                    ("UInt64", 9_007_199_254_740_992.0),
                ]);
            }
            for (name, value) in &pairs {
                run.set(&format!("{name}_input"), *value, None).unwrap();
            }
            run.advance_to(0.35).unwrap();
            for (name, value) in &pairs {
                near(&run, &format!("{name}_output"), *value, 0.0);
            }
        }
    }
}

#[test]
#[ignore = "needs the Reference FMUs"]
fn a_unit_finds_its_resources_and_clocks_are_refused() {
    for version in ["2.0", "3.0"] {
        for kind in KINDS {
            let mut run = begin(version, "Resource", kind);
            run.advance_to(1.0).unwrap();
            // The file contains an `a`.
            near(&run, "y", f64::from(b'a'), 0.0);
        }
    }
    let error = Project::new().add_unit(file("3.0", "Clocks"), None, UnitOptions::default());
    assert_eq!(error.unwrap_err().code(), "unsupported-fmu");
}
