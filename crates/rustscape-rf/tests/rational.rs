//! Passive models of data.
#![allow(clippy::unwrap_used)]

use std::f64::consts::TAU;

use rustscape_rf::{Complex, Matrix, Network, Rational, RationalOptions};

fn c(re: f64, im: f64) -> Complex {
    Complex::new(re, im)
}

/// A resonance in series between two ports.
fn resonance(f: &[f64], (r, l, k): (f64, f64, f64)) -> Network {
    let chain = |f: &f64| {
        let w = TAU * f;
        let z = c(r, w * l - 1.0 / (w * k));
        Matrix::from_rows(2, 2, vec![c(1.0, 0.0), z, c(0.0, 0.0), c(1.0, 0.0)]).unwrap()
    };
    let chains: Vec<Matrix> = f.iter().map(chain).collect();
    Network::from_chains(f.to_vec(), [c(50.0, 0.0), c(75.0, 0.0)], &chains).unwrap()
}

fn even(from: f64, to: f64, count: usize) -> Vec<f64> {
    (0..count).map(|k| from + (to - from) * k as f64 / (count - 1) as f64).collect()
}

/// The largest gain over a fine grid from zero to far beyond the data.
fn largest(own: &Rational, last: f64) -> f64 {
    let mut f = even(0.0, 3.0 * last, 20_000);
    f.extend([10.0 * last, 100.0 * last, 1e6 * last]);
    own.network(&f).unwrap().largest_gains().into_iter().fold(0.0, f64::max)
}

#[test]
fn a_circuit_with_two_states_is_found_again() {
    let f = even(1e8, 3e9, 201);
    let data = resonance(&f, (3.0, 5e-9, 5e-12));
    let own = Rational::new(&data, &RationalOptions { error: 1e-6, ..Default::default() }).unwrap();
    assert_eq!(own.poles.len(), 2, "{own:?}");
    assert!(own.error < 1e-6);
    // The poles are those of the circuit: s^2 l + s (r + 125) + 1/c = 0.
    let (sum, product) = (128.0 / 5e-9, 1.0 / (5e-9 * 5e-12));
    let [a, b] = [own.poles[0].place, own.poles[1].place];
    assert!(((a + b).re / -sum - 1.0).abs() < 1e-6, "{a} {b}");
    assert!(((a * b).re / product - 1.0).abs() < 1e-6, "{a} {b}");
    assert!(largest(&own, 3e9) <= 1.0);
}

#[test]
fn an_attenuator_needs_no_state() {
    let s = Matrix::from_rows(2, 2, vec![c(0.0, 0.0), c(0.3, 0.0), c(0.3, 0.0), c(0.0, 0.0)]);
    let own = vec![s.clone().unwrap(), s.unwrap()];
    let data = Network::new(vec![0.0, 1e9], vec![c(50.0, 0.0); 2], own).unwrap();
    let own = Rational::new(&data, &RationalOptions::default()).unwrap();
    assert_eq!((own.states(), own.error < 1e-15), (0, true));
}

#[test]
fn data_with_noise_become_passive() {
    // A line without losses has a gain of one everywhere, so any error is active.
    let delay = 0.4e-9;
    let f = even(1e7, 2e9, 301);
    let mut state = 88_172_645_463_325_252_u64;
    let mut dice = || {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        (state >> 11) as f64 / (1_u64 << 53) as f64 - 0.5
    };
    let list = f
        .iter()
        .map(|f| {
            let t = c((TAU * f * delay).cos(), -(TAU * f * delay).sin()) * 0.9995;
            let mut noisy = |own: Complex| own + c(dice(), dice()) * 5e-4;
            let own = vec![noisy(c(0.0, 0.0)), noisy(t), noisy(t), noisy(c(0.0, 0.0))];
            Matrix::from_rows(2, 2, own).unwrap()
        })
        .collect();
    let data = Network::new(f, vec![c(50.0, 0.0); 2], list).unwrap();
    let own = Rational::new(&data, &RationalOptions::default()).unwrap();
    assert!(own.error <= 0.005, "{}", own.error);
    let gain = largest(&own, 2e9);
    assert!(gain <= 1.0, "{gain}");
    assert!(own.poles.iter().all(|own| own.place.re < 0.0));
    // What the model says about itself is true.
    let left = own.network(data.frequencies()).unwrap();
    let pairs = left.matrices().iter().zip(data.matrices());
    let worst = pairs
        .flat_map(|(a, b)| a.minus(b).values().iter().map(|own| own.abs()).collect::<Vec<_>>())
        .fold(0.0, f64::max);
    assert!((worst - own.error).abs() < 1e-9, "{worst} {}", own.error);
}

