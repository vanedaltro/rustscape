//! Tests of `propulsion.controllers`.

use std::f64::consts::PI;
use std::sync::Arc;

use rustscape::solver::{Settings, Simulator};

use crate::PACKS;
use crate::bench::{Bench, refuses, text, try_compile};
use crate::steps::{Averages, Steps};

/// The default motor and controller.
const K_V: f64 = 900.0 * PI / 30.0;
const R_LINE: f64 = 0.1;
const R_ON: f64 = 3e-3;
const L_LINE: f64 = 25e-6;
const MOST: f64 = 30.0;
/// What the control aims at.
const AIM: f64 = 0.99 * MOST;
/// The other numbers of the default controller.
const F_PWM: f64 = 24e3;
const T_EDGE: f64 = 0.1e-6;
const T_DEAD: f64 = 0.5e-6;
const V_DIODE: f64 = 0.8;
const AIR: f64 = 298.15;

/// Numbers of `propulsion.controllers.reason`.
const NONE: f64 = 0.0;
const CURRENT: f64 = 1.0;
const VOLTAGE: f64 = 2.0;
const TEMPERATURE: f64 = 3.0;
const BRAKING: f64 = 4.0;

const KINDS: [&str; 2] = ["speed_controller", "sine_drive"];

/// What a drive consists of.
struct Setup<'a> {
    /// `speed_controller` or `sine_drive`.
    kind: &'a str,
    depth: &'a str,
    /// Options of the controller.
    options: &'a str,
    /// Throttle over time in s.
    throttle: &'a str,
    /// Voltage of the battery without load over time.
    volts: &'a str,
    start: f64,
    inertia: f64,
    /// Turns a propeller?
    propeller: bool,
}

impl Setup<'_> {
    /// A battery with 15 mOhm, a controller `d`, a motor `m`, and a propeller. `got` has the integrals of
    /// what flows, in J and A s.
    fn sections(&self) -> String {
        let sine = self.kind == "sine_drive";
        let windings = if self.depth == "averages" { "turns" } else { "windings" };
        let motor = if sine {
            String::new()
        } else {
            format!(
                // The heat of seconds would hide how far the depths agree.
                "drag = propulsion.motors.brushless(C_winding = {{1, 'MJ/K'}}, w_start = {{{}, 'rad/s'}}, \
                 model = propulsion.motors.detail.{windings});",
                self.start
            )
        };
        let links = if sine {
            "connect(d.R, rotor.I); connect(d.C, *); connect(d.M, air.B);"
        } else {
            "connect(d.s, drag.s); connect(drag.h, d.h); connect(drag.R, rotor.I); connect(drag.C, *);
             connect(drag.H, air.B);"
        };
        let start =
            if sine { format!(", w_start = {{{}, 'rad/s'}}", self.start) } else { String::new() };
        let machine = if sine { "d" } else { "drag" };
        let load = if self.propeller {
            (
                "load = driveline.loads.propeller;",
                "connect(load.A, rotor.I); connect(load.P, *);",
                "load.wake",
                "load.F",
            )
        } else {
            ("", "", "{0, 'W'}", "{0, 'N'}")
        };
        format!(
            "components
               source = foundation.electrical.sources.controlled_voltage;
               inside = foundation.electrical.elements.resistor(R = {{15, 'mOhm'}});
               volts = foundation.signal.sources.time_table({volts});
               wish = foundation.signal.sources.time_table({throttle});
               d = propulsion.controllers.{kind}(model = propulsion.controllers.detail.{depth}{start} {options});
               {motor}
               {load}
               rotor = foundation.mechanical.rotational.inertia(inertia = {{{inertia}, 'kg*m^2'}}, \
                 w.value = {{{w}, 'rad/s'}});
               air = foundation.thermal.sources.constant_temperature(T0 = {{{AIR}, 'K'}});
             end
             connections
               connect(volts.y, source.vT); connect(wish.y, d.throttle);
               connect(source.p, inside.p); connect(inside.n, d.p); connect(source.n, d.n, *);
               {links}
               {load_links}
               connect(d.H, air.B); connect(air.A, *);
             end
             variables
               E_battery = {{value = {{0, 'J'}}, priority = priority.high}};
               E_conduction = {{value = {{0, 'J'}}, priority = priority.high}};
               E_switching = {{value = {{0, 'J'}}, priority = priority.high}};
               E_buffer = {{value = {{0, 'J'}}, priority = priority.high}};
               E_copper = {{value = {{0, 'J'}}, priority = priority.high}};
               E_running = {{value = {{0, 'J'}}, priority = priority.high}};
               E_air = {{value = {{0, 'J'}}, priority = priority.high}};
               torque = {{value = {{0, 'A*s'}}, priority = priority.high}};
               charge = {{value = {{0, 'A*s'}}, priority = priority.high}};
               pushed = {{value = {{0, 'N*s'}}, priority = priority.high}};
               angle = {{value = {{0, 'rad'}}, priority = priority.high}};
             end
             equations
               der(E_battery) == (source.v - inside.v) * inside.i;
               der(E_conduction) == d.conduction;
               der(E_switching) == d.switching;
               der(E_buffer) == d.buffer;
               der(E_copper) == {machine}.copper;
               der(E_running) == {machine}.iron + {machine}.bearings;
               der(E_air) == {wake};
               der(torque) == {machine}.current;
               der(charge) == d.current;
               der(pushed) == {push};
               der(angle) == rotor.w;
             end\n",
            volts = self.volts,
            throttle = self.throttle,
            kind = self.kind,
            depth = self.depth,
            options = self.options,
            inertia = self.inertia,
            w = self.start,
            load = load.0,
            load_links = load.1,
            wake = load.2,
            push = load.3,
        )
    }

    /// A run without a meter for the energy of each part, which takes most of the time.
    #[track_caller]
    fn run(&self) -> Run {
        let model =
            try_compile(PACKS, &self.sections()).unwrap_or_else(|errors| panic!("{errors}"));
        let run = Simulator::new(Arc::new(model), settings());
        Run(run.unwrap_or_else(|errors| panic!("{}", text(&errors))))
    }
}

