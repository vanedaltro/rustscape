//! Passive models of data.
#![allow(
    clippy::unwrap_used,
    clippy::many_single_char_names,
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss
)]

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
    // A weakly damped pole makes a peak that such a grid does not show.
    for pole in &own.poles {
        let (place, width) = (pole.place.im / TAU, pole.place.re / TAU);
        f.extend((-400..=400).map(|k| (place + width * f64::from(k) / 20.0).abs()));
    }
    f.sort_by(f64::total_cmp);
    f.dedup();
    let gains = own.network(&f).unwrap().largest_gains();
    let best =
        gains.iter().enumerate().fold((0, 0.0), |a, b| if *b.1 > a.1 { (b.0, *b.1) } else { a });
    println!("largest gain is 1 + {:e} at {:e} Hz", best.1 - 1.0, f[best.0]);
    best.1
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

#[test]
fn whatever_comes_out_is_passive() {
    // Ladders with random parts, lines and references, some with noise.
    let mut state = 0x9e37_79b9_7f4a_7c15_u64;
    let mut dice = || {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        (state >> 11) as f64 / (1_u64 << 53) as f64
    };
    let (mut models, mut refusals) = (0, 0);
    for _ in 0..40 {
        let f = even(if dice() < 0.5 { 0.0 } else { 2e8 }, 4e9, 121);
        let mut chains = vec![Matrix::diagonal(&[c(1.0, 0.0); 2]); f.len()];
        for k in 0..2 + (dice() * 4.0) as usize {
            let (r, l, g, own) = (10.0 * dice(), 5e-9 * dice(), 2e-3 * dice(), 3e-12 * dice());
            let (z, t, line) = (20.0 + 100.0 * dice(), 2e-10 * dice(), dice() < 0.3);
            for (chain, f) in chains.iter_mut().zip(&f) {
                let w = TAU * f;
                let next = if line {
                    let (sin, cos) = (w * t).sin_cos();
                    vec![c(cos, 0.0), c(0.0, z * sin), c(0.0, sin / z), c(cos, 0.0)]
                } else if k % 2 == 0 {
                    vec![c(1.0, 0.0), c(r, w * l), c(0.0, 0.0), c(1.0, 0.0)]
                } else {
                    vec![c(1.0, 0.0), c(0.0, 0.0), c(g, w * own), c(1.0, 0.0)]
                };
                *chain = chain.times(&Matrix::from_rows(2, 2, next).unwrap());
            }
        }
        let references = [c(20.0 + 80.0 * dice(), 0.0), c(20.0 + 80.0 * dice(), 0.0)];
        let mut data = Network::from_chains(f.clone(), references, &chains).unwrap();
        if dice() < 0.5 {
            let mut noisy = |own: &Matrix| {
                let list = own.values().iter().map(|x| *x + c(dice() - 0.5, dice() - 0.5) * 2e-4);
                Matrix::from_rows(2, 2, list.collect()).unwrap()
            };
            let list = data.matrices().iter().map(&mut noisy).collect();
            data = Network::new(f, references.to_vec(), list).unwrap();
        }
        match Rational::new(&data, &RationalOptions { error: 2e-3, ..Default::default() }) {
            Ok(own) => {
                models += 1;
                assert!(own.error <= 2e-3);
                assert!(largest(&own, 4e9) < 1.0);
            }
            Err(_) => refusals += 1,
        }
    }
    println!("{models} models, {refusals} refusals");
    assert!(models >= 36, "{models} models, {refusals} refusals");
}

#[test]
fn narrow_resonances_stay_passive() {
    // Coils and capacitors without losses: the gain is one everywhere, and all that
    // the error of the search adds is too much.
    for (l, k, r) in [(5e-6, 5e-15, 0.0), (1e-6, 2e-14, 0.01), (5e-9, 5e-12, 0.0)] {
        let place = 1.0 / (TAU * f64::sqrt(l * k));
        let width = 125.0 / (TAU * l);
        let mut f: Vec<f64> = (-150..=150)
            .map(|j| place + width * f64::from(j) / 15.0)
            .filter(|f| *f > 0.0)
            .collect();
        f.dedup();
        let data = resonance(&f, (r, l, k));
        let own = Rational::new(&data, &RationalOptions::default()).unwrap();
        assert!(largest(&own, f[f.len() - 1]) <= 1.0, "{own:?}");
    }
}
