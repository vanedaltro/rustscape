//! Faults of bearings, belts, clutches, brakes and gears against closed forms.

use std::f64::consts::PI;

use crate::faulty::{Case, case, check_package};

const IMPORTS: &str = "import foundation.electrical.elements.*;
import foundation.electrical.sources.*;
import foundation.mechanical.rotational.inertia;
import foundation.mechanical.sources.constant_angular_velocity;
import foundation.signal.sources.*;";

/// A part between two shafts whose speeds are given in rad/s.
fn driven(fault: &str, part: &str, speeds: [f64; 2], extra: [&str; 2], stop: f64) -> Case {
    let choice = fault.split_once(':').unwrap();
    let (first, second) = if part.contains("belts") { ("A", "B") } else { ("R", "C") };
    case(
        &format!("driveline.{}", choice.0),
        &format!(
            "a = constant_angular_velocity(w0 = {{{}, 'rad/s'}}); b = constant_angular_velocity(w0 = {{{}, 'rad/s'}});
             still = foundation.mechanical.rotational.reference; x = driveline.{part}; {}",
            speeds[0], speeds[1], extra[0]
        ),
        &format!("still.W a.C b.C; a.R x.{first}; b.R x.{second}; {}", extra[1]),
        choice.1,
        stop,
    )
}

fn pairs() -> Vec<Case> {
    // The usual formula for rolling bearings: 1e-10 f0 (nu n)^(2/3) d^3 in N m, with
    // mm and 1/min, and 5e-4 (P/C0)^0.55 P d.
    let churning = 2e-10 * (110.0 * 100.0 * 30.0 / PI).powf(2.0 / 3.0) * 38.5_f64.powi(3);
    let bearing = churning + 5e-4 * (500.0_f64 / 7800.0).powf(0.55) * 500.0 * 0.0385;
    // Tension of a belt on the smaller wheel, and the torque that a force of 1 kN gives
    // a cone with rings between 90 mm and 110 mm.
    let wrap = PI - 2.0 * f64::asin(0.05 / 0.4);
    let grip = f64::tanh(0.4 * wrap / (2.0 * 19.0_f64.to_radians().sin()));
    let slack = 2.0 * (300.0 * 0.3 - 0.1 * 4.5 * 4.5) * grip;
    let (outer, inner) = (0.11_f64, 0.09_f64);
    let arm = 2.0 / 3.0 * (outer.powi(3) - inner.powi(3)) / (outer.powi(2) - inner.powi(2));
    let cone = 1000.0 / 12.5_f64.to_radians().sin() * arm;
    let press = "hand = ramp(slope = {-20, 'bar/s'}, start = {50, 'bar'});";
    let pedal = "hand = ramp(slope = {-0.2, '1/s'}, start = 1);";
    let push = "hand = constant(c = {1000, 'N'});";
    let steady = "hand = constant(c = {50, 'bar'});";
    let on = "hand = constant(c = 1);";
    vec![
        driven("bearings.rolling_bearing.worn:x.worn(from = 1 s)", "bearings.rolling_bearing", [100.0, 0.0], ["", ""], 2.0)
            .is("x.t", 5.0 * bearing, 1e-9),
        driven("bearings.rolling_bearing.seized:x.seized(from = 1 s, torque = 7 N*m)", "bearings.rolling_bearing", [100.0, 0.0], ["", ""], 2.0)
            .is("x.t", 7.0 + bearing, 1e-9),
        // 50 N*m stop 1 kg*m^2 with 10 rad/s within 0.2 s.
        case(
            "driveline.bearings.rolling_bearing.seized",
            "disc = inertia(inertia = {1, 'kg*m^2'}, w.value = {10, 'rad/s'}); x = driveline.bearings.rolling_bearing;
             still = foundation.mechanical.rotational.reference;",
            "disc.I x.R; x.C still.W",
            "x.seized(from = 1 s)",
            1.5,
        )
        .is("disc.w", 0.0, 1e-7),
        driven("belts.belt_drive.torn:x.torn(from = 1 s)", "belts.belt_drive", [100.0, 40.0], ["", ""], 2.0)
            .is("x.t_A", 0.0, 0.0)
            .is("x.heat", 0.0, 0.0),
        driven("belts.belt_drive.slack:x.slack(from = 1 s)", "belts.belt_drive", [100.0, 40.0], ["", ""], 2.0)
            .is("x.t_A", 0.05 * slack, 1e-9)
            .is("x.t_B", -0.1 * slack, 1e-9),
        driven("belts.toothed_belt.torn:x.torn(from = 1 s)", "belts.toothed_belt", [10.0, 4.99], ["", ""], 2.0)
            .is("x.t_A", 0.0, 0.0)
            .is("x.t_B", 0.0, 0.0)
            .stores("x", 0.0, 1e-9),
        driven("belts.chain.torn:x.torn(from = 2 s)", "belts.chain", [10.0, 4.9], ["", ""], 3.0)
            .is("x.t_A", 0.0, 0.0)
            .is("x.t_B", 0.0, 0.0)
            .stores("x", 0.0, 1e-9),
        driven("couplings.flexible_coupling.torn:x.torn(from = 1 s)", "couplings.flexible_coupling", [10.01, 10.0], ["", ""], 2.0)
            .is("x.t", 1e-8, 1e-15)
            .stores("x", 0.0, 1e-9),
        // Two linings with 20 cm^2 at 12 cm: 0.4 of the friction, and then what 40 bar give.
        driven("brakes.disk_brake.slipping:x.slipping(from = 1 s)", "brakes.disk_brake", [100.0, 0.0], [steady, "hand.y x.p"], 2.0)
            .is("x.t", 0.4 * 2.0 * 0.4 * 50e5 * 20e-4 * 0.12, 1e-9),
        driven("brakes.disk_brake.stuck:x.stuck(from = 0.5 s)", "brakes.disk_brake", [100.0, 0.0], [press, "hand.y x.p"], 1.0)
            .is("x.t", 2.0 * 0.4 * 40e5 * 20e-4 * 0.12, 1e-6),
        driven("clutches.cone_clutch.slipping:x.slipping(from = 1 s, share = 0.5, growth = 2 s)", "clutches.cone_clutch", [100.0, 90.0], [push, "hand.y x.F"], 2.0)
            .is("x.t", 0.75 * 0.3 * cone, 1e-6),
        driven("clutches.disk_clutch.slipping:x.slipping(from = 1 s)", "clutches.disk_clutch", [100.0, 90.0], [on, "hand.y x.u"], 2.0)
            .is("x.t", 0.4 * 240.0, 1e-9),
        driven("clutches.disk_clutch.stuck:x.stuck(from = 0.5 s)", "clutches.disk_clutch", [100.0, 90.0], [pedal, "hand.y x.u"], 1.0)
            .is("x.t", 0.9 * 240.0, 1e-6),
    ]
}

