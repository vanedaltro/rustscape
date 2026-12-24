//! Formulas, statuses and changes between steps.
#![allow(clippy::unwrap_used, clippy::float_cmp)]

mod common;

use std::f64::consts::PI;
use std::sync::Arc;

use common::{adjustable, close, model, stepper, text};
use rustscape_realtime::{Flags, Initial, Method, Role, Settings, Stepper, prepare};
use rustscape_solve::Start;

const DECAY: &str = "
component decay
  parameters
    T = {2, 's'};
  end
  variables
    x = {value = 1, priority = priority.high};
  end
  equations
    T*der(x) == -x;
  end
end
";

fn trapezoidal(step: f64) -> Settings {
    Settings { method: Method::Trapezoidal, ..Settings::new(step) }
}

#[test]
fn steps_follow_the_formulas() {
    // By hand: backward Euler divides by `1 + h/T`; the trapezoidal rule
    // multiplies by `(1 - h/2T)/(1 + h/2T)`, except for its first step.
    let model = model(DECAY);
    let share: f64 = 0.1 / 2.0;
    let mut run = stepper(&model, &Settings::new(0.1));
    for k in 1..=50 {
        assert!(run.step().is_good());
        close(run.value("x").unwrap(), (1.0 + share).powi(-k), 1e-13);
    }
    close(run.time(), 5.0, 1e-12);
    let mut run = stepper(&model, &trapezoidal(0.1));
    let factor = (1.0 - share / 2.0) / (1.0 + share / 2.0);
    for k in 0..50 {
        assert!(run.step().is_good());
        close(run.value("x").unwrap(), factor.powi(k) / (1.0 + share), 1e-13);
        close(run.value("der(x)").unwrap(), -run.value("x").unwrap() / 2.0, 1e-13);
    }
}

/// A swing with a known solution, written with a second derivative that the
/// compiler finds by itself.
#[test]
fn errors_shrink_with_the_order_of_the_method() {
    let model = model(
        "
component swing
  variables
    x = {value = {1, 'm'}, priority = priority.high};
    v = {value = {0, 'm/s'}, priority = priority.high};
  end
  equations
    der(x) == v;
    der(v) == {-9, '1/s^2'}*x;
  end
end
",
    );
    let error = |settings: &Settings, steps: u32| {
        let mut run = stepper(&model, settings);
        for _ in 0..steps {
            assert!(run.step().is_good());
        }
        (run.value("x").unwrap() - (3.0 * run.time()).cos()).abs()
    };
    let euler = error(&Settings::new(2e-3), 500) / error(&Settings::new(1e-3), 1000);
    assert!((1.8..2.2).contains(&euler), "{euler}");
    let rule = error(&trapezoidal(2e-3), 500) / error(&trapezoidal(1e-3), 1000);
    assert!((3.6..4.4).contains(&rule), "{rule}");
}

/// An amplifier stage whose smallest time constant is a ten-thousandth of the
/// step.
#[test]
fn a_stiff_circuit_stays_bounded() {
    let model = model(
        "
component stiff
  parameters
    R = {1, 'Ohm'};
    fast = {1, 'nF'};
    slow = {1, 'mF'};
    load = {100, 'Ohm'};
  end
  variables
    a = {value = {50, 'V'}, priority = priority.high};
    b = {value = {0, 'V'}, priority = priority.high};
    u = {0, 'V'};
  end
  equations
    u == {10, 'V'}*sin(2*pi*time*{50, 'Hz'});
    fast*der(a) == (u - a)/R - (a - b)/load;
    slow*der(b) == (a - b)/load - b/load;
  end
end
",
    );
    let mut run = stepper(&model, &Settings::new(1e-5));
    for k in 1..=5_000 {
        let status = run.step();
        assert!(status.is_good(), "{status:?}");
        // The fast node follows its divider at once: its current is zero.
        let u = 10.0 * (2.0 * PI * 50.0 * 1e-5 * f64::from(k)).sin();
        let settled = (u + run.value("b").unwrap() / 100.0) / 1.01;
        let a = run.value("a").unwrap();
        // The first step still carries 50 V times fast*R/(h + ...) of the start.
        close(a, settled, if k == 1 { 0.01 } else { 1e-4 });
        assert!(run.value("b").unwrap().abs() < 5.0);
    }
}

