//! Networks against closed forms.
#![allow(clippy::unwrap_used)]

use std::f64::consts::TAU;

use rustscape_rf::{Beyond, Complex, Matrix, Network, NoiseParameters, Place, T0, thermal_waves};

fn c(re: f64, im: f64) -> Complex {
    Complex::new(re, im)
}

fn matrix(rows: usize, own: &[Complex]) -> Matrix {
    Matrix::from_rows(rows, own.len() / rows, own.to_vec()).unwrap()
}

#[track_caller]
fn close(a: Complex, b: Complex, within: f64) {
    assert!((a - b).abs() <= within, "{a} is not {b}");
}

#[test]
fn a_resistance_in_series_and_one_across() {
    // In series: S11 = Z / (Z + 2 R), S21 = 2 R / (Z + 2 R).
    let (r, z) = (c(50.0, 0.0), c(25.0, 0.0));
    let chain = matrix(2, &[c(1.0, 0.0), z, c(0.0, 0.0), c(1.0, 0.0)]);
    let own = Network::from_chains(vec![1e9], [r, r], &[chain]).unwrap();
    close(own.s(1, 1)[0], z / (z + r * 2.0), 1e-15);
    close(own.s(2, 1)[0], r * 2.0 / (z + r * 2.0), 1e-15);
    // It has admittances but no impedances.
    let y = &own.admittances().unwrap()[0];
    close(y[(0, 0)], c(0.04, 0.0), 1e-16);
    close(y[(1, 0)], c(-0.04, 0.0), 1e-16);
    let error = own.impedances().unwrap_err();
    assert!(error.to_string().contains("no impedances at 1000000000 Hz"), "{error}");
}

#[test]
fn all_forms_lead_back() {
    let f = vec![1e9];
    let s = [c(0.3, -0.4), c(0.05, 0.02), c(-2.5, 1.5), c(0.4, 0.1)];
    for references in [[c(50.0, 0.0), c(75.0, 0.0)], [c(30.0, 20.0), c(80.0, -45.0)]] {
        let own = Network::new(f.clone(), references.to_vec(), vec![matrix(2, &s)]).unwrap();
        let same = |other: &Network| {
            let left = own.matrices()[0].minus(&other.matrices()[0]);
            assert!(left.largest_gain() < 1e-13, "{left:?}");
        };
        let list = references.to_vec();
        let z = own.impedances().unwrap();
        let y = own.admittances().unwrap();
        same(&Network::from_impedances(f.clone(), list.clone(), z.clone()).unwrap());
        same(&Network::from_admittances(f.clone(), list.clone(), y.clone()).unwrap());
        same(&Network::from_chains(f.clone(), references, &own.chains().unwrap()).unwrap());
        let unit = z[0].times(&y[0]).minus(&Matrix::diagonal(&[c(1.0, 0.0), c(1.0, 0.0)]));
        assert!(unit.largest_gain() < 1e-13);
        let other = [c(10.0, -5.0), c(200.0, 100.0)];
        same(&own.renormalised(&other).unwrap().renormalised(&references).unwrap());
    }
}

#[test]
fn power_waves_say_how_much_power_a_load_takes() {
    // With the conjugate of the load as its reference, nothing comes back, and with
    // Kurokawa's waves |S|^2 is always the power that a source keeps.
    let load = c(20.0, 35.0);
    let z = matrix(1, &[load]);
    for source in [c(50.0, 0.0), c(20.0, -35.0), c(5.0, 60.0)] {
        let own = Network::from_impedances(vec![1.0], vec![source], vec![z.clone()]).unwrap();
        let back = own.s(1, 1)[0];
        close(back, (load - source.conj()) / (load + source), 1e-15);
        // A source of 1 V behind its impedance offers 1 / (4 Re Z).
        let taken = load.re / (load + source).abs().powi(2);
        let offered = 1.0 / (4.0 * source.re);
        assert!((1.0 - back.abs().powi(2) - taken / offered).abs() < 1e-14);
    }
}

