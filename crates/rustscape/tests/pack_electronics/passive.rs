//! Capacitors, coils and crystals with their losses against closed forms.

use std::f64::consts::PI;

use crate::bench;
use crate::bench::account;
use crate::board::{circuit, circuit_with, integrals, run_with};
use crate::near;
use crate::usual;

/// Size of the wave with the angular frequency `w` in a variable, from ten periods at the end.
fn wave(
    parts: &[(&str, &str)],
    nets: &str,
    variable: &str,
    unit: &str,
    w: f64,
    settle: f64,
) -> f64 {
    let period = 2.0 * PI / w;
    let sections = circuit_with(
        &integrals(&[
            ("sine", unit, &format!("{variable}*sin({w}*time*{{1, '1/s'}})")),
            ("cosine", unit, &format!("{variable}*cos({w}*time*{{1, '1/s'}})")),
        ]),
        parts,
        nets,
    );
    let mut run = bench(&sections);
    run.to(settle);
    let (s, c) = (run.value("sine"), run.value("cosine"));
    run.to(settle + 10.0 * period);
    run.audit(&["i"]);
    f64::hypot(run.value("sine") - s, run.value("cosine") - c) * 2.0 / (10.0 * period)
}

fn tone(amperes: f64, hertz: f64) -> String {
    format!(
        "foundation.electrical.sources.ac_current(amp = {{{amperes}, 'A'}}, frequency = {{{hertz}, 'Hz'}})"
    )
}

#[test]
fn a_capacitor_has_the_impedance_of_its_three_parts() {
    // 10 uF, 4 mOhm and 1 nH meet their resonance at 1.59 MHz, where only the resistance is left.
    let resonance = 1.0 / (2.0 * PI * f64::sqrt(10e-6 * 1e-9));
    for hertz in [resonance / 10.0, resonance, resonance * 10.0] {
        let w = 2.0 * PI * hertz;
        let ohms = f64::hypot(4e-3, w * 1e-9 - 1.0 / (w * 10e-6));
        // The capacitor starts at rest, so its mean voltage stays, but no wave.
        let volts = wave(
            &[("i", &tone(1.0, hertz)), ("c", "electronics.passive.real_capacitor")],
            "i.n c.p; i.p c.n 0",
            "c.v",
            "mV*us",
            w,
            1e-6,
        );
        near(volts, ohms, 2e-3);
    }
}

#[test]
fn a_ceramic_capacitor_loses_capacitance_under_voltage() {
    // A constant current I gives C_0 V_h atan(v/V_h) = I t. After v = V_h, half of the capacitance is left.
    let part = "electronics.passive.real_capacitor(bias = true, ESR = {0, 'Ohm'}, R_leak = {1e6, 'MOhm'}, i_l = {value = {10, 'mA'}, priority = priority.high})";
    let mut run = bench(&circuit(&[("i", "I 10e-3"), ("c", part)], "i.n c.p; i.p c.n 0"));
    let half = 10e-6 * 8.0 * PI / 4.0 / 10e-3;
    run.to(half).is("c.v", 8.0, 1e-6);
    let slope = run.to(half * 1.001).value("c.v") - 8.0;
    near(slope, 10e-3 * half * 0.001 / 5e-6, 2e-3);
    let report = run.audit(&["i"]);
    let stored = 10e-6 * 64.0 / 2.0 * f64::ln(1.0 + (run.value("c.v") / 8.0).powi(2));
    account(&report, "c", stored, 0.0);
    // With 1 MOhm beside the 50 MOhm of its own leakage, it loses its charge with 9.8 s.
    let mut run = bench(&circuit(
        &[
            (
                "c",
                "electronics.passive.real_capacitor(v_c = {value = {5, 'V'}, priority = priority.high})",
            ),
            ("r", "R 1e6"),
        ],
        "c.p r.p; c.n r.n 0",
    ));
    near(run.to(500.0 / 51.0).value("c.v"), 5.0 * f64::exp(-1.0), 1e-4);
}

#[test]
fn a_coil_saturates_as_stated_and_keeps_its_energy_account() {
    // Without resistances, 10 V raise the flux by 10 V*t = L_inf i + (L_0 - L_inf) I_h atan(i/I_h).
    let part = "electronics.passive.saturating_inductor(R = {0, 'Ohm'}, R_core = {1, 'MOhm'})";
    let mut run = bench(&circuit(&[("v", "V 10"), ("l", part)], "v.p l.p; v.n l.n 0"));
    let reach = 3.0 * f64::sqrt(0.65 / 0.3);
    let flux = |i: f64| 22e-6 * (0.05 * i + 0.95 * reach * f64::atan(i / reach));
    near(run.to(1e-9).value("l.L"), 22e-6, 1e-6);
    for (i, share) in [(3.0, 0.7), (30.0, 0.05 + 0.95 / (1.0 + (30.0 / reach).powi(2)))] {
        run.to(flux(i) / 10.0).is("l.i_m", i, 1e-5 * i);
        near(run.value("l.L"), share * 22e-6, 1e-5);
    }
    let report = run.audit(&["v"]);
    let stored =
        22e-6 / 2.0 * (0.05 * 900.0 + 0.95 * reach.powi(2) * f64::ln(1.0 + (30.0 / reach).powi(2)));
    account(&report, "l", stored, 10.0 * 10.0 / 1e6 * flux(30.0) / 10.0);
    // At rest the winding is left, and a wave makes heat in the core.
    let mut run = bench(&circuit(
        &[("v", "V 0.1"), ("l", "electronics.passive.saturating_inductor")],
        "v.p l.p; v.n l.n 0",
    ));
    run.to(20e-3).is("l.i", 2.0, 1e-6);
}

