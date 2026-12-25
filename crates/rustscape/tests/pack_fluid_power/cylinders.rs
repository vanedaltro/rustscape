//! The hydraulic cylinder against a separate integration.

use std::f64::consts::{E, PI};

use crate::oil::{density, opening, slope};
use crate::{ATM, BAR, Flows, bench, near, step};

const A: f64 = PI * 0.05 * 0.05 / 4.0;
const B: f64 = PI * (0.05 * 0.05 - 0.028 * 0.028) / 4.0;
const STROKE: f64 = 0.3;

pub fn smooth(x: f64) -> f64 {
    let x = x.clamp(0.0, 1.0);
    x * x * (3.0 - 2.0 * x)
}

/// Share of a port with a cushion of 20 mm that leaves 2 %, whose check valve opens within 1 bar.
fn cushion(distance: f64, inwards: f64) -> f64 {
    let left = 0.02 + 0.98 * smooth(distance / 0.02);
    left + (1.0 - left) * smooth(inwards / BAR)
}

/// The curve of Stribeck with 150 N at rest and 100 N of a slow piston
pub fn friction(v: f64) -> f64 {
    let x = v / (2.0_f64.sqrt() * 5e-3);
    (2.0 * E).sqrt() * 50.0 * x * (-x * x).exp() + 100.0 * (v / 5e-4).tanh() + 200.0 * v
}

/// Position, speed and both pressures of a cylinder that moves 500 kg, with 40 bar at A
/// through an opening of 20 mm^2 and the air at B.
fn rates(&[x, v, a, b]: &[f64; 4]) -> [f64; 4] {
    let port =
        |from: f64, to: f64, distance: f64| cushion(distance, from - to) * opening(50e-6, from, to);
    let into_a = port(ATM + 40.0 * BAR, a, x);
    let into_b = port(ATM, b, STROKE - x);
    let rise = |into: f64, p: f64, space: f64, growth: f64| {
        (into - density(p) * growth) / (space * slope(p))
    };
    let force = (a - ATM) * A - (b - ATM) * B - friction(v);
    [
        v,
        force / 500.0,
        rise(into_a, a, 30e-6 + A * x, A * v),
        rise(into_b, b, 30e-6 + B * (STROKE - x), -B * v),
    ]
}

#[test]
fn a_cylinder_drives_a_mass_into_its_cushion() {
    let mut run = Flows::new(
        "components
           oil = F.liquids.oil;
           tank = I.reservoir;
           supply = I.reservoir(p0 = {4101325, 'Pa'});
           x = F.cylinders.cylinder;
           load = MT.mass(mass = {500, 'kg'});
         end
         connections
           connect(oil.A, tank.A, x.B); connect(supply.A, x.A);
           connect(x.R, load.M); connect(x.C, *);
         end",
        &["x.body.a", "x.body.b"],
    );
    let mut state = [0.0, 0.0, ATM, ATM];
    let (mut fastest, mut braked) = (0.0_f64, 0.0_f64);
    // At rest the port is steep, so the steps are short.
    let h = 2e-6;
    let mut count = 0_u32;
    for k in 1..=60 {
        while f64::from(count) * h < f64::from(k) * 5e-3 - h / 2.0 {
            step(&mut state, h, rates);
            count += 1;
        }
        if state[0] > STROKE - 2e-4 {
            break;
        }
        run.to(f64::from(k) * 5e-3);
        assert!((run.value("x.x") - state[0]).abs() < 1e-6, "{} {state:?}", run.value("x.x"));
        assert!((run.value("load.v") - state[1]).abs() < 1e-4, "{} {state:?}", run.value("load.v"));
        fastest = fastest.max(state[1]);
        braked = state[1];
    }
    assert!(fastest > 0.4 && braked < 0.25 * fastest, "{fastest} {braked}");
    // The mass and the friction take mechanical energy, not liquid.
    run.closes(&["tank", "supply", "load", "x.rub"], 1e-6);
}

#[test]
fn a_piston_leaks() {
    let run = &mut bench(
        "components
           oil = F.liquids.oil;
           tank = I.reservoir;
           supply = I.reservoir(p0 = {10101325, 'Pa'});
           x = F.cylinders.cylinder(leak = {0.02, 'ml/(s*bar)'}, x_start = {0.15, 'm'}, p_A_start = {100, 'bar'});
         end
         connections
           connect(oil.A, tank.A, x.B); connect(supply.A, x.A);
           connect(x.R, x.C, *);
         end",
    );
    run.to(1.0);
    // 2 ml/s at 100 bar; the ports lose nothing worth mentioning.
    near(run.value("x.gap.mdot"), 2e-6 * density(ATM + 50.0 * BAR), 1e-4);
}

#[test]
fn a_rod_that_sticks_does_not_creep() {
    // 140 N are less than the friction at rest.
    let mut run = bench(
        "components
           oil = F.liquids.oil;
           tank = I.reservoir;
           x = F.cylinders.cylinder(model = foundation.enum.friction_model.modechart, x_start = {0.1, 'm'});
           load = MT.mass(mass = {10, 'kg'});
           push = MS.constant_force(f0 = {140, 'N'});
         end
         connections
           connect(oil.A, tank.A, x.A, x.B);
           connect(x.R, load.M, push.R); connect(x.C, push.C, *);
         end",
    );
    run.to(10.0).is("x.x", 0.1, 1e-9);
}
