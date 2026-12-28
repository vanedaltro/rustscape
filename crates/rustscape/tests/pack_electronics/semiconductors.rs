//! Transistors, diodes and thyristors of circuit boards against the equations of their
//! junctions and numbers of data sheets.

use std::f64::consts::PI;

use crate::bench;
use crate::board::{K_Q, circuit, circuit_with, integrals, passes};
use crate::near;

const S: &str = "electronics.semiconductors";

fn part(name: &str, values: &str) -> String {
    format!("{S}.{name}({values})")
}

#[test]
fn a_bipolar_transistor_meets_its_data_sheet() {
    // 0.68 V and a gain of 180 at 10 mA and 5 V, and 0.2 V at 50 mA with 5 mA at the base.
    let sheet = "parameters
        [I_s, beta_F, R_c] = electronics.data_sheets.bipolar_transistor({0.68, 'V'}, {10, 'mA'}, 180, {5, 'V'},
            {80, 'V'}, {0.2, 'V'}, {50, 'mA'}, {5, 'mA'}, 4, {300.15, 'K'});
      end";
    for (kind, sign) in [("n", 1.0), ("p", -1.0)] {
        let q = part(
            "bipolar_transistor",
            &format!(
                "polarity = {S}.polarity.{kind}, I_s = I_s, beta_F = beta_F, R_c = R_c, R_b = {{0, 'Ohm'}}, V_A = {{80, 'V'}}"
            ),
        );
        let volts = |v: f64| format!("V {}", sign * v);
        let amperes = |i: f64| format!("I {}", sign * i);
        let mut run = bench(&circuit_with(
            sheet,
            &[
                ("active", &q),
                ("vc", &volts(5.0)),
                ("ib", &amperes(10e-3 / 180.0)),
                ("closed", &q),
                ("ic", &amperes(50e-3)),
                ("base", &amperes(5e-3)),
            ],
            "vc.p active.c; ib.n active.b; ic.n closed.c; base.n closed.b;
             vc.n ib.p active.e ic.p base.p closed.e 0",
        ));
        run.to(1e-3);
        near(run.value("active.i_c"), sign * 10e-3, 2e-3);
        near(run.value("active.b.v"), sign * 0.68, 1e-3);
        near(run.value("closed.c.v"), sign * 0.2, 2e-3);
        run.audit(&["vc", "ib", "ic", "base"]);
    }
}

#[test]
fn a_bipolar_transistor_follows_ebers_and_moll() {
    let v_t = K_Q * 300.15;
    let own = "I_s = {2e-14, 'A'}, beta_F = 150, beta_R = 3, V_A = {50, 'V'}, R_b = {0, 'Ohm'}, R_c = {0, 'Ohm'}";
    // Active, saturated, with collector and emitter exchanged, and closed.
    for (v_be, v_ce) in [(0.6, 5.0), (0.65, 0.05), (0.0, -0.6), (-2.0, 3.0)] {
        let mut run = bench(&circuit(
            &[
                ("q", &part("bipolar_transistor", own)),
                ("b", &format!("V {v_be}")),
                ("c", &format!("V {v_ce}")),
            ],
            "b.p q.b; c.p q.c; b.n c.n q.e 0",
        ));
        let forward = 2e-14 * (f64::exp(v_be / v_t) - 1.0);
        let reverse = 2e-14 * (f64::exp((v_be - v_ce) / v_t) - 1.0);
        let early = 1.0 + f64::abs(v_ce) / 50.0;
        run.to(1e-3);
        let currents = (forward - reverse) * early - reverse / 3.0;
        run.is("q.i_c", currents, 1e-6 * currents.abs() + 1e-15);
        let base = forward / 150.0 + reverse / 3.0;
        run.is("q.i_b", base, 1e-6 * base.abs() + 1e-15);
        run.audit(&["b", "c"]);
    }
}

