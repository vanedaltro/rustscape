//! Circuits with a periodic steady state, against closed forms and runs over time.

mod common;

use common::{close, found, near, netlist, refusal, scape, settled};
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

#[test]
fn waves_for_one_input_are_added() {
    let model = scape(&["component law
        inputs
            u = {0, 'V'};
        end
        variables
            v = {0, 'V'};
            w = {0, 'V'};
        end
        equations
            v == u + {0.1, '1/V^2'} * u^3;
            der(w) == (u - w)/{1, 'ms'};
        end
    end"]);
    let wave = |mean, amplitude, frequency| Drive {
        input: "u".into(),
        mean,
        amplitude,
        frequency,
        phase: 0.0,
    };
    let request = Request::two_tones(50.0, 63.0);
    let request = request.with_drive(wave(0.25, 0.5, 50.0)).with_drive(wave(-0.25, 0.2, 63.0));
    let state = found(&model, &request);
    near(state.amplitude("u", [1, 0]).unwrap().re, 0.5, 1e-9);
    near(state.amplitude("u", [0, 1]).unwrap().re, 0.2, 1e-9);
    // 3/4 a3 A^2 B of the product of third order.
    near(state.amplitude("v", [2, -1]).unwrap().re, 0.75 * 0.1 * 0.25 * 0.2, 1e-9);
    let followed = common::good(state.follow(&model, 2));
    assert!(followed.last.value < 1e-3, "{followed:?}");
}

#[test]
fn a_junction_that_opens_far_from_the_operating_point_is_no_obstacle() {
    // At rest, the transistor takes a billionth of what flows when it holds the voltage.
    let circuit = netlist(
        "clamp\nv1 a 0 sin(0 1 1k)\nr1 a b 1k\nr2 b 0 3k\nq0 0 b 0 npn\n\
         .model npn npn(is=1e-15 bf=100)\n.tran 1u 1m\n.end",
    );
    let state = found(&circuit.experiment, &Request::one_tone(1e3).with_harmonics(60));
    let node = circuit.node("b");
    let run = settled(&circuit.experiment, &[node], 1e3, 3.0, &[0, 1, 2, 3]);
    for (k, value) in (0..).zip(&run[0]) {
        close((state.amplitude(node, [k, 0]).unwrap() - *value).abs(), 0.0, 1e-5);
    }
}

#[test]
fn a_run_cannot_follow_a_source_before_it_has_begun() {
    for source in ["pulse(0 1 1.7m 0.2m 0.2m 0.25m 1m)", "sin(0 1 1k 1.7m)"] {
        let circuit = netlist(&format!("late\nv1 a 0 {source}\nr1 a 0 1k\n.tran 1u 1m\n.end"));
        let state = found(&circuit.experiment, &Request::one_tone(1e3).with_harmonics(100));
        let (_, text) = refusal(state.follow(&circuit.experiment, 1));
        assert!(text.contains("only after 0.0017 s"), "{text}");
        let node = circuit.node("a");
        let run = settled(&circuit.experiment, &[node], 1e3, 3.0, &[1]);
        close((state.amplitude(node, [1, 0]).unwrap() - run[0][0]).abs(), 0.0, 1e-5);
    }
}