const STEEP: &str = "
component steep
  parameters
    rate = {1000, '1/s'};
  end
  variables
    x = {value = 2, priority = priority.high};
  end
  equations
    der(x) == -rate*x^3;
  end
end
";

/// With a single iteration the result is that of one Newton step, which can be
/// calculated by hand, and the status must say how far off it is.
#[test]
fn a_difficult_step_ends_with_a_flag_and_the_residual() {
    let model = model(STEEP);
    let settings = Settings { newton_iterations: 1, ..Settings::new(0.1) };
    let mut run = stepper(&model, &settings);
    let (mut x, mut rate) = (2.0_f64, -8000.0);
    let mut statuses = Vec::new();
    for _ in 0..40 {
        let status = run.step();
        // F(r) = r + 1000 (x + h r)^3 from the previous rate.
        let y = x + 0.1 * rate;
        rate -= (rate + 1000.0 * y.powi(3)) / (1.0 + 1000.0 * 0.3 * y * y);
        x += 0.1 * rate;
        close(run.value("x").unwrap(), x, 1e-9 * x.abs().max(1.0));
        let wanted = (rate + 1000.0 * x.powi(3)).abs() * run.plan().equations[0].scale;
        close(status.residual, wanted, 1e-9 * wanted.max(1.0));
        assert_eq!(status.worst, 0);
        statuses.push(status);
    }
    assert!(statuses[0].flags.contains(Flags::NOT_CONVERGED), "{:?}", statuses[0]);
    assert!(statuses[0].residual > 0.1 && statuses[0].correction > 1e-3);
    // The run goes on, and later steps are easy.
    assert!(run.value("x").unwrap().abs() < 0.2);

    let settings = Settings { newton_iterations: 25, ..Settings::new(0.1) };
    let status = stepper(&model, &settings).step();
    assert!(status.is_good(), "{status:?}");
}

#[test]
fn values_that_are_no_numbers_are_flagged_and_not_kept() {
    let model = model(
        "
component root
  variables
    x = {value = 1, priority = priority.high};
    y = 1;
  end
  equations
    der(x) == {-1, '1/s'};
    y == sqrt(x);
  end
end
",
    );
    let mut run = stepper(&model, &Settings::new(0.25));
    let statuses: Vec<_> = (0..8).map(|_| run.step()).collect();
    assert!(statuses[..3].iter().all(rustscape_realtime::Status::is_good));
    assert!(statuses[5].flags.contains(Flags::NOT_FINITE | Flags::NOT_CONVERGED));
    assert!(statuses[5].correction.is_infinite());
    close(run.value("x").unwrap(), -1.0, 1e-12);
}

/// Neither value is an unknown of the equations, so that these stay good.
#[test]
fn computed_values_and_actions_that_are_no_numbers_are_flagged() {
    let model = model(
        "
component beside
  variables
    x = {value = 1, priority = priority.high};
    y = 1;
  end
  variables (Event = true)
    k = 0;
  end
  events
    when edge(time > {0.35, 's'})
      k = log(-x);
    end
  end
  equations
    der(x) == -x/{1, 's'};
    if time < {0.25, 's'}
      y == sqrt(1 - time*{6, '1/s'});
    else
      y == 2;
    end
  end
end
",
    );
    let mut run = stepper(&model, &Settings::new(0.1));
    let flags: Vec<bool> = (0..5).map(|_| run.step().flags.contains(Flags::NOT_FINITE)).collect();
    // The root fails at 0.2 s, the logarithm from 0.4 s on.
    assert_eq!(flags, [false, true, false, true, true]);
    // Taking back the short step of the event leaves (0.1/1024)^2 of the value.
    close(run.value("x").unwrap(), 1.1_f64.powi(-5), 1e-8);
}

