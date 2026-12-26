//! The clamping cycle against a separate integration of its equations.

use std::f64::consts::PI;

use rustscape::solver::Settings;

use crate::bench::Bench;
use crate::cylinders::smooth;
use crate::pneumatics::iso;
use crate::{ATM, BAR, PACK, full, step};

const R: f64 = 287.117;
const CP: f64 = 1004.7;
const ROOM: f64 = 293.15;
const A: f64 = PI * 0.04 * 0.04 / 4.0;
const B: f64 = PI * (0.04 * 0.04 - 0.016 * 0.016) / 4.0;
const STROKE: f64 = 0.1;

const VALVE: (f64, f64) = (2.5, 0.35);
const SCREW: (f64, f64) = (0.2, 0.3);
const PORT: (f64, f64) = (2.5, 0.4);

/// The pressure behind an opening through which a flow goes, if it can be so large. The law
/// of ISO 6358 turned round.
fn behind((c, b): (f64, f64), p: f64, flow: f64) -> Option<f64> {
    let used = flow / (c * 1e-8 * 1.185 * p);
    (used < 1.0).then(|| p * (b + (1.0 - b) * (1.0 - used * used).sqrt()))
}

/// The same for an opening of which a check valve opens more: `share` of it is open at a
/// pressure difference, and all from 0.1 bar on.
fn beyond((c, b): (f64, f64), p: f64, flow: f64, share: impl Fn(f64) -> f64) -> Option<f64> {
    let wide = behind((c, b), p, flow)?;
    if p - wide >= 0.1 * BAR || share(0.0) >= 1.0 {
        return Some(wide);
    }
    let (mut low, mut high) = (0.0, 0.1 * BAR);
    for _ in 0..40 {
        let d = f64::midpoint(low, high);
        if share(d) * iso(c, b, p, p - d) < flow { low = d } else { high = d }
    }
    Some(p - high)
}

/// The largest flow that all openings in a row pass until `to`.
fn largest(to: f64, end: impl Fn(f64) -> Option<f64>) -> f64 {
    let (mut low, mut high) = (0.0, 0.05);
    for _ in 0..45 {
        let flow = f64::midpoint(low, high);
        if end(flow).is_some_and(|p| p > to) { low = flow } else { high = flow }
    }
    low
}

/// Open share of the port before the piston is at its end, for gas that leaves
fn cushion(distance: f64) -> f64 {
    0.02 + 0.98 * smooth(distance / 0.015)
}

/// Mass and enthalpy flow into a chamber at `p` and `t`, from a line at `supply` and `warm`
/// through the open share `on` of the valve, or out to the room through the share `off`.
fn fill(p: f64, t: f64, on: f64, off: f64, supply: (f64, f64), distance: f64) -> (f64, f64) {
    let left = cushion(distance);
    let port = |d: f64| left + (1.0 - left) * smooth(d / (0.1 * BAR));
    let valve = |share: f64| (VALVE.0 * share, VALVE.1);
    let into = |share: f64, (from, warm): (f64, f64)| {
        if share <= 0.0 || from <= p {
            return (0.0, 0.0);
        }
        // The check valve of 1.2 l/(s*bar) opens from 0.02 to 0.1 bar.
        let check = |d: f64| (0.2 + 1.2 * smooth((d / BAR - 0.02) / 0.08)) / 1.4;
        let flow = largest(p, |flow| {
            let line = behind(valve(share), from, flow)?;
            beyond(PORT, beyond((1.4, 0.3), line, flow, check)?, flow, port)
        });
        let mass = flow * (ROOM / warm).sqrt();
        (mass, mass * CP * warm)
    };
    let out = |share: f64, to: f64| {
        if share <= 0.0 || p <= to {
            return (0.0, 0.0);
        }
        let flow = largest(to, |flow| {
            let line = behind(SCREW, behind((PORT.0 * left, PORT.1), p, flow)?, flow)?;
            behind(valve(share), line, flow)
        });
        let mass = flow * (ROOM / t).sqrt();
        (-mass, -mass * CP * t)
    };
    let all = [into(on, supply), out(on, supply.0), into(off, (ATM, ROOM)), out(off, ATM)];
    all.iter().fold((0.0, 0.0), |sum, one| (sum.0 + one.0, sum.1 + one.1))
}

/// A stop that a body enters, with the depth over which its force is blended in
fn stop(depth: f64, rate: f64, stiffness: f64, damping: f64) -> f64 {
    if depth > 0.0 { smooth(depth / 1e-4) * (stiffness * depth + damping * rate) } else { 0.0 }
}

fn work_force(x: f64, v: f64) -> f64 {
    stop(x - 0.08, v, 2e6, 2000.0)
}

/// Pressure and temperature of a mass of air with an internal energy. The enthalpy is
/// cp T here, not that of the library, which has another zero.
fn state(mass: f64, energy: f64, volume: f64) -> (f64, f64) {
    let t = energy / (mass * (CP - R));
    (mass * R * t / volume, t)
}

const STORE: f64 = 0.5e-3;

fn spaces(x: f64) -> (f64, f64) {
    (15e-6 + A * x, 15e-6 + B * (STROKE - x))
}

