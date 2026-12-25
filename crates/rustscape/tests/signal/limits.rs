//! Values that make no sense are refused with the valid range.

use crate::bench::{diagram, refusal};

/// Blocks with a wrong value, and what the message must say.
const WRONG: &[(&str, &str)] = &[
    ("ramp(t_start = {2, 's'}, t_stop = {1, 's'})", "t_stop must be t_start or later"),
    ("sine(frequency = {-1, 'Hz'})", "frequency must be 0 Hz or more"),
    ("pulse_train(t_delay = {-1, 's'})", "t_delay must be 0 s or more"),
    ("pulse_train(t_width = {0, 's'})", "t_width must be greater than 0 s and less than"),
    ("pulse_train(t_width = {1, 's'})", "t_width must be greater than 0 s and less than"),
    (
        "pulse_train(t_delay = {1, 's'}, t_width = {1e-18, 's'}, t_period = {2e-18, 's'})",
        "t_period is too short to change the time",
    ),
    ("uniform_noise(T = {1e-18, 's'}, t_start = {1, 's'})", "T is too short to change the time"),
    ("uniform_noise(lower = 2)", "lower must not be greater than upper"),
    ("uniform_noise(seed = 0)", "seed must be a whole number from 1"),
    ("normal_noise(seed = 1.5)", "seed must be a whole number from 1"),
    ("normal_noise(deviation = -1)", "deviation must be 0 or more"),
    ("normal_noise(T = {0, 's'})", "T must be greater than 0 s"),
    ("time_table(t_table = {[1, 1], 's'})", "ris"),
    ("weighted_sum(w = [1, 1])", "w must have one weight"),
    ("saturation(lower = 1, upper = 1)", "lower must be less than upper"),
    ("dead_zone(lower = 1)", "lower must not be greater than upper"),
    ("relay(off_level = 1)", "on_level must be greater than off_level"),
    ("quantizer(interval = 0)", "interval must be greater than 0"),
    ("rate_limiter(rise = {0, '1/s'})", "rise must be greater than 0"),
    ("rate_limiter(fall = {-1, '1/s'})", "fall must be greater than 0"),
    ("rate_limiter(T = {0, 's'})", "T must be greater than 0 s"),
    ("is_between(lower = 1, upper = 0)", "lower must not be greater than upper"),
    ("table_1d(u_table = [1, 1])", "ris"),
    ("integrator(lower = {1, 's'}, upper = {0, 's'})", "lower must be less than upper"),
    ("integrator(start = {2, 's'}, upper = {1, 's'})", "start must be from lower to upper"),
    ("filtered_derivative(T = {0, 's'})", "T must be greater than 0 s"),
    ("first_order(T = {0, 's'})", "T must be greater than 0 s"),
    ("second_order(w0 = {0, 'rad/s'})", "w0 must be greater than 0 rad/s"),
    ("second_order(zeta = -1)", "zeta must be 0 or more"),
    ("transfer_function(den = 3)", "den must have at least two coefficients"),
    ("transfer_function(den = [0, 1])", "the first of which is not 0"),
    (
        "transfer_function(num = [1, 1, 1])",
        "num must have at least one coefficient, and not more than den",
    ),
    ("state_space(A = [1, 2])", "A must be square"),
    ("state_space(B = [1; 2])", "B must have as many rows as A"),
    ("state_space(C = [1, 2])", "C must have as many columns as A"),
    ("state_space(D = [1, 2])", "D must have the rows of C"),
    ("pi_controller(Ti = {0, 's'}, Tt = {1, 's'})", "Ti must be greater than 0 s"),
    ("pi_controller(Tt = {0, 's'})", "Tt must be greater than 0 s"),
    ("pi_controller(lower = 1, upper = 0)", "lower must be less than upper"),
    ("pid_controller(Ti = {0, 's'}, Tt = {1, 's'})", "Ti must be greater than 0 s"),
    ("pid_controller(Td = {-1, 's'})", "Td must be 0 s or more"),
    ("pid_controller(Tf = {0, 's'})", "Tf must be greater than 0 s"),
    ("pid_controller(Tt = {0, 's'})", "Tt must be greater than 0 s"),
    ("pid_controller(lower = 1, upper = 0)", "lower must be less than upper"),
    ("sample_and_hold(T = {0, 's'})", "T must be greater than 0 s"),
    ("unit_delay(t_start = {-1, 's'})", "t_start must be 0 s or more"),
    ("discrete_integrator(lower = {1, 's'}, upper = {0, 's'})", "lower must be less than upper"),
    ("discrete_integrator(start = {-1, 's'}, lower = {0, 's'})", "start must be from lower to"),
    ("transfer_function(num = [])", "num must have at least one coefficient"),
    ("discrete_transfer_function(num = [])", "num must have at least one coefficient"),
    ("discrete_transfer_function(den = [0, 1])", "the first coefficient of den must not be 0"),
    ("counter(last = -1)", "last must not be less than first"),
    ("transport_delay(t_delay = {0, 's'})", "delay must be finite and greater than zero"),
    ("variable_delay(t_max = {0, 's'})", "must be finite and greater than zero"),
    ("RMS(f0 = {0, 'Hz'})", "window of an integral must be finite"),
    ("average(f0 = {0, 'Hz'})", "window of an integral must be finite"),
];

#[test]
fn wrong_values_are_refused() {
    let mut problems = Vec::new();
    for (block, wanted) in WRONG {
        let message = refusal(&diagram(&[&format!("b = {block}")], &[]), 1e-3);
        if !message.contains(wanted) {
            problems.push(format!("{block}: {message}\n"));
        }
    }
    assert!(problems.is_empty(), "{}", problems.concat());
}

#[test]
fn forbidden_values_of_signals_stop_a_run() {
    for (block, input, wanted) in [
        ("square_root", "u", "the signal must not be negative"),
        ("natural_logarithm", "u", "the signal must be positive"),
        ("select_by_number", "k", "k must be from 1 to the number of signals"),
    ] {
        let source = "s = step(before = 1, after = -1)";
        let sections = diagram(&[source, &format!("b = {block}")], &[&format!("s.y, b.{input}")]);
        let message = refusal(&sections, 5.0);
        assert!(message.contains(wanted), "{message}");
    }
}