#[test]
fn a_saturated_transistor_opens_after_its_storage_time() {
    // 5 mA close the base, then 2 mA empty it. The charge t_R i_R of the collector junction must go first
    // (charge control, as in textbooks): t_s = tau log((I_1 + I_2)/(I_c/beta + I_2)).
    let (beta, reverse, t_r, collector) = (100.0, 4.0, 1e-6, 1e-2);
    let mut run = bench(&circuit(
        &[
            (
                "q",
                &part(
                    "bipolar_transistor",
                    "beta_F = 100, beta_R = 4, V_A = {1e6, 'V'}, t_R = {1, 'us'}, t_F = {0, 's'}, C_be = {0.01, 'pF'}, C_bc = {0.01, 'pF'}, R_b = {0, 'Ohm'}",
                ),
            ),
            ("s", "V 10"),
            ("r", "R 1000"),
            ("open", "I -2e-3"),
            (
                "close",
                "foundation.electrical.sources.pulse_current(i_high = {7, 'mA'}, t_width = {50, 'us'}, t_rise = {1, 'ns'}, t_fall = {1, 'ns'}, t_period = {1, 's'}, t_delay = {1, 'us'})",
            ),
            ("d", "foundation.electrical.elements.diode(Vf = {0.5, 'V'})"),
        ],
        "s.p r.p; r.n q.c; open.n close.n q.b d.n; s.n q.e open.p close.p d.p 0",
    ));
    let start = 51e-6 + 2e-9;
    let opens = passes(&mut run, "q.c.v", 0.5, start, 2e-9) - start;
    let share = (1.0 + 1.0 / reverse) / beta + 1.0 / reverse;
    let tau = t_r * (1.0 + 1.0 / beta) / share;
    let currents = collector * 0.995;
    let expected = tau * f64::ln((5e-3 + 2e-3) / (currents / beta + 2e-3));
    near(opens, expected, 0.02);
    run.to(60e-6).audit(&["s", "open", "close"]);
}

#[test]
fn the_gain_of_a_transistor_falls_with_its_transition_frequency() {
    // A tenth of f_T: |h| = beta/sqrt(1 + (beta f/f_T)^2). A small current swings around 1 mA.
    let (f_t, f, beta): (f64, f64, f64) = (100e6, 10e6, 200.0);
    let w = 2.0 * PI * f;
    let before = "parameters
         t_F = electronics.data_sheets.transit_time({100, 'MHz'}, {1, 'mA'}, {8, 'pF'}, {4, 'pF'}, {300.15, 'K'});
       end"
        .to_owned()
        + &integrals(&[
            ("s", "nA*us", &format!("q.i_c*sin({w}*time*{{1, '1/s'}})")),
            ("c", "nA*us", &format!("q.i_c*cos({w}*time*{{1, '1/s'}})")),
        ]);
    let mut run = bench(&circuit_with(
        &before,
        &[
            ("q", &part("bipolar_transistor", "t_F = t_F, V_A = {1e6, 'V'}, R_c = {0, 'Ohm'}")),
            ("v", "V 5"),
            ("b", "I 5e-6"),
            (
                "wave",
                "foundation.electrical.sources.ac_current(amp = {0.05, 'uA'}, frequency = {10, 'MHz'})",
            ),
        ],
        "v.p q.c; b.n wave.n q.b; v.n b.p wave.p q.e 0",
    ));
    let begin = 40e-6;
    run.to(begin);
    let (s, c) = (run.value("s"), run.value("c"));
    run.to(begin + 10.0 / f);
    let parts = f64::hypot(run.value("s") - s, run.value("c") - c);
    let gain = parts * 2.0 / (10.0 / f) / 0.05e-6;
    // Without its collector the junction there carries C_bc of the current that beta does not see.
    near(gain, beta / f64::sqrt(1.0 + (beta * f / f_t).powi(2)), 0.02);
}

const FET: &str = "V_th = {2, 'V'}, K = {0.5, 'A/V^2'}, lambda = {0.02, '1/V'}, R_d = {0, 'Ohm'}, G_off = {1e-12, '1/Ohm'}";

