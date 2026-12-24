//! Recommended settings reach the wanted accuracy.
#![allow(clippy::unwrap_used)]

mod common;

use std::sync::Arc;

use common::{model, text, tight};
use rustscape_compile::CompiledModel;
use rustscape_realtime::{Goal, Initial, Method, Stepper, advise, prepare};
use rustscape_solve::{Sampling, Simulator};

/// The largest error of a run with recommended settings, measured without the
/// code that recommends: at the ends of steps, relative to the largest value,
/// against a reference with tighter tolerances. Steps next to an event of the
/// reference are left out, because their results may be one step late.
fn error(model: &Arc<CompiledModel>, goal: &Goal, names: &[&str]) -> f64 {
    let advice = advise(model, goal).unwrap_or_else(|errors| panic!("{}", text(&errors)));
    let settings = advice.best.settings;
    println!("{settings:?}: {} for {}", advice.best.error, advice.best.variable);
    let mut run = Stepper::new(Arc::new(prepare(model, &settings, &Initial::default()).unwrap()));
    let mut reference = Simulator::new(model.clone(), tight(1e-9)).unwrap();
    reference.record(names, Sampling::EveryAndEvents(settings.step)).unwrap();
    reference.advance(goal.duration * (1.0 + 1e-9)).unwrap();
    let trace = reference.trace();
    let events: Vec<f64> =
        trace.times.windows(2).filter(|pair| pair[0] == pair[1]).map(|pair| pair[0]).collect();
    let mut worst = 0.0_f64;
    let (mut compared, mut steps) = (0, 0);
    while run.time() + 0.5 * settings.step < goal.duration {
        run.step();
        steps += 1;
        let time = run.time();
        if events.iter().any(|event| (event - time).abs() <= settings.step * 1.001) {
            continue;
        }
        compared += 1;
        let near = |other: &f64| (other - time).abs() < 1e-6 * settings.step;
        let row = trace.times.iter().position(near).unwrap();
        for name in names {
            let values = trace.get(name).unwrap();
            let largest = values.iter().fold(0.0_f64, |largest, x| largest.max(x.abs()));
            worst = worst.max((run.value(name).unwrap() - values[row]).abs() / largest);
        }
    }
    assert!(compared * 2 > steps, "only {compared} of {steps} steps were compared");
    println!("measured {worst}");
    worst
}

/// Requires that recommendations for one percent and for a tenth of a percent
/// keep what they promise.
fn verify(source: &str, duration: f64, names: &[&str], smooth: bool) {
    let model = model(source);
    for method in [Method::BackwardEuler, Method::Trapezoidal] {
        for accuracy in [1e-2, 1e-3] {
            let variables = names.iter().map(ToString::to_string).collect();
            let goal = Goal { method, variables, ..Goal::new(accuracy, duration) };
            let error = error(&model, &goal, names);
            assert!(error <= accuracy, "{error} instead of {accuracy} with {method:?}");
            // Nor is it far better than asked for. With events, the time at which
            // they are noticed decides, and the rest can be much more exact.
            assert!(!smooth || error > accuracy * 0.05, "{error} for {accuracy}, {method:?}");
        }
    }
}

#[test]
fn a_filter_with_two_time_constants() {
    verify(
        "
component filter
  variables
    a = {value = {0, 'V'}, priority = priority.high};
    b = {value = {0, 'V'}, priority = priority.high};
  end
  equations
    {1, 'ms'}*der(a) == {5, 'V'}*sin(2*pi*time*{50, 'Hz'}) - a;
    {20, 'ms'}*der(b) == a - b;
  end
end
",
        0.05,
        &["a", "b"],
        true,
    );
}

#[test]
fn a_swing_with_large_angles() {
    verify(
        "
component swing
  variables
    angle = {value = {2, 'rad'}, priority = priority.high};
    speed = {value = {0, 'rad/s'}, priority = priority.high};
  end
  equations
    der(angle) == speed;
    der(speed) == {-9.81, '1/s^2'}*sin(angle/{1, 'rad'})*{1, 'rad'} - {0.5, '1/s'}*speed;
  end
end
",
        3.0,
        &["angle", "speed"],
        true,
    );
}