#[test]
fn inputs_and_parameters_change_between_steps() {
    let model = adjustable(
        "
component driven
  inputs
    u = {0, 'V'};
  end
  parameters
    T = {1, 's'};
  end
  variables
    x = {value = {0, 'V'}, priority = priority.high};
    double = {0, 'V'};
  end
  equations
    T*der(x) == u - x;
    double == 2*x;
  end
end
",
        &["T"],
    );
    for method in [Method::BackwardEuler, Method::Trapezoidal] {
        let settings = Settings { method, ..Settings::new(0.5) };
        let mut run = stepper(&model, &settings);
        let (mut x, mut rate) = (0.0, 0.0);
        let mut broken = true;
        for (u, time) in [(0.0, 1.0), (4.0, 1.0), (4.0, 1.0), (-1.0, 1.0), (-1.0, 3.0), (2.0, 3.0)]
        {
            run.set_input("u", u).unwrap();
            if run.parameters() != [time] {
                run.set_parameter("T", time).unwrap();
                broken = true;
            }
            assert!(run.step().is_good());
            // x1 = x0 + g (r1 + w r0) with r1 = (u - x1)/T, solved for x1.
            let (g, w) =
                if broken || method == Method::BackwardEuler { (0.5, 0.0) } else { (0.25, 1.0) };
            broken = false;
            x = (x + g * w * rate + g * u / time) / (1.0 + g / time);
            rate = (u - x) / time;
            close(run.value("x").unwrap(), x, 1e-13);
            close(run.value("double").unwrap(), 2.0 * x, 1e-13);
        }
        assert_eq!(run.set_input("T", 1.0).unwrap_err().code.as_deref(), Some("unknown-name"));
        assert_eq!(
            run.set_parameter("u", 1.0).unwrap_err().code.as_deref(),
            Some("not-adjustable")
        );
        assert_eq!(
            run.set_input("u", f64::NAN).unwrap_err().code.as_deref(),
            Some("invalid-value")
        );
        assert_eq!(
            run.set_parameter("T", f64::INFINITY).unwrap_err().code.as_deref(),
            Some("invalid-value")
        );
        assert_eq!(run.value("nothing"), None);
    }
}

#[test]
fn a_run_starts_from_given_values() {
    let model = adjustable(
        "
component lag
  inputs
    u = 0;
  end
  parameters
    T = {1, 's'};
  end
  variables
    x = 0;
    y = 0;
  end
  equations
    T*der(x) == u - x;
    y == x*T/{1, 's'};
  end
end
",
        &["T"],
    );
    let initial = Initial {
        parameters: vec![("T".into(), 4.0)],
        inputs: vec![("u".into(), 3.0)],
        start: Start::Steady,
    };
    let mut run = Stepper::new(Arc::new(prepare(&model, &Settings::new(0.1), &initial).unwrap()));
    for _ in 0..3 {
        close(run.value("x").unwrap(), 3.0, 1e-9);
        close(run.value("y").unwrap(), 12.0, 1e-9);
        assert!(run.step().is_good());
    }
}

#[test]
fn plans_are_the_same_every_time() {
    let model = model(DECAY);
    let plan = || prepare(&model, &Settings::new(0.1), &Initial::default()).unwrap();
    let first = plan();
    assert_eq!(first, plan());
    let x = first.symbol("x").unwrap();
    assert_eq!(first.symbols[x].role, Role::Integrated);
    assert_eq!(first.symbols[first.symbol("der(x)").unwrap()].role, Role::Rate);
}

#[test]
fn settings_without_sense_are_refused() {
    let model = model(DECAY);
    let refuse = |settings: &Settings| {
        let errors = prepare(&model, settings, &Initial::default()).unwrap_err();
        assert!(
            errors.iter().all(|error| error.code.as_deref() == Some("invalid-setting")),
            "{}",
            text(&errors)
        );
        errors.len()
    };
    assert_eq!(refuse(&Settings::new(0.0)), 1);
    assert_eq!(refuse(&Settings::new(f64::NAN)), 1);
    let none = Settings {
        newton_iterations: 0,
        mode_iterations: 0,
        event_iterations: 0,
        impulse_iterations: 1_000_000,
        ..Settings::new(-1.0)
    };
    assert_eq!(refuse(&none), 5);
}