#[test]
fn coupled_coils_transform_voltages_and_currents() {
    let part = |more: &str| {
        format!(
            "electronics.passive.coupled_coils(R_1 = {{0, 'Ohm'}}, R_2 = {{0, 'Ohm'}}, I_sat = {{1000, 'A'}}, R_core = {{1000, 'MOhm'}}{more})"
        )
    };
    // Open: k n times the voltage. The input shows L_1.
    let mut run = bench(&circuit(
        &[("v", "V 10"), ("t", &part("")), ("r", "R 1e9")],
        "v.p t.a; t.c r.p; v.n t.b t.d r.n 0",
    ));
    run.to(1e-5).is("r.v", 10.0 * 0.98 * 0.5, 1e-6).is("t.i_1", 1.0, 1e-5);
    run.audit(&["v"]);
    // Short: L_1 (1 - k^2) is left, and the currents have the ratio k/n.
    let mut run = bench(&circuit(&[("v", "V 10"), ("t", &part(""))], "v.p t.a; v.n t.b t.c t.d 0"));
    let current = 10.0 * 1e-6 / (100e-6 * (1.0 - 0.98 * 0.98));
    run.to(1e-6);
    near(run.value("t.i_1"), current, 1e-5);
    near(run.value("t.i_2"), -0.98 / 0.5 * current, 1e-5);
    run.audit(&["v"]);
    // With its losses and its saturation it keeps its account.
    let mut run = bench(&circuit(
        &[
            (
                "v",
                "foundation.electrical.sources.ac_voltage(amp = {40, 'V'}, frequency = {10, 'kHz'})",
            ),
            ("t", "electronics.passive.coupled_coils"),
            ("r", "R 10"),
        ],
        "v.p t.a; t.c r.p; v.n t.b t.d r.n 0",
    ));
    run.to(1e-3);
    assert!(run.value("t.i_m").abs() < 100.0);
    run.audit(&["v"]);
}

#[test]
fn a_crystal_has_two_resonances() {
    // A quality of 100 and C_p = 50 C_1 keep the run short. f_s is 1 MHz.
    let part = "electronics.passive.crystal(f_s = {1, 'MHz'}, C_1 = {1, 'pF'}, C_p = {50, 'pF'}, R_1 = {1591.5494, 'Ohm'})";
    let ohms = |hertz: f64| {
        let w = 2.0 * PI * hertz;
        let volts = wave(
            &[("i", &tone(1e-3, hertz)), ("x", part), ("bias", "R 1e6")],
            "i.n x.p bias.p; i.p x.n bias.n 0",
            "x.v",
            "mV*us",
            w,
            1e-3,
        );
        volts / 1e-3
    };
    // The impedance of the circuit of Butterworth and Van Dyke, with complex numbers by hand.
    let expected = |hertz: f64| {
        let w = 2.0 * PI * hertz;
        let coil = 1.0 / ((2.0 * PI * 1e6_f64).powi(2) * 1e-12);
        let (r, x) = (1591.5494, w * coil - 1.0 / (w * 1e-12));
        let size = r * r + x * x;
        let (g, b) = (r / size + 1e-6, w * 50e-12 - x / size);
        1.0 / f64::hypot(g, b)
    };
    let parallel = 1e6 * f64::sqrt(1.0 + 1.0 / 50.0);
    for hertz in [1e6, parallel, 1.1e6] {
        near(ohms(hertz), expected(hertz), 3e-3);
    }
    assert!(expected(parallel) > 3.0 * expected(1e6));
    // Left alone with its ends joined, the current falls with 2 L_1/R_1 = Q/(pi f_s).
    let mut run = bench(&circuit(
        &[
            (
                "x",
                &part.replace(')', ", i_1.value = {1, 'A'})").replace("'Ohm'}, i_1", "'Ohm'}, i_1"),
            ),
            ("r", "R 1e-3"),
        ],
        "x.p r.p; x.n r.n 0",
    ));
    let period = 1e-6 / f64::sqrt(1.0 - 1.0 / (4.0 * 100.0 * 100.0));
    run.to(20.0 * period);
    near(run.value("x.i_1"), f64::exp(-PI * 20.0 * period * 1e6 / 100.0), 1e-3);
}

#[test]
fn a_transistor_and_coupled_coils_make_a_flyback_converter() {
    // The field of the leakage has to go somewhere: into the clamp at the first winding.
    let mut run = run_with(
        usual(),
        &circuit(
            &[
                ("s", "V 24"),
                ("t", "electronics.passive.coupled_coils"),
                ("q", "electronics.semiconductors.field_effect_transistor"),
                (
                    "g",
                    "foundation.electrical.sources.pulse_voltage(v_high = {8, 'V'}, t_width = {4, 'us'}, t_rise = {20, 'ns'}, t_fall = {20, 'ns'}, t_period = {10, 'us'})",
                ),
                (
                    "clamp",
                    "electronics.protection.transient_suppressor(V_br = {60, 'V'}, V_clamp = {70, 'V'}, I_pulse = {5, 'A'})",
                ),
                ("d", "electronics.semiconductors.schottky_diode"),
                (
                    "c",
                    "foundation.electrical.elements.capacitor(c = {10, 'uF'}, vc.value = {7.5, 'V'})",
                ),
                ("r", "R 10"),
            ],
            "s.p t.a; t.b q.d clamp.p; g.p q.g; t.d d.p; d.n c.p r.p; s.n g.n q.s clamp.n c.n r.n t.c 0",
        ),
    );
    // Without losses 0.5*24 V*0.4/0.6 = 8 V. The capacitor starts near what is left of it.
    run.to(200e-6);
    let volts = run.value("r.v");
    assert!(volts > 7.2 && volts < 8.0, "{volts}");
    run.audit(&["s", "g"]);
}
