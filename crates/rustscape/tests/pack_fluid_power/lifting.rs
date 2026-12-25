//! The lifting circuit: its speed against a chain of openings, the load at rest, and the
//! balance of work, heat and stored energy.

use std::f64::consts::PI;

use rustscape::solver::Settings;

use crate::bench::Bench;
use crate::cylinders::friction;
use crate::oil::{density, opening, work};
use crate::{ATM, BAR, G, PACK, full, near, root};

const A: f64 = PI * 0.05 * 0.05 / 4.0;
const B: f64 = PI * (0.05 * 0.05 - 0.028 * 0.028) / 4.0;
const STROKE: f64 = 0.6;

/// Up for a second, still for a second, down for half a second, and still again.
const CIRCUIT: &str = "components
       command = SS.time_table(t_table = {[0, 0.1, 0.15, 1.15, 1.2, 2.2, 2.25, 2.75, 2.8, 4], 's'}, ...
           y_table = [0, 0, 1, 1, 0, 0, -1, -1, 0, 0]);
       x = F.systems.lifting_circuit;
       given = foundation.signal.continuous.integrator;
       lost = foundation.signal.continuous.integrator;
     end
     connections
       connect(command.y, x.u); connect(x.work_in, given.u); connect(x.heat, lost.u);
     end";

/// Energy in the liquid of a chamber, relative to liquid at the pressure of the air: its mass
/// times the work of the pressure, less the work on the air around.
fn stored(p: f64, volume: f64) -> f64 {
    density(p) * volume * work(ATM, p) - (p - ATM) * volume
}

/// Energy of the load, the liquid and the tank.
fn energy(run: &Bench) -> f64 {
    let x = run.value("x.x");
    let v = run.value("x.weight.v");
    let (level, bottom) = (run.value("x.tank.level"), run.value("x.tank.p"));
    1000.0 * (G * x + v * v / 2.0)
        + stored(run.value("x.supply.p"), 0.5e-3)
        + stored(run.value("x.line_A.p"), 0.1e-3)
        + stored(run.value("x.line_B.p"), 0.1e-3)
        + stored(run.value("x.cylinder.body.a.p"), 30e-6 + A * x)
        + stored(run.value("x.cylinder.body.b.p"), 30e-6 + B * (STROKE - x))
        + density(bottom) * G * 0.12 * level * level / 2.0
}

/// The pressure in front of an opening through which a mass flow goes.
fn before(area: f64, behind: f64, flow: f64) -> f64 {
    root(behind, behind + 300.0 * BAR, |p| opening(area, p, behind) - flow)
}

/// The steady speed of the load, at which pump and cylinder agree about the flow.
fn speed(tank: f64) -> f64 {
    let turned = 1500.0 * PI / 30.0 * 16e-6 / (2.0 * PI);
    let excess = |v: f64| {
        // From the tank back to the rod side: filter, valve and port
        let mut b = ATM;
        for _ in 0..20 {
            let flow = density(b) * B * v;
            let share = flow / density(tank) / 1e-3;
            let filter = 0.4 * BAR * (0.7 * share + 0.3 * share * share);
            b = before(50e-6, before(12e-6, tank + filter, flow), flow);
        }
        let a = ATM + (1000.0 * G + friction(v) + (b - ATM) * B) / A;
        let flow = density(a) * A * v;
        // From the piston side to the pump: port, counterbalance valve and valve
        let supply = before(12e-6, before(15e-6, before(50e-6, a, flow), flow), flow);
        let mean = density(f64::midpoint(supply, tank));
        let dp = supply - tank;
        let share = ((110.0 * BAR - dp) / (10.0 * BAR)).clamp(0.0, 1.0);
        let leak = 0.05 * turned * dp / (200.0 * BAR) * 870.0 / mean;
        mean * (share * turned - leak) - flow
    };
    root(0.01, 0.4, excess)
}

#[test]
fn a_lifting_circuit_lifts_holds_and_balances_its_energy() {
    let settings =
        Settings { relative_tolerance: 1e-5, absolute_tolerance: 1e-7, ..Settings::default() };
    let mut run = Bench::with(PACK, &full(CIRCUIT), settings, &[]);
    run.to(1e-6);
    let start = energy(&run) - run.value("given.y") + run.value("lost.y");
    let balanced = |run: &Bench| {
        let now = energy(run) - run.value("given.y") + run.value("lost.y");
        // Relative to the work that went in
        let missing = (now - start).abs() / run.value("given.y");
        assert!(missing < 2e-3, "{missing} at {} s", run.run.time());
    };
    run.to(1.1);
    near(run.value("x.weight.v"), speed(run.value("x.tank.p")), 2e-3);
    balanced(&run);
    // At rest, the counterbalance valve holds the weight, less the friction at most.
    run.to(1.8);
    let height = run.value("x.x");
    assert!(height > 0.2, "{height}");
    let held =
        (run.value("x.cylinder.body.a.p") - ATM) * A - (run.value("x.cylinder.body.b.p") - ATM) * B;
    assert!((held - 1000.0 * G).abs() < 150.0, "{held}");
    run.to(2.2).is("x.x", height, 1e-5);
    balanced(&run);
    run.to(3.6);
    assert!(run.value("x.x") < height - 0.1);
    balanced(&run);
    // Most of the work became heat.
    let (given, lost) = (run.value("given.y"), run.value("lost.y"));
    assert!(lost > 0.5 * given && lost < given, "{lost} of {given}");
}