#[test]
fn a_field_effect_transistor_has_its_three_regions() {
    for (kind, sign) in [("n", 1.0), ("p", -1.0)] {
        // Closed, linear, saturated, backward through the channel.
        for (gate, drain, expected) in [
            (1.5, 10.0, 1e-11),
            (6.0, 1.0, 0.5 * (4.0 - 0.5) * 1.02),
            (4.0, 10.0, 0.5 * 2.0 * 1.2),
            (6.0, -0.5, -0.5 * (4.5 * 0.5 - 0.125) * 1.01),
        ] {
            let mut run = bench(&circuit(
                &[
                    (
                        "t",
                        &part(
                            "field_effect_transistor",
                            &format!("polarity = {S}.polarity.{kind}, {FET}"),
                        ),
                    ),
                    ("g", &format!("V {}", sign * gate)),
                    ("d", &format!("V {}", sign * drain)),
                ],
                "g.p t.g; d.p t.d; g.n d.n t.s 0",
            ));
            run.to(1e-3).is("t.i_d", sign * expected, 1e-6 * f64::abs(expected));
            run.audit(&["g", "d"]);
        }
    }
    // The body diode carries what flows backward while the gate is closed.
    let mut run = bench(&circuit(
        &[("t", &part("field_effect_transistor", FET)), ("i", "I 2"), ("g", "V 0")],
        "i.p t.d; g.p t.g; i.n t.s g.n 0",
    ));
    run.to(1e-3).is("t.d.v", -0.7 - 2.0 * 0.03, 1e-6);
    run.audit(&["i"]);
}

#[test]
fn a_field_effect_transistor_meets_its_data_sheet() {
    // 1.7 V at 0.25 mA, 12 S at 5 A, and 30 mOhm at 4.5 V.
    let sheet = "parameters
        [K, V_th, R_d] = electronics.data_sheets.field_effect_transistor({1.7, 'V'}, {0.25, 'mA'}, {12, 'A/V'}, {5, 'A'}, {30, 'mOhm'}, {4.5, 'V'});
      end";
    let t = part("field_effect_transistor", "K = K, V_th = V_th, R_d = R_d, lambda = {0, '1/V'}");
    let mut run = bench(&circuit_with(
        sheet,
        &[
            ("small", &t),
            ("i1", "I 0.25e-3"),
            ("on", &t),
            ("i2", "I 0.1"),
            ("g2", "V 4.5"),
            ("low", &t),
            ("high", &t),
            ("d", "V 10"),
            ("g3", "V 2.51"),
            ("g4", "V 2.53"),
        ],
        "i1.n small.d small.g; i2.n on.d; g2.p on.g; d.p low.d high.d; g3.p low.g; g4.p high.g;
         i1.p i2.p small.s on.s g2.n low.s high.s d.n g3.n g4.n 0",
    ));
    run.to(1e-3).is("small.g.v", 1.7, 1e-4);
    near(run.value("on.d.v") / 0.1, 0.03, 2e-3);
    let slope = (run.value("high.i_d") - run.value("low.i_d")) / 0.02;
    // The transconductance grows with the root of the current.
    let current = f64::midpoint(run.value("high.i_d"), run.value("low.i_d"));
    near(slope, 12.0 * f64::sqrt(current / 5.0), 1e-3);
}