#[test]
fn a_diode_that_charges_a_capacitor() {
    verify(
        "
component charger
  variables
    out = {value = {0, 'V'}, priority = priority.high};
    v = {0, 'V'};
    i = {0, 'A'};
  end
  equations
    {10, 'V'}*sin(2*pi*time*{50, 'Hz'}) == v + {1, 'Ohm'}*i + out;
    {1, 'mF'}*der(out) == i - out/{50, 'Ohm'};
    i == {1e-6, 'A'}*(exp(v/{50, 'mV'}) - 1);
  end
end
",
        0.04,
        &["out"],
        true,
    );
}

#[test]
fn a_room_with_a_thermostat() {
    verify(
        "
component room
  variables
    T = {value = {10, 'K'}, priority = priority.high};
  end
  variables (Event = true)
    heating = {2, 'K'};
  end
  events
    when edge(T > {21, 'K'})
      heating = {0, 'K'};
    elsewhen edge(T < {19, 'K'})
      heating = {2, 'K'};
    end
  end
  equations
    {600, 's'}*der(T) == heating*20 - T;
  end
end
",
        900.0,
        &["T"],
        false,
    );
}

#[test]
fn a_clutch_that_joins_two_shafts() {
    verify(
        "
component clutch
  variables
    w1 = {value = {100, 'rad/s'}, priority = priority.high};
    w2 = {value = {0, 'rad/s'}, priority = priority.high};
    t = {0, 'N*m'};
  end
  modecharts
    grip = modechart
      modes
        mode open
          equations
            t == {0, 'N*m'};
          end
        end
        mode slips
          equations
            t == {20, 'N*m'};
          end
        end
        mode closed
          equations
            w1 == w2;
          end
        end
      end
      transitions
        open -> slips : time > {0.21, 's'};
        slips -> closed : w1 < w2;
      end
    end
  end
  equations
    {0.1, 'kg*m^2'}*der(w1) == {5, 'N*m'} - {0.02, 'N*m*s/rad'}*w1 - t;
    {0.2, 'kg*m^2'}*der(w2) == t - {0.05, 'N*m*s/rad'}*w2;
  end
end
",
        2.0,
        &["w1", "w2"],
        false,
    );
}

/// A filter behind a square wave that events make.
const SQUARE: &str = "
component square
  variables
    x = {value = {0, 'V'}, priority = priority.high};
    c = 0;
  end
  variables (Event = true)
    u = {0, 'V'};
  end
  events
    when edge(c > 0)
      u = {1, 'V'};
    elsewhen edge(c < 0)
      u = {0, 'V'};
    end
  end
  equations
    c == sin(2*pi*time*{9.7, 'Hz'});
    {10, 'ms'}*der(x) == u - x;
  end
end
";

/// If each step is close to some event, every value seems right. Such a step
/// must not be recommended.
#[test]
fn a_signal_that_switches_all_the_time_needs_short_steps() {
    let model = model(SQUARE);
    let goal = Goal { variables: vec!["x".into()], ..Goal::new(0.05, 1.0) };
    let error = error(&model, &goal, &["x"]);
    assert!(error <= 0.05, "{error}");
    // Steps of 0.1 s and 0.05 s: there are 19 events in the run.
    let errors = advise(&model, &Goal { most_steps: 20, ..goal }).unwrap_err();
    assert_eq!(errors[0].code.as_deref(), Some("accuracy-not-reached"));
    let message = text(&errors);
    assert!(message.contains("steps of 0.05 s, events still follow each other"), "{message}");
}