#[test]
fn stability_of_a_published_kind_of_transistor() {
    // From the definitions, and mu > 1 exactly where K > 1 and |Delta| < 1.
    let polar = |size: f64, degrees: f64| {
        c(size * degrees.to_radians().cos(), size * degrees.to_radians().sin())
    };
    let cases = [
        [polar(0.6, -160.0), polar(0.045, 16.0), polar(2.5, 30.0), polar(0.5, -90.0)],
        [polar(0.9, -60.0), polar(0.08, 50.0), polar(3.1, 124.0), polar(0.8, -28.0)],
        [polar(0.1, 0.0), polar(0.0, 0.0), polar(5.0, 0.0), polar(0.2, 0.0)],
    ];
    let mut seen = [false; 2];
    for s in cases {
        let own = Network::new(vec![1.0], vec![c(50.0, 0.0); 2], vec![matrix(2, &s)]).unwrap();
        let found = own.stability().unwrap()[0];
        let delta = (s[0] * s[3] - s[1] * s[2]).abs();
        let above = 1.0 - s[0].abs().powi(2) - s[3].abs().powi(2) + delta * delta;
        let k = above / (2.0 * (s[1] * s[2]).abs());
        assert!((found.delta - delta).abs() < 1e-15);
        assert!(found.k == k || (found.k - k).abs() < 1e-12);
        assert_eq!(found.is_unconditional(), k > 1.0 && delta < 1.0);
        assert_eq!(found.mu > 1.0, found.mu_source > 1.0);
        seen[usize::from(found.is_unconditional())] = true;
        let Some(gain) = found.available_gain else { continue };
        if k.is_finite() {
            let wanted = found.stable_gain * (k - (k * k - 1.0).sqrt());
            assert!((gain / wanted - 1.0).abs() < 1e-12, "{gain} {wanted}");
        } else {
            // Without a way back: |S21|^2 / ((1 - |S11|^2) (1 - |S22|^2)).
            assert!((gain - 25.0 / (0.99 * 0.96)).abs() < 1e-12);
            assert!(found.stable_gain.is_infinite());
        }
        // No passive matching gives more: try many sources and loads.
        let mut most = 0.0_f64;
        for a in 0..40 {
            for b in 0..60 {
                let source = polar(f64::from(a) / 40.0, f64::from(b) * 6.0);
                let out = s[3] + s[1] * s[2] * source / (c(1.0, 0.0) - s[0] * source);
                let first =
                    (1.0 - source.abs().powi(2)) / (c(1.0, 0.0) - s[0] * source).abs().powi(2);
                most = most.max(first * s[2].abs().powi(2) / (1.0 - out.abs().powi(2)));
            }
        }
        assert!(most <= gain * (1.0 + 1e-12) && most > 0.98 * gain, "{most} {gain}");
    }
    assert_eq!(seen, [true; 2]);
}

#[test]
fn a_line_delays_all_groups_equally() {
    let delay = 3e-9;
    let f: Vec<f64> = (0..101).map(|k| 1e8 + 1e5 * f64::from(k)).collect();
    let s = f
        .iter()
        .map(|f| {
            let through = c((TAU * f * delay).cos(), -(TAU * f * delay).sin());
            matrix(2, &[c(0.0, 0.0), through, through, c(0.0, 0.0)])
        })
        .collect();
    let own = Network::new(f, vec![c(50.0, 0.0); 2], s).unwrap();
    for found in own.group_delay(2, 1) {
        assert!((found / delay - 1.0).abs() < 1e-5, "{found}");
    }
    assert!(own.largest_gains().iter().all(|own| (own - 1.0).abs() < 1e-14));
    assert!(own.asymmetry() < 1e-15);
    // Two of them take twice as long.
    let both = own.then(&own).unwrap();
    close(both.s(2, 1)[7], own.s(2, 1)[7] * own.s(2, 1)[7], 1e-13);
}

#[test]
fn values_between_and_beyond_are_marked() {
    let one = |x: f64| matrix(1, &[c(x, -x)]);
    let own = Network::new(vec![1.0, 3.0], vec![c(50.0, 0.0)], vec![one(0.1), one(0.5)]).unwrap();
    assert_eq!(own.at(3.0, Beyond::Refuse).unwrap(), (one(0.5), Place::Exact));
    let (found, place) = own.at(1.5, Beyond::Refuse).unwrap();
    close(found[(0, 0)], c(0.2, -0.2), 1e-16);
    assert_eq!(place, Place::Between);
    assert_eq!(own.at(9.0, Beyond::Hold).unwrap(), (one(0.5), Place::Beyond));
    assert_eq!(own.at(0.0, Beyond::Hold).unwrap(), (one(0.1), Place::Beyond));
    let error = own.at(3.5, Beyond::Refuse).unwrap_err().to_string();
    assert!(error.contains("no data for 3.5 Hz, only from 1 to 3 Hz"), "{error}");
}

#[test]
fn warm_attenuators_have_the_noise_of_their_loss() {
    // F = 1 + (L - 1) T / T0, for any source: Fmin at a matched one.
    let k: f64 = 10_f64.powf(-0.5);
    let s = matrix(2, &[c(0.0, 0.0), c(k, 0.0), c(k, 0.0), c(0.0, 0.0)]);
    for temperature in [0.0, 77.0, T0, 400.0] {
        let own = NoiseParameters::from_waves(&s, &thermal_waves(&s, temperature), c(50.0, 0.0));
        let own = own.unwrap();
        let wanted = 1.0 + 9.0 * temperature / T0;
        assert!((own.factor(c(0.0, 0.0)) - wanted).abs() < 1e-12, "{own:?}");
        assert!(own.is_possible());
    }
}

#[test]
fn wrong_numbers_are_refused() {
    let r = vec![c(50.0, 0.0)];
    let s = || matrix(1, &[c(0.5, 0.0)]);
    assert!(Network::new(vec![1.0], vec![c(0.0, 5.0)], vec![s()]).is_err());
    assert!(Network::new(vec![1.0, 1.0], r.clone(), vec![s(), s()]).is_err());
    assert!(Network::new(vec![1.0, 2.0], r.clone(), vec![s()]).is_err());
    assert!(Network::new(vec![-1.0], r.clone(), vec![s()]).is_err());
    assert!(Network::new(vec![1.0], r.clone(), vec![matrix(1, &[c(f64::NAN, 0.0)])]).is_err());
    assert!(Network::new(vec![1.0], r, vec![Matrix::zeros(2, 2)]).is_err());
}