/// A gear 3 to 1 that turns a disc with a brake of 0.05 N*m*s/rad at 10 rad/s.
fn gear(friction: &str, fault: &str, choice: &str, stop: f64) -> Case {
    let gear = format!("simple_gear(friction = foundation.enum.friction_model.{friction})");
    case(
        &format!("driveline.gears.simple_gear.{fault}"),
        &"a = constant_angular_velocity(w0 = {30, 'rad/s'}); still = foundation.mechanical.rotational.reference;
         x = driveline.gears.simple_gear; disc = inertia(w.value = {10, 'rad/s'});
         drag = foundation.mechanical.rotational.damper(D = {0.05, 'N*m*s/rad'});"
            .replace("simple_gear", &gear),
        "still.W a.C drag.C; a.R x.S; x.O disc.I; disc.J drag.R",
        choice,
        stop,
    )
}

fn cases() -> Vec<Case> {
    let mut cases = pairs();
    for friction in ["smooth", "modechart"] {
        let broken = "x.broken(from = 1 s, loose = 1e-10 N*m*s/rad)";
        let left = 10.0 * f64::exp(-1.0);
        cases.push(gear(friction, "broken", broken, 1.2).is("disc.w", left, 1e-6));
        let torque = 0.5 / (3.0 * 0.98 * 0.9);
        let worn = gear(friction, "worn", "x.worn(from = 1 s)", 2.0);
        cases.push(worn.is("x.t_S", torque, 1e-8));
    }
    cases
}

#[test]
fn faults_of_drive_parts_do_what_they_say() {
    check_package("driveline", "", IMPORTS, &cases());
}