fn settings() -> Settings {
    Settings { relative_tolerance: 1e-5, absolute_tolerance: 1e-7, ..Settings::default() }
}

struct Run(Simulator);

impl Run {
    #[track_caller]
    fn to(&mut self, time: f64) -> &mut Self {
        self.0.advance(time).unwrap_or_else(|errors| panic!("{}", text(&errors)));
        self
    }

    #[track_caller]
    fn value(&self, name: &str) -> f64 {
        self.0.value(name).unwrap_or_else(|| panic!("no variable `{name}`"))
    }

    /// Mean rates of integrals from now until `time`.
    #[track_caller]
    fn means<const N: usize>(&mut self, names: [&str; N], time: f64) -> [f64; N] {
        let begun = self.0.time();
        let before = names.map(|name| self.value(name));
        self.to(time);
        let mut means = names.map(|name| self.value(name));
        for (mean, before) in means.iter_mut().zip(before) {
            *mean = (*mean - before) / (time - begun);
        }
        means
    }
}

#[track_caller]
fn near(actual: f64, expected: f64, share: f64) {
    let error = actual / expected - 1.0;
    println!("{actual} for {expected}: {error:.2e}");
    assert!(error.abs() <= share, "{actual} instead of {expected}");
}

fn steady(level: f64) -> String {
    format!("t_table = {{[0, 100], 's'}}, y_table = [{level}, {level}]")
}

fn battery(volts: f64) -> String {
    format!("t_table = {{[0, 100], 's'}}, y_table = {{[{volts}, {volts}], 'V'}}")
}

/// Largest mean over some steps in s of a current whose integral was read at each.
fn sliding(charge: &[f64], step: f64, steps: u32) -> f64 {
    let span = step * f64::from(steps);
    charge
        .windows(steps as usize + 1)
        .map(|w| (w[w.len() - 1] - w[0]) / span)
        .fold(f64::MIN, f64::max)
}

/// The throttle jumps from 0 to 1 at rest. From the jump on, the mean current of any 5 ms stays below the
/// limit and comes close to it, that of any 2 ms is at most 1.5 % above it, and the controller says why it does not follow.
fn jump(kind: &str, depth: &str) {
    let mut run = Setup {
        kind,
        depth,
        options: ", t_ramp = {2, 'ms'}",
        throttle: "t_table = {[0, 1e-3, 1.001e-3, 100], 's'}, y_table = [0, 0, 1, 1]",
        volts: &battery(14.8),
        start: 0.0,
        inertia: 5e-5,
        propeller: true,
    }
    .run();
    assert_eq!(run.to(0.9e-3).value("d.limit"), NONE);
    assert!(run.value("d.current").abs() < 1e-3);
    let step = 0.25e-3;
    let charge: Vec<f64> = (4..=96)
        .map(|k| {
            let charge = run.to(step * f64::from(k)).value("charge");
            assert!(k < 20 || run.value("d.limit") == CURRENT, "{kind} {depth}");
            charge
        })
        .collect();
    let [long, short] = [20, 8].map(|span| sliding(&charge, step, span));
    println!("{kind} {depth}: {long} A over 5 ms, {short} A over 2 ms");
    assert!(long < MOST && long > 0.95 * MOST, "{kind} {depth}: {long} A");
    assert!(short < 1.015 * MOST, "{kind} {depth}: {short} A");
}

#[test]
fn a_jump_of_the_throttle_stays_below_the_limit() {
    for kind in KINDS {
        jump(kind, "averages");
        jump(kind, "commutation");
    }
}

#[test]
fn a_jump_stays_below_the_limit_with_six_steps_in_pulses() {
    jump("speed_controller", "pulses");
}

#[test]
fn a_jump_stays_below_the_limit_with_sine_waves_in_pulses() {
    jump("sine_drive", "pulses");
}

