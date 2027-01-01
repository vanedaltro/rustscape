//! Drives in which a part fails: what is left of the thrust, against calculations that do not use the models.

use std::f64::consts::PI;

use rustscape::session::Simulation;

use crate::faulty::{Case, case};
use crate::flights::{
    Cells, DIAMETER, R_ON, SEA, backwards, close, forwards, hover_time, open, propeller,
    quadcopter, resistance, root, running, sheet, to, try_open, value, warnings,
};
use crate::steps::Steps;

/// Share of thrust and power that a propeller with two blades keeps if one of them has lost its outer half.
const LEFT: f64 = 1.0 - 0.875 / 2.0;

/// The faults of controllers, cells and propellers alone, for the list of all faults of the package.
pub fn cases() -> Vec<Case> {
    // A motor that is held at 600 rad/s and does not warm up, at a controller and 14.8 V.
    let drive = |fault: &str, choice: &str| {
        case(
            &format!("propulsion.controllers.controller_base.{fault}"),
            "s = foundation.electrical.sources.dc_voltage(v0 = {14.8, 'V'}); g = foundation.electrical.elements.reference;
             u = foundation.signal.sources.constant(c = 0.5); x = propulsion.controllers.speed_controller(throttle_start = 0.5);
             m = propulsion.motors.brushless(C_winding = {1e6, 'J/K'}, w_start = {600, 'rad/s'});
             a = foundation.mechanical.sources.constant_angular_velocity(w0 = {600, 'rad/s'});
             f = foundation.mechanical.rotational.reference; zero = foundation.thermal.elements.reference;
             air = foundation.thermal.sources.constant_temperature(T0 = {298.15, 'K'});",
            "s.p x.p; s.n x.n g.V; u.y x.throttle; x.s m.s; m.h x.h; a.R m.R; a.C m.C f.W; x.H m.H air.B; air.A zero.H",
            choice,
            0.3,
        )
    };
    // The same motor, whose torque is 0.01048 V s for each ampere.
    let motor = Steps {
        l: 12.5e-6,
        r: resistance(298.15) / 2.0 + R_ON,
        w: 600.0,
        pairs: 7.0,
        e: 0.010_48 * 600.0,
    };
    let current = motor.at(0.6 * 14.8, 14.8).torque;
    let (push, w_2) = (SEA * (600.0 / (2.0 * PI)).powi(2) * DIAMETER.powi(4), 600.0 * 600.0);
    let cells = "x = propulsion.batteries.polymer_cell(capacity = {4, 'A*hr'}, soc_points = [0, 1], \
         ocv = {[3, 4], 'V'}, entropy = {[0, 0], 'mV/K'}, resistance_factors = [1, 1], resistance = {5, 'mOhm'}, \
         specific_heat = {1e12, 'J/(kg*K)'});
         load = foundation.electrical.sources.dc_current(i0 = {20, 'A'}); ground = foundation.electrical.elements.reference;
         air = foundation.thermal.sources.constant_temperature(T0 = {298.15, 'K'}); zero = foundation.thermal.elements.reference;";
    // 200 C leave the whole cell and 1800 C the one with 7200 C, which is empty at 3.3 V + 20 A 10 mOhm.
    let soc = 1.0 - 200.0 / 14_400.0 - 1800.0 / 7200.0;
    vec![
        drive("stuck", "x.stuck(from = 10 ms, at = 0.6)").is("m.current", current, 0.01 * current),
        drive("off", "x.off(from = 10 ms)").is("m.current", 0.0, 1e-3).is("x.limit", 5.0, 0.0),
        // With sine waves, the motor is a part of the drive.
        case(
            "propulsion.controllers.controller_base.off",
            "s = foundation.electrical.sources.dc_voltage(v0 = {14.8, 'V'}); g = foundation.electrical.elements.reference;
             u = foundation.signal.sources.constant(c = 0.7);
             x = propulsion.controllers.sine_drive(throttle_start = 0.7, w_start = {600, 'rad/s'});
             a = foundation.mechanical.sources.constant_angular_velocity(w0 = {600, 'rad/s'});
             f = foundation.mechanical.rotational.reference; zero = foundation.thermal.elements.reference;
             air = foundation.thermal.sources.constant_temperature(T0 = {298.15, 'K'});",
            "s.p x.p; s.n x.n g.V; u.y x.throttle; a.R x.R; a.C x.C f.W; x.H x.M air.B; air.A zero.H",
            "x.off(from = 10 ms)",
            0.1,
        )
        .is("x.current", 0.0, 1e-3)
        .is("x.limit", 5.0, 0.0),
        case(
            "propulsion.air.propeller.broken_blade",
            "a = foundation.mechanical.sources.constant_angular_velocity(w0 = {600, 'rad/s'}); x = propulsion.air.propeller;
             f = foundation.mechanical.rotational.reference; mount = foundation.mechanical.translational.reference;",
            "a.R x.A; a.C f.W; x.P mount.V",
            "x.broken_blade(from = 10 ms, blades = 3, left = 0.5, blade_mass = 6 g)",
            0.1,
        )
        // One of three blades gives 0.5^3 of its share.
        .is("x.thrust", 0.11 * push * 2.125 / 3.0, 1e-4)
        .is("x.torque", 0.045 * push * DIAMETER / (2.0 * PI) * 2.125 / 3.0, 1e-6)
        // 3 g are missing, with their centre at three quarters of the radius.
        .is("x.shake", 3e-3 * 0.75 * DIAMETER / 2.0 * w_2, 1e-6),
        case(
            "propulsion.batteries.polymer_cell.weak",
            cells,
            "x.p load.p; x.n load.n ground.V; x.H air.B; air.A zero.H",
            "x.weak(from = 10 s, left = 0.5, factor = 2)",
            100.0,
        )
        .is("x.soc", soc, 1e-7)
        .is("x.usable", 7200.0 * (soc - 0.5), 1e-2),
    ]
}