#[test]
fn a_constant_gate_current_needs_the_time_of_the_plateau() {
    // 1 mA charges the gate while the transistor takes over 1 A from a diode at 20 V. The drain falls as fast
    // as C_rss lets it: 60 pF * 20 V/1 mA = 1.2 us.
    let mut run = bench(&circuit(
        &[
            ("t", &part("field_effect_transistor", "lambda = {0, '1/V'}")),
            ("g", "I 1e-3"),
            ("load", "I 1"),
            ("s", "V 20"),
            ("d", "foundation.electrical.elements.diode(Vf = {0, 'V'}, R_on = {1, 'mOhm'})"),
            ("z", &part("zener_diode", "V_z = {10, 'V'}, I_z = {1, 'mA'}")),
        ],
        "g.n t.g z.n; load.n t.d d.p; d.n s.p load.p; g.p t.s s.n z.p 0",
    ));
    // The load lifts the drain from 0 V within some nanoseconds first.
    let begins = passes(&mut run, "t.d.v", 18.0, 1e-8, 1e-9);
    let ends = passes(&mut run, "t.d.v", 2.0, begins + 1e-9, 1e-9);
    // The channel also takes the current of C_oss, which bends the plateau a little.
    near(ends - begins, 60e-12 * 16.0 / 1e-3, 0.02);
    run.to(1e-4).audit(&["g", "s", "load"]);
}

#[test]
fn a_zener_diode_meets_its_data_sheet() {
    // 5.6 V at 5 mA, with 40 Ohm there and 400 Ohm at 0.25 mA.
    let sheet = "parameters
        [V_k, R_s] = electronics.data_sheets.zener_diode({5, 'mA'}, {40, 'Ohm'}, {0.25, 'mA'}, {400, 'Ohm'});
      end";
    let z = |warm: f64| {
        part(
            "zener_diode",
            &format!(
                "V_z = {{5.6, 'V'}}, V_k = V_k, R_s = R_s, TC = {{4e-4, '1/K'}}, T_j = {{{warm}, 'K'}}"
            ),
        )
    };
    let volts = |amperes: f64, warm: f64| {
        let mut run = bench(&circuit_with(
            sheet,
            &[("z", &z(warm)), ("i", &format!("I {amperes}"))],
            "i.n z.n; i.p z.p 0",
        ));
        run.to(1e-3).audit(&["i"]);
        run.value("z.n.v")
    };
    near(volts(5e-3, 298.15), 5.6, 1e-6);
    for (current, ohms) in [(5e-3, 40.0), (0.25e-3, 400.0)] {
        let rise = volts(current * 1.01, 298.15) - volts(current * 0.99, 298.15);
        near(rise / (0.02 * current), ohms, 1e-3);
    }
    near(volts(5e-3, 348.15), 5.6 * 1.02, 1e-6);
    // Forward 0.7 V at the same current.
    near(volts(-5e-3, 298.15), -0.7, 1e-6);
}

#[test]
fn a_schottky_diode_leaks_more_when_it_is_warm() {
    let sheet = "parameters
        [I_s, R_s] = electronics.data_sheets.diode_curve({0.32, 'V'}, {0.1, 'A'}, {0.45, 'V'}, {1, 'A'}, 1.05, {298.15, 'K'});
      end";
    let current = |volts: f64, warm: f64| {
        let d = part("schottky_diode", &format!("I_s = I_s, R_s = R_s, T_j = {{{warm}, 'K'}}"));
        let mut run = bench(&circuit_with(
            sheet,
            &[("d", &d), ("v", &format!("V {volts}"))],
            "v.p d.p; v.n d.n 0",
        ));
        run.to(1e-3).audit(&["v"]);
        run.value("d.i")
    };
    near(current(0.32, 298.15), 0.1, 1e-3);
    near(current(0.45, 298.15), 1.0, 1e-3);
    // The diode of Shockley's equation takes its share besides the 20 uA.
    let cold = current(-40.0, 298.15);
    let own = -current(-1.0, 298.15) - 20e-6 / 40.0;
    near(-cold, 20e-6 + own, 1e-6);
    // Thermionic emission over 0.7 V: (T/T0)^2 exp(0.7 V/(k/q) (1/T0 - 1/T)) from 25 to 75 degC.
    let grows = |n: f64| {
        (348.15_f64 / 298.15).powf(2.0 / n)
            * f64::exp(0.7 / n / K_Q * (1.0 / 298.15 - 1.0 / 348.15))
    };
    near(-current(-40.0, 348.15), 20e-6 * grows(1.0) + own * grows(1.05), 1e-5);
}