#[test]
fn a_form_without_correct_digits_is_refused() {
    // A series resistance has no impedances and one across no admittances. For large
    // and small ones, 1 - S and 1 + S are small themselves, and only rounding keeps
    // them from being singular.
    let r = [c(50.0, 0.0), c(75.0, 0.0)];
    for z in [1e2, 1e4, 1e5, 1e6, 3.3e7, 1e8] {
        let series = matrix(2, &[c(1.0, 0.0), c(z, 0.0), c(0.0, 0.0), c(1.0, 0.0)]);
        let own = Network::from_chains(vec![1e9], r, &[series]).unwrap();
        assert!(own.impedances().is_err(), "{z}: {:?}", own.impedances());
        let y = &own.admittances().unwrap()[0];
        assert!((y[(0, 1)] * -z - c(1.0, 0.0)).abs() < 1e-6, "{y:?}");
        let across = matrix(2, &[c(1.0, 0.0), c(0.0, 0.0), c(z, 0.0), c(1.0, 0.0)]);
        let own = Network::from_chains(vec![1e9], r, &[across]).unwrap();
        assert!(own.admittances().is_err(), "{z}: {:?}", own.admittances());
        let found = &own.impedances().unwrap()[0];
        assert!((found[(0, 1)] * z - c(1.0, 0.0)).abs() < 1e-6, "{found:?}");
    }
}

#[test]
fn a_filter_far_from_its_band_still_has_a_chain() {
    // Little passes, but what passes has all its digits.
    let s = [c(0.6, 0.8), c(0.0, 1e-9), c(0.0, 1e-9), c(-0.8, 0.6)];
    let own = Network::new(vec![1.0], vec![c(50.0, 0.0); 2], vec![matrix(2, &s)]).unwrap();
    let mut all = own.clone();
    for _ in 0..3 {
        all = all.then(&own).unwrap();
    }
    // Between two stages: b = S21 a / (1 - S22 S11).
    let between = c(1.0, 0.0) - s[3] * s[0];
    let wanted = s[2] * s[2] * s[2] * s[2] / (between * between * between);
    let found = all.s(2, 1)[0];
    assert!((found / wanted - c(1.0, 0.0)).abs() < 1e-9, "{found} {wanted}");
}

#[test]
fn a_chain_keeps_what_hardly_passes() {
    // Two pieces of 200 dB each, with different references where they meet. Both obey
    // reciprocity, so the way back is that of the way there. Of 400 dB, the matrices ABCD
    // have no digit left.
    let (far, middle) = (c(0.0, 1e-10), c(0.2, 0.1));
    let one = Network::new(
        vec![1.0],
        vec![c(50.0, 0.0), c(75.0, 5.0)],
        vec![matrix(2, &[c(0.1, 0.0), far, far, c(0.0, 0.0)])],
    )
    .unwrap();
    let next = Network::new(
        vec![1.0],
        vec![c(75.0, -5.0), c(20.0, 0.0)],
        vec![matrix(2, &[middle, far, far, c(0.3, 0.0)])],
    )
    .unwrap();
    let both = one.then(&next).unwrap();
    let (there, back) = (both.s(2, 1)[0], both.s(1, 2)[0]);
    close(there * 1e20, back * 1e20, 1e-13);
    assert!((there.abs() / 1e-20 - 1.0).abs() < 0.3, "{there}");
    close(both.s(1, 1)[0], c(0.1, 0.0), 1e-15);
    close(both.s(2, 2)[0], c(0.3, 0.0), 1e-15);
    // Nothing passes: what comes back is that of each alone.
    let wall = Network::new(
        vec![1.0],
        vec![c(50.0, 0.0); 2],
        vec![matrix(2, &[c(0.5, 0.0), c(0.0, 0.0), c(0.0, 0.0), c(0.5, 0.0)])],
    )
    .unwrap();
    let both = wall.then(&wall).unwrap();
    close(both.s(1, 1)[0], c(0.5, 0.0), 1e-15);
    close(both.s(2, 1)[0], c(0.0, 0.0), 0.0);
}

#[test]
fn what_nothing_passes_has_no_gain() {
    // An open circuit at both ports: 0 / 0 is not a gain.
    let s = matrix(2, &[c(1.0, 0.0), c(0.0, 0.0), c(0.0, 0.0), c(1.0, 0.0)]);
    let own = Network::new(vec![1.0], vec![c(50.0, 0.0); 2], vec![s]).unwrap();
    let found = own.stability().unwrap()[0];
    assert!(found.available_gain.is_none_or(|own| own == 0.0), "{found:?}");
    assert!(!found.stable_gain.is_nan() && !found.mu.is_nan() && !found.k.is_nan());
}
