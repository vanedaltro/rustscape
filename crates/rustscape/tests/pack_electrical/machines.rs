//! Machines against their equivalent circuits, at speeds that are held.

use std::f64::consts::PI;

use rustscape::results::Audit;
use rustscape::solver::Settings;

use crate::bench::{Bench, balanced, close, narrow};
use crate::phasor::Complex;

/// Components that hold the speed of the machine `m`, and its supply.
fn quick() -> Settings {
    Settings { relative_tolerance: 1e-7, absolute_tolerance: 1e-8, ..Settings::default() }
}

fn held(machine: &str, speed: f64, supply: &str, wires: &str) -> Bench {
    let (name, values) = machine.split_once('(').unwrap_or((machine, "heat_port = false)"));
    Bench::new(&format!(
        "components
           m = {name}(w_rotor.value = {{{speed}, 'rad/s'}}, {values};
           drive = constant_angular_velocity(w0 = {{{speed}, 'rad/s'}});
           {supply}
         end
         connections
           connect(m.R, drive.R); connect(m.C, drive.C, *);
           {wires}
         end"
    ))
}

/// A supply with the peak voltage `volts` of a phase, at 50 Hz.
fn mains(volts: f64, shift: f64) -> String {
    format!(
        "s = foundation.electrical.sources.three_phase_voltage(amp = {{{volts}, 'V'}}, \
         frequency = {{50, 'Hz'}}, shift = {{{shift}, 'rad'}});"
    )
}

const STAR: &str = "connect(s.p, m.s); connect(s.n, *);";

#[test]
fn a_machine_with_magnets_has_a_straight_torque_curve() {
    for speed in [-100.0, 0.0, 200.0, 342.0, 400.0] {
        let bench = held(
            "dc_permanent_magnet(D = {1e-4, 'N*m*s/rad'})",
            speed,
            "s = dc_voltage(v0 = {24, 'V'});",
            "connect(s.p, m.p); connect(s.n, m.n, *);",
        );
        let mut run = bench.start(narrow());
        run.to(0.03);
        let field = 0.07 * (24.0 - 0.07 * speed) / 0.5;
        close(run.value("m.t_e"), field, 1e-6);
        close(run.value("m.t"), field - 1e-4 * speed, 1e-6);
        let audit = bench.audit().source("s").source("drive");
        let audit = audit
            .stores("m", &["m.i", "m.w"], |x| (0.5e-3 * x[0] * x[0] + 0.01 * x[1] * x[1]) / 2.0)
            .dissipates("m", &["m.i", "m.w"], |x| 0.5 * x[0] * x[0] + 1e-4 * x[1] * x[1]);
        balanced(&audit, 0.02);
    }
}

#[test]
fn a_machine_with_magnets_runs_up_to_its_speed() {
    // The slow time constant is J R/K^2 with the correction for the inductance
    // from the characteristic equation.
    let bench = Bench::new(
        "components
           m = dc_permanent_magnet(J = {1e-4, 'kg*m^2'});
           s = dc_voltage(v0 = {24, 'V'});
           brake = constant_torque(t0 = {-0.3, 'N*m'});
         end
         connections
           connect(s.p, m.p); connect(s.n, m.n, *);
           connect(m.C, brake.C, *); connect(brake.R, m.R);
         end",
    );
    let (r, l, k, j) = (0.5, 0.5e-3, 0.07, 1e-4);
    let end = (24.0 - r * 0.3 / k) / k;
    let root = f64::sqrt(r * r / (4.0 * l * l) - k * k / (j * l));
    let (a, b) = (r / (2.0 * l) - root, r / (2.0 * l) + root);
    // w(0) = 0 and dw/dt(0) = -0.3/J.
    let slope = -0.3 / j;
    let first = -(b * end - slope) / (b - a);
    let second = -end - first;
    let mut run = bench.start(narrow());
    for time in [1e-3, 5e-3, 0.02, 0.1] {
        let wanted = end + first * f64::exp(-a * time) + second * f64::exp(-b * time);
        run.to(time);
        close(run.value("m.w"), wanted, 1e-5);
    }
    balanced(&bench.audit().source("s").source("brake"), 0.05);
}

#[test]
fn a_field_winding_can_have_its_own_supply_or_be_in_series() {
    for speed in [0.0, 150.0, 200.0] {
        let bench = held(
            "dc_wound(L_f = {4, 'H'})",
            speed,
            "s = dc_voltage(v0 = {220, 'V'}); e = dc_voltage(v0 = {165, 'V'});",
            "connect(s.p, m.p); connect(e.p, m.f); connect(s.n, e.n, m.n, m.g, *);",
        );
        let mut run = bench.start(narrow());
        run.to(0.5);
        let flux = 1.2 * 165.0 / 220.0;
        close(run.value("m.t_e"), flux * (220.0 - flux * speed) / 1.0, 1e-6);
        balanced(&bench.audit().source("s").source("e").source("drive"), 0.1);
    }
    for speed in [0.0, 100.0, 300.0] {
        let bench = held(
            "dc_wound(R_f = {0.5, 'Ohm'}, L_f = {10, 'mH'}, L_af = {0.05, 'H'})",
            speed,
            "s = dc_voltage(v0 = {220, 'V'});",
            "connect(s.p, m.p); connect(m.n, m.f); connect(s.n, m.g, *);",
        );
        let mut run = bench.start(narrow());
        run.to(0.4);
        let current = 220.0 / (1.0 + 0.5 + 0.05 * speed);
        close(run.value("m.t_e"), 0.05 * current * current, 1e-6);
        balanced(&bench.audit().source("s").source("drive"), 0.1);
    }
}

/// Torque, effective stator current and copper losses of the equivalent circuit
/// of the induction machine with its default values at 230.94 V.
fn circuit(slip: f64) -> (f64, f64, f64) {
    let volts = 400.0 / 3.0_f64.sqrt();
    let stator = Complex(1.4, 1.8);
    if slip == 0.0 {
        let current = (Complex(volts, 0.0) / (stator + Complex(0.0, 54.0))).size();
        return (0.0, current, 3.0 * 1.4 * current * current);
    }
    let rotor = Complex(1.4 / slip, 1.8);
    let magnet = Complex(0.0, 54.0);
    let current = Complex(volts, 0.0) / (stator + rotor.beside(magnet));
    let inner = current * magnet / (magnet + rotor);
    let gap = 3.0 * inner.size().powi(2) * 1.4 / slip;
    let copper = 3.0 * 1.4 * (current.size().powi(2) + inner.size().powi(2));
    (gap / (100.0 * PI / 2.0), current.size(), copper)
}

/// The energy in the fields of the induction machine and in its rotor, and its
/// losses. The flux in the air gap comes from both sides.
fn account<'a>(audit: Audit<'a>, inertia: f64, friction: f64) -> Audit<'a> {
    const NAMES: [&str; 6] =
        ["m.i_dq0(1)", "m.i_dq0(2)", "m.i_dq0(3)", "m.i_r(1)", "m.i_r(2)", "m.w"];
    let w = 100.0 * PI;
    audit
        .stores("m", &NAMES, move |x| {
            let gap = (x[0] + x[3]).powi(2) + (x[1] + x[4]).powi(2);
            let stator = x[0] * x[0] + x[1] * x[1] + x[2] * x[2];
            let rotor = x[3] * x[3] + x[4] * x[4];
            (54.0 * gap + 1.8 * stator + 1.8 * rotor) / w / 2.0 + inertia * x[5] * x[5] / 2.0
        })
        .dissipates("m", &NAMES, move |x| {
            1.4 * x[..5].iter().map(|x| x * x).sum::<f64>() + friction * x[5] * x[5]
        })
}