/// At a speed that hardly changes, where the current has its largest ripple from the change of the windings.
#[test]
fn the_limit_holds_while_the_motor_turns() {
    for (kind, depth) in [
        ("speed_controller", "averages"),
        ("speed_controller", "commutation"),
        ("speed_controller", "pulses"),
        ("sine_drive", "commutation"),
    ] {
        let mut run = Setup {
            kind,
            depth,
            options: ", throttle_start = 0.4, t_ramp = {2, 'ms'}",
            throttle: &steady(1.0),
            volts: &battery(14.8),
            start: 500.0,
            inertia: 1e-2,
            propeller: false,
        }
        .run();
        run.to(6e-3);
        let [mean] = run.means(["charge"], 12e-3);
        println!("{kind} {depth}: {mean} A");
        assert!(mean < MOST && mean > 0.97 * MOST, "{kind} {depth}: {mean} A");
        assert_eq!(run.value("d.limit"), CURRENT);
    }
}

/// From rest to full speed: the limit holds until the voltage of the motor leaves no more current, and then
/// the controller follows the throttle.
#[test]
fn the_limit_ends_when_the_motor_is_fast() {
    for kind in KINDS {
        let mut run = Setup {
            kind,
            depth: "averages",
            options: ", t_ramp = {2, 'ms'}",
            throttle: &steady(1.0),
            volts: &battery(14.8),
            start: 0.0,
            inertia: 5e-5,
            propeller: true,
        }
        .run();
        let (mut reasons, mut largest) = (vec![NONE], 0.0_f64);
        for step in 1..=500 {
            run.to(1e-3 * f64::from(step));
            largest = largest.max(run.value("d.current"));
            let reason = run.value("d.limit");
            if *reasons.last().unwrap() != reason {
                reasons.push(reason);
            }
        }
        println!("{kind}: {largest} A, {reasons:?}, {} A at the end", run.value("d.current"));
        assert!(largest < MOST * (1.0 + 1e-6));
        assert_eq!(reasons, [NONE, CURRENT, NONE]);
        assert!(run.value("d.current") < 0.95 * MOST);
    }
}

/// The default motor with six steps, at a speed and the temperature of its winding.
fn steps(run: &Run, w: f64) -> Steps {
    let r = R_LINE / 2.0 * (1.0 + 3.93e-3 * (run.value("drag.T_winding") - 293.15)) + R_ON;
    Steps { l: L_LINE / 2.0, r, w, pairs: 7.0, e: 2.0 * 5.24e-3 * w }
}

/// The voltage between two windings that the current needs grows with the speed, by the rotation and by the change
/// of the windings. The current stays below the limit by `t_c/R` times the rate of this voltage.
#[test]
fn a_rising_speed_keeps_the_current_below_the_limit() {
    let (t_c, inertia) = (2e-3, 5e-5);
    let mut run = Setup {
        kind: "speed_controller",
        depth: "averages",
        options: ", t_ramp = {1, 'ms'}, t_c = {2, 'ms'}",
        throttle: &steady(1.0),
        volts: &battery(14.8),
        start: 0.0,
        inertia,
        propeller: false,
    }
    .run();
    run.to(0.02);
    let below = AIM - run.value("d.current");
    let w = run.value("rotor.w");
    let needed = |w: f64| {
        let (mut low, mut high) = (0.0, 14.8);
        for _ in 0..40 {
            let middle = f64::midpoint(low, high);
            let now = steps(&run, w).at(middle, 14.8);
            if now.torque > 0.0 && now.measured > AIM - below {
                high = middle;
            } else {
                low = middle;
            }
        }
        (low, steps(&run, w).at(low, 14.8).torque)
    };
    let (slow, fast) = (needed(0.9 * w), needed(1.1 * w));
    let slope = (fast.0 - slow.0) / (0.2 * w);
    // The bearings and the hysteresis take 3.2 mN m.
    let rate = slope * (2.0 * 5.24e-3 * needed(w).1 - 3.2e-3) / (inertia + 3.5e-6);
    println!("{below} A below the aim at {w} rad/s");
    near(below, t_c / (R_LINE + 2.0 * R_ON) * rate, 0.03);
}

/// Thrust, power of the battery and losses at a constant throttle.
fn at(kind: &str, depth: &str, level: f64, w: f64) -> ([f64; 3], f64) {
    let frozen = if kind == "sine_drive" { ", C_winding = {1, 'MJ/K'}" } else { "" };
    let options = format!(", throttle_start = {level}{frozen}");
    // With a light rotor, the speed settles with a time constant of about 6 ms.
    let mut run = Setup {
        kind,
        depth,
        options: &options,
        throttle: &steady(level),
        volts: &battery(14.8),
        start: w,
        inertia: 5e-6,
        propeller: true,
    }
    .run();
    let end = match depth {
        "averages" => 0.3,
        "commutation" => 0.04,
        // At little throttle, the speed needs longer to settle.
        _ if level < 0.5 => 0.03,
        _ => 0.018,
    };
    run.to(end);
    let means = run.means(["pushed", "E_battery", "angle"], end + 6e-3);
    (means, run.value("rotor.w"))
}