const HOVER: &str = "times = {[0, 2], 's'}, thrust_points = {[14.7, 14.7], 'N'}";

/// Inertia of the default motor with its propeller. The rotor has 7 % of the mass of the motor times the square of its diameter.
fn inertia() -> f64 {
    let diameter = 0.028 * f64::powf(60.0 / 55.0, 1.0 / 3.0);
    5e-5 + 0.07 * 0.06 * diameter * diameter
}

/// What the account leaves open is the energy of the rotors `drives`, each of which counts `count` times.
#[track_caller]
fn closes(run: &Simulation, craft: &str, drives: &[&str], count: f64) {
    let (cells, open) =
        (value(run, &format!("{craft}.E_cells")), value(run, &format!("{craft}.E_open")));
    let squares: f64 =
        drives.iter().map(|drive| value(run, &format!("{craft}.{drive}.w")).powi(2)).sum();
    let missing = open - count * inertia() * squares / 2.0;
    println!(
        "{craft}: {:.1e} of {cells} J are open, and {:.1e} without the rotors",
        open / cells,
        missing / cells
    );
    assert!(missing.abs() < 1e-4 * cells, "{missing} of {cells} J");
    let report = run.energy().unwrap();
    assert!(report.imbalance().abs() < 1e-4 * cells, "{report}");
}

/// The other three drives go on, and the failed one gives what its controller or its propeller still allows.
#[test]
fn one_of_four_drives_fails() {
    let text = quadcopter(HOVER, "separate = true, soc_start = 0.9");
    let each = 14.7 / 4.0;
    let fly = |fault: &str| {
        let mut run = open(&text, &[&format!("quad.drive(2).{fault}(from = 60 s)")], 120.0);
        to(&mut run, 120.0);
        closes(&run, "quad", &["drive(1)", "drive(2)", "drive(3)", "drive(4)"], 1.0);
        run
    };
    let volts = |run: &Simulation, drive: u32| {
        let current =
            value(run, &format!("quad.drive({drive}).power")) / value(run, "quad.voltage");
        value(run, "quad.voltage") - 3e-3 * current
    };

    let off = fly("controller.off");
    close("thrust without a controller", value(&off, "quad.thrust"), 3.0 * each, 1e-3);
    close("missing", value(&off, "quad.missing"), each, 1e-3);
    assert!(value(&off, "quad.drive(2).power").abs() < 0.01);

    let stuck = fly("controller.stuck");
    let separate =
        forwards(0.5, 0.0, SEA, volts(&stuck, 2), value(&stuck, "quad.drive(2).T_motor"));
    close("thrust at half throttle", value(&stuck, "quad.drive(2).thrust"), separate.thrust, 5e-3);
    close("its power", value(&stuck, "quad.drive(2).power"), separate.power, 5e-3);
    close("thrust of the others", value(&stuck, "quad.drive(3).thrust"), each, 1e-3);

    // The control holds the thrust with more speed. Less thrust and power at a speed are the same as thinner air.
    let broken = fly("propeller.broken_blade");
    let separate = backwards(each, 0.0, LEFT * SEA, volts(&broken, 2), 288.15, true);
    close("thrust with a broken blade", value(&broken, "quad.drive(2).thrust"), each, 1e-3);
    close("speed with it", value(&broken, "quad.drive(2).w"), separate.w, 2e-3);
    close("power with it", value(&broken, "quad.drive(2).power"), separate.power, 0.01);
    let shake = 2e-3 * 0.75 * DIAMETER / 2.0 * separate.w * separate.w;
    close("its shaking force", value(&broken, "quad.drive(2).propeller.shake"), shake, 5e-3);
}