fn induction(slip: f64) -> Bench {
    held(
        "induction",
        (1.0 - slip) * 100.0 * PI / 2.0,
        &mains(400.0 * f64::sqrt(2.0 / 3.0), 0.0),
        STAR,
    )
}

#[test]
fn the_torque_of_an_induction_machine_is_that_of_its_circuit() {
    // Among others, the locked rotor (slip 1), braking, and a generator.
    for slip in [1.5, 1.0, 0.5, 0.2, 0.1, 0.03, 0.0, -0.05] {
        let mut run = induction(slip).start(quick());
        // A direct current in the gap of a rotor that is locked decays with about
        // L_m (1/R_s + 1/R_r) = 0.25 s; otherwise the motion ends it sooner.
        run.to(if slip == 1.0 { 4.0 } else { 0.4 });
        let (torque, current, copper) = circuit(slip);
        let found = run.value("m.t_e");
        assert!((found - torque).abs() < 1e-5 * 60.0, "slip {slip}: {found}, not {torque}");
        // Balanced phases have the length sqrt(3) times the effective value.
        let [d, q, zero] = run.three("m.i_dq0");
        close(d.hypot(q), 3.0_f64.sqrt() * current, 1e-5);
        assert!(zero.abs() < 1e-6);
        close(run.value("m.loss"), copper, 1e-5);
    }
    for slip in [1.0, -0.05] {
        let bench = induction(slip);
        let audit = bench.audit().source("s").source("drive");
        balanced(&account(audit, 0.01, 0.0), 0.05);
    }
}

