//! Circuits with a periodic steady state, against closed forms and runs over time.

mod common;

use common::{close, found, near, netlist, scape, settled};
use rustscape_periodic::{Drive, Request};

#[test]
fn a_filter_answers_like_its_formula() {
    let circuit = netlist(
        "rc
        v1 in 0 sin(1 2 1k)
        r1 in out 1k
        c1 out 0 100n
        .tran 1u 1m
        .end",
    );
    let state = found(&circuit.experiment, &Request::one_tone(1e3).with_harmonics(4));
    let out = circuit.node("out");
    close(state.mean(out).unwrap(), 1.0, 1e-9);
    // 2 sin(w t) is the amplitude -2j, and the filter is 1/(1 + j w RC).
    let x = std::f64::consts::TAU * 1e3 * 1e3 * 100e-9;
    let size = 2.0 / (1.0 + x * x).sqrt();
    let part = state.amplitude(out, [1, 0]).unwrap();
    near(part.abs(), size, 1e-9);
    close(part.arg(), -std::f64::consts::FRAC_PI_2 - x.atan(), 1e-9);
    assert!(state.amplitude(out, [2, 0]).unwrap().abs() < 1e-12);
}

#[test]
fn a_rectifier_agrees_with_a_run_over_time() {
    let circuit = netlist(
        "rectifier
        v1 in 0 sin(0 5 1k)
        d1 in out dio
        r1 out 0 1k
        c1 out 0 1u
        .model dio d(is=1e-14 rs=1 cjo=2p)
        .tran 1u 1m
        .end",
    );
    let state = found(&circuit.experiment, &Request::one_tone(1e3).with_harmonics(60));
    let out = circuit.node("out");
    let run = settled(&circuit.experiment, &[out], 1e3, 20.0, &[0, 1, 2, 3]);
    for (k, own) in (0..).zip(&run[0]) {
        let state = state.amplitude(out, [k, 0]).unwrap();
        close((state - *own).abs(), 0.0, 1e-5 * run[0][0].abs());
    }
}

#[test]
fn an_input_follows_a_wave() {
    let model = scape(&["component low
        inputs
            u = {0, 'V'};
        end
        variables
            v = {0, 'V'};
        end
        equations
            der(v) == (u - v)/{1, 'ms'};
        end
    end"]);
    let wave = Drive { input: "u".into(), mean: 2.0, amplitude: 1.0, frequency: 50.0, phase: 0.0 };
    let state = found(&model, &Request::one_tone(50.0).with_drive(wave));
    close(state.mean("v").unwrap(), 2.0, 1e-9);
    let x = std::f64::consts::TAU * 50.0 * 1e-3;
    near(state.amplitude("v", [1, 0]).unwrap().abs(), 1.0 / (1.0 + x * x).sqrt(), 1e-9);
    near(state.amplitude("u", [1, 0]).unwrap().re, 1.0, 1e-9);
}