/// Mass and energy of the store and of both chambers; positions of the spool and of the two
/// poppets of the regulator; position and speed of the rod.
fn rates(s: &[f64; 12], command: f64) -> [f64; 12] {
    let [m, u, ma, ua, mb, ub, spool, rate, closed, relief, x, v] = *s;
    let (va, vb) = spaces(x);
    let line = state(m, u, STORE);
    let (a, b) = (state(ma, ua, va), state(mb, ub, vb));

    let w = 2.0 * PI * 30.0;
    let wanted = (w * (command - spool) / 2.0).clamp(-1.0 / 0.015, 1.0 / 0.015);
    let place = 2.0 * spool.clamp(0.0, 1.0) - 1.0;
    let ahead = ((place - 0.1) / 0.9).clamp(0.0, 1.0);
    let back = ((-place - 0.1) / 0.9).clamp(0.0, 1.0);

    let into_a = fill(a.0, a.1, ahead, back, line, x);
    let into_b = fill(b.0, b.1, back, ahead, line, STROKE - x);
    let fed = (1.0 - closed) * iso(5.0, 0.3, 8.0 * BAR, line.0);
    let blown = relief * iso(0.3, 0.3, line.0, ATM) * (ROOM / line.1).sqrt();
    // What enters a chamber comes from the line if its way to the line is open.
    let from = |share: f64, flow: (f64, f64)| if share > 0.0 { flow } else { (0.0, 0.0) };
    let (one, two) = (from(ahead, into_a), from(back, into_b));

    let over = (line.0 - ATM) / BAR;
    let slow = v / (2.0_f64.sqrt() * 5e-3);
    let rub = (2.0 * std::f64::consts::E).sqrt() * 15.0 * slow * (-slow * slow).exp()
        + 25.0 * (v / 5e-4).tanh()
        + 60.0 * v;
    let ends = work_force(x, v) - stop(-x, -v, 1e7, 1e4);
    let push = (a.0 - ATM) * A - (b.0 - ATM) * B - rub - ends;
    [
        fed - blown - one.0 - two.0,
        fed * CP * ROOM - blown * CP * line.1 - one.1 - two.1,
        into_a.0,
        into_a.1 + (ROOM - a.1) / 2.0 - a.0 * A * v,
        into_b.0,
        into_b.1 + (ROOM - b.1) / 2.0 + b.0 * B * v,
        rate,
        2.0 * w * (wanted - rate),
        ((over - 4.0).clamp(0.0, 1.0) - closed) / 0.01,
        ((over - 5.2).clamp(0.0, 1.0) - relief) / 0.01,
        v,
        push / 2.0,
    ]
}

fn start(p: f64, volume: f64) -> [f64; 2] {
    let mass = p * volume / (R * ROOM);
    [mass, mass * (CP - R) * ROOM]
}

/// The separate calculation has the smooth friction.
#[test]
fn a_clamping_cycle_agrees_with_a_separate_calculation() {
    let settings =
        Settings { relative_tolerance: 1e-6, absolute_tolerance: 1e-8, ..Settings::default() };
    let circuit = "components
           u = SS.pulse_train(t_width = {0.7, 's'}, t_period = {3, 's'}, t_delay = {0.1, 's'});
           x = F.systems.clamping_cycle(friction = foundation.enum.friction_model.smooth);
         end
         connections
           connect(u.y, x.u);
         end";
    let mut run = Bench::with(PACK, &full(circuit), settings, &[]);
    let (va, vb) = spaces(0.0);
    let ([m, u], [ma, ua], [mb, ub]) =
        (start(ATM + 4.5 * BAR, STORE), start(ATM, va), start(ATM, vb));
    let mut s = [m, u, ma, ua, mb, ub, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0];
    // The workpiece and the friction at rest are stiff, so the steps are short.
    let h = 2e-5;
    let mut most = [0.0_f64; 4];
    let mut strongest = 0.0_f64;
    for k in 0..75_000_u32 {
        let time = f64::from(k) * h;
        let command = if (0.1 - h / 2.0..0.8 - h / 2.0).contains(&time) { 1.0 } else { 0.0 };
        step(&mut s, h, |s| rates(s, command));
        if (k + 1) % 500 != 0 {
            continue;
        }
        run.to(f64::from(k + 1) * h);
        let (x, v) = (s[10], s[11]);
        let (va, vb) = spaces(x);
        let force = work_force(x, v);
        strongest = strongest.max(force);
        let errors = [
            (run.value("x.x") - x).abs() / STROKE,
            (run.value("x.cylinder.body.a.p") - state(s[2], s[3], va).0).abs() / (5.0 * BAR),
            (run.value("x.cylinder.body.b.p") - state(s[4], s[5], vb).0).abs() / (5.0 * BAR),
            (run.value("x.store.p") - state(s[0], s[1], STORE).0).abs() / (5.0 * BAR),
        ];
        for (most, error) in most.iter_mut().zip(errors) {
            *most = most.max(error);
        }
        if std::env::var("SHOW").is_ok() {
            println!(
                "{:.3} {x:.5} {:.5} {force:.1} {:.1} {errors:.5?}",
                time + h,
                run.value("x.x"),
                run.value("x.force")
            );
        }
        if force > 100.0 {
            assert!((run.value("x.force") - force).abs() < 5.0, "{force}");
        }
    }
    assert!(most.iter().all(|error| *error < 5e-3), "{most:?}");
    assert!(strongest > 500.0, "{strongest}");
}