#[test]
fn an_induction_machine_starts_and_finds_its_speed() {
    let bench = Bench::new(&format!(
        "components
           m = induction(J = {{0.02, 'kg*m^2'}}, D = {{0.01, 'N*m*s/rad'}});
           {}
           brake = constant_torque(t0 = {{-20, 'N*m'}});
         end
         connections
           {STAR} connect(brake.R, m.R); connect(brake.C, m.C, *);
         end",
        mains(400.0 * f64::sqrt(2.0 / 3.0), 0.0)
    ));
    let mut run = bench.start(quick());
    run.to(1.0);
    let slip = 1.0 - run.value("m.w") / (50.0 * PI);
    assert!((0.0..0.1).contains(&slip), "{slip}");
    close(circuit(slip).0, 20.0 + 0.01 * run.value("m.w"), 1e-5);
    balanced(&account(bench.audit().source("s").source("brake"), 0.02, 0.01), 0.1);
}

/// Steady state of a machine whose rotor turns at the frequency of the supply,
/// in peak values of a phase: torque without and copper losses.
/// `supply` and `flux` are peak values, and `delta` is the angle of the q axis
/// ahead of the voltage.
fn synchronous(supply: f64, own: f64, delta: f64, z: [f64; 3], pairs: f64) -> (f64, f64) {
    let [r, x_d, x_q] = z;
    // The voltage of the supply lies behind q, which is towards d.
    let (v_d, v_q) = (supply * delta.sin(), supply * delta.cos());
    // r i_d - x_q i_q = v_d and r i_q + x_d i_d = v_q - own.
    let bottom = r * r + x_d * x_q;
    let i_d = (r * v_d + x_q * (v_q - own)) / bottom;
    let i_q = (r * (v_q - own) - x_d * v_d) / bottom;
    let copper = 1.5 * r * (i_d * i_d + i_q * i_q);
    let power = 1.5 * (v_d * i_d + v_q * i_q) - copper;
    (power / (100.0 * PI / pairs), copper)
}

#[test]
fn a_machine_with_magnets_inside_has_two_kinds_of_torque() {
    for degrees in [-60.0_f64, 0.0, 35.0, 80.0, 120.0] {
        // The d axis starts at phase 1 and turns with the supply, so the q axis is
        // ahead of sin(100 pi t + shift) by 180 degrees less the shift.
        let delta = degrees.to_radians();
        let bench = held(
            "permanent_magnet_synchronous(pole_pairs = 3, L_q = {9, 'mH'}, psi_m = {0.2, 'Wb'})",
            100.0 * PI / 3.0,
            &mains(80.0, PI - delta),
            "connect(s.p, m.s); connect(s.n, m.n, *);",
        );
        let mut run = bench.start(quick());
        run.to(0.4);
        let z = [0.5, 0.4 * PI, 0.9 * PI];
        let (torque, copper) = synchronous(80.0, 20.0 * PI, delta, z, 3.0);
        close(run.value("m.t_e"), torque, 1e-5);
        close(run.value("m.loss"), copper, 1e-5);
        balanced(&bench.audit().source("s").source("drive"), 0.05);
    }
}