/// Compares a depth with averages, in thrust and in power of the battery.
#[track_caller]
fn agree(kind: &str, depth: &str, level: f64, thrust: f64, power: f64) {
    let (averages, w) = at(kind, "averages", level, 950.0 * level);
    let (other, _) = at(kind, depth, level, w);
    let errors = [0, 1].map(|k| other[k] / averages[k] - 1.0);
    println!("{kind} {depth} at {level}: {averages:?}, {other:?}, {errors:?}");
    assert!(errors[0].abs() < thrust && errors[1].abs() < power, "{errors:?}");
}

#[test]
fn averages_and_commutation_agree() {
    for level in [0.4, 0.7, 1.0] {
        agree("speed_controller", "commutation", level, 3e-3, 3e-3);
        agree("sine_drive", "commutation", level, 1e-3, 1e-3);
    }
}

#[test]
fn averages_and_pulses_agree_with_six_steps() {
    agree("speed_controller", "pulses", 0.7, 0.025, 0.02);
}

#[test]
fn averages_and_pulses_agree_with_six_steps_and_little_throttle() {
    agree("speed_controller", "pulses", 0.3, 0.025, 0.02);
}

#[test]
fn averages_and_pulses_agree_with_sine_waves() {
    agree("sine_drive", "pulses", 0.7, 2e-3, 0.01);
}

#[test]
fn averages_and_pulses_agree_with_sine_waves_and_little_throttle() {
    agree("sine_drive", "pulses", 0.3, 2e-3, 0.01);
}

#[test]
fn averages_and_pulses_agree_with_sine_waves_at_full_throttle() {
    agree("sine_drive", "pulses", 1.0, 0.02, 0.025);
}

/// Energy of the capacitor, the currents and the rotor.
fn stored(run: &Run, kind: &str, depth: &str, inertia: f64) -> f64 {
    let squares = |names: &[&str]| names.iter().map(|n| run.value(n).powi(2)).sum::<f64>();
    let currents = match (kind, depth) {
        ("sine_drive", "averages") => squares(&["d.motor.i(1)", "d.motor.i(2)"]),
        ("sine_drive", _) => squares(&["d.motor.I(1)", "d.motor.I(2)", "d.motor.I(3)"]),
        _ => squares(&["drag.machine.I(1)", "drag.machine.I(2)", "drag.machine.I(3)"]),
    };
    (470e-6 * run.value("d.link.vc").powi(2)
        + L_LINE / 2.0 * currents
        + (inertia + 3.5e-6) * run.value("rotor.w").powi(2))
        / 2.0
}

/// Full throttle up to some speed and then little, so that the motor brakes: what left the battery is in
/// the air, in the losses or stored. The losses of the controller are in its body or left at H.
fn closes(kind: &str, depth: &str) {
    let inertia = 1e-5;
    let mut run = Setup {
        kind,
        depth,
        options: ", throttle_start = 0.5, t_ramp = {5, 'ms'}",
        throttle: "t_table = {[0, 1e-3, 9e-3, 9.1e-3, 100], 's'}, y_table = [0.5, 0.9, 0.9, 0.2, 0.2]",
        volts: &battery(14.8),
        start: 500.0,
        inertia,
        propeller: true,
    }
    .run();
    run.to(1e-9);
    let before = stored(&run, kind, depth, inertia);
    let mut back = 0.0_f64;
    for step in 1..=20 {
        run.to(1e-3 * f64::from(step));
        back = back.min(run.value("d.current"));
    }
    assert!(back < -1.0, "{kind} {depth} did not brake: {back} A");
    let given = run.value("E_battery");
    let losses = ["E_conduction", "E_switching", "E_buffer"].map(|name| run.value(name));
    let others = ["E_copper", "E_running", "E_air"].map(|name| run.value(name));
    let change = stored(&run, kind, depth, inertia) - before;
    let missing = given - losses.iter().sum::<f64>() - others.iter().sum::<f64>() - change;
    println!(
        "{kind} {depth}: {given} J, {losses:?}, {others:?}, {change} J stored, {missing:.2e} J missing"
    );
    assert!(losses.iter().chain(&others).all(|energy| *energy > 0.0));
    assert!(missing.abs() < 1e-3 * given, "{kind} {depth}: {missing} of {given} J");
    let (rise, heat) = (run.value("d.T") - AIR, losses.iter().sum::<f64>());
    // 20 J/K, and less than a thousandth left through 6 K/W.
    near(20.0 * rise, heat, 1e-3);
}

#[test]
fn the_energy_closes_with_averages_and_commutation() {
    for kind in KINDS {
        closes(kind, "averages");
        closes(kind, "commutation");
    }
}

#[test]
fn the_energy_closes_with_six_steps_in_pulses() {
    closes("speed_controller", "pulses");
}

#[test]
fn the_energy_closes_with_sine_waves_in_pulses() {
    closes("sine_drive", "pulses");
}

