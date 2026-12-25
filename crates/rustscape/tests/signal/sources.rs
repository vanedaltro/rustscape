//! Sources, and what the units of their values are.

use std::f64::consts::PI;

use crate::bench::{build, course, follows, unit};

#[test]
fn a_constant_has_the_unit_of_its_value() {
    let mut run = build(&["s = constant(c = {3, 'kPa'})", "p = constant"], &[]);
    run.advance(1.0).unwrap();
    assert_eq!((run.value("s.y"), run.value("p.y")), (Some(3000.0), Some(1.0)));
    assert_eq!(unit(&run, "s.y"), "kPa");
}

#[test]
fn a_step_changes_once() {
    let parts = ["s = step(before = {-1, 'V'}, after = {4, 'V'}, t_step = {20, 'ms'})"];
    follows(&parts, &[], "s.y", &[0.0, 0.019, 0.02, 0.021], |t| if t < 0.02 { -1.0 } else { 4.0 });
    follows(&["s = step(after = {4, 'V'})"], &[], "s.y", &[0.5, 1.5], |t| {
        if t < 1.0 { 0.0 } else { 4.0 }
    });
}

#[test]
fn a_ramp_has_a_beginning_and_an_end() {
    let slope = "slope = {3, 'm/s'}, t_start = {1, 's'}";
    let parts = [&*format!("r = ramp({slope}, start = {{2, 'm'}}, t_stop = {{2, 's'}})")];
    follows(&parts, &[], "r.y", &[0.5, 1.5, 3.0], |t| 2.0 + 3.0 * (t.clamp(1.0, 2.0) - 1.0));
    follows(&["r = ramp(slope = {3, 'm/s'})"], &[], "r.y", &[0.5, 50.0], |t| 3.0 * t);
}

#[test]
fn a_sine_wave_has_offset_and_phase() {
    let parts =
        ["s = sine(amp = {2, 'A'}, offset = {1, 'A'}, frequency = {5, 'Hz'}, shift = {90, 'deg'})"];
    follows(&parts, &[], "s.y", &[0.0, 0.03, 0.17], |t| 1.0 + 2.0 * (10.0 * PI * t).cos());
}

#[test]
fn pulses_come_and_go() {
    let parts = ["p = pulse_train(low = {1, 'V'}, high = {5, 'V'}, t_delay = {0.3, 's'}, \
                  t_width = {0.1, 's'}, t_period = {0.25, 's'})"];
    let wanted = |t: f64| if t >= 0.3 && (t - 0.3) % 0.25 < 0.1 { 5.0 } else { 1.0 };
    follows(&parts, &[], "p.y", &[0.1, 0.29, 0.31, 0.39, 0.41, 0.54, 0.56, 0.66, 10.32], wanted);
}

#[test]
fn short_pulses_are_not_missed_in_a_long_run() {
    let parts = ["p = pulse_train(t_width = {1, 'ms'}, t_period = {1, 's'})", "i = integrator"];
    let found = course(&parts, &["p.y, i.u"], "i.y", &[20.5]);
    assert!((found[0] - 0.021).abs() < 1e-7, "{found:?}");
}

#[test]
fn a_single_short_pulse_is_not_missed() {
    // The steps before it are much longer than the pulse, and nothing else happens.
    let parts = [
        "p = pulse_train(t_delay = {5, 's'}, t_width = {1, 'ms'}, t_period = {1, 'hr'})",
        "i = integrator",
    ];
    let found = course(&parts, &["p.y, i.u"], "i.y", &[4.9, 20.0]);
    assert!(found[0].abs() < 1e-9 && (found[1] - 1e-3).abs() < 1e-7, "{found:?}");
}

#[test]
fn a_clock_supplies_time() {
    follows(&["c = clock(t_start = {2, 's'})"], &[], "c.y", &[0.0, 5.0], |t| t - 2.0);
}