/// Integral of a function with many steps.
fn area(from: f64, to: f64, f: impl Fn(f64) -> f64) -> f64 {
    let steps = 100_000;
    let width = (to - from) / f64::from(steps);
    (0..steps).map(|k| f(from + (f64::from(k) + 0.5) * width) * width).sum()
}

const MAINS: &str =
    "foundation.electrical.sources.ac_voltage(amp = {325, 'V'}, frequency = {50, 'Hz'})";

/// Pulses of 5 V for the gate, 0.2 ms long, from `delay` seconds on after each `period`.
fn gate(delay: f64, period: f64) -> String {
    format!(
        "foundation.electrical.sources.pulse_voltage(v_high = {{5, 'V'}}, t_delay = {{{delay}, 's'}}, t_width = {{0.2, 'ms'}}, t_period = {{{period}, 's'}})"
    )
}

#[test]
fn a_thyristor_controls_the_phase_and_stops_by_itself() {
    // Fired at 60 degrees, with 100 Ohm at 230 V. The last 6 mA are gone sooner than the charge that
    // keeps it conducting for 20 us, so it stops without a current.
    let start = 0.01 / 3.0;
    let mut run = bench(&circuit_with(
        &integrals(&[("q", "A*s", "t.i")]),
        &[
            ("t", &part("thyristor", "")),
            ("s", MAINS),
            ("r", "R 100"),
            ("g", &gate(start, 0.02)),
            ("rg", "R 100"),
        ],
        "s.p r.p; r.n t.a; g.p rg.p; rg.n t.g; s.n t.k g.n 0",
    ));
    let w = 100.0 * PI;
    let current = |t: f64| (325.0 * f64::sin(w * t) - 0.85) / 100.04;
    // The gate needs half of its rising edge of 1 us.
    let stops = 0.01 - f64::asin(0.85 / 325.0) / w;
    let expected = area(start, stops, current);
    run.to(0.02);
    near(run.value("q"), expected, 2e-4);
    run.to(0.06);
    near(run.value("q"), 3.0 * expected, 2e-4);
    run.audit(&["s", "g"]);
}

#[test]
fn a_thyristor_needs_its_latching_current_and_holds_until_it_is_nearly_gone() {
    // 12 V rise the current in 100 mH by 111 A/s, so 10 mA need 90 us.
    let fired = |width: f64| {
        let mut run = bench(&circuit(
            &[
                ("t", &part("thyristor", "")),
                ("s", "V 12"),
                ("r", "R 100"),
                ("l", "L 0.1"),
                ("g", &format!("P 5 1e-5 {width}")),
                ("rg", "R 100"),
                ("rs", "R 1e5"),
            ],
            "s.p r.p; r.n l.p; l.n t.a rs.p; g.p rg.p; rg.n t.g; s.n t.k g.n rs.n 0",
        ));
        run.to(0.02).audit(&["s", "g"]);
        run.value("t.i")
    };
    assert!(fired(60e-6) < 1e-4, "it holds without its latching current");
    near(fired(150e-6), (12.0 - 0.85) / 100.04, 1e-3);
    // The current is lowered by 1 A/s from 20 mA. It stops 20 us after 6 mA and stays so when the current is asked for again.
    let mut run = bench(&circuit(
        &[
            ("t", &part("thyristor", "")),
            ("s", "foundation.electrical.sources.controlled_voltage"),
            (
                "wave",
                "foundation.signal.sources.time_table(t_table = {[0, 10, 30, 40], 'ms'}, y_table = {[20, 20, 0, 20], 'V'})",
            ),
            ("r", "R 1000"),
            ("g", "P 5 1e-4 1e-3"),
            ("rg", "R 100"),
        ],
        "wave.y s.vT; s.p r.p; r.n t.a; g.p rg.p; rg.n t.g; s.n t.k g.n 0",
    ));
    // (V - 0.85 V)/1000.04 Ohm = 6 mA at 6.85 V, 13.15 ms after the fall begins.
    run.to(0.023_165);
    assert!(run.value("t.i") > 5.9e-3, "{}", run.value("t.i"));
    run.to(0.023_175);
    assert!(run.value("t.i") < 1e-5, "{}", run.value("t.i"));
    run.to(0.05);
    assert!(run.value("t.i") < 1e-5, "{}", run.value("t.i"));
}

