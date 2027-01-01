//! Sources, and what the units of their values are.

use std::f64::consts::PI;
use std::sync::Arc;

use rustscape::compiler::{Options, compile};
use rustscape::realtime::{Initial, Settings, Stepper, prepare};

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

#[test]
fn a_short_peak_of_a_table_is_not_missed() {
    // The area of a peak of 1 s and 20 V is 10 V s. Before it nothing happens for a long time.
    let volts = "y_table = {[0, 0, 20, 0, 0], 'V'}";
    let late = "t_table = {[0, 3000, 3000.5, 3001, 6000], 's'}";
    for more in ["", ", interpolation = simscape.enum.interpolation.smooth"] {
        let table = format!("s = time_table({late}, {volts}{more})");
        let found = course(&[&table, "i = integrator"], &["s.y, i.u"], "i.y", &[6000.0]);
        assert!((found[0] - 10.0).abs() < 1e-4, "{more}: {found:?}");
    }
    let early = "s = time_table(t_table = {[0, 1, 2, 3000, 3000.5, 3001, 6000], 's'}, \
                 y_table = {[0, 1, 0, 0, 20, 0, 0], 'V'})";
    let found = course(&[early, "i = integrator"], &["s.y, i.u"], "i.y", &[6000.0]);
    assert!((found[0] - 11.0).abs() < 1e-5, "{found:?}");
    let again = format!("s = time_table({late}, {volts}, repeats = true)");
    let found = course(&[&again, "i = integrator"], &["s.y, i.u"], "i.y", &[5999.0, 29_000.0]);
    assert!((found[0] - 10.0).abs() < 1e-5 && (found[1] - 50.0).abs() < 5e-5, "{found:?}");
}

#[test]
fn a_table_that_repeats_may_begin_anywhere_and_jump() {
    // From 1 s to 4 s it rises, and then it jumps back. It also covers the time before.
    for first in [-7.5, -3.0, 0.0, 1.0, 2.5] {
        let table = format!(
            "s = time_table(t_table = {{[{first}, {}, {}], 's'}}, y_table = {{[1, 2, 7], 'V'}}, \
             repeats = true, extrapolation = simscape.enum.extrapolation.error)",
            first + 1.0,
            first + 3.0
        );
        let shape = |t: f64| {
            let own = (t - first).rem_euclid(3.0);
            if own < 1.0 { 1.0 + own } else { 2.0 + 2.5 * (own - 1.0) }
        };
        let times = [0.0, 0.3, 1.2, 2.3, 2.9, 3.2, 4.4, 30.7, 301.1];
        follows(&[&table], &[], "s.y", &times, shape);
        let found = course(&[&table, "i = integrator"], &["s.y, i.u"], "i.y", &[300.0]);
        assert!((found[0] - 1050.0).abs() < 1e-3, "{first}: {found:?}");
    }
}

#[test]
fn a_table_goes_on_after_its_last_point() {
    let table = "s = time_table(t_table = {[-2, -1, 1, 2], 's'}, y_table = {[5, 0, 2, 5], 'V'}, \
                 extrapolation = simscape.enum.extrapolation.linear)";
    follows(&[table], &[], "s.y", &[0.0, 0.5, 1.5, 2.0, 2.5, 90.0], |t| {
        if t < 1.0 { 1.0 + t } else { 3.0 * t - 1.0 }
    });
}

#[test]
fn points_of_a_table_may_be_closer_than_the_solver_can_tell() {
    let table = "s = time_table(t_table = {[0, 1e6, 1000000.0000000002, 1000000.0000000004, 1000001], 's'}, \
                 y_table = {[0, 0, 1, 2, 2], 'V'})";
    let found = course(&[table], &[], "s.y", &[999_999.0, 1_000_000.5, 1_000_010.0]);
    assert_eq!(found, [0.0, 2.0, 2.0]);
}

#[test]
fn steps_of_fixed_length_may_pass_many_points_of_a_table() {
    let times = [0.0, 1.0, 1.2, 1.3, 1.4, 3.0, 3.5, 5.0];
    let values = [0.0, 4.0, -3.0, 8.0, 1.0, 1.0, 9.0, 2.0];
    let shape = |t: f64| {
        let k = times.iter().skip(1).take(6).filter(|time| **time <= t).count();
        let part = (t - times[k]) / (times[k + 1] - times[k]);
        values[k] + (values[k + 1] - values[k]) * part
    };
    let table = format!("t_table = {{{times:?}, 's'}}, y_table = {values:?}");
    let once = format!("once = time_table({table})");
    let again = format!("again = time_table({table}, repeats = true)");
    let run = build(&[&once, &again], &[]);
    let model = Arc::new(compile(run.model().model(), &Options::default()).unwrap());
    // The longer ones pass the end of the table and some points in one step.
    for step in [0.07, 0.7, 2.0, 3.3, 7.0] {
        let plan = prepare(&model, &Settings::new(step), &Initial::default()).unwrap();
        let mut fixed = Stepper::new(Arc::new(plan));
        for k in 1..=20 {
            assert!(fixed.step().is_good());
            let time = f64::from(k) * step;
            let own = |name: &str| fixed.value(name).unwrap();
            let wanted = [if time < 5.0 { shape(time) } else { 2.0 }, shape(time % 5.0)];
            let found = [own("once.y"), own("again.y")];
            for (found, wanted) in found.iter().zip(wanted) {
                assert!((found - wanted).abs() < 1e-9, "{step} {time}: {found} {wanted}");
            }
        }
    }
}