#[test]
fn magnets_give_their_voltage_and_losses_become_heat() {
    // Only resistors at the terminals: a circuit of one voltage and impedances.
    let bench = held(
        "permanent_magnet_synchronous(heat_port = true, D = {1e-3, 'N*m*s/rad'})",
        200.0,
        "load = three_phase_star_load(R = {4.5, 'Ohm'}, L = {0, 'H'});
         h = constant_temperature(T0 = {25, 'degC'});",
        "connect(m.s, load.p); connect(m.H, h.B); connect(h.A, *); connect(m.n, *);",
    );
    let mut run = bench.start(narrow());
    run.to(0.05);
    let volts = 400.0 * 0.1;
    let current = volts / 5.0_f64.hypot(400.0 * 4e-3);
    let [d, q, _] = run.three("m.i_dq0");
    close(d.hypot(q), 1.5_f64.sqrt() * current, 1e-6);
    close(run.value("m.t_e") * 200.0, -1.5 * 5.0 * current * current, 1e-6);
    let heat = 1.5 * 0.5 * current * current + 1e-3 * 200.0 * 200.0;
    close(-run.value("h.Q"), heat, 1e-6);
    balanced(&bench.audit().source("drive"), 0.05);
}

/// Reactances of the default synchronous machine in ohms, for 400 V and 1 MV A.
const BASE: f64 = 0.16;

/// Voltage of the field winding for a current of `amperes`, from the time
/// constant and the reactances of the datasheet.
fn field(amperes: f64) -> f64 {
    let w = 100.0 * PI;
    let own = (2.4 - 0.08) * BASE / w;
    let leakage = (2.4 - 0.08) * (0.2 - 0.08) / (2.4 - 0.2) * BASE / w;
    let turns = 400.0 / (w * own * 20.0);
    turns * turns * (own + leakage) / 2.0 * amperes
}

/// Starts with the field current that gives the nominal voltage.
const LOADED: &str = "synchronous(i_f = {value = {20, 'A'}, priority = priority.high}, \
    psi_F = {priority = priority.none}, i_D = {value = {0, 'A'}, priority = priority.high}, \
    psi_D = {priority = priority.none}";

fn generator(amperes: f64, supply: &str, wires: &str) -> Bench {
    held(
        &format!("{LOADED})"),
        50.0 * PI,
        &format!("e = dc_voltage(v0 = {{{}, 'V'}}); {supply}", field(amperes)),
        &format!("connect(e.p, m.f); connect(e.n, m.g, *); {wires}"),
    )
}

#[test]
fn a_synchronous_machine_has_the_torque_of_its_load_angle() {
    // Many periods are needed until the field is steady.
    let coarse =
        Settings { relative_tolerance: 1e-6, absolute_tolerance: 1e-7, ..Settings::default() };
    let peak = 400.0 * f64::sqrt(2.0 / 3.0);
    for (degrees, amperes) in [(20.0_f64, 40.0), (-30.0, 30.0), (25.0, 0.0)] {
        let delta = degrees.to_radians();
        let bench = generator(amperes, &mains(peak, PI - delta), STAR);
        let mut run = bench.start(coarse.clone());
        run.to(2.5);
        let z = [0.01 * BASE, 2.4 * BASE, 1.4 * BASE];
        let (torque, copper) = synchronous(peak, peak * amperes / 20.0, delta, z, 2.0);
        close(run.value("m.t_e"), torque, 5e-4);
        close(run.value("m.loss"), copper + field(amperes) * amperes, 5e-4);
        // The formula of the page, for the power that leaves, without resistance.
        let (e, v) = (400.0 * amperes / 20.0, 400.0);
        let formula = e * v * delta.sin() / z[1]
            + v * v * (1.0 / z[2] - 1.0 / z[1]) * (2.0 * delta).sin() / 2.0;
        close(-torque * 50.0 * PI, formula, 0.05);
    }
}