/// At the same throttle, a broken blade costs thrust and power.
#[test]
fn a_broken_blade_gives_less_at_the_same_throttle() {
    let flight = "times = {[0, 2], 's'}, thrust_points = {[0, 0], 'N'}, throttle_points = [0, 0.6]";
    let text = quadcopter(flight, "follows = propulsion.drives.goal.throttle, soc_start = 0.9");
    let [whole, broken] = [vec![], vec!["quad.drive.propeller.broken_blade"]]
        .map(|faults| {
            let mut run = open(&text, &faults, 120.0);
            to(&mut run, 120.0);
            closes(&run, "quad", &["drive"], 4.0);
            (run, if faults.is_empty() { 1.0 } else { LEFT })
        })
        .map(|(run, share)| {
            let volts = value(&run, "quad.voltage") - 3e-3 * value(&run, "quad.current") / 4.0;
            let separate = forwards(0.6, 0.0, share * SEA, volts, value(&run, "quad.T_motor"));
            close("thrust", value(&run, "quad.thrust"), 4.0 * separate.thrust, 5e-3);
            close("power", value(&run, "quad.drive.power"), 4.0 * separate.power, 5e-3);
            (value(&run, "quad.thrust"), value(&run, "quad.drive.power"))
        });
    println!(
        "{} of the thrust and {} of the power are left",
        broken.0 / whole.0,
        broken.1 / whole.1
    );
    assert!(broken.0 < 0.8 * whole.0 && broken.1 < 0.8 * whole.1);
}

#[test]
fn a_weak_cell_ends_the_flight_earlier() {
    let mut cells = Cells::full(1.0);
    (cells.capacity[2], cells.factor[2]) = (0.8 * 18_000.0, 1.5);
    let (time, _) = hover_time(&mut cells, 14.7);
    let (healthy, _) = hover_time(&mut Cells::full(1.0), 14.7);
    let text = quadcopter(HOVER, "separate_cells = true");
    let mut run = open(&text, &["quad.pack.cell(3).weak"], 1400.0);
    to(&mut run, 1400.0);
    let flown = value(&run, "quad.flight_time");
    close("time of flight", flown, time, 0.01);
    println!("{time} s instead of {healthy} s");
    assert!(flown < 0.85 * healthy);
    closes(&run, "quad", &["drive"], 4.0);
    // The controllers see only the whole battery and go on, while the weak cell is below its lowest voltage.
    assert!(value(&run, "quad.pack.cell(3).cell_v") < 3.3 && value(&run, "quad.voltage") > 13.2);
    assert!(
        warnings(&run)
            .iter()
            .any(|text| text.contains("lowest voltage") && text.contains("cell(3)"))
    );
    // A cell that becomes weak during the flight loses charge, which is no energy for the drives.
    let mut later = open(&text, &["quad.pack.cell(3).weak(from = 600 s)"], 900.0);
    to(&mut later, 900.0);
    closes(&later, "quad", &["drive"], 4.0);
}

/// Without a controller, the air turns the propeller of an aeroplane, and its friction brakes the aircraft.
#[test]
fn an_aeroplane_without_its_controller_is_braked_by_its_propeller() {
    let text = include_str!("../../../../packs/propulsion/examples/flight_aeroplane.scape");
    let mut run = open(text, &["plane.drive.controller.off(from = 600 s)"], 700.0);
    to(&mut run, 700.0);
    let w = root(300.0, 700.0, |w| propeller(w, 16.0, 1.1901).1 + running(w));
    let thrust = propeller(w, 16.0, 1.1901).0;
    close("speed", value(&run, "plane.drive.w"), w, 2e-3);
    close("thrust", value(&run, "plane.thrust"), thrust, 5e-3);
    assert!(thrust < 0.0);
    closes(&run, "plane", &["drive"], 1.0);
}