/// The account of each part, also with the meter of the engine. The body gets the losses as signals.
#[test]
fn no_part_makes_energy() {
    for (kind, heater) in [("speed_controller", true), ("sine_drive", false)] {
        let sections = Setup {
            kind,
            depth: "averages",
            options: ", t_ramp = {50, 'ms'}",
            throttle: "t_table = {[0, 0.2, 0.201, 100], 's'}, y_table = [0.8, 0.8, 0.3, 0.3]",
            volts: &battery(14.8),
            start: 0.0,
            inertia: 5e-5,
            propeller: true,
        }
        .sections();
        let how =
            Settings { relative_tolerance: 1e-8, absolute_tolerance: 1e-10, ..Settings::default() };
        let mut bench = Bench::with(PACKS, &sections, how, &[]);
        let report = bench.to(0.3).audit(&["source", "d.warmth"]);
        // The bridge with sine waves has a port for its heat.
        assert_eq!(report.account("d.warmth").unwrap().supplied > 0.1, heater, "{report}");
    }
}

/// The battery becomes empty: its voltage without load falls from 14.5 V to 12.9 V. The controller begins to
/// take away power at 13.2 V, once, and the power falls all the time from there on.
#[test]
fn a_low_voltage_reduces_the_power_without_chatter() {
    for (kind, depth, end) in [
        ("speed_controller", "averages", 2.0),
        ("sine_drive", "averages", 2.0),
        ("speed_controller", "commutation", 0.1),
    ] {
        let volts =
            format!("t_table = {{[0, {end}, 100], 's'}}, y_table = {{[14.5, 12.9, 12.9], 'V'}}");
        let mut run = Setup {
            kind,
            depth,
            options: ", throttle_start = 0.8, t_voltage = {5, 'ms'}",
            throttle: &steady(0.8),
            volts: &volts,
            start: if kind == "sine_drive" { 780.0 } else { 820.0 },
            inertia: 5e-6,
            propeller: true,
        }
        .run();
        let pieces = 100;
        let slice = |k: u32| end * f64::from(k) / f64::from(pieces);
        let (mut reasons, mut powers) = (vec![run.value("d.limit")], Vec::new());
        let finer = 20;
        for step in 0..pieces {
            let begun = run.value("E_battery");
            for part in 1..=finer {
                run.to(slice(step) + slice(1) * f64::from(part) / f64::from(finer));
                let reason = run.value("d.limit");
                if *reasons.last().unwrap() != reason {
                    reasons.push(reason);
                }
            }
            powers.push((reason(&run), (run.value("E_battery") - begun) / slice(1)));
        }
        let first = powers.iter().position(|(reason, _)| *reason == VOLTAGE).unwrap();
        let (before, last) = (powers[first - 1].1, powers.last().unwrap().1);
        println!("{kind} {depth}: {reasons:?}, {before} W before, {last} W at the end");
        assert_eq!(reasons, [NONE, VOLTAGE], "{kind} {depth}");
        assert!(last < 0.7 * before, "{kind} {depth}: {last} W after {before} W");
        // Steps of the windings are not in phase with the pieces, which gives a ripple of the mean.
        let ripple = if depth == "averages" { 0.0 } else { 0.03 * before };
        for pair in powers[first + 1..].windows(2) {
            assert!(pair[1].1 < pair[0].1 + ripple, "{kind} {depth}: {pair:?}");
        }
    }
}

fn reason(run: &Run) -> f64 {
    run.value("d.limit")
}

/// While the battery is steady, the drive settles where the share fits the voltage. At 12.8 V without
/// load, v = 12.8 V - 15 mOhm i and share = 0.8 (v - 12.2 V)/1 V.
#[test]
fn a_low_voltage_has_a_steady_state() {
    let mut run = Setup {
        kind: "speed_controller",
        depth: "averages",
        options: ", throttle_start = 0.8",
        throttle: &steady(0.8),
        volts: &battery(12.8),
        start: 500.0,
        inertia: 5e-6,
        propeller: true,
    }
    .run();
    run.to(0.5);
    let w = run.value("rotor.w");
    let volts = run.value("d.voltage.V");
    near(run.value("d.edges.u"), 0.8 * (volts - 12.2), 1e-4);
    near(volts, 12.8 - 0.015 * run.value("inside.i"), 1e-6);
    near(run.to(0.6).value("rotor.w"), w, 1e-4);
    assert_eq!(run.value("d.limit"), VOLTAGE);
}

/// The throttle falls to zero while the motor turns. With braking, energy comes back to the battery. Without it,
/// only iron and bearings brake the rotor, whose speed is a closed form, and the battery gets nothing.
#[test]
fn braking_can_be_turned_off() {
    let (w, inertia, end) = (700.0, 5e-5, 0.1);
    for depth in ["averages", "commutation"] {
        let run = |braking: &str| {
            let options =
                format!(", throttle_start = 0.5, t_ramp = {{5, 'ms'}}, braking = {braking}");
            let mut run = Setup {
                kind: "speed_controller",
                depth,
                options: &options,
                throttle: &steady(0.0),
                volts: &battery(14.8),
                start: w,
                inertia,
                propeller: false,
            }
            .run();
            run.to(0.01);
            run.to(end);
            run
        };
        let free = run("false");
        // J dw/dt = -(t + k w)
        let (t, k, j) = (3.2e-3, 3.4e-6, inertia + 3.5e-6);
        let wanted = (w + t / k) * f64::exp(-k / j * end) - t / k;
        let braked = run("true");
        println!(
            "{depth}: {} J and {} J from the battery, {} rad/s with braking",
            free.value("E_battery"),
            braked.value("E_battery"),
            braked.value("rotor.w")
        );
        near(free.value("rotor.w"), wanted, 0.01);
        assert_eq!(free.value("d.limit"), BRAKING);
        assert!(free.value("E_battery").abs() < 0.1);
        assert!(braked.value("rotor.w") < 0.5 * wanted);
        assert!(braked.value("E_battery") < -1.0);
    }
}

