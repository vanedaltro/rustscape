//! Blocks that act at sampling instants.

use std::f64::consts::PI;

use crate::bench::{build, course, follows};

const WAVE: &str = "s = sine(amp = {2, 'V'})";

fn wave(t: f64) -> f64 {
    2.0 * (2.0 * PI * t).sin()
}

/// The number of the latest instant.
fn latest(t: f64, period: f64) -> f64 {
    (t / period + 1e-9).floor()
}

#[test]
fn samples_are_held() {
    let parts = [WAVE, "b = sample_and_hold(T = {0.1, 's'})"];
    let times = [0.0, 0.05, 0.1, 0.15, 0.2, 0.29, 0.3, 0.31, 0.77];
    follows(&parts, &["s.y, b.u"], "b.y", &times, |t| wave(latest(t, 0.1) * 0.1));
    let later = "b = sample_and_hold(T = {0.1, 's'}, t_start = {0.25, 's'}, start = {7, 'V'})";
    let wanted = |t: f64| {
        if t < 0.25 { 7.0 } else { wave(0.25 + latest(t - 0.25, 0.1) * 0.1) }
    };
    follows(&[WAVE, later], &["s.y, b.u"], "b.y", &[0.0, 0.24, 0.26, 0.36, 0.64], wanted);
}

/// A signal that jumps exactly at an instant is read as it was before, whether
/// it rises or falls and whether its source has events of its own.
#[test]
fn a_jump_at_an_instant_is_sampled_one_period_later() {
    let pulses = "s = pulse_train(t_width = {0.3, 's'}, t_period = {0.6, 's'})";
    let block = "b = sample_and_hold(T = {0.3, 's'})";
    let times = [0.15, 0.45, 0.75, 1.05, 1.35, 1.65, 1.95, 2.25];
    for parts in [[pulses, block], [block, pulses]] {
        let found = course(&parts, &["s.y, b.u"], "b.y", &times);
        assert_eq!(found, [1.0, 1.0, 0.0, 1.0, 0.0, 1.0, 0.0, 1.0]);
    }
    for (step, before, after) in [("before = 0", 0.0, 1.0), ("before = 3", 3.0, 1.0)] {
        let step = format!("s = step(t_step = {{0.6, 's'}}, {step})");
        let found = course(&[&step, block], &["s.y, b.u"], "b.y", &[0.45, 0.75, 1.05]);
        assert_eq!(found, [before, before, after]);
    }
}

#[test]
fn a_signal_can_order_a_sample() {
    let parts = [
        WAVE,
        "c = pulse_train(t_delay = {0.2, 's'}, t_period = {0.6, 's'})",
        "b = triggered_sample",
    ];
    let wanted = |t: f64| match t {
        t if t < 0.2 => 0.0,
        t if t < 0.8 => wave(0.2),
        _ => wave(0.8),
    };
    follows(&parts, &["s.y, b.u", "c.y, b.c"], "b.y", &[0.1, 0.3, 0.75, 0.9], wanted);
}

#[test]
fn a_unit_delay_is_one_sample_late() {
    let parts = [WAVE, "b = unit_delay(T = {0.1, 's'}, start = {9, 'V'})"];
    let wanted = |t: f64| {
        let k = latest(t, 0.1);
        if k < 1.0 { 9.0 } else { wave((k - 1.0) * 0.1) }
    };
    follows(&parts, &["s.y, b.u"], "b.y", &[0.0, 0.05, 0.1, 0.25, 0.71], wanted);
}

#[test]
fn a_discrete_integrator_adds_samples() {
    let ramp = "s = ramp(slope = {1, 'V/s'})";
    let parts = [ramp, "b = discrete_integrator(T = {0.1, 's'}, upper = {0.5, 'V*s'})"];
    // 0.1 (0 + 0.1 + ... + 0.1 k)
    let sum = |t: f64| (0.005 * latest(t, 0.1) * (latest(t, 0.1) + 1.0)).min(0.5);
    follows(&parts, &["s.y, b.u"], "b.y", &[0.0, 0.05, 0.35, 0.7, 2.0], sum);
    let parts = [
        "s = constant(c = 1)",
        "r = pulse_train(t_delay = {0.45, 's'}, t_width = {0.1, 's'}, t_period = {10, 's'})",
        "b = discrete_integrator(T = {0.1, 's'}, start = {3, 's'})",
    ];
    // The reset counts at the next instant, 0.5 s.
    let wanted = |t: f64| {
        let k = latest(t, 0.1);
        3.0 + 0.1 * if k < 5.0 { k + 1.0 } else { k - 5.0 }
    };
    follows(&parts, &["s.y, b.u", "r.y, b.r"], "b.y", &[0.05, 0.48, 0.52, 0.93], wanted);
}