#[test]
fn a_synchronous_machine_keeps_its_energy() {
    let peak = 400.0 * f64::sqrt(2.0 / 3.0);
    let bench = generator(30.0, &mains(peak, 2.5), STAR);
    const NAMES: [&str; 6] =
        ["m.i_dq0(1)", "m.i_dq0(2)", "m.i_dq0(3)", "m.i_f", "m.i_D", "m.i_Q"];
    // Inductances for reactances, and the leakages of the windings of the rotor
    // from the usual relations.
    let base = BASE / (100.0 * PI);
    let turns = 400.0 / (100.0 * PI * 2.32 * base * 20.0);
    let one_field = 2.32 * 0.12 / 2.2;
    let one_d = 0.12 * 0.06 / 0.06;
    let one_q = 1.32 * 0.08 / 1.24;
    let audit = bench.audit().source("s").source("e").source("drive");
    let audit = audit
        .stores("m", &NAMES, move |x| {
            let (field, along) = (turns * x[3], x[0] + turns * x[3] + x[4]);
            let stator = 0.08 * (x[0] * x[0] + x[1] * x[1] + x[2] * x[2]);
            let rotor = one_field * field * field + one_d * x[4] * x[4] + one_q * x[5] * x[5];
            base * (stator + rotor + 2.32 * along * along + 1.32 * (x[1] + x[5]).powi(2)) / 2.0
        })
        .dissipates("m", &NAMES, move |x| {
            let resistance = |own: f64, leakage: f64, time: f64| base * (own + leakage) / time;
            let inner = 2.32 * one_field / (2.32 + one_field);
            0.01 * BASE * (x[0] * x[0] + x[1] * x[1] + x[2] * x[2])
                + resistance(2.32, one_field, 2.0) * (turns * x[3]).powi(2)
                + resistance(inner, one_d, 0.02) * x[4] * x[4]
                + resistance(1.32, one_q, 0.08) * x[5] * x[5]
        });
    balanced(&audit, 0.1);
}

#[test]
fn a_short_circuit_shows_the_reactances_of_the_datasheet() {
    // Without load, then all phases to ground at 50 ms.
    let speed = 50.0 * PI;
    let bench = Bench::new(&format!(
        "variables
           sum = {{value = {{0, 'C'}}, priority = priority.high}};
         end
         equations
           der(sum) == m.i_dq0(1);
         end
         components
           m = {LOADED}, w_rotor.value = {{{speed}, 'rad/s'}});
           drive = constant_angular_velocity(w0 = {{{speed}, 'rad/s'}});
           e = dc_voltage(v0 = {{{}, 'V'}});
           f = fault(t_start = {{50, 'ms'}}, duration = {{9, 's'}}, R_fault = {{1e-7, 'Ohm'}});
         end
         connections
           connect(m.R, drive.R); connect(m.C, drive.C, *);
           connect(e.p, m.f); connect(e.n, m.g, *);
           connect(m.s, f.p); connect(m.n, *);
         end",
        field(20.0)
    ));
    let mut run = bench.start(quick());
    run.to(0.049);
    // Field current i_f0 at nominal speed: the nominal voltage.
    let volts = run.three("m.v_dq0");
    close(volts[1], 400.0, 1e-4);
    assert!(volts[0].abs() < 0.1);
    // The usual formula neglects resistances and the effect of field and damper
    // on each other. An integration of the two axes with the same data, apart from
    // this package, differs from it by up to 5 %, and starts with -15090 A,
    // -11745 A and -9014 A.
    // The mean over a period removes what turns with the direct currents.
    let mut mean = |from: f64| {
        let before = run.to(0.05 + from).value("sum");
        (run.to(0.07 + from).value("sum") - before) / 0.02
    };
    let wanted = |from: f64| {
        let part = |tau: f64| tau / 0.02 * (f64::exp(-from / tau) - f64::exp(-(from + 0.02) / tau));
        let (slow, quick) = (2.0 * 0.2 / 2.4, 0.02 * 0.14 / 0.2);
        let share = 1.0 / 2.4
            + (1.0 / 0.2 - 1.0 / 2.4) * part(slow)
            + (1.0 / 0.14 - 1.0 / 0.2) * part(quick);
        -400.0 / BASE * share
    };
    for from in [0.0, 0.02, 0.06, 0.2, 0.5] {
        close(mean(from), wanted(from), 0.06);
    }
}

