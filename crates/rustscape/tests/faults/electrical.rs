//! Electrical, magnetic and thermal parts.

use std::f64::consts::PI;

use crate::faults::{Case, case, check};

const IMPORTS: &str = "import foundation.electrical.elements.*;
import foundation.electrical.sources.*;
import foundation.signal.sources.constant;";

/// 12 V and 2 Ohm in series with a part `x`.
fn series(fault: &str, part: &str, choice: &str, stop: f64) -> Case {
    case(
        fault,
        &format!(
            "s = dc_voltage(v0 = {{12, 'V'}}); r1 = resistor(R = {{2, 'Ohm'}}); g = reference;
             x = {part};"
        ),
        "s.p r1.p; r1.n x.p; x.n s.n g.V",
        choice,
        stop,
    )
}

fn passive() -> Vec<Case> {
    let resistor = "resistor(R = {4, 'Ohm'})";
    let capacitor = "capacitor(c = {1, 'mF'}, r = {1, 'Ohm'}, vc.value = {5, 'V'})";
    let inductor = "inductor(l = {10, 'mH'}, r = {0.5, 'Ohm'})";
    // Before the fault at 2 ms: 3 Ohm charge 1 mF from 5 V, and 2.5 Ohm let the
    // current of 10 mH rise from 0.
    let charged = 12.0 - 7.0 * (-2.0_f64 / 3.0).exp();
    let rising = 4.8 * (1.0 - (-0.5_f64).exp());
    vec![
        series("electrical.elements.resistor.open", resistor, "x.open(from = 1 ms)", 2e-3)
            .is("x.i", 12.0 / 1_000_002.0, 1e-10)
            .is("x.v", 12.0 * 1e6 / 1_000_002.0, 1e-6),
        series("electrical.elements.resistor.shorted", resistor, "x.shorted(from = 1 ms)", 2e-3)
            .is("x.i", 12.0 / 2.001, 1e-6),
        series(
            "electrical.elements.resistor.drifted",
            resistor,
            "x.drifted(factor = 3, from = 1 ms, growth = 4 ms)",
            3e-3,
        )
        .is("x.i", 12.0 / 10.0, 1e-8),
        series(
            "electrical.elements.capacitor.open",
            capacitor,
            "x.open(from = 2 ms, resistance = 1 kOhm)",
            0.102,
        )
        .is("x.vc", 12.0 - (12.0 - charged) * (-0.1_f64 / 1.002).exp(), 1e-6),
        series("electrical.elements.capacitor.shorted", capacitor, "x.shorted(from = 2 ms)", 4e-3)
            .is("x.i", 12.0 / 3.001, 1e-6)
            .is("x.vc", 12.0 / 3001.0, 1e-7),
        series(
            "electrical.elements.capacitor.dried",
            capacitor,
            "x.dried(from = 2 ms, share = 0.5, added = 2 Ohm)",
            5e-3,
        )
        .is("x.vc", 12.0 - (12.0 - charged) * (-3.0_f64 / (5.0 * 0.5)).exp(), 1e-6),
        series("electrical.elements.inductor.open", inductor, "x.open(from = 2 ms)", 3e-3).is(
            "x.i",
            12.0 / 1_000_002.0,
            1e-9,
        ),
        series(
            "electrical.elements.inductor.shorted",
            inductor,
            "x.shorted(from = 2 ms, share = 0.2)",
            4e-3,
        )
        .is("x.i", 5.0 + (rising - 5.0) * (-2.0_f64 * 2.4 / 6.4).exp(), 1e-6),
    ]
}

