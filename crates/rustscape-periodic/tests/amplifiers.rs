//! Gain, compression and intercept of an amplifier with a cubic law, for which there are
//! closed forms, and the same against a run over time.

mod common;

use std::f64::consts::TAU;

use common::{Circuit, close, found, near, netlist, settled};
use rustscape_periodic::Request;

/// Slopes of the amplifier in S and A/V^3.
const FIRST: f64 = 0.02;
const THIRD: f64 = -0.004;
const LOAD: f64 = 500.0;
const STORE: f64 = 100e-12;

/// `i = FIRST v + THIRD v^3` into a resistor and a capacitor.
fn amplifier(sources: &str) -> Circuit {
    netlist(&format!(
        "cubic
        {sources}
        b1 0 out i = {FIRST}*v(in) + ({THIRD})*v(in)*v(in)*v(in)
        r1 out 0 {LOAD}
        c1 out 0 {STORE}
        .tran 1n 1u
        .end"
    ))
}

/// The size of the load at a frequency.
fn load(frequency: f64) -> f64 {
    LOAD / (1.0 + (TAU * frequency * LOAD * STORE).powi(2)).sqrt()
}

/// The gain with an amplitude of one tone.
fn gain(amplitude: f64) -> f64 {
    let circuit = amplifier(&format!("v1 in 0 sin(0 {amplitude} 10meg)"));
    let state = found(&circuit.experiment, &Request::one_tone(10e6).with_harmonics(5));
    let (input, output) = (circuit.node("in"), circuit.node("out"));
    state.gain((output, [1, 0]), (input, [1, 0])).unwrap().abs()
}

#[test]
fn gain_and_compression_follow_the_formula() {
    near(gain(1e-3), FIRST * load(10e6), 1e-6);
    // The gain falls by 1 dB where 3/4 |a3| A^2 = (1 - 10^(-1/20)) a1.
    let compressed = ((1.0 - 10.0_f64.powf(-0.05)) * 4.0 / 3.0 * (FIRST / THIRD).abs()).sqrt();
    let drop = 20.0 * (gain(compressed) / gain(1e-4)).log10();
    close(drop, -1.0, 1e-6);
}

#[test]
fn the_intercept_follows_the_formula() {
    let (first, second, size) = (10e6, 11.3e6, 0.05);
    let circuit = amplifier(&format!(
        "v1 in a sin(0 {size} {first})
        v2 a 0 sin(0 {size} {second})"
    ));
    let state = found(&circuit.experiment, &Request::two_tones(first, second));
    let part = |product| state.amplitude(circuit.node("out"), product).unwrap().abs();
    let (wanted, unwanted) =
        (part([1, 0]) / load(first), part([2, -1]) / load(2.0 * first - second));
    near(wanted, (FIRST + 9.0 / 4.0 * THIRD * size * size) * size, 1e-8);
    near(unwanted, 0.75 * THIRD.abs() * size.powi(3), 1e-8);
    // Where the straight lines of both meet.
    let intercept = size * (FIRST * size / unwanted).sqrt();
    near(intercept, (4.0 / 3.0 * (FIRST / THIRD).abs()).sqrt(), 1e-8);
    // The fifth order has none, as the law has no such term.
    assert!(part([3, -2]) < 1e-9 * part([1, 0]));
}

#[test]
fn a_transistor_amplifier_agrees_with_a_run_over_time() {
    let circuit = netlist(
        "common emitter
        vcc vcc 0 12
        vs s 0 sin(0 0.03 1meg)
        rs s a 50
        c1 a b 100n
        rb1 vcc b 47k
        rb2 b 0 10k
        rc vcc c 2.2k
        re e 0 470
        ce e x 1u
        rx x 0 10
        q1 c b e npn
        cl c 0 10p
        .model npn npn(is=1e-15 bf=150 vaf=80 cje=2p cjc=1p tf=0.3n rb=100)
        .tran 1n 1u
        .end",
    );
    let state = found(&circuit.experiment, &Request::one_tone(1e6).with_harmonics(12));
    let out = circuit.node("c");
    // The coupling takes long to settle, so the run starts from the state itself.
    let followed = state.follow(&circuit.experiment, 5);
    let followed = common::good(followed);
    assert!(followed.last.value < 1e-4, "{followed:?}");
    let run = settled(&circuit.experiment, &[out], 1e6, 200.0, &[1, 2]);
    for (k, own) in (1..).zip(&run[0]) {
        let state = state.amplitude(out, [k, 0]).unwrap();
        close((state - *own).abs(), 0.0, 1e-3 * run[0][0].abs());
    }
}