fn length(x: [f64; 3]) -> f64 {
    x.iter().map(|x| x * x).sum::<f64>().sqrt()
}

#[test]
fn the_transform_keeps_powers() {
    let bench = Bench::new(
        "components
           x = three_phase_sine(amp = {100, 'V'}, shift = {40, 'deg'});
           angle = foundation.signal.sources.constant(c = {25, 'deg'});
           there = to_rotor_frame(like = {1, 'V'});
           back = from_rotor_frame(like = {1, 'V'});
         end
         connections
           connect(x.y, there.x); connect(angle.y, there.theta, back.theta);
           connect(there.y, back.y);
         end",
    );
    let mut run = bench.start(narrow());
    run.to(1e-3);
    let [x, y, back] = ["x.y", "there.y", "back.x"].map(|name| run.three(name));
    let theta = 25.0_f64.to_radians();
    let turn = 2.0 * PI / 3.0;
    let phases = [0.0, turn, 2.0 * turn];
    for (x, shift) in x.iter().zip(phases) {
        close(*x, 100.0 * (0.1 * PI + 40.0_f64.to_radians() - shift).sin(), 1e-9);
    }
    let along = |angle: f64| {
        let parts = x.iter().zip(phases).map(|(x, shift)| x * (angle - shift).cos());
        f64::sqrt(2.0 / 3.0) * parts.sum::<f64>()
    };
    close(y[0], along(theta), 1e-9);
    close(y[1], along(theta + PI / 2.0), 1e-9);
    assert!(y[2].abs() < 1e-9);
    close(length(y), 1.5_f64.sqrt() * 100.0, 1e-9);
    for (a, b) in x.iter().zip(back) {
        close(b, *a, 1e-9);
    }
}

#[test]
fn wrong_machines_are_refused() {
    for (machine, message) in [
        ("dc_permanent_magnet(R_a = {0, 'Ohm'})", "R_a must be greater than 0 Ohm"),
        ("dc_wound(L_af = {0, 'H'})", "L_af must be greater than 0 H"),
        ("induction(X_m = {0, 'Ohm'})", "X_ls, X_lr and X_m must be greater than 0 Ohm"),
        ("induction(pole_pairs = 0)", "pole_pairs must be 1 or more"),
        ("permanent_magnet_synchronous(J = {0, 'kg*m^2'})", "J must be greater than 0 kg*m^2"),
        ("synchronous(x_d1 = 0.1)", "reactances must rise in the order x_l, x_d2, x_d1, x_d"),
    ] {
        let ports = match machine.split_once('(') {
            Some(("dc_permanent_magnet", _)) => "m.n",
            Some(("dc_wound", _)) => "m.n, m.g",
            Some(("synchronous", _)) => "m.n, m.g",
            _ => "m.n",
        };
        let sections = format!(
            "components
               m = {machine};
             end
             connections
               connect(m.C, *); connect({ports}, *);
             end"
        );
        let errors = match Bench::attempt(&sections) {
            Err(errors) => errors,
            Ok(bench) => {
                let options = rustscape::compiler::Options::default();
                match rustscape::compiler::compile(&bench.model, &options) {
                    Err(errors) => crate::bench::text(&errors),
                    Ok(_) => panic!("`{machine}` was accepted"),
                }
            }
        };
        assert!(errors.contains(message), "{errors}");
    }
}
