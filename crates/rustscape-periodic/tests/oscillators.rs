//! Models that oscillate by themselves, and states that are not the only ones or that
//! nothing real would stay in.

mod common;

use std::f64::consts::TAU;

use common::{close, found, good, near, netlist, refusal, scape, value};
use rustscape_analysis::Experiment;
use rustscape_periodic::{Request, periodic_state};
use rustscape_solve::Start;

/// The equation of van der Pol with the angular frequency 1 for a small `mu`.
fn van_der_pol(mu: f64) -> Experiment {
    scape(&[&format!(
        "component pol
            variables
                x = {{value = {{2, 'V'}}, priority = priority.high}};
                y = {{value = {{0, 'V'}}, priority = priority.high}};
            end
            equations
                der(x) == y/{{1, 's'}};
                der(y) == ({mu}*(1 - x*x/{{1, 'V^2'}})*y - x)/{{1, 's'}};
            end
        end"
    )])
}

#[test]
fn a_soft_oscillator_follows_the_series() {
    let mu = 0.1_f64;
    let state = found(&van_der_pol(mu), &Request::oscillator(0.15, "x"));
    // The angular frequency from the expansion in mu, up to the fourth order.
    let omega = 1.0 - mu.powi(2) / 16.0 + 17.0 * mu.powi(4) / 3072.0;
    near(state.tones()[0] * TAU, omega, 1e-7);
    // The amplitude is 2 up to the second order.
    let first = state.amplitude("x", [1, 0]).unwrap();
    close(first.re, 2.0, mu * mu / 10.0);
    close(first.im, 0.0, 1e-9);
    // The third harmonic has the amplitude mu/4.
    near(state.amplitude("x", [3, 0]).unwrap().abs(), mu / 4.0, 0.01);
    assert!(state.warnings.is_empty(), "{state}");
}

#[test]
fn a_hard_oscillator_agrees_with_a_run_over_time() {
    let model = van_der_pol(2.0);
    let state = found(&model, &Request::oscillator(0.1, "x").with_harmonics(60));
    let mut run = good(model.simulator());
    good(run.start(&Start::Targets));
    good(run.advance(60.0));
    // The time between passages upwards through zero, by small steps.
    let (mut passages, mut before, mut largest) = (Vec::new(), value(&run, "x"), 0.0_f64);
    for k in 1..=40_000 {
        let time = 60.0 + 1e-3 * f64::from(k);
        good(run.advance(time));
        let now = value(&run, "x");
        if before < 0.0 && now >= 0.0 {
            passages.push(time - 1e-3 * now / (now - before));
        }
        largest = largest.max(now);
        before = now;
    }
    near(1.0 / state.tones()[0], passages[2] - passages[1], 1e-6);
    let wave = state.waveform("x", 4000).unwrap();
    near(wave.iter().map(|point| point.1).fold(0.0, f64::max), largest, 1e-5);
}

#[test]
fn a_transistor_oscillator_agrees_with_a_run_over_time() {
    // A Colpitts oscillator in the common base circuit.
    let circuit = netlist(
        "colpitts
        vcc vcc 0 5
        l1 vcc c 1u ic=0
        rl vcc c 1k
        c1 c e 100p
        c2 e 0 100p
        q1 c b e npn
        vb b 0 1.5
        re e 0 1k
        .model npn npn(is=1e-15 bf=100 cje=1p cjc=0.5p tf=0.1n)
        .tran 1n 1u
        .end",
    );
    let out = circuit.node("c").to_owned();
    let model = &circuit.experiment;
    let state = found(model, &Request::oscillator(20e6, &out));
    let followed = good(state.follow(model, 20));
    assert!(followed.last.value < 1e-3, "{followed:?}");
    // Near the resonance of the coil with the capacitors.
    let resonance = 1.0 / (TAU * (1e-6_f64 * 51e-12).sqrt());
    near(state.tones()[0], resonance, 0.05);
}

#[test]
fn an_unstable_state_is_found_and_followed_away() {
    // dx/dt = x + cos t has one periodic state, which every disturbance leaves.
    let model = scape(&["component away
        variables
            x = {0, 'V'};
        end
        equations
            {1, 's'}*der(x) == x + {1, 'V'}*cos(time/{1, 's'});
        end
    end"]);
    let state = found(&model, &Request::one_tone(1.0 / TAU).with_harmonics(3));
    // X (j - 1) = 1
    let own = state.amplitude("x", [1, 0]).unwrap();
    close(own.re, -0.5, 1e-9);
    close(own.im, -0.5, 1e-9);
    let followed = good(state.follow(&model, 3));
    assert!(followed.last.value > 100.0 * followed.first.value, "{followed:?}");
    assert!(state.to_string().contains("whether this one is stable"), "{state}");
}

#[test]
fn one_of_several_states_is_found() {
    // A spring that gets stiffer, driven above its resonance, moves far or little:
    // x'' + 0.05 x' + x + x^3 = 0.3 cos(1.6 t).
    let duffing = |first: f64| {
        scape(&[&format!(
            "component duffing
                variables
                    x = {{value = {first}, priority = priority.high}};
                    y = {{value = {{0, '1/s'}}, priority = priority.high}};
                end
                equations
                    der(x) == y;
                    der(y)*{{1, 's^2'}} == 0.3*cos({{1.6, '1/s'}}*time) - 0.05*y*{{1, 's'}} - x - x^3;
                end
            end"
        )])
    };
    let model = duffing(0.0);
    let state = found(&model, &Request::one_tone(1.6 / TAU).with_harmonics(15));
    let own = state.amplitude("x", [1, 0]).unwrap().abs();
    let followed = good(state.follow(&model, 10));
    assert!(followed.last.value < 1e-4, "{followed:?}");
    // Both ends that runs over time reach from different starts.
    let ends: Vec<f64> = [0.0, 1.5]
        .into_iter()
        .map(|first| {
            let mut run = good(duffing(first).simulator());
            good(run.start(&Start::Targets));
            let period = TAU / 1.6;
            let mut samples = Vec::new();
            for k in 0..256 {
                good(run.advance((150.0 + f64::from(k) / 256.0) * period));
                samples.push(value(&run, "x"));
            }
            common::harmonic(&samples, 1).abs()
        })
        .collect();
    assert!((ends[0] / ends[1]).max(ends[1] / ends[0]) > 2.0, "{ends:?}");
    assert!(ends.iter().any(|end| (own / end - 1.0).abs() < 1e-3), "{own} of {ends:?}");
}

#[test]
fn what_does_not_oscillate_has_no_oscillation() {
    let model = scape(&["component rest
        variables
            x = {value = {1, 'V'}, priority = priority.high};
            y = {value = {0, 'V'}, priority = priority.high};
        end
        equations
            der(x) == y/{1, 's'};
            der(y) == (-0.5*y - x)/{1, 's'};
        end
    end"]);
    let (code, _) = refusal(periodic_state(&model, &Request::oscillator(0.16, "x")));
    assert_eq!(code, "no-periodic-state");
    let (code, text) = refusal(periodic_state(&model, &Request::one_tone(0.16)));
    assert_eq!(code, "no-periodic-form");
    assert!(text.contains("nothing in the model changes with the time"), "{text}");
}