/// A hot controller gives less current: at `T_most` + 5 K of 20 K, three quarters of the limit.
#[test]
fn a_hot_controller_reduces_the_current() {
    for kind in KINDS {
        let mut run = Setup {
            kind,
            depth: "averages",
            options: ", t_ramp = {2, 'ms'}, T_start = {378.15, 'K'}, C_body = {1e4, 'J/K'}",
            throttle: &steady(1.0),
            volts: &battery(14.8),
            start: 0.0,
            inertia: 1e-2,
            propeller: false,
        }
        .run();
        run.to(0.05);
        near(run.value("d.current"), 0.75 * AIM, 2e-3);
        assert_eq!(run.value("d.limit"), TEMPERATURE);
    }
}

/// Losses and temperature in steady state. For six steps, currents that are integrated within a step give the squares in the
/// switches and what the diodes carry; switching costs f i (v `t_edge` + 2 `t_dead` `V_diode`).
#[test]
fn losses_and_temperature_follow_their_closed_forms() {
    for kind in KINDS {
        let mut run = Setup {
            kind,
            depth: "averages",
            options: ", throttle_start = 0.6, C_body = {0.01, 'J/K'}",
            throttle: &steady(0.6),
            volts: &battery(14.8),
            start: 650.0,
            inertia: 5e-6,
            propeller: true,
        }
        .run();
        run.to(0.6);
        let (v, w, i) = (run.value("d.voltage.V"), run.value("rotor.w"), run.value("d.current"));
        let [conduction, switching, buffer] =
            ["d.conduction", "d.switching", "d.buffer"].map(|name| run.value(name));
        if kind == "sine_drive" {
            // The peak i in three phases, and the mean 2/pi of a sine wave. The dead time counts at 13.2 V.
            near(conduction, 1.5 * R_ON * i * i, 1e-4);
            let edge = v * T_EDGE + 2.0 * T_DEAD * V_DIODE * v / 13.2;
            near(switching, 3.0 * 2.0 / PI * F_PWM * i * edge, 2e-3);
            // Voltages along and across the magnets, with the length of 0.6 times the longest.
            let along = 7.0 * w * L_LINE / 2.0 * i;
            let warm = 1.0 + 3.93e-3 * (run.value("d.T_winding") - 293.15);
            let across = (R_LINE / 2.0 * warm + R_ON) * i + w / (f64::sqrt(3.0) * K_V);
            near(along.hypot(across), 0.6 * v / 2.0, 1e-3);
        } else {
            let Averages { torque, squares, diodes, measured, .. } = steps(&run, w).at(0.6 * v, v);
            near(i, measured, 0.01);
            near(conduction, R_ON * squares + V_DIODE * diodes, 0.02);
            near(switching, F_PWM * torque * (v * T_EDGE + 2.0 * T_DEAD * V_DIODE), 0.01);
        }
        near(run.value("d.T") - AIR, 6.0 * (conduction + switching + buffer), 1e-3);
    }
}

/// The ramp goes by 1/`t_ramp` for each second, and the throttle counts from 0 to 1 only. Within a fiftieth of its end, the
/// ramp becomes an exponential with the time constant `t_ramp/50`.
#[test]
fn the_throttle_has_a_ramp_and_ends() {
    for (wish, goal, rate) in [(0.6, 0.6, 5.0), (1.5, 1.0, 5.0), (-0.5, 0.0, -5.0)] {
        for kind in KINDS {
            let mut run = Setup {
                kind,
                depth: "averages",
                options: ", throttle_start = 0.4",
                throttle: &steady(wish),
                volts: &battery(14.8),
                start: 380.0,
                inertia: 1e-2,
                propeller: false,
            }
            .run();
            near(run.to(0.01).value("d.command.share"), 0.4 + 0.01 * rate, 1e-4);
            let linear = (goal - 0.4) / rate - 0.02 / 5.0;
            near(run.to(linear).value("d.command.share"), goal - 0.02 * rate.signum(), 1e-3);
            let end = run.to(linear + 4e-3).value("d.command.share");
            let left = 0.02 * rate.signum() * f64::exp(-1.0);
            assert!((goal - left - end).abs() < 1e-4, "{end}");
        }
    }
}

