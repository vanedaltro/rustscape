//! Continuous systems and delays against their closed forms.

use std::f64::consts::PI;

use crate::bench::{build, course, diagram, follows, refusal, unit};

const STEP: &str = "s = step(after = {3, 'V'}, t_step = {1, 's'})";

/// Time since the step.
fn since(t: f64) -> f64 {
    (t - 1.0).max(0.0)
}

#[test]
fn an_integrator_adds_up() {
    let parts = [STEP, "b = integrator(start = {2, 'V*s'})"];
    follows(&parts, &["s.y, b.u"], "b.y", &[0.0, 1.0, 1.5, 4.0], |t| 2.0 + 3.0 * since(t));
    assert_eq!(unit(&build(&parts, &["s.y, b.u"]), "b.total"), "kg*m^2*s^-2*A^-1");
}

#[test]
fn an_integrator_leaves_its_limit_at_once() {
    // The integral of the wave would reach 2/(2 pi) between its zeros.
    let limit = 0.2;
    let block = "b = integrator(upper = {0.2, 'V*s'}, lower = {-0.05, 'V*s'})";
    let parts = ["s = sine(amp = {1, 'V'})", block];
    let area = |t: f64| (1.0 - (2.0 * PI * t).cos()) / (2.0 * PI);
    let wanted = |t: f64| {
        let falling = limit + area(t.max(0.5)) - area(0.5);
        if t < 0.5 { area(t).min(limit) } else { falling.max(-0.05) }
    };
    follows(&parts, &["s.y, b.u"], "b.y", &[0.1, 0.3, 0.5, 0.6, 0.7, 0.9, 1.0], wanted);
    // Then it rises from the lower limit.
    let found = course(&parts, &["s.y, b.u"], "b.y", &[1.2]);
    assert!((found[0] - (area(0.2) - 0.05)).abs() < 1e-6, "{found:?}");
}

#[test]
fn an_integrator_starts_again() {
    let parts = [
        "s = constant(c = 2)",
        "r = pulse_train(t_delay = {1, 's'}, t_width = {0.7, 's'})",
        "b = integrator(start = {5, 's'}, upper = {6, 's'})",
    ];
    let wanted = |t: f64| (5.0 + 2.0 * if t < 1.0 { t } else { t % 1.0 }).min(6.0);
    let times = [0.2, 0.8, 1.1, 1.4, 1.9, 2.3, 7.45];
    follows(&parts, &["s.y, b.u", "r.y, b.r"], "b.y", &times, wanted);
}

#[test]
fn a_derivative_is_filtered() {
    let parts = ["s = sine(amp = {3, 'V'})", "b = filtered_derivative(T = {10, 'ms'})"];
    // The answer of the filter s/(1 + s T), once the start has died away.
    let (w, tau) = (2.0 * PI, 0.01_f64);
    let gain = 3.0 * w / (1.0 + (w * tau).powi(2)).sqrt();
    let wanted = |t: f64| gain * (w * t - (w * tau).atan()).cos();
    follows(&parts, &["s.y, b.u"], "b.y", &[0.5, 0.75, 1.1], wanted);
    let start = course(
        &["s = constant(c = 7)", "b = filtered_derivative"],
        &["s.y, b.u"],
        "b.y",
        &[0.0, 1.0],
    );
    assert!(start.iter().all(|rate| rate.abs() < 1e-9), "{start:?}");
}

#[test]
fn a_first_order_lag_follows_a_step() {
    let parts = [STEP, "b = first_order(K = {2, 'A/V'}, T = {0.5, 's'}, start = {1, 'A'})"];
    let wanted = |t: f64| {
        let first = (-t.min(1.0) / 0.5).exp();
        6.0 + (first - 6.0) * (-since(t) / 0.5).exp()
    };
    let wanted = |t: f64| if t < 1.0 { (-t / 0.5).exp() } else { wanted(t) };
    follows(&parts, &["s.y, b.u"], "b.y", &[0.0, 0.7, 1.2, 3.0], wanted);
}

#[test]
fn a_second_order_system_rings() {
    let parts = [STEP, "b = second_order(K = 2, w0 = {10, 'rad/s'}, zeta = 0.2)"];
    let damped = 10.0 * (1.0_f64 - 0.04).sqrt();
    let wanted = |t: f64| {
        let t = since(t);
        6.0 * (1.0 - (-2.0 * t).exp() * ((damped * t).cos() + 2.0 / damped * (damped * t).sin()))
    };
    follows(&parts, &["s.y, b.u"], "b.y", &[0.9, 1.1, 1.3, 2.5], wanted);
}

