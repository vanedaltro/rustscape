//! Machines against their equivalent circuits, at speeds that are held.

use std::f64::consts::PI;

use rustscape::results::Audit;
use rustscape::solver::Settings;

use crate::bench::{Bench, balanced, close, narrow, stated};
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
        let audit = || bench.audit().source("s").source("drive");
        stated(
            audit,
            "m",
            |audit| {
                audit
                    .stores("m", &["m.i", "m.w"], |x| 0.25e-3 * x[0] * x[0] + 0.005 * x[1] * x[1])
                    .dissipates("m", &["m.i", "m.w"], |x| 0.5 * x[0] * x[0] + 1e-4 * x[1] * x[1])
            },
            0.02,
        );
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
    let (slow, quick) = (r / (2.0 * l) - root, r / (2.0 * l) + root);
    // w(0) = 0 and dw/dt(0) = -0.3/J.
    let slope = -0.3 / j;
    let first = -(quick * end - slope) / (quick - slow);
    let second = -end - first;
    let mut run = bench.start(narrow());
    for time in [1e-3, 5e-3, 0.02, 0.1] {
        let wanted = end + first * f64::exp(-slow * time) + second * f64::exp(-quick * time);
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
fn account(audit: Audit<'_>, inertia: f64, friction: f64) -> Audit<'_> {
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
    let coarse =
        Settings { relative_tolerance: 1e-6, absolute_tolerance: 1e-7, ..Settings::default() };
    for slip in [1.5, 1.0, 0.2, 0.03, 0.0, -0.05] {
        let mut run = induction(slip).start(coarse.clone());
        // A direct current in the gap of a rotor that is locked decays with about
        // L_m (1/R_s + 1/R_r) = 0.25 s; otherwise the motion ends it sooner.
        run.to(if slip == 1.0 { 2.5 } else { 0.4 });
        let (torque, current, copper) = circuit(slip);
        let found = run.value("m.t_e");
        assert!((found - torque).abs() < 1e-4 * 60.0, "slip {slip}: {found}, not {torque}");
        // Balanced phases have the length sqrt(3) times the effective value.
        let [d, q, zero] = run.three("m.i_dq0");
        close(d.hypot(q), 3.0_f64.sqrt() * current, 1e-4);
        assert!(zero.abs() < 1e-5);
        close(run.value("m.loss"), copper, 1e-4);
    }
    for slip in [1.0, -0.05] {
        let bench = induction(slip);
        let audit = || bench.audit().source("s").source("drive");
        stated(audit, "m", |audit| account(audit, 0.01, 0.0), 0.05);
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
    let audit = || bench.audit().source("s").source("brake");
    stated(audit, "m", |audit| account(audit, 0.02, 0.01), 0.1);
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
fn field(amperes: f64, time: f64) -> f64 {
    let w = 100.0 * PI;
    let own = (2.4 - 0.08) * BASE / w;
    let leakage = (2.4 - 0.08) * (0.2 - 0.08) / (2.4 - 0.2) * BASE / w;
    let turns = 400.0 / (w * own * 20.0);
    turns * turns * (own + leakage) / time * amperes
}

/// Starts with the field current that gives the nominal voltage.
const LOADED: &str = "synchronous(i_f = {value = {20, 'A'}, priority = priority.high}, \
    psi_F = {priority = priority.none}, i_D = {value = {0, 'A'}, priority = priority.high}, \
    psi_D = {priority = priority.none}";

fn generator(amperes: f64, time: f64, supply: &str, wires: &str) -> Bench {
    held(
        &format!("{LOADED}, T_d01 = {{{time}, 's'}})"),
        50.0 * PI,
        &format!("e = dc_voltage(v0 = {{{}, 'V'}}); {supply}", field(amperes, time)),
        &format!("connect(e.p, m.f); connect(e.n, m.g, *); {wires}"),
    )
}

#[test]
fn a_synchronous_machine_has_the_torque_of_its_load_angle() {
    let peak = 400.0 * f64::sqrt(2.0 / 3.0);
    for (degrees, amperes) in [(20.0_f64, 40.0), (-30.0, 30.0), (25.0, 0.0)] {
        let delta = degrees.to_radians();
        let bench = generator(amperes, 0.3, &mains(peak, PI - delta), STAR);
        let mut run = bench.start(quick());
        run.to(0.6);
        let z = [0.01 * BASE, 2.4 * BASE, 1.4 * BASE];
        let (torque, copper) = synchronous(peak, peak * amperes / 20.0, delta, z, 2.0);
        close(run.value("m.t_e"), torque, 5e-4);
        close(run.value("m.loss"), copper + field(amperes, 0.3) * amperes, 5e-4);
        // The formula of the page, for the power that leaves, without resistance.
        let (e, v) = (400.0 * amperes / 20.0, 400.0);
        let formula = e * v * delta.sin() / z[1]
            + v * v * (1.0 / z[2] - 1.0 / z[1]) * (2.0 * delta).sin() / 2.0;
        close(-torque * 50.0 * PI, formula, 0.05);
    }
}

#[test]
fn a_synchronous_machine_keeps_its_energy() {
    const NAMES: [&str; 6] = ["m.i_dq0(1)", "m.i_dq0(2)", "m.i_dq0(3)", "m.i_f", "m.i_D", "m.i_Q"];

    let peak = 400.0 * f64::sqrt(2.0 / 3.0);
    let bench = generator(30.0, 2.0, &mains(peak, 2.5), STAR);
    // Inductances for reactances, and the leakages of the windings of the rotor
    // from the usual relations.
    let base = BASE / (100.0 * PI);
    let turns = 400.0 / (100.0 * PI * 2.32 * base * 20.0);
    let one_field = 2.32 * 0.12 / 2.2;
    let one_d = 0.12 * 0.06 / 0.06;
    let one_q = 1.32 * 0.08 / 1.24;
    let audit = || bench.audit().source("s").source("e").source("drive");
    stated(
        audit,
        "m",
        |audit| {
            audit
                .stores("m", &NAMES, move |x| {
                    let (field, along) = (turns * x[3], x[0] + turns * x[3] + x[4]);
                    let stator = 0.08 * (x[0] * x[0] + x[1] * x[1] + x[2] * x[2]);
                    let rotor =
                        one_field * field * field + one_d * x[4] * x[4] + one_q * x[5] * x[5];
                    base * (stator + rotor + 2.32 * along * along + 1.32 * (x[1] + x[5]).powi(2))
                        / 2.0
                })
                .dissipates("m", &NAMES, move |x| {
                    let resistance =
                        |own: f64, leakage: f64, time: f64| base * (own + leakage) / time;
                    let inner = 2.32 * one_field / (2.32 + one_field);
                    0.01 * BASE * (x[0] * x[0] + x[1] * x[1] + x[2] * x[2])
                        + resistance(2.32, one_field, 2.0) * (turns * x[3]).powi(2)
                        + resistance(inner, one_d, 0.02) * x[4] * x[4]
                        + resistance(1.32, one_q, 0.08) * x[5] * x[5]
                })
        },
        0.1,
    );
}

/// The mean current along d in each period after a short circuit at the nominal
/// voltage, from the two axes of the default machine in relative values, by the
/// method of Runge and Kutta.
fn short_circuit() -> Vec<f64> {
    let speed = 100.0 * PI;
    let (own_d, own_q, leak) = (2.32, 1.32, 0.08);
    let (field, damper, across) = (2.32 * 0.12 / 2.2, 0.12 * 0.06 / 0.06, 1.32 * 0.08 / 1.24);
    let r_field = (own_d + field) / (speed * 2.0);
    let r_damper = (damper + own_d * field / (own_d + field)) / (speed * 0.02);
    let r_across = (own_q + across) / (speed * 0.08);
    // The flux of the gap from the fluxes of all windings, per axis.
    let gap_d = 1.0 / (1.0 / own_d + 1.0 / leak + 1.0 / field + 1.0 / damper);
    let gap_q = 1.0 / (1.0 / own_q + 1.0 / leak + 1.0 / across);
    let slope = |x: [f64; 6]| {
        let [psi_d, psi_q, psi_f, psi_k, psi_l, _] = x;
        let along = gap_d * (psi_d / leak + psi_f / field + psi_k / damper);
        let ahead = gap_q * (psi_q / leak + psi_l / across);
        let (i_d, i_q) = ((psi_d - along) / leak, (psi_q - ahead) / leak);
        [
            speed * (psi_q - 0.01 * i_d),
            speed * (-psi_d - 0.01 * i_q),
            speed * r_field * (1.0 / own_d - (psi_f - along) / field),
            -speed * r_damper * (psi_k - along) / damper,
            -speed * r_across * (psi_l - ahead) / across,
            i_d,
        ]
    };
    // Without load the field current 1/own_d gives the flux 1 of the gap.
    let mut x = [1.0, 0.0, 1.0 + field / own_d, 1.0, 0.0, 0.0];
    let step = 0.02 / 2000.0;
    let mut means = Vec::new();
    for _ in 0..26 {
        let before = x[5];
        for _ in 0..2000 {
            let along = |s: [f64; 6], h: f64| std::array::from_fn(|k| x[k] + h * s[k]);
            let first = slope(x);
            let second = slope(along(first, step / 2.0));
            let third = slope(along(second, step / 2.0));
            let last = slope(along(third, step));
            x = std::array::from_fn(|k| {
                x[k] + step / 6.0 * (first[k] + 2.0 * second[k] + 2.0 * third[k] + last[k])
            });
        }
        means.push((x[5] - before) / 0.02 * 400.0 / BASE);
    }
    means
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
        field(20.0, 2.0)
    ));
    let mut run = bench.start(quick());
    run.to(0.049);
    // Field current i_f0 at nominal speed: the nominal voltage.
    let volts = run.three("m.v_dq0");
    close(volts[1], 400.0, 1e-4);
    assert!(volts[0].abs() < 0.1);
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
    // The usual formula neglects resistances and the effect of field and damper
    // on each other, so the integration of the two axes decides.
    let exact = short_circuit();
    for from in [0_u8, 1, 3, 10, 25] {
        let found = mean(0.02 * f64::from(from));
        close(found, exact[usize::from(from)], 1e-4);
        close(found, wanted(0.02 * f64::from(from)), 0.06);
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
        ("induction(pole_pairs = 1.5)", "pole_pairs must be a whole number"),
        ("permanent_magnet_synchronous(J = {0, 'kg*m^2'})", "J must be greater than 0 kg*m^2"),
        ("synchronous(x_d1 = 0.1)", "reactances must rise in the order x_l, x_d2, x_d1, x_d"),
    ] {
        let ports = match machine.split_once('(') {
            Some(("dc_wound" | "synchronous", _)) => "m.n, m.g",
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

/// The currents in the frame of the rotor are constant, up to rounding. This
/// noise is no oscillation that keeps the steps short; the sines of the phases
/// do. Attempts to let it die out took a fifth more steps, 774 instead of 639.
#[test]
fn noise_in_constant_currents_costs_no_steps() {
    let bench = Bench::new(
        "components
           drive = constant_angular_velocity(w0 = {200, 'rad/s'});
           machine = permanent_magnet_synchronous(w_rotor.value = {200, 'rad/s'});
           meter = power_meter;
           load = three_phase_star_load(R = {4.5, 'Ohm'});
         end
         connections
           connect(drive.R, machine.R); connect(drive.C, machine.C, *); connect(machine.s, meter.p);
           connect(meter.n, load.p); connect(load.n, *);
         end",
    );
    let settings =
        Settings { relative_tolerance: 1e-6, absolute_tolerance: 1e-9, ..Settings::default() };
    let mut run = bench.start(settings);
    run.to(0.1);
    // 40 V behind 0.5 Ohm + 4.5 Ohm and 1.6 Ohm.
    close(run.value("meter.A"), 40.0 / f64::hypot(5.0, 1.6) / 2.0_f64.sqrt(), 1e-4);
    let steps = run.simulator.statistics().steps;
    assert!(steps < 700, "{steps} steps");
}