/// From a high speed the throttle falls to zero. The motor brakes with `I_brake`, and a hot controller with three
/// quarters of it at `T_most` + 5 K.
#[test]
fn braking_holds_its_limit() {
    for kind in KINDS {
        for (depth, warmth, limit) in
            [("averages", 298.15, 20.0), ("commutation", 298.15, 20.0), ("averages", 378.15, 15.0)]
        {
            let options = format!(
                ", throttle_start = 0.5, t_ramp = {{5, 'ms'}}, T_start = {{{warmth}, 'K'}}, C_body = {{1e4, 'J/K'}}"
            );
            let mut run = Setup {
                kind,
                depth,
                options: &options,
                throttle: &steady(0.0),
                volts: &battery(14.8),
                start: 900.0,
                inertia: 1e-2,
                propeller: false,
            }
            .run();
            run.to(15e-3);
            let [mean] = run.means(["charge"], 20e-3);
            near(mean, -limit, 0.01);
            let reason = if warmth < 373.0 { BRAKING } else { TEMPERATURE };
            assert_eq!(run.value("d.limit"), reason);
        }
    }
}

/// At a constant speed without throttle, from a crawl to above the speed at full voltage, both depths give the same torque, current
/// of the battery and current of the motor.
#[test]
fn braking_agrees_between_the_depths() {
    for (w, level) in [
        (188.0, 0.0),
        (300.0, 0.0),
        (900.0, 0.0),
        (1300.0, 0.0),
        (1800.0, 0.0),
        (700.0, 0.3),
        (1200.0, 0.7),
    ] {
        let [averages, commutation] = ["averages", "commutation"].map(|depth| {
            let options = format!(", throttle_start = {level}");
            let mut run = Setup {
                kind: "speed_controller",
                depth,
                options: &options,
                throttle: &steady(level),
                volts: &battery(14.8),
                start: w,
                inertia: 1e3,
                propeller: false,
            }
            .run();
            let turn = 2.0 * PI / (7.0 * w);
            let begin = (0.02 / turn).ceil() * turn;
            run.to(begin);
            run.means(["torque", "charge", "E_battery"], begin + 3.0 * turn)
        });
        println!("{w} rad/s, {level}: {averages:?}, {commutation:?}");
        near(averages[0], commutation[0], 0.01);
        near(averages[1], commutation[1], 0.015);
        // At low speed little goes back, and its error is that of a small difference.
        let most = if w < 200.0 { 0.3 } else { 0.015 * commutation[2].abs() };
        assert!((averages[2] - commutation[2]).abs() < most);
    }
}

/// The throttle ends in flight, for blades of several weights, ramps and winds. The run goes on, and in the
/// end the propeller stands or the wind turns it.
#[test]
fn the_throttle_can_end_in_flight() {
    for kind in KINDS {
        for inertia in [2e-5, 1e-4] {
            for ramp in [0.02, 0.05, 0.2] {
                for level in [0.4, 0.7, 1.0] {
                    let options = format!(", throttle_start = {level}, t_ramp = {{{ramp}, 's'}}");
                    let mut run = Setup {
                        kind,
                        depth: "averages",
                        options: &options,
                        throttle: "t_table = {[0, 0.1, 0.1001, 100], 's'}, y_table = [0.7, 0.7, 0, 0]",
                        volts: &battery(14.8),
                        start: 900.0 * level,
                        inertia,
                        propeller: true,
                    }
                    .run();
                    run.to(1.5);
                    assert!(run.value("rotor.w").abs() < 1.0, "{kind} {inertia} {ramp} {level}");
                }
            }
        }
    }
}

/// Wind turns the motor backward. Its own voltage then drives the current of a throttle above zero, and a short circuit
/// would give 59 A; the limit holds in both depths.
#[test]
fn the_limit_holds_while_the_motor_turns_backward() {
    for kind in KINDS {
        for depth in ["averages", "commutation"] {
            for options in [", braking = false", ", t_ramp = {2, 'ms'}"] {
                let mut run = Setup {
                    kind,
                    depth,
                    options,
                    throttle: &steady(0.3),
                    volts: &battery(14.8),
                    start: -600.0,
                    inertia: 1e-2,
                    propeller: false,
                }
                .run();
                run.to(10e-3);
                let [mean] = run.means(["charge"], 15e-3);
                near(mean, AIM, 0.01);
                assert_eq!(run.value("d.limit"), CURRENT, "{kind} {depth}");
                assert!(run.0.warnings().is_empty(), "{}", text(run.0.warnings()));
            }
        }
    }
}

/// Above the speed at which the motor gives more voltage than the supply, nothing holds the current back, and the run says so.
#[test]
fn a_current_that_nothing_holds_back_warns() {
    for kind in KINDS {
        for (w, warned) in [(1000.0, false), (1800.0, true)] {
            let mut run = Setup {
                kind,
                depth: "averages",
                options: ", throttle_start = 1, braking = false",
                throttle: &steady(0.0),
                volts: &battery(14.8),
                start: w,
                inertia: 1e-2,
                propeller: false,
            }
            .run();
            run.to(0.25);
            let said = text(run.0.warnings());
            assert_eq!(said.contains("beyond its limit"), warned, "{kind} {w}: {said}");
        }
    }
}