/// Steps longer than a pulse can miss it altogether.
#[test]
fn a_short_pulse_is_not_missed() {
    let model = model(
        "
component pulse
  variables
    x = {value = {0, 'V'}, priority = priority.high};
  end
  variables (Event = true)
    u = {0, 'V'};
  end
  events
    when edge(time > {0.5031, 's'} && time < {0.5131, 's'})
      u = {1, 'V'};
    elsewhen edge(time > {0.5131, 's'})
      u = {0, 'V'};
    end
  end
  equations
    {1, 'ms'}*der(x) == u - x;
  end
end
",
    );
    let advice = advise(&model, &Goal::new(0.05, 1.0)).unwrap();
    let plan = prepare(&model, &advice.best.settings, &Initial::default()).unwrap();
    let mut run = Stepper::new(Arc::new(plan));
    let mut largest = 0.0_f64;
    while run.time() < 1.0 {
        run.step();
        largest = largest.max(run.value("x").unwrap());
    }
    // The pulse lasts ten time constants.
    assert!((0.95..=1.0).contains(&largest), "{largest} with {:?}", advice.best);
}

const LAG: &str = "
component lag
  variables
    x = {value = 1, priority = priority.high};
    y = 0;
  end
  equations
    {1, 's'}*der(x) == -x;
    y == 2*x;
  end
end
";

#[test]
fn the_error_of_a_known_solution_is_measured_right() {
    // Backward Euler gives (1 + h)^(-n) for exp(-n h), and in between the
    // comparison takes a straight line. The largest difference is near t = 1:
    // about h/(2 e), which is 1.8 % for steps of 0.1 s and 0.9 % for 0.05 s.
    let advice = advise(&model(LAG), &Goal::new(0.01, 4.0)).unwrap();
    assert!((advice.best.settings.step - 0.05).abs() < 1e-15, "{advice:?}");
    let mut exact = 0.0_f64;
    for k in 1..=320 {
        let (step, share) = ((k - 1) / 4, f64::from((k - 1) % 4 + 1) / 4.0);
        let (from, to) = (1.05_f64.powi(-step), 1.05_f64.powi(-step - 1));
        let line = from + share * (to - from);
        exact = exact.max((line - (-0.0125 * f64::from(k)).exp()).abs());
    }
    assert!((advice.best.error - exact).abs() < 1e-5, "{advice:?}, {exact}");
    // The equations are linear.
    assert_eq!(advice.best.settings.newton_iterations, 1);
    assert_eq!((advice.best.flagged, &*advice.best.variable), (0, "x"));
    let steps: Vec<f64> = advice.tried.iter().map(|trial| trial.settings.step).collect();
    assert_eq!(steps, [0.2, 0.1, 0.05, 0.02]);
}

#[test]
fn goals_out_of_reach_are_explained() {
    let model = model(LAG);
    let fail = |goal: &Goal| {
        let errors = advise(&model, goal).unwrap_err();
        (errors[0].code.clone().unwrap().into_owned(), text(&errors))
    };
    let (code, message) = fail(&Goal { most_steps: 100, ..Goal::new(1e-6, 4.0) });
    assert_eq!(code, "accuracy-not-reached");
    assert!(message.contains("0.0001 %") && message.contains("for `x`"), "{message}");
    let (code, message) = fail(&Goal { most_steps: 2, ..Goal::new(1e-2, 4.0) });
    assert_eq!(code, "accuracy-not-reached");
    assert!(message.contains("more steps than are allowed"), "{message}");
    let wrong = Goal { largest_step: Some(-1.0), most_steps: 0, ..Goal::new(0.0, f64::NAN) };
    assert_eq!(advise(&model, &wrong).unwrap_err().len(), 4);
    assert_eq!(fail(&wrong).0, "invalid-setting");
    let endless = Goal { most_steps: u32::MAX, ..Goal::new(0.01, 4.0) };
    assert_eq!(fail(&endless).0, "invalid-setting");
    let unknown = Goal { variables: vec!["y".into(), "z".into()], ..Goal::new(0.01, 4.0) };
    let (code, message) = fail(&unknown);
    assert_eq!(code, "unknown-name");
    assert!(message.contains("`z`") && !message.contains("`y`"), "{message}");
}

#[test]
fn a_component_without_variables_is_refused() {
    let errors = advise(&model("component bare\nend\n"), &Goal::new(0.01, 1.0)).unwrap_err();
    assert_eq!(errors[0].code.as_deref(), Some("invalid-setting"));
    assert!(text(&errors).contains("`bare` has no variables"), "{}", text(&errors));
}