/// Mean current that makes torque, for a motor at a constant speed whose first winding is interrupted. The other two are
/// one way for one current, which the bridge drives in two of six steps. In two more, one side of it is open, and only
/// its diodes conduct.
fn without_a_winding(w: f64, throttle: f64, volts: f64, winding: f64) -> f64 {
    const PIECES: u32 = 12_000;
    let turn = 2.0 * PI / (7.0 * w);
    let dt = turn / f64::from(PIECES);
    let trapezoid = |angle: f64| (6.0 / PI * angle.sin().clamp(-0.5, 0.5).asin()).clamp(-1.0, 1.0);
    let third = 2.0 * PI / 3.0;
    let (mut i, mut sum) = (0.0, 0.0);
    // Two turns to settle, and one for the mean.
    for piece in 0..3 * PIECES {
        let angle = 2.0 * PI * (f64::from(piece) + 0.5) / f64::from(PIECES);
        let seen = angle - PI / 6.0;
        let h = [seen.sin() > 0.0, (seen - third).sin() > 0.0, (seen + third).sin() > 0.0];
        // Voltage of a half bridge with the current out of it: on the upper or the lower side, or open.
        let leg = |upper: bool, lower: bool, out: f64| {
            let inner = if upper {
                throttle * volts
            } else if lower {
                0.0
            } else if out > 0.0 {
                -0.8
            } else {
                volts + 0.8
            };
            inner - R_ON * out
        };
        let (two, three) = ((h[1] && !h[2], !h[1] && h[2]), (h[2] && !h[0], !h[2] && h[0]));
        let share = (trapezoid(angle - third) - trapezoid(angle + third)) / 2.0;
        let rate = |i: f64, way: f64| {
            let out = if i == 0.0 { way * 1e-12 } else { i };
            let given = leg(two.0, two.1, out) - leg(three.0, three.1, -out);
            (given - sheet().k * w * share - resistance(winding) * i) / 25e-6
        };
        let next = if i == 0.0 {
            // It starts only in a direction in which something drives it.
            let (forward, backward) = (rate(0.0, 1.0), rate(0.0, -1.0));
            if forward > 0.0 {
                dt * forward
            } else if backward < 0.0 {
                dt * backward
            } else {
                0.0
            }
        } else {
            let next = i + dt * rate(i, 1.0);
            if next * i < 0.0 { 0.0 } else { next }
        };
        if piece >= 2 * PIECES {
            sum += f64::midpoint(i, next) * share;
        }
        i = next;
    }
    sum / f64::from(PIECES)
}

/// A drive at 60 % throttle and 15 V with the currents of each winding.
const ONE: &str = "component bench
    parameters
      w_0 = {WWW, 'rad/s'};
    end
    components
      supply = foundation.electrical.sources.dc_voltage(v0 = {15, 'V'});
      throttle = foundation.signal.sources.constant(c = 0.6);
      drive = propulsion.drives.propeller_drive(follows = propulsion.drives.goal.throttle, w_start = w_0, throttle_start = 0.6,
        v_start = {15, 'V'}, model = propulsion.controllers.detail.DEPTH);
      air = foundation.thermal.sources.constant_temperature(T0 = {288.15, 'K'});
    end
    connections
      connect(supply.p, drive.p); connect(supply.n, drive.n, *); connect(throttle.y, drive.throttle);
      connect(air.B, drive.H); connect(air.A, *);
    end
    end";

#[test]
fn a_lost_phase_leaves_about_half_of_the_thrust() {
    let load = |w: f64| (propeller(w, 0.0, SEA).1 + running(w)) / sheet().k;
    let w = root(200.0, 800.0, |w| load(w) - without_a_winding(w, 0.6, 15.0, 288.15));
    let healthy = forwards(0.6, 0.0, SEA, 15.0, 288.15);
    let thrust = propeller(w, 0.0, SEA).0;
    println!("{w} rad/s and {thrust} N, healthy {} rad/s and {} N", healthy.w, healthy.thrust);
    assert!(thrust > 0.5 * healthy.thrust && thrust < 0.6 * healthy.thrust);
    // The run starts at this speed. What the speed still changes, over whole turns of the field, is the error of the torque.
    let text = ONE.replace("WWW", &w.to_string()).replace("DEPTH", "commutation");
    let mut run = open(&text, &["drive.motor.machine.lost_phase"], 0.04);
    let turn = 2.0 * PI / (7.0 * w);
    let mut mean = |first: f64| -> f64 {
        let speeds = (0..40).map(|k| {
            to(&mut run, (first + f64::from(k) / 40.0) * turn);
            value(&run, "drive.w")
        });
        speeds.sum::<f64>() / 40.0
    };
    let (early, late) = (mean(4.0), mean(18.0));
    let torque = load(w) * sheet().k;
    let error = inertia() * (late - early) / (14.0 * turn) / torque;
    println!("{early} rad/s and {late} rad/s, {:.2} % of the torque is missing", -100.0 * error);
    assert!(error.abs() < 0.03, "{error}");
    close("thrust", value(&run, "drive.thrust"), thrust, 0.01);
    let report = run.energy().unwrap();
    assert!(report.imbalance().abs() < 1e-3 * report.total().supplied, "{report}");
}

/// Averages know no single winding. They offer no such fault instead of showing something wrong.
#[test]
fn averages_offer_no_lost_phase() {
    let text = ONE.replace("WWW", "600").replace("DEPTH", "averages");
    let message = try_open(&text, &["drive.motor.machine.lost_phase"], 0.1).err().unwrap();
    println!("{message}");
    assert!(message.contains("has no fault `lost_phase`"), "{message}");
}