#[test]
fn transfer_functions_of_all_degrees_work() {
    // (s + 3)/((s + 1)(s + 2)): residues 2 and -1, and 3/2 at rest.
    let parts = [STEP, "b = transfer_function(num = [2, 6], den = [2, 6, 4])"];
    let wanted = |t: f64| {
        let t = since(t);
        3.0 * (1.5 - 2.0 * (-t).exp() + 0.5 * (-2.0 * t).exp())
    };
    follows(&parts, &["s.y, b.u"], "b.y", &[0.5, 1.2, 2.0, 5.0], wanted);
    // As many zeros as poles: (2 s + 1)/(s + 4) passes a step on at once.
    let parts = [STEP, "b = transfer_function(num = [2, 1], den = [1, 4])"];
    let lead = |t: f64| if t < 1.0 { 0.0 } else { 3.0 * (0.25 + 1.75 * (-4.0 * since(t)).exp()) };
    follows(&parts, &["s.y, b.u"], "b.y", &[0.5, 1.0, 1.1, 3.0], lead);
    // Four equal lags.
    let parts = [STEP, "b = transfer_function(den = [1, 4, 6, 4, 1])"];
    let wanted = |t: f64| {
        let t = since(t);
        3.0 * (1.0 - (-t).exp() * (1.0 + t + t * t / 2.0 + t.powi(3) / 6.0))
    };
    follows(&parts, &["s.y, b.u"], "b.y", &[1.5, 3.0, 8.0], wanted);
}

#[test]
fn a_state_space_system_has_several_inputs() {
    // A rotation by 2 rad/s, driven by one input and disturbed by another.
    let block = "b = state_space(A = [0, 2; -2, 0], B = [1, 0; 0, 1], C = [1, 0; 0, 1; 1, 1], \
                 start = {[1; 0], 'V'})";
    let parts = ["a = constant(c = {4, 'V'})", "z = constant(c = {0, 'V'})", block];
    let wires = ["[a.y; z.y], b.u"];
    // x1' = 2 x2 + 4 and x2' = -2 x1.
    let first = |t: f64| (2.0 * t).cos() + 2.0 * (2.0 * t).sin();
    let second = |t: f64| 2.0 * (2.0 * t).cos() - (2.0 * t).sin() - 2.0;
    let times = [0.0, 0.4, 1.3];
    follows(&parts, &wires, "b.y(1)", &times, first);
    follows(&parts, &wires, "b.y(2)", &times, second);
    follows(&parts, &wires, "b.y(3)", &times, |t| first(t) + second(t));
}

#[test]
fn a_rate_limiter_holds_back() {
    let block = "b = rate_limiter(rise = {2, 'V/s'}, fall = {5, 'V/s'}, T = {1, 'us'})";
    let source = "s = pulse_train(low = {1, 'V'}, high = {4, 'V'}, t_delay = {1, 's'}, \
                  t_width = {2, 's'}, t_period = {9, 's'})";
    let wanted = |t: f64| match t {
        t if t < 1.0 => 1.0,
        t if t < 3.0 => (1.0 + 2.0 * (t - 1.0)).min(4.0),
        t => (4.0 - 5.0 * (t - 3.0)).max(1.0),
    };
    let found = course(&[source, block], &["s.y, b.u"], "b.y", &[0.5, 1.5, 2.9, 3.2, 4.0]);
    for (found, t) in found.into_iter().zip([0.5, 1.5, 2.9, 3.2, 4.0]) {
        assert!((found - wanted(t)).abs() < 1e-5, "{t}: {found}");
    }
    // A slow signal arrives T later.
    let slow =
        ["s = ramp(slope = {1, 'V/s'})", "b = rate_limiter(rise = {2, 'V/s'}, T = {0.1, 's'})"];
    let lag = |t: f64| t - 0.1 * (1.0 - (-t / 0.1).exp());
    follows(&slow, &["s.y, b.u"], "b.y", &[0.05, 0.3, 2.0], lag);
}

#[test]
fn delays_bring_values_from_the_past() {
    let parts =
        ["s = sine(amp = {1, 'V'})", "b = transport_delay(t_delay = {0.3, 's'}, start = {5, 'V'})"];
    let wave = |t: f64| (2.0 * PI * t).sin();
    let late = |t: f64| if t < 0.3 { 5.0 } else { wave(t - 0.3) };
    follows(&parts, &["s.y, b.u"], "b.y", &[0.1, 0.29, 0.31, 1.0, 2.2], late);
    let parts = [
        "s = sine(amp = {1, 'V'})",
        "d = ramp(slope = 0.5, start = {0.1, 's'})",
        "b = variable_delay(t_max = {2, 's'})",
    ];
    let wires = ["s.y, b.u", "d.y, b.d"];
    let late = |t: f64| if t < 0.2 { 0.0 } else { wave(0.5 * t - 0.1) };
    follows(&parts, &wires, "b.y", &[0.1, 0.5, 1.0, 3.0], late);
    let message = refusal(&diagram(&parts, &wires).replace("t_max = {2", "t_max = {1"), 5.0);
    assert!(message.contains("delay"), "{message}");
}

#[test]
fn periodic_operators_see_one_period() {
    let source = "s = sine(amp = {10, 'V'}, offset = {3, 'V'}, frequency = {50, 'Hz'})";
    let parts = [source, "b = RMS", "m = average"];
    let wires = ["s.y, b.I, m.I"];
    let effective = (9.0_f64 + 50.0).sqrt();
    follows(&parts, &wires, "b.O", &[0.021, 0.05, 0.0734], |_| effective);
    follows(&parts, &wires, "m.O", &[0.0, 0.021, 0.0734], |t| if t > 0.0 { 3.0 } else { 0.0 });
}
