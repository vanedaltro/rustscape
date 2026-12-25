//! A car from 0 to 100 km/h against a separate calculation.
//!
//! The calculation knows only two speeds, that of the engine and that of the
//! car. In each small step it finds the acceleration at which all forces are
//! in balance: the slip of the tyres is that which gives the needed force, and
//! the wheels turn as if this slip stayed the same. It shares no code with the
//! simulation and reads nothing from it.

use std::path::Path;
use std::sync::Arc;

use rustscape::compiler::{Options, compile};
use rustscape::language::model::Project;
use rustscape::solver::Simulator;

use crate::bench::{text, tight};
use crate::roads::grip;

const TARGET: f64 = 100.0 / 3.6;
const SHIFTS: [f64; 2] = [3.6, 7.8];
/// What the slipping clutches pass on: 80 % of what they hold.
const CLUTCHES: [f64; 3] = [128.0, 160.0, 160.0];
const GEARS: [f64; 3] = [3.4, 1.95, 1.36];
const FINAL: f64 = 4.1;
const EFFICIENCY: f64 = 0.97 * 0.97;
const MASS: f64 = 1400.0;
const DRAG: f64 = 0.6 * 0.65;
const RADIUS: f64 = 0.31;
const CRANK: f64 = 0.15;
/// The wheels of one axle.
const WHEELS: f64 = 1.8;

/// Torque of the engine at full throttle.
fn engine(w: f64) -> f64 {
    let points = [
        (0.0, 0.0),
        (800.0, 95.0),
        (1500.0, 120.0),
        (2500.0, 138.0),
        (3500.0, 148.0),
        (4500.0, 146.0),
        (5500.0, 135.0),
        (6500.0, 114.0),
    ];
    let rpm = w * 30.0 / std::f64::consts::PI;
    let above = points.iter().position(|(n, _)| *n > rpm).expect("the engine stays below 6500 rpm");
    let ((n0, t0), (n1, t1)) = (points[above - 1], points[above]);
    t0 + (t1 - t0) * (rpm - n0) / (n1 - n0)
}

/// The smallest slip that gives a force relative to the load.
fn slip(force: f64) -> f64 {
    let (mut low, mut high) = (0.0, 0.15);
    assert!(force < grip(high), "the wheels would spin");
    for _ in 0..50 {
        let middle: f64 = f64::midpoint(low, high);
        if grip(middle) < force { low = middle } else { high = middle }
    }
    low
}

/// Acceleration of the car and speed of the front wheels.
fn motion(v: f64, gear: usize, locked: bool) -> (f64, f64) {
    let ratio = GEARS[gear] * FINAL;
    let roll = 0.01 + 1.6e-6 * v * v;
    let mut a = 3.0;
    for _ in 0..200 {
        let pull = MASS * a + DRAG * v * v;
        let front = (MASS * 9.81 * 1.5 - 0.55 * pull) / 2.6;
        let rear = -roll * (MASS * 9.81 - front) - WHEELS * a / RADIUS / RADIUS;
        let k = slip((pull - rear) / front);
        let wheel = (v + k * f64::sqrt(v * v + 0.25)) / RADIUS;
        let faster = a * (1.0 + k) / RADIUS;
        let torque =
            if locked { engine(wheel * ratio) - CRANK * ratio * faster } else { CLUTCHES[gear] };
        let drive = (torque * ratio * EFFICIENCY - WHEELS * faster) / RADIUS - roll * front;
        let next = (drive + rear - DRAG * v * v) / MASS;
        if (next - a).abs() < 1e-11 {
            return (next, wheel);
        }
        a = f64::midpoint(a, next);
    }
    panic!("the forces find no balance");
}

/// Time and distance to 100 km/h, and the heat in the clutches.
fn by_hand(step: f64) -> (f64, f64, f64) {
    let (mut crank, mut v, mut x, mut heat, mut t) = (300.0, 0.0, 0.0, 0.0, 0.0);
    let (mut gear, mut locked) = (0, false);
    loop {
        if gear < 2 && t >= SHIFTS[gear] {
            gear += 1;
            locked = false;
        }
        let ratio = GEARS[gear] * FINAL;
        let (before, wheel) = motion(v, gear, locked);
        locked = locked || crank <= wheel * ratio;
        if locked {
            crank = wheel * ratio;
        } else {
            heat += CLUTCHES[gear] * (crank - wheel * ratio) * step;
            crank += step * (engine(crank) - CLUTCHES[gear]) / CRANK;
        }
        let (after, _) = motion(v + step * before, gear, locked);
        let faster = v + step * f64::midpoint(before, after);
        if faster >= TARGET {
            let part = (TARGET - v) / (faster - v);
            return (t + part * step, x + part * step * f64::midpoint(v, TARGET), heat);
        }
        x += step * f64::midpoint(v, faster);
        v = faster;
        t += step;
    }
}

#[test]
fn a_car_reaches_100_km_per_hour_as_calculated_by_hand() {
    let (time, distance, heat) = by_hand(2e-3);
    let (finer, ..) = by_hand(1e-3);
    assert!((time - finer).abs() < 0.01, "{time} and {finer}");

    let pack = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../packs/driveline");
    let source = std::fs::read_to_string(pack.join("examples/car_from_rest.scape")).unwrap();
    let project = Project::new().root(pack.join("models")).source("car_from_rest.scape", source);
    let model = project.model("car_from_rest", &[]).unwrap_or_else(|e| panic!("{}", text(&e)));
    let model = compile(&model, &Options::default()).unwrap_or_else(|e| panic!("{}", text(&e)));
    let mut run = Simulator::new(Arc::new(model), tight()).unwrap();
    let speed = |run: &Simulator| run.value("body.v").unwrap();
    let (mut before, mut now) = ((0.0, 0.0), (0.0, 0.0));
    while now.1 < TARGET {
        before = now;
        now.0 += 0.01;
        assert!(now.0 < 20.0, "the car is too slow");
        run.advance(now.0).unwrap_or_else(|errors| panic!("{}", text(&errors)));
        now.1 = speed(&run);
    }
    let simulated = before.0 + (TARGET - before.1) / (now.1 - before.1) * 0.01;
    eprintln!("simulated {simulated:.3} s, by hand {finer:.3} s and {distance:.1} m, {heat:.0} J");
    assert!((simulated / finer - 1.0).abs() < 0.01, "{simulated} s against {finer} s");
    let x = run.value("body.x").unwrap() - (now.0 - simulated) * TARGET;
    assert!((x / distance - 1.0).abs() < 0.01, "{x} m against {distance} m");
}