#[test]
fn an_amplifier_is_refused_with_its_frequency() {
    let f = even(1e9, 2e9, 11);
    let one = |f: &f64| {
        let gain = if *f == 1.4e9 { 3.0 } else { 0.5 };
        Matrix::from_rows(2, 2, vec![c(0.1, 0.0), c(0.0, 0.0), c(gain, 0.0), c(0.1, 0.0)]).unwrap()
    };
    let data = Network::new(f.clone(), vec![c(50.0, 0.0); 2], f.iter().map(one).collect());
    let error = Rational::new(&data.unwrap(), &RationalOptions::default()).unwrap_err().to_string();
    assert!(error.contains("1400000000 Hz") && error.contains("not passive"), "{error}");
}

#[test]
fn an_answer_before_the_question_is_refused() {
    // A passive network with a negative delay is not causal.
    let f = even(1e7, 2e9, 101);
    let one = |f: &f64| {
        let t = c((TAU * f * 1e-9).cos(), (TAU * f * 1e-9).sin()) * 0.9;
        Matrix::from_rows(1, 1, vec![t]).unwrap()
    };
    let data = Network::new(f.clone(), vec![c(50.0, 0.0)], f.iter().map(one).collect()).unwrap();
    let options = RationalOptions { poles: 12, ..Default::default() };
    let error = Rational::new(&data, &options).unwrap_err().to_string();
    assert!(error.contains("causal and passive") && error.contains("differs by"), "{error}");
}

#[test]
fn many_ports_and_poles() {
    // Three ports with a common point behind resonances of their own.
    let f = even(1e8, 4e9, 161);
    let one = |f: &f64| {
        let w = TAU * f;
        let y: Vec<Complex> = [(2.0, 3e-9, 4e-12), (1.0, 6e-9, 1e-12), (4.0, 2e-9, 2e-12)]
            .iter()
            .map(|(r, l, k)| c(1.0, 0.0) / c(*r, w * l - 1.0 / (w * k)))
            .collect();
        let sum = y.iter().fold(c(0.0, w * 0.5e-12), |sum, own| sum + *own);
        let mut own = Matrix::zeros(3, 3);
        for i in 0..3 {
            for j in 0..3 {
                own[(i, j)] = -(y[i] * y[j] / sum);
            }
            own[(i, i)] += y[i];
        }
        own
    };
    let list = f.iter().map(one).collect();
    let data = Network::from_admittances(f, vec![c(50.0, 0.0); 3], list).unwrap();
    let own = Rational::new(&data, &RationalOptions { error: 1e-3, ..Default::default() }).unwrap();
    assert!(own.states() <= 30, "{}", own.states());
    assert!(largest(&own, 4e9) <= 1.0);
    // It stays reciprocal.
    assert!(own.network(data.frequencies()).unwrap().asymmetry() < 1e-12);
}

#[test]
fn the_text_has_its_name_and_no_strange_letters() {
    let data = resonance(&even(1e8, 3e9, 51), (3.0, 5e-9, 5e-12));
    let own = Rational::new(&data, &RationalOptions::default()).unwrap();
    assert!(own.text("2nd", "x").is_err());
    let text = own.text("filter", "a\nb").unwrap();
    assert!(text.starts_with("component filter\n") && text.contains("from ab\n"), "{text}");
}