fn switching() -> Vec<Case> {
    let mut cases = vec![
        series("electrical.elements.diode.open", "diode", "x.open(from = 1 ms)", 2e-3)
            .is("x.i", 12e-9, 1e-13),
        case(
            "electrical.elements.diode.shorted",
            "s = dc_voltage(v0 = {-12, 'V'}); r1 = resistor(R = {2, 'Ohm'}); g = reference; x = diode;",
            "s.p r1.p; r1.n x.p; x.n s.n g.V",
            "x.shorted(from = 1 ms)",
            2e-3,
        )
        .is("x.i", -12.0 / 2.001, 1e-6),
        series(
            "electrical.elements.exponential_diode.open",
            "exponential_diode",
            "x.open(from = 1 ms)",
            2e-3,
        )
        .is("x.i", 12e-9, 1e-13),
        series(
            "electrical.elements.exponential_diode.shorted",
            "exponential_diode(R_s = {0.5, 'Ohm'})",
            "x.shorted(from = 1 ms)",
            2e-3,
        )
        .is("x.i", 12.0 / 2.501, 1e-6),
    ];
    for kind in ["controlled_switch", "smooth_controlled_switch"] {
        let stated = |name: &str, signal: f64, choice: &str| {
            case(
                &format!("electrical.elements.{kind}.{name}"),
                &format!(
                    "s = dc_voltage(v0 = {{12, 'V'}}); r1 = resistor(R = {{2, 'Ohm'}}); g = reference;
                     x = {kind}; hand = constant(c = {{{signal}, 'V'}});"
                ),
                "s.p r1.p; r1.n x.p; x.n s.n g.V; hand.y x.vT",
                choice,
                2e-3,
            )
        };
        cases.push(stated("stuck_open", 1.0, "x.stuck_open(from = 1 ms)").is("x.i", 12e-8, 1e-12));
        cases.push(stated("stuck_closed", 0.0, "x.stuck_closed(from = 1 ms)").is(
            "x.i",
            12.0 / 2.01,
            1e-6,
        ));
        cases.push(stated("worn", 1.0, "x.worn(from = 1 ms)").is("x.i", 12.0 / 2.1, 1e-6));
    }
    cases
}

fn amplifier(name: &str, choice: &str) -> Case {
    // The output is loaded with 100 Ohm to 10 V, as much as its own resistance.
    case(
        &format!("electrical.band_limited_amplifier.{name}"),
        "s = dc_voltage(v0 = {10, 'V'}); x = band_limited_op_amp(R_out = {100, 'Ohm'});
         signal = dc_voltage(v0 = {0.1, 'mV'}); load = resistor(R = {100, 'Ohm'}); g = reference;",
        "s.p load.p; load.n x.out; signal.p x.p; x.n signal.n s.n g.V",
        choice,
        2e-3,
    )
}

fn three_phases() -> Vec<Case> {
    // At 7 ms: each voltage against the neutral of the source.
    let phase = |k: f64| 325.0 * (2.0 * PI * 50.0 * 7e-3 - k * 2.0 * PI / 3.0).sin();
    let reactance = 2.0 * PI * 50.0 * 0.03;
    let behind = |k: f64| {
        let angle = 2.0 * PI * 50.0 * 7e-3 + PI / 6.0 - k * 2.0 * PI / 3.0;
        325.0 * 3.0_f64.sqrt() / reactance.hypot(10.0) * (angle - reactance.atan2(10.0)).sin()
    };
    let star = "s = three_phase_voltage; x = three_phase_star_load; n = resistor(R = {1, 'GOhm'}); g = reference;";
    let star = star.replace("{1, 'GOhm'}", "{1e9, 'Ohm'}");
    let nets = "s.p x.p; x.n n.p; n.n s.n g.V";
    let delta =
        "s = three_phase_voltage; x = three_phase_delta_load(R = {20, 'Ohm'}); g = reference;";
    vec![
        // The two others are in series between their terminals.
        case(
            "electrical.elements.three_phase_star_load.lost_phase",
            &star,
            nets,
            "x.lost_phase(from = 3 ms, phase = 2)",
            7e-3,
        )
        .is("x.I(1)", (phase(0.0) - phase(2.0)) / 20.0, 1e-3)
        .is("x.I(2)", 0.0, 1e-3)
        .is("x.I(3)", (phase(2.0) - phase(0.0)) / 20.0, 1e-3),
        case(
            "electrical.elements.three_phase_delta_load.lost_branch",
            delta,
            "s.p x.p; s.n g.V",
            "x.lost_branch(from = 3 ms, branch = 3)",
            7e-3,
        )
        .is("x.I(1)", (phase(0.0) - phase(1.0)) / 20.0, 1e-3)
        .is("x.I(3)", (phase(2.0) - phase(1.0)) / 20.0, 1e-3),
        // Ten periods later, with 30 mH in each branch: 325 sqrt(3) V behind each.
        case(
            "electrical.elements.three_phase_delta_load.lost_branch",
            &delta.replace("{20, 'Ohm'}", "{10, 'Ohm'}, L = {30, 'mH'}"),
            "s.p x.p; s.n g.V",
            "x.lost_branch(from = 3 ms, branch = 2)",
            0.207,
        )
        .is("x.I_b(1)", behind(0.0), 1e-3)
        .is("x.I_b(3)", behind(2.0), 1e-3)
        // Only the first branch is left at the second phase.
        .is("x.I(2)", -behind(0.0), 1e-3)
        .stores("x", 0.015 * (behind(0.0).powi(2) + behind(2.0).powi(2)), 1e-2),
    ]
}