#[test]
fn a_triac_dims_a_lamp() {
    // Fired at 90 degrees of each half wave, also by the negative gate in the second one.
    let mut run = bench(&circuit_with(
        &integrals(&[("q", "J", "r.v*r.i"), ("total", "A*s", "r.i")]),
        &[
            ("t", &part("triac", "")),
            ("s", MAINS),
            ("r", "R 500"),
            ("g", &gate(0.005, 0.01)),
            ("rg", "R 50"),
        ],
        "s.p r.p; r.n t.a; g.p rg.p; rg.n t.g; s.n t.k g.n 0",
    ));
    let w = 100.0 * PI;
    // It conducts for 20 us after the current has fallen to 15 mA.
    let stops = 0.01 - f64::asin((0.9 + 500.05 * 15e-3) / 325.0) / w + 20e-6;
    let half = area(0.005, stops, |t| 500.0 * ((325.0 * f64::sin(w * t) - 0.9) / 500.05).powi(2));
    run.to(0.04);
    near(run.value("q"), 4.0 * half, 5e-4);
    assert!(run.value("total").abs() < 1e-6, "both halves differ");
    run.audit(&["s", "g"]);
    // A steady current of the gate lets nearly the whole wave pass, in either direction of the gate.
    for volts in [5.0, -5.0] {
        let mut run = bench(&circuit_with(
            &integrals(&[("q", "J", "r.v*r.i")]),
            &[
                ("t", &part("triac", "")),
                ("s", MAINS),
                ("r", "R 500"),
                ("g", &format!("V {volts}")),
                ("rg", "R 50"),
            ],
            "s.p r.p; r.n t.a; g.p rg.p; rg.n t.g; s.n t.k g.n 0",
        ));
        run.to(0.04);
        near(run.value("q"), 0.04 * 325.0_f64.powi(2) / 1000.0, 0.01);
    }
}

#[test]
fn an_optocoupler_meets_its_data_sheet() {
    // Twice 5 mA in the diode with a ratio of 0.8, on another potential.
    let o = part("optocoupler", "CTR = 0.8, t_r = {4, 'us'}");
    let mut run = bench(&circuit(
        &[("o", &o), ("i", "P 1000 1e-6 1"), ("ri", "R 2e5"), ("v", "V 5"), ("lift", "V 300")],
        "i.p ri.p; ri.n o.p; v.p o.c; v.n o.e lift.p; i.n o.n lift.n 0",
    ));
    let current = 0.8 * (1000.0 - 1.2) / 2e5;
    let low = passes(&mut run, "o.i_c", 0.1 * current, 1.001e-6, 1e-8);
    let high = passes(&mut run, "o.i_c", 0.9 * current, low, 1e-8);
    near(high - low, 4e-6, 2e-3);
    run.to(1e-3).is("o.p.v", 1.2, 1e-3).is("o.i_c", current, 1e-6);
    run.audit(&["i", "v", "lift"]);
    // Saturated: 0.15 V at 1 mA.
    let mut run = bench(&circuit(
        &[("o", &o), ("i", "I 5e-3"), ("c", "I 1e-3")],
        "i.n o.p; c.n o.c; i.p o.n c.p o.e 0",
    ));
    run.to(1e-3).is("o.c.v", 0.15, 1e-6);
}