/// With pulses, each period costs f i (v `t_edge` + 2 `t_dead` `V_diode`); without pulses, at full throttle, nothing.
#[test]
fn pulses_cost_switching_and_full_throttle_does_not() {
    let mut run = Setup {
        kind: "speed_controller",
        depth: "pulses",
        options: ", throttle_start = 0.6",
        throttle: &steady(0.6),
        volts: &battery(14.8),
        start: 660.0,
        inertia: 1e-2,
        propeller: false,
    }
    .run();
    run.to(3e-3);
    // Two turns of the field
    let time = 2.0 * 2.0 * PI / (7.0 * run.value("rotor.w"));
    let [switching, torque] = run.means(["E_switching", "torque"], 3e-3 + time);
    near(switching, F_PWM * torque * (14.7 * T_EDGE + 2.0 * T_DEAD * V_DIODE), 0.05);
    for depth in ["averages", "commutation"] {
        let mut run = Setup {
            kind: "speed_controller",
            depth,
            options: ", throttle_start = 1",
            throttle: &steady(1.0),
            volts: &battery(14.8),
            start: 980.0,
            inertia: 1e-2,
            propeller: false,
        }
        .run();
        assert!(run.to(0.01).value("d.switching").abs() < 1e-3, "{depth}");
        assert_eq!(run.value("d.limit"), NONE);
    }
}

/// The motor of the sine waves warms up like a closed form: the heat of the winding grows with its
/// temperature, and iron and bearings heat the case.
#[test]
fn the_motor_with_sine_waves_warms_up() {
    for depth in ["averages", "commutation"] {
        // The controller holds the current of the limit. Little heat capacity, so that the end comes soon.
        let mut run = Setup {
            kind: "sine_drive",
            depth,
            options: ", I_most = {20, 'A'}, t_ramp = {2, 'ms'}, C_winding = {5e-3, 'J/K'}, C_case = {5e-3, 'J/K'}",
            throttle: &steady(1.0),
            volts: &battery(14.8),
            start: 300.0,
            inertia: 1e3,
            propeller: false,
        }
        .run();
        run.to(0.3);
        let current = 0.99 * 20.0;
        near(run.value("d.current"), current, 1e-3);
        // Three phases with the peak of the current, and the resistance between 20 degC and the winding.
        let cold = 1.5 * R_LINE / 2.0 * current * current;
        let drag = (3.2e-3 + 3.4e-6 * 300.0) * 300.0;
        let (path, alpha) = (1.5, 3.93e-3);
        let rise = (path * cold * (1.0 + 5.0 * alpha) + 1.1 * drag) / (1.0 - path * cold * alpha);
        near(run.value("d.T_winding") - AIR, rise, 2e-3);
        let copper = cold * (1.0 + alpha * (AIR + rise - 293.15));
        near(run.value("d.T_case") - AIR, 1.1 * (copper + drag), 2e-3);
        near(run.value("d.copper"), copper, 2e-3);
    }
}

/// A motor of the other kind is found out.
#[test]
fn controller_and_motor_must_have_the_same_depth() {
    let sections = |depth, motor| {
        Setup {
            kind: "speed_controller",
            depth,
            options: "",
            throttle: &steady(0.5),
            volts: &battery(14.8),
            start: 0.0,
            inertia: 1e-4,
            propeller: false,
        }
        .sections()
        .replace("detail.turns", "detail.other")
        .replace("detail.windings", "detail.other")
        .replace("detail.other", motor)
    };
    let start = |sections: &str| {
        Simulator::new(Arc::new(try_compile(PACKS, sections).unwrap()), settings())
    };
    let errors = start(&sections("averages", "detail.windings"))
        .and_then(|mut run| run.advance(1e-3).map(|_| ()))
        .err()
        .unwrap();
    assert!(text(&errors).contains("choose model = turns"), "{}", text(&errors));
    let mut run = start(&sections("commutation", "detail.turns")).unwrap();
    run.advance(1e-3).unwrap();
    assert!(text(run.warnings()).contains("seems to have only averages"));
}

#[test]
fn wrong_parameters_are_refused() {
    for kind in KINDS {
        let nodes = if kind == "sine_drive" { "p n H R C M" } else { "p n H s" };
        for (value, message) in [
            ("t_ramp = {0, 's'}", "t_ramp and t_voltage must be greater"),
            ("throttle_start = 1.5", "throttle at the start"),
            ("I_most = {0, 'A'}", "I_most must be greater"),
            ("I_brake = {-1, 'A'}", "I_brake must be 0 A or more"),
            ("V_band = {20, 'V'}", "V_band must be greater than 0 V"),
            ("pole_pairs = 2.5", "pole_pairs must be a whole number"),
            ("R_line = {0, 'Ohm'}", "R_line and L_line must be greater"),
            ("R_on = {0, 'Ohm'}", "R_on and R_dc must be greater"),
            ("R_body = {0, 'K/W'}", "C_body and R_body must be greater"),
        ] {
            refuses(PACKS, &format!("propulsion.controllers.{kind}({value})"), nodes, message);
        }
    }
    let quick = "propulsion.controllers.speed_controller(t_c = {0.1, 'ms'}, model = propulsion.controllers.detail.pulses)";
    refuses(PACKS, quick, "p n H s", "three periods of the pulses");
    let edges = "propulsion.controllers.edge_loss(t_dead = {20, 'us'})";
    refuses(PACKS, edges, "p n", "more than half of a period");
}