#[test]
fn a_discrete_filter_follows_its_difference_equation() {
    let (num, den) = ([0.4, 0.2, 0.1], [2.0, -1.0, 0.5]);
    let block =
        "b = discrete_transfer_function(T = {0.1, 's'}, num = [0.4, 0.2, 0.1], den = [2, -1, 0.5])";
    let mut outputs: Vec<f64> = Vec::new();
    for k in 0..12_usize {
        let input = |back: usize| {
            k.checked_sub(back).map_or(0.0, |k| wave(0.1 * f64::from(u8::try_from(k).unwrap())))
        };
        let past = |back: usize| k.checked_sub(back).map_or(0.0, |k| outputs[k]);
        let sum: f64 = (0..3).map(|i| num[i] * input(i)).sum();
        outputs.push((sum - den[1] * past(1) - den[2] * past(2)) / den[0]);
    }
    let times: Vec<f64> = (0..12).map(|k| 0.1 * f64::from(k) + 0.05).collect();
    let found = course(&[WAVE, block], &["s.y, b.u"], "b.y", &times);
    for (found, wanted) in found.iter().zip(&outputs) {
        assert!((found - wanted).abs() < 1e-8, "{found} instead of {wanted}");
    }
    // A constant arrives with the gain at z = 1, here from a single coefficient.
    let parts = ["s = constant(c = 3)", "b = discrete_transfer_function(num = 0.5)"];
    follows(&parts, &["s.y, b.u"], "b.y", &[0.0, 0.1], |t| if t > 0.0 { 3.0 } else { 1.5 });
}

#[test]
fn a_counter_counts_edges() {
    let parts = [
        "s = pulse_train(t_delay = {0.5, 's'})",
        "r = step(t_step = {6.7, 's'})",
        "b = counter(first = 1, last = 4)",
        "e = counter",
    ];
    let wires = ["s.y, b.u, e.u", "r.y, b.r"];
    let edges = |t: f64| (t + 0.5).floor();
    let wanted = |t: f64| if t < 6.7 { 1.0 + edges(t) % 4.0 } else { 1.0 + edges(t) - 7.0 };
    follows(&parts, &wires, "b.y", &[0.2, 0.6, 2.8, 3.6, 5.0, 6.6, 6.8, 8.0], wanted);
    follows(&parts, &wires, "e.y", &[0.2, 0.6, 9.9], edges);
}

/// Blocks with 1 ms and 10 ms: at common instants the slow one reads what the
/// fast one held before, whatever the order of the parts, and also where
/// rounding puts 7*10 ms and 70*1 ms at different numbers.
#[test]
fn two_rates_meet_in_a_defined_way() {
    let chain = [
        "s = ramp",
        "fast = sample_and_hold(T = {1, 'ms'})",
        "slow = sample_and_hold(T = {10, 'ms'})",
    ];
    let wires = ["s.y, fast.u", "fast.y, slow.u"];
    let backwards = [chain[2], chain[1], chain[0]];
    for parts in [chain, backwards] {
        let mut run = build(&parts, &wires);
        for k in 1..=40_u32 {
            // Exactly at the instant, where rounding matters most.
            let time = f64::from(k) * 0.01;
            run.advance(time).unwrap();
            let (slow, fast) = (run.value("slow.y").unwrap(), run.value("fast.y").unwrap());
            assert!((slow - (time - 1e-3)).abs() < 1e-9, "{time}: {slow}");
            assert!((fast - time).abs() < 1e-9, "{time}: {fast}");
        }
        run.advance(0.4095).unwrap();
        assert_eq!((run.value("fast.n"), run.value("slow.n")), (Some(410.0), Some(41.0)));
        assert!((run.value("slow.y").unwrap() - 0.399).abs() < 1e-9);
    }
}

#[test]
fn outputs_change_only_at_instants() {
    let parts = [WAVE, "a = sample_and_hold(T = {1, 'ms'})", "b = sample_and_hold(T = {10, 'ms'})"];
    let mut run = build(&parts, &["s.y, a.u, b.u"]);
    run.advance(0.1).unwrap();
    let trace = run.trace();
    for (name, period) in [("a.y", 1e-3), ("b.y", 1e-2)] {
        let values = trace.get(name).unwrap();
        let mut changes = 0;
        for k in 1..values.len() {
            if values[k] != values[k - 1] {
                let share = trace.times[k] / period;
                assert!(
                    (share - share.round()).abs() * period < 1e-9,
                    "{name} at {}",
                    trace.times[k]
                );
                changes += 1;
            }
        }
        assert_eq!(f64::from(changes), (0.1 / period).round(), "{name}");
    }
}

/// Of two blocks with the same instants, the second gets each value one period
/// after the first.
#[test]
fn equal_rates_pass_values_on_one_period_later() {
    let chain = [
        WAVE,
        "a = sample_and_hold(T = {0.1, 's'})",
        "b = sample_and_hold(T = {0.1, 's'}, start = {9, 'V'})",
    ];
    let wanted = |t: f64| if t < 0.1 { 0.0 } else { wave((latest(t, 0.1) - 1.0) * 0.1) };
    follows(&chain, &["s.y, a.u", "a.y, b.u"], "b.y", &[0.05, 0.15, 0.2, 0.55], wanted);
}
