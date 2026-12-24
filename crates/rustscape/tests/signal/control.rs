//! Control loops from library blocks.

use crate::bench::{attempt, build, course, follows};

/// Kp (1 + 1/(s Ti)) and K/(1 + s T) in a loop: a system of second order.
#[test]
fn a_pi_controller_regulates_a_first_order_plant() {
    let parts = [
        "wanted = constant(c = {10, 'rad/s'})",
        "error = subtract",
        "control = pi_controller(Kp = {0.5, 'V*s/rad'}, Ti = {0.2, 's'})",
        "plant = first_order(K = {4, 'rad/s/V'}, T = {0.6, 's'})",
    ];
    let wires =
        ["wanted.y, error.u1", "plant.y, error.u2", "error.y, control.u", "control.y, plant.u"];
    // T Ti s^2 + (1 + K Kp) Ti s + K Kp = 0, with K Kp = 2.
    let (gain, ti, tau): (f64, f64, f64) = (2.0, 0.2, 0.6);
    let a = (1.0 + gain) / (2.0 * tau);
    let w = (gain / (tau * ti) - a * a).sqrt();
    let slope = 10.0 * gain / tau;
    let wanted = |t: f64| {
        10.0 + (-a * t).exp() * (-10.0 * (w * t).cos() + (slope - 10.0 * a) / w * (w * t).sin())
    };
    let times = [0.0, 0.1, 0.3, 0.7, 1.5, 10.0];
    follows(&parts, &wires, "plant.y", &times, wanted);
    // The order of the parts does not matter, nor for the units.
    let mut backwards = parts;
    backwards.reverse();
    follows(&backwards, &wires, "plant.y", &times, wanted);
}

/// A supply holds the voltage of a capacitor, also when a load is switched on.
#[test]
fn a_pi_controller_regulates_a_circuit() {
    let sections = "
  components
    wanted = constant(c = {5, 'V'});
    error = subtract;
    control = pi_controller(Kp = 4, Ti = {2, 'ms'}, lower = {0, 'V'}, upper = {12, 'V'});
    supply = controlled_voltage;
    series = resistor(R = {10, 'Ohm'});
    store = capacitor(c = {100, 'uF'});
    connected = step(after = {1, 'V'}, t_step = {50, 'ms'});
    contact = controlled_switch(R_closed = {1, 'mOhm'});
    load = resistor(R = {20, 'Ohm'});
    meter = voltage;
    ground = reference;
  end
  connections
    connect(wanted.y, error.u1);
    connect(meter.V, error.u2);
    connect(error.y, control.u);
    connect(control.y, supply.vT);
    connect(connected.y, contact.vT);
    connect(supply.p, series.p);
    connect(series.n, store.p, contact.p, meter.p);
    connect(contact.n, load.p);
    connect(supply.n, store.n, load.n, meter.n, ground.V);
  end";
    let mut run = attempt(sections).unwrap_or_else(|errors| panic!("{errors}"));
    // At first the output is at its upper limit, so the capacitor charges
    // freely towards 12 V.
    run.advance(1e-4).unwrap();
    assert_eq!(run.value("control.y"), Some(12.0));
    let charged = 12.0 * (1.0 - f64::exp(-0.1));
    assert!((run.value("meter.V").unwrap() - charged).abs() < 1e-6);
    for (time, supply) in [(0.0499, 5.0), (0.15, 7.5)] {
        run.advance(time).unwrap();
        let (found, given) = (run.value("meter.V").unwrap(), run.value("control.y").unwrap());
        assert!((found - 5.0).abs() < 1e-6, "{time}: {found}");
        assert!((given - supply).abs() < 1e-3, "{time}: {given}");
    }
    let dip = 5.0 - {
        let mut run = attempt(sections).unwrap();
        run.advance(0.0502).unwrap();
        run.value("meter.V").unwrap()
    };
    assert!((0.01..1.0).contains(&dip), "the load disturbs it: {dip}");
}

#[test]
fn a_controller_does_not_wind_up() {
    let run = |tracking: &str| {
        let control = format!(
            "control = pi_controller(Kp = 2, Ti = {{0.5, 's'}}, upper = 1.2, Tt = {tracking})"
        );
        let parts = ["wanted = constant", "error = subtract", &control, "plant = first_order"];
        let wires =
            ["wanted.y, error.u1", "plant.y, error.u2", "error.y, control.u", "control.y, plant.u"];
        let times: Vec<f64> = (1..200).map(|k| 0.05 * f64::from(k)).collect();
        course(&parts, &wires, "plant.y", &times)
    };
    let most = |values: &[f64]| values.iter().copied().fold(f64::NEG_INFINITY, f64::max);
    let (guarded, wound_up) = (most(&run("{0.1, 's'}")), most(&run("{1e6, 's'}")));
    assert!(guarded < 1.05, "{guarded}");
    assert!(wound_up > 1.1, "{wound_up}");
}

/// The parts of a PID controller for a ramp as error, without a loop.
#[test]
fn a_pid_controller_has_three_parts() {
    let block =
        "b = pid_controller(Kp = {2, 'A/V'}, Ti = {0.5, 's'}, Td = {0.1, 's'}, Tf = {0.02, 's'})";
    let parts = ["s = ramp(slope = {3, 'V/s'})", block];
    let wanted = |t: f64| {
        let rate = 3.0 * (1.0 - (-t / 0.02).exp());
        2.0 * (3.0 * t + 0.1 * rate + 3.0 * t * t / 2.0 / 0.5)
    };
    follows(&parts, &["s.y, b.u"], "b.y", &[0.0, 0.01, 0.1, 1.0], wanted);
    let limited = [parts[0], &block.replace("Td =", "upper = {4, 'A'}, Td =")];
    follows(&limited, &["s.y, b.u"], "b.y", &[0.1, 2.0], |t| wanted(t).min(4.0));
}

/// Sampled control: the same loop with a difference equation as controller.
#[test]
fn a_sampled_controller_regulates_a_plant() {
    let parts = [
        "wanted = constant(c = {1, 'V'})",
        "error = subtract",
        "sum = discrete_integrator(T = {20, 'ms'})",
        "scale = gain(K = {2, '1/s'})",
        "plant = first_order(T = {0.1, 's'})",
    ];
    let wires = [
        "wanted.y, error.u1",
        "plant.y, error.u2",
        "error.y, sum.u",
        "sum.y, scale.u",
        "scale.y, plant.u",
    ];
    // Between instants the plant moves to the held value like exp(-t/T).
    let keep = f64::exp(-0.2);
    let (mut x, mut sum) = (0.0, 0.0);
    let mut run = build(&parts, &wires);
    for k in 0..100_u32 {
        run.advance(f64::from(k) * 0.02).unwrap();
        let found = run.value("plant.y").unwrap();
        assert!((found - x).abs() < 1e-7, "{k}: {found} instead of {x}");
        sum += 0.02 * (1.0 - x);
        x = 2.0 * sum + (x - 2.0 * sum) * keep;
    }
    assert!((x - 1.0).abs() < 0.05, "{x}");
}