/// The generator of Park and Miller with whole numbers.
fn random(seed: u64) -> impl Iterator<Item = f64> {
    let next = |z: &u64| Some(16807 * z % 2_147_483_647);
    let whole = std::iter::successors(Some(seed), next).skip(4);
    whole.map(|z| f64::from(u32::try_from(z).unwrap()) / 2_147_483_647.0)
}

#[test]
fn noise_follows_from_its_seed() {
    let times: Vec<f64> = (0..500).map(|k| (f64::from(k) + 0.5) * 1e-3).collect();
    let uniform = |seed: u32| {
        let part =
            format!("n = uniform_noise(lower = {{-1, 'V'}}, upper = {{3, 'V'}}, seed = {seed})");
        course(&[&part], &[], "n.y", &times)
    };
    let found = uniform(5);
    for (found, draw) in found.iter().zip(random(5).step_by(2)) {
        assert!((found - (4.0 * draw - 1.0)).abs() < 1e-12, "{found}");
    }
    assert_eq!(found, uniform(5), "a run can be repeated");
    assert_ne!(found, uniform(6));
    let mean = found.iter().sum::<f64>() / 500.0;
    let spread = found.iter().map(|x| (x - mean).powi(2)).sum::<f64>() / 500.0;
    // Four standard errors: variance 16/12, and that of its estimate.
    assert!((mean - 1.0).abs() < 4.0 * (16.0_f64 / 12.0 / 500.0).sqrt(), "{mean}");
    assert!((spread - 16.0 / 12.0).abs() < 0.22, "{spread}");
}

#[test]
fn noise_that_starts_later_changes_at_its_first_instant() {
    for part in ["uniform_noise", "normal_noise"] {
        let part = format!("n = {part}(T = {{1, 's'}}, t_start = {{1, 's'}})");
        let found = course(&[&part], &[], "n.y", &[0.5, 1.5, 2.5]);
        assert!(found[0] != found[1] && found[1] != found[2], "{part}: {found:?}");
    }
}

#[test]
fn normal_noise_has_the_wanted_spread() {
    let times: Vec<f64> = (0..1000).map(|k| (f64::from(k) + 0.5) * 1e-3).collect();
    let parts = ["n = normal_noise(average = {10, 'V'}, deviation = {2, 'V'})"];
    let found = course(&parts, &[], "n.y", &times);
    let draws: Vec<f64> = random(1).take(2).collect();
    let first = 10.0 + 2.0 * (-2.0 * draws[0].ln()).sqrt() * (2.0 * PI * draws[1]).cos();
    assert!((found[0] - first).abs() < 1e-9, "{} instead of {first}", found[0]);
    let mean = found.iter().sum::<f64>() / 1000.0;
    let spread = (found.iter().map(|x| (x - mean).powi(2)).sum::<f64>() / 1000.0).sqrt();
    assert!((mean - 10.0).abs() < 0.26 && (spread - 2.0).abs() < 0.2, "{mean} {spread}");
    let inside = found.iter().filter(|x| (**x - 10.0).abs() < 2.0).count();
    assert!((630..740).contains(&inside), "{inside}");
}

#[test]
fn a_table_supplies_values_over_time() {
    let table = "t_table = {[1, 2, 4], 's'}, y_table = {[10, 30, 10], 'V'}";
    let shape = |t: f64| if t < 2.0 { 10.0 + 20.0 * (t - 1.0) } else { 30.0 - 10.0 * (t - 2.0) };
    let once = format!("s = time_table({table})");
    follows(&[&once], &[], "s.y", &[0.0, 1.25, 3.0, 9.0], |t| shape(t.clamp(1.0, 4.0)));
    let again = format!("s = time_table({table}, repeats = true)");
    let times = [0.0, 1.25, 3.0, 4.5, 9.0, 31.5];
    follows(&[&again], &[], "s.y", &times, |t| shape(1.0 + (t - 1.0).rem_euclid(3.0)));
    let curve =
        format!("s = time_table({table}, interpolation = simscape.enum.interpolation.smooth)");
    follows(&[&curve], &[], "s.y", &[1.0, 2.0, 4.0], shape);
}