fn magnets_and_heat() -> Vec<Case> {
    let machine = |kind: &str, source: &str, domain: &str, port: &str| {
        case(
            &format!("electrical.elements.{kind}.weakened"),
            &format!(
                "drive = foundation.mechanical.sources.{source}; x = {kind}(K = {{0.1, 'V*s/{port}'}});
                 load = resistor(R = {{10, 'Ohm'}}); g = reference; frame = foundation.mechanical.{domain}.reference;"
            ),
            &format!("drive.R x.R; drive.C x.C frame.{}; x.p load.p; x.n load.n g.V", if port == "rad" { "W" } else { "V" }),
            "x.weakened(from = 1 ms)",
            2e-3,
        )
        .is("load.i", 0.8, 1e-6)
    };
    // 10 mm of air with 100 mm^2.
    let reluctance = 0.01 / (4e-7 * PI * 1e-4);
    vec![
        machine("rotational_converter", "constant_angular_velocity(w0 = {100, 'rad/s'})", "rotational", "rad"),
        machine("translational_converter", "constant_velocity(v0 = {100, 'm/s'})", "translational", "m"),
        case(
            "magnetic.elements.electromagnetic_converter.shorted",
            "s = dc_voltage(v0 = {12, 'V'}); r1 = resistor(R = {2, 'Ohm'}); g = reference;
             x = foundation.magnetic.elements.electromagnetic_converter;
             gap = foundation.magnetic.elements.reluctance; zero = foundation.magnetic.elements.reference;",
            "s.p r1.p; r1.n x.p; x.n s.n g.V; x.N gap.N; x.S gap.S zero.N",
            "x.shorted(from = 0.1 ms, share = 0.2)",
            1e-3,
        )
        .is("gap.phi", 80.0 * 6.0 / reluctance, 1e-11),
        case(
            "magnetic.sources.mmf.weakened",
            "x = foundation.magnetic.sources.mmf; gap = foundation.magnetic.elements.reluctance;
             zero = foundation.magnetic.elements.reference;",
            "x.N gap.N; x.S gap.S zero.N",
            "x.weakened(from = 1 ms, growth = 2 ms)",
            2e-3,
        )
        .is("gap.phi", 90.0 / reluctance, 1e-13),
        warm("convection(area = {0.1, 'm^2'})", "thermal.elements.convection.fan_stopped", "x.fan_stopped(from = 1 s)", 50.0 * 0.1 * 20.0 * 0.2),
        warm("resistance(resistance = {2, 'K/W'})", "thermal.elements.resistance.loosened", "x.loosened(from = 1 s, factor = 4)", 50.0 / 8.0),
    ]
}

/// A part between 50 K above the surroundings and these.
fn warm(part: &str, fault: &str, choice: &str, heat: f64) -> Case {
    case(
        fault,
        &format!(
            "hot = foundation.thermal.sources.constant_temperature(T0 = {{343.15, 'K'}});
             air = foundation.thermal.sources.constant_temperature(T0 = {{293.15, 'K'}});
             zero = foundation.thermal.elements.reference; x = foundation.thermal.elements.{part};"
        ),
        "zero.H hot.A air.A; hot.B x.A; x.B air.B",
        choice,
        2.0,
    )
    .is("x.Q", heat, 1e-9)
}

pub fn cases() -> Vec<Case> {
    let mut cases = passive();
    cases.extend(switching());
    cases.push(amplifier("stuck", "x.stuck(from = 1 ms, voltage = -4 V)").is("load.v", 7.0, 1e-9));
    cases.push(amplifier("dead", "x.dead(from = 1 ms, leakage = 1 mS)").is(
        "load.v",
        10.0 - 10.0 / 1.1,
        1e-9,
    ));
    cases.extend(three_phases());
    cases.extend(magnets_and_heat());
    cases
}

#[test]
fn electrical_magnetic_and_thermal_faults_do_what_they_say() {
    check("", IMPORTS, &cases());
}