#[test]
fn a_gate_that_is_fed_from_the_anode_does_not_make_endless_events() {
    // The usual switch for mains: firing takes away the current of the gate, and the coil lets the
    // current of the load grow slowly. It must still pass nearly the whole wave.
    let mut run = bench(&circuit_with(
        &integrals(&[("q", "J", "r.v*r.i")]),
        &[("t", &part("triac", "")), ("s", MAINS), ("r", "R 100"), ("l", "L 0.1"), ("rg", "R 330")],
        "s.p r.p; r.n l.p; l.n t.a rg.p; rg.n t.g; s.n t.k 0",
    ));
    let before = run.to(0.2).value("q");
    let heat = run.to(0.22).value("q") - before;
    let ohms = f64::hypot(100.0, 100.0 * PI * 0.1);
    // 0.9 V of 325 V are lost, and a gap of some degrees at each change of the direction.
    near(heat, (325.0 / ohms).powi(2) / 2.0 * 100.0 * 0.02, 0.02);
    run.audit(&["s"]);
    // 8 mA are less than the thyristor needs to hold without its gate, so it fires again and again.
    let mut run = bench(&circuit(
        &[("t", &part("thyristor", "")), ("s", "V 12"), ("r", "R 1500"), ("rg", "R 330")],
        "s.p r.p; r.n t.a rg.p; rg.n t.g; s.n t.k 0",
    ));
    run.to(5.01e-3);
    near(run.value("r.i"), (12.0 - 0.85) / 1500.0, 0.01);
    run.audit(&["s"]);
}

#[test]
fn junctions_follow_steep_edges_at_any_tolerance() {
    // Two Zener diodes against each other limit pulses of 12 V with edges of 10 ns, as at a gate.
    // An optocoupler switches a transistor.
    let pulses = |volts: f64| {
        format!(
            "foundation.electrical.sources.pulse_voltage(v_high = {{{volts}, 'V'}}, t_delay = {{10, 'us'}}, t_width = {{100, 'us'}}, t_rise = {{10, 'ns'}}, t_fall = {{10, 'ns'}}, t_period = {{200, 'us'}})"
        )
    };
    let z = part("zener_diode", "");
    let clamp = circuit(
        &[("g", &pulses(12.0)), ("r", "R 330"), ("a", &z), ("b", &z)],
        "g.p r.p; r.n a.n; a.p b.p; b.n g.n 0",
    );
    let coupled = circuit(
        &[
            ("g", &pulses(5.0)),
            ("ri", "R 330"),
            ("o", &part("optocoupler", "")),
            ("v", "V 5"),
            ("up", "R 1000"),
            ("t", &part("field_effect_transistor", "")),
            ("r", "R 10"),
        ],
        "g.p ri.p; ri.n o.p; v.p up.p r.p; up.n o.c t.g; r.n t.d; v.n o.e o.n g.n t.s 0",
    );
    // Forward 0.7 V at 5 mA and the knee of 5.1 V, with 10 Ohm each.
    let v_t = K_Q * 298.15;
    let volts =
        |i: f64| 5.1 + 0.09 * f64::ln(i / 5e-3) + 0.7 + v_t * f64::ln(i / 5e-3) + 20.0 * (i - 5e-3);
    let mut current = 10e-3;
    for _ in 0..50 {
        current = (12.0 - volts(current)) / 330.0;
    }
    for step in 0..12 {
        let relative_tolerance = 10_f64.powf(-3.0 - 0.5 * f64::from(step));
        let settings = rustscape::solver::Settings {
            relative_tolerance,
            absolute_tolerance: relative_tolerance * 1e-3,
            ..crate::usual()
        };
        let mut run = crate::board::run_with(settings.clone(), &clamp);
        run.to(0.9e-4);
        near(run.value("r.i"), current, 2e-3);
        run.to(1e-3);
        let mut run = crate::board::run_with(settings, &coupled);
        run.to(1e-3);
        near(run.value("r.i"), 0.4985, 2e-3);
    }
}
