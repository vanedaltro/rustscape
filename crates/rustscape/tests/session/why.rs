//! Why a run did what it did, against closed forms.

use std::sync::Arc;
use std::sync::atomic::{AtomicU32, Ordering};

use rustscape::HostError;
use rustscape::analysis::Design;
use rustscape::session::{
    CauseKind, CompileOptions, Determination, ExplainedChange, InputFunction, Options, Project,
    Simulation, SweepOptions,
};

fn simulation(text: &str, stop: f64) -> Simulation {
    let name = text.split_whitespace().nth(1).unwrap();
    let model = Project::from_text(&format!("{name}.scape"), text).model(None, &[]).unwrap();
    let compiled = model.compile(&CompileOptions::default()).unwrap();
    compiled.simulate(&Options::until(stop)).unwrap()
}

/// The contribution of the only cause with a name.
#[track_caller]
fn part(change: &ExplainedChange, kind: CauseKind, name: &str) -> f64 {
    let mut found = change.causes.iter().filter(|own| own.kind == kind && own.name.contains(name));
    let own = found.next().unwrap_or_else(|| panic!("no {name}:\n{change}"));
    assert!(found.next().is_none(), "two of {name}:\n{change}");
    own.contribution
}

#[track_caller]
fn near(actual: f64, expected: f64, tolerance: f64) {
    let error = (actual - expected).abs();
    assert!(error <= tolerance, "{actual} instead of {expected}, off by {error:e}");
}

const TWO_INPUTS: &str = "component linear
  inputs
    a = 0;
    b = 0;
  end
  variables
    x = {value = 0, priority = priority.high};
    y = 0;
  end
  equations
    {1, 's'}*der(x) == -x + a + b;
    y == 2*x;
  end
end";

#[test]
fn two_inputs_share_a_change_as_in_closed_form() {
    let mut run = simulation(TWO_INPUTS, 3.0);
    run.set("a", 1.0, None).unwrap();
    run.advance_to(1.0).unwrap();
    run.set("b", 2.0, None).unwrap();
    run.advance_to(2.0).unwrap();
    run.set("a", 0.5, None).unwrap();
    run.advance_to(3.0).unwrap();
    let change = run.explain_change("y", 1.0, 3.0).unwrap();
    println!("{change}");
    // Before, x = 1 - exp(-t). At 1 s, it rises at exp(-1), b adds 2 and at 2 s, a
    // takes 0.5 away.
    let e = |t: f64| (-t).exp();
    near(part(&change, CauseKind::State, "x"), 2.0 * e(1.0) * (1.0 - e(2.0)), 1e-4);
    near(part(&change, CauseKind::Input, "b"), 4.0 * (1.0 - e(2.0)), 1e-4);
    near(part(&change, CauseKind::Input, "a"), e(1.0) - 1.0, 1e-4);
    near(change.remainder, 0.0, 1e-4);
}

const PRODUCT: &str = "component product
  inputs
    a = 1;
    b = 2;
  end
  variables
    x = {value = 0, priority = priority.high};
  end
  equations
    {1, 's'}*der(x) == a*b;
  end
end";

#[test]
fn ramps_that_are_multiplied_share_a_change_as_in_closed_form() {
    let mut run = simulation(PRODUCT, 2.0);
    run.set_ramp("a", 1.0, 1.0, None).unwrap();
    run.set_ramp("b", 2.0, 1.0, None).unwrap();
    run.run().unwrap();
    let change = run.explain_change("x", 0.0, 2.0).unwrap();
    println!("{change}");
    // The rate at the beginning is 2. It grows by b da + a db, for the time that
    // is left.
    near(part(&change, CauseKind::State, "x"), 4.0, 1e-3);
    near(part(&change, CauseKind::Input, "a"), 16.0 / 3.0, 1e-3);
    near(part(&change, CauseKind::Input, "b"), 10.0 / 3.0, 1e-3);
    near(change.after - change.before, 38.0 / 3.0, 1e-3);
    assert!(!change.doubtful, "{change}");
}

const DRAG: &str = "component drag
  inputs
    push = 0;
  end
  variables
    v = {value = 0, priority = priority.high};
  end
  equations
    {1, 's'}*der(v) == push - v^2;
  end
end";

#[test]
fn a_nonlinear_answer_belongs_to_its_only_input() {
    let mut run = simulation(DRAG, 1.5);
    run.advance_to(0.5).unwrap();
    run.set("push", 1.0, None).unwrap();
    run.advance_to(1.5).unwrap();
    let change = run.explain_change("v", 0.5, 1.5).unwrap();
    println!("{change}");
    near(part(&change, CauseKind::Input, "push"), 1.0_f64.tanh(), 1e-3);
    near(change.remainder, 0.0, 1e-3);
}

const TIMED: &str = "component timed
  variables
    x = {value = 1, priority = priority.high};
    y = 0;
  end
  equations
    {1, 's'}*der(x) == -x;
    y == x + sin(time*{3, '1/s'});
  end
end";

#[test]
fn equations_with_the_time_are_named() {
    let mut run = simulation(TIMED, 1.0);
    run.run().unwrap();
    let change = run.explain_change("y", 0.0, 1.0).unwrap();
    println!("{change}");
    near(part(&change, CauseKind::State, "x"), (-1.0_f64).exp() - 1.0, 1e-3);
    let time = change.causes.iter().find(|own| own.kind == CauseKind::Time).unwrap();
    near(time.contribution, 3.0_f64.sin(), 1e-3);
    assert!(time.origin.to_string().contains("timed.scape:8"), "{}", time.origin);
}

/// A coil whose current must go through a large resistance once a switch opens.
const COIL: &str = "component coil
  parameters
    L = {0.1, 'H'};
    R = {10, 'Ohm'};
    off = {1000, 'Ohm'};
    opening = {20, 'ms'};
  end
  variables
    i = {value = {1, 'A'}, priority = priority.high};
    v = {0, 'V'};
  end
  equations
    if time < opening
      v == {0, 'V'};
    else
      v == off*i;
    end
    L*der(i) == {10, 'V'} - R*i - v;
  end
end";

#[test]
fn a_spike_belongs_to_the_switch_that_opened() {
    let mut run = simulation(COIL, 0.021);
    run.run().unwrap();
    let change = run.explain_change("v", 0.0199, 0.020_01).unwrap();
    println!("{change}");
    let first = &change.causes[0];
    assert_eq!(first.kind, CauseKind::Event, "{change}");
    assert!(first.name.contains("time") && first.name.contains("opening"), "{}", first.name);
    assert!(first.origin.to_string().contains("coil.scape:14"), "{}", first.origin);
    near(first.time.unwrap(), 0.02, 1e-9);
    assert!(!change.doubtful, "{change}");
    // i decays from 1 A to 10/1010 A with L/(R + off).
    let i = 10.0 / 1010.0 + (1.0 - 10.0 / 1010.0) * (-1e-5 * 10100.0_f64).exp();
    near(change.after, 1000.0 * i, 1.0);
    let sum: f64 = change.causes.iter().map(|own| own.contribution).sum();
    near(sum + change.remainder, change.after - change.before, 1e-9);
}

/// An event that raises a signal twice and then takes it back. In the numbers of a
/// computer, -0.4 + (0.4 - 0.1) + 0.1 is not 0.
const PULSES: &str = "component pulses
  variables (Event = true)
    n = 0;
    y = 0;
  end
  variables
    x = {value = 0, priority = priority.high};
  end
  events
    when edge(time >= (n + 1)*{1, 's'})
      n = n + 1;
      y = (if n == 0, 0.1 elseif n == 1, 0.4 else 0 end);
    end
  end
  equations
    {1, 's'}*der(x) == y;
  end
end";

#[test]
fn what_rounding_leaves_of_pulses_is_no_cause() {
    let mut run = simulation(PULSES, 3.5);
    run.run().unwrap();
    let change = run.explain_change("y", 0.5, 3.5).unwrap();
    assert_eq!((change.before, change.after), (0.0, 0.0));
    assert!(change.causes.is_empty() && change.remainder == 0.0 && !change.doubtful, "{change}");
    // Before the last of them it is a cause.
    let change = run.explain_change("y", 0.5, 2.5).unwrap();
    near(change.causes[0].contribution, 0.4, 1e-12);
}

const CIRCUIT: &str = "component circuit
  inputs
    drive = {12, 'V'};
  end
  parameters
    R = {6, 'Ohm'};
    G = {0.25, 'S'};
  end
  variables
    lamp = {0, 'A'};
    motor = {0, 'A'};
    total = {0, 'A'};
    left = {0, 'V'};
    right = {0, 'V'};
  end
  equations
    lamp == drive/R;
    motor == G*{4, 'V'};
    total == lamp + motor;
    left + 0.5*right == drive;
    left - tanh(right/{1, 'V'})*{1, 'V'} == {2, 'V'};
  end
end";

#[test]
fn a_value_is_the_sum_of_its_terms() {
    let mut run = simulation(CIRCUIT, 1.0);
    run.run().unwrap();
    let why = run.explain_value("total", 1.0).unwrap();
    println!("{why}");
    assert_eq!(why.determination, Determination::Equation);
    near(why.value, 3.0, 1e-12);
    let terms: Vec<_> =
        why.terms.iter().map(|own| (own.text.as_deref().unwrap(), own.value)).collect();
    assert_eq!(terms, [("lamp", 2.0), ("motor", 1.0)]);
    assert!(why.equation.unwrap().origin.to_string().contains("circuit.scape:19"));
    let input = run.explain_value("drive", 1.0).unwrap();
    assert_eq!(input.determination, Determination::Input);
    let group = run.explain_value("left", 1.0).unwrap();
    println!("{group}");
    assert_eq!(group.determination, Determination::Group);
    let mut names = group.group.unwrap().variables;
    names.sort();
    assert_eq!(names, ["left", "right"]);
}

#[test]
fn a_question_leaves_the_run_as_it_is() {
    let run_to = |ask: bool| {
        let mut run = simulation(TWO_INPUTS, 3.0);
        for k in 1..=30_u8 {
            run.set("a", f64::from(k).sin(), None).unwrap();
            run.advance_to(f64::from(k) * 0.1).unwrap();
            if ask && k % 10 == 0 {
                run.explain_value("x", run.time()).unwrap();
                run.explain_change("x", 0.05, run.time()).unwrap();
                run.explain_slow(0.05, run.time()).unwrap();
            }
        }
        run.results().column("x").unwrap().iter().map(|own| own.to_bits()).collect::<Vec<_>>()
    };
    assert_eq!(run_to(true), run_to(false));
}

#[test]
fn a_question_belongs_to_the_run_as_it_was() {
    let mut run = simulation(TWO_INPUTS, 3.0);
    run.set("a", 1.0, None).unwrap();
    run.advance_to(1.0).unwrap();
    let mark = run.snapshot();
    let value = run.value("x", None).unwrap();
    run.set("a", 5.0, None).unwrap();
    run.advance_to(2.0).unwrap();
    // Later changes do not matter at an earlier time.
    assert_eq!(run.explain_value("x", 1.0).unwrap().value.to_bits(), value.to_bits());
    run.restore(&mark).unwrap();
    run.advance_to(2.0).unwrap();
    let change = run.explain_change("x", 0.0, 2.0).unwrap();
    // The input had its value from the start on, so `x` was changing already.
    near(part(&change, CauseKind::State, "x"), 1.0 - (-2.0_f64).exp(), 1e-3);
    let copy = run.duplicate().unwrap();
    assert_eq!(copy.explain_change("x", 0.0, 2.0).unwrap(), change);
}

#[test]
fn mistakes_say_what_to_do() {
    let mut run = simulation(TWO_INPUTS, 3.0);
    run.advance_to(1.0).unwrap();
    let late = run.explain_value("x", 2.0).unwrap_err().to_string();
    assert!(late.contains("has not reached 2 s"), "{late}");
    let unknown = run.explain_value("z", 1.0).unwrap_err().to_string();
    assert!(unknown.contains("`z`"), "{unknown}");
    assert!(run.explain_change("x", 0.8, 0.2).is_err());
    assert!(run.explain_change("x", f64::NAN, 1.0).is_err());
    assert!(run.explain_slow(1.0, 1.0).is_err());
    // There are no values before the start.
    let early = run.explain_change("x", -1.0, 1.0).unwrap_err().to_string();
    assert!(early.contains("begins at 0 s"), "{early}");
    assert!(run.explain_slow(-1.0, 1.0).is_err());
}

/// The solver does not look for the jump of `y`, since nothing depends on it.
const SHOWN: &str = "component shown
  variables
    x = {value = 0, priority = priority.high};
    y = 0;
  end
  equations
    {1, 's'}*der(x) == 1;
    y == (if x < 0.7, x else x - 5 end);
  end
end";

#[test]
fn a_jump_that_the_solver_passes_has_its_condition() {
    let mut run = simulation(SHOWN, 2.0);
    run.run().unwrap();
    let change = run.explain_change("y", 0.0, 2.0).unwrap();
    near(part(&change, CauseKind::Event, "x < 0.7"), -5.0, 1e-9);
    near(part(&change, CauseKind::State, "x"), 2.0, 1e-9);
    let cause = &change.causes[0];
    assert!((cause.time.unwrap() - 0.7).abs() < 1e-9 && cause.count == 1, "{change}");
    assert_eq!(cause.origin.to_string(), "shown.scape:8:5");
}

#[test]
fn functions_are_called_no_more_often_than_before() {
    let calls = Arc::new(AtomicU32::new(0));
    let count = Arc::clone(&calls);
    let mut run = simulation(TWO_INPUTS, 0.1);
    let failing = InputFunction::new(move |_| {
        count.fetch_add(1, Ordering::Relaxed);
        Err::<f64, _>(HostError::new("no value", ()))
    });
    run.set_input_function("a", failing).unwrap();
    let design = Design::list(&["b"], vec![vec![1.0], vec![2.0], vec![3.0]]);
    let options = SweepOptions { threads: 1, ..SweepOptions::default() };
    let samples = run.sweep(&design, &["x"], &options).unwrap();
    // Each sample fails at the first call. Copies of a run call nothing themselves.
    assert_eq!((samples.len(), calls.load(Ordering::Relaxed)), (3, 3));
}

#[test]
fn functions_must_repeat_their_results() {
    let calls = Arc::new(AtomicU32::new(0));
    let count = Arc::clone(&calls);
    let mut run = simulation(TWO_INPUTS, 1.0);
    let growing = InputFunction::new(move |_| {
        Ok::<_, HostError>(f64::from(count.fetch_add(1, Ordering::Relaxed)))
    });
    run.set_input_function("a", growing).unwrap();
    run.run().unwrap();
    let error = run.explain_value("x", 1.0).unwrap_err();
    assert_eq!(error.code(), "cannot-repeat", "{error}");
    // The same functions of the time repeat, and are inputs like others.
    let mut run = simulation(TWO_INPUTS, 1.0);
    let wave = InputFunction::new(|time: f64| Ok::<_, HostError>((5.0 * time).sin()));
    run.set_input_function("a", wave).unwrap();
    run.run().unwrap();
    let change = run.explain_change("x", 0.0, 1.0).unwrap();
    near(part(&change, CauseKind::Input, "a"), change.after, 1e-3);
}

#[test]
fn a_replaced_function_is_dropped_at_once() {
    let kept = Arc::new(());
    let slope = |kept: &Arc<()>| {
        let kept = Arc::clone(kept);
        InputFunction::new(move |time: f64| {
            let _ = &kept;
            Ok::<_, HostError>(time)
        })
    };
    let mut run = simulation(TWO_INPUTS, 3.0);
    run.set_input_function("a", slope(&kept)).unwrap();
    run.set_input_function("b", slope(&kept)).unwrap();
    // One that was not used yet does not matter.
    run.set("b", 1.0, None).unwrap();
    assert_eq!(Arc::strong_count(&kept), 2);
    run.advance_to(1.0).unwrap();
    run.explain_value("x", 1.0).unwrap();
    let mark = run.snapshot();
    run.set("a", 0.0, None).unwrap();
    run.advance_to(2.0).unwrap();
    // The snapshot has it.
    run.explain_value("x", 2.0).unwrap();
    drop(mark);
    assert_eq!(Arc::strong_count(&kept), 1);
    let error = run.explain_value("x", 2.0).unwrap_err();
    assert_eq!(error.code(), "cannot-repeat");
    assert!(error.to_string().contains("replaced a function that it used for `a`"), "{error}");
}

/// Measured inputs are numbers, so nothing of the program is needed to repeat them.
#[test]
fn a_measured_input_explains_a_change_even_after_it_was_replaced() {
    let mut run = simulation(TWO_INPUTS, 3.0);
    let measured = vec![(0.0, 0.0), (1.0, 1.0), (1.0, 3.0), (2.0, 3.0)];
    run.set_input_function("a", InputFunction::through(measured)).unwrap();
    run.advance_to(2.0).unwrap();
    let e = (-1.0_f64).exp();
    let expected = 2.0 * (3.0 + (e - 3.0) * e);
    let check = |run: &Simulation| {
        let change = run.explain_change("y", 0.0, 2.0).unwrap();
        near(part(&change, CauseKind::Input, "a"), expected, 1e-4);
        near(change.remainder, 0.0, 1e-4);
    };
    check(&run);
    run.set("a", 0.0, None).unwrap();
    run.advance_to(3.0).unwrap();
    check(&run);
}

/// A relief valve without hysteresis next to a slow tank.
const VALVE: &str = "component valve
  parameters
    limit = {2, 'bar'};
  end
  variables
    p = {value = {1.9, 'bar'}, priority = priority.high};
    h = {value = 0, priority = priority.high};
  end
  variables (Event = true)
    open = 0;
  end
  events
    when edge(p > limit)
      open = 1;
    elsewhen edge(p < limit - {0.001, 'bar'})
      open = 0;
    end
  end
  equations
    {1, 's'}*der(p) == {1, 'bar'} - open*{2, 'bar'};
    {1, 's'}*der(h) == 10*cos(time*{40, '1/s'})*(if time < {0.05, 's'}, 1 else 0 end);
  end
end";

#[test]
fn a_chattering_valve_is_named_for_its_stretch() {
    let mut run = simulation(VALVE, 1.0);
    run.run().unwrap();
    let slow = run.explain_slow(0.2, 1.0).unwrap();
    println!("{slow}");
    let names: Vec<_> = slow.conditions.iter().map(|own| own.description.as_str()).collect();
    assert!(names.iter().any(|own| own.contains("p > limit")), "{names:?}");
    assert!(!names.iter().any(|own| own.contains("0.05")), "{names:?}");
    assert!(slow.work.events > 100, "{slow}");
    let early = run.explain_slow(0.0, 0.06).unwrap();
    assert!(early.work.events < 5, "{early}");
}

/// A state in a loop with a bounded controller, in closed form while the
/// controller is at its bound.
const LOOP: &str = "component feedback
  inputs
    wanted = 0;
  end
  variables
    x = {value = 0, priority = priority.high};
    drive = 0;
  end
  equations
    drive == (if wanted - x > 0.5, 0.5 else wanted - x end);
    {1, 's'}*der(x) == 4*drive - x;
  end
end";

#[test]
fn a_bound_that_is_left_keeps_its_share() {
    let mut run = simulation(LOOP, 2.0);
    run.advance_to(0.1).unwrap();
    run.set("wanted", 1.0, None).unwrap();
    run.advance_to(2.0).unwrap();
    let change = run.explain_change("x", 0.1, 2.0).unwrap();
    println!("{change}");
    assert_eq!(change.causes[0].kind, CauseKind::Input, "{change}");
    assert!(!change.doubtful, "{change}");
    // At the bound, x = 2 (1 - exp(-t)) until x = 1/2, and then it goes to 4/5 with
    // the rate 5.
    let left = 0.1 - (0.75_f64).ln();
    near(change.after, 0.8 - 0.3 * (-5.0 * (2.0 - left)).exp(), 1e-3);
    let at_bound = run.explain_value("drive", 0.2).unwrap();
    assert!(at_bound.conditions[0].holds, "{at_bound}");
    println!("{at_bound}");
    assert!(!run.explain_value("drive", 1.0).unwrap().conditions[0].holds);
}

#[test]
fn several_inputs_at_once_share_a_jump() {
    let mut run = simulation(TWO_INPUTS, 2.0);
    run.advance_to(1.0).unwrap();
    run.set("a", 1.0, None).unwrap();
    run.set("b", 3.0, None).unwrap();
    run.advance_to(2.0).unwrap();
    let change = run.explain_change("y", 1.0, 2.0).unwrap();
    let part_of = 2.0 * (1.0 - (-1.0_f64).exp());
    near(part(&change, CauseKind::Input, "a"), part_of, 1e-3);
    near(part(&change, CauseKind::Input, "b"), 3.0 * part_of, 1e-3);
}

/// Newton's iteration for an arcus tangent diverges unless it starts close to the
/// solution.
const HARD: &str = "component hard
  variables
    x = {value = 0, priority = priority.high};
    easy = 1;
    y = 1;
  end
  equations
    {1, 's'}*der(x) == 1;
    easy == 2*x;
    atan(y) == 1.57*sin(50*x);
  end
end";

#[test]
fn failed_iterations_name_their_equation() {
    let model = Project::from_text("hard.scape", HARD).model(None, &[]).unwrap();
    let compiled = model.compile(&CompileOptions::default()).unwrap();
    // Large steps make the first guesses bad.
    let options = Options { rtol: 0.1, atol: 1.0, ..Options::until(1.0) };
    let mut run = compiled.simulate(&options).unwrap();
    run.run().unwrap();
    let slow = run.explain_slow(0.0, 1.0).unwrap();
    println!("{slow}");
    let failed = slow.failed.iter().find(|own| own.variables.iter().any(|name| name == "y"));
    let equation = failed.unwrap_or_else(|| panic!("{slow}")).equation.clone().unwrap();
    assert!(equation.2.to_string().contains("hard.scape:10"), "{}", equation.2);
}

/// Much happens at the same moments, but not all of it matters to everything.
const CROWD: &str = "component crowd
  inputs
    p = 0;
  end
  variables
    x = {value = 0, priority = priority.high};
    y = {value = 0, priority = priority.high};
    a = 0;
    b = 0;
    s = 0;
    t = 0;
  end
  variables (Event = true)
    m = 0;
    n = 0;
    k = 1;
  end
  events
    when initialevent
      m = 3;
    elsewhen edge(p > 5)
      m = 7;
    end
    when edge(x > 0.5)
      k = -1;
      n = 1;
    end
  end
  equations
    {1, 's'}*der(x) == k;
    a == (if time > {0.25, 's'}, 3 else 0 end);
    b == (if time > {0.25, 's'}, 7 else 1 end);
    s == ceil(x*2);
    t == a*b;
    {1, 's'}*der(y) == b + p;
  end
end";

#[test]
fn a_start_event_is_not_behind_later_events() {
    let mut run = simulation(CROWD, 1.0);
    run.run().unwrap();
    let why = run.explain_value("n", 1.0).unwrap().event.unwrap();
    assert!(why.description.contains("x > 0.5"), "{}", why.description);
    assert!(run.explain_value("m", 1.0).unwrap().event.is_none());
}

#[test]
fn only_what_matters_is_behind_a_jump() {
    let mut run = simulation(CROWD, 1.0);
    run.run().unwrap();
    // The sign in `s` changes at the same moment as `k`.
    let why = run.explain_value("k", 1.0).unwrap().event.unwrap();
    assert!(why.description.contains("the event on `x > 0.5`"), "{}", why.description);
    // The rate turns around, so its older causes end there.
    let change = run.explain_change("x", 0.1, 1.0).unwrap();
    near(part(&change, CauseKind::Event, "x > 0.5"), -0.5, 1e-6);
    assert_eq!(change.causes.len(), 2, "{change}");
    let change = run.explain_change("s", 0.0, 0.2).unwrap();
    let cause = change.causes.iter().find(|own| own.name.contains("ceil")).unwrap();
    assert_eq!(cause.origin.to_string(), "crowd.scape:33:5");
}

#[test]
fn a_condition_of_several_equations_has_the_place_that_matters() {
    let mut run = simulation(CROWD, 1.0);
    run.run().unwrap();
    for (name, line) in [("a", 31), ("b", 32), ("y", 32)] {
        let change = run.explain_change(name, 0.1, 0.4).unwrap();
        let cause = change.causes.iter().find(|own| own.kind == CauseKind::Event).unwrap();
        assert_eq!(cause.origin.to_string(), format!("crowd.scape:{line}:5"), "{change}");
        assert!(!cause.name.contains("together"), "{change}");
    }
    // Both equations matter here, and the answer says so.
    let change = run.explain_change("t", 0.1, 0.4).unwrap();
    near(change.causes[0].contribution, 21.0, 1e-9);
    assert_eq!(change.causes[0].origin.to_string(), "crowd.scape:31:5");
    assert!(change.causes[0].name.contains("together with"), "{change}");
    assert!(change.causes[0].name.contains("crowd.scape:32:5"), "{change}");
}

#[test]
fn an_input_comes_before_the_event_that_it_causes() {
    let mut run = simulation(CROWD, 0.2);
    run.advance_to(0.1).unwrap();
    run.set("p", 10.0, None).unwrap();
    run.advance_to(0.2).unwrap();
    let change = run.explain_change("y", 0.05, 0.2).unwrap();
    near(part(&change, CauseKind::Input, "p"), 1.0, 1e-9);
    assert!(change.causes.iter().all(|own| own.kind != CauseKind::Event), "{change}");
    let why = run.explain_value("m", 0.2).unwrap().event.unwrap();
    assert!(why.description.contains("p > 5"), "{}", why.description);
}

#[test]
fn a_change_before_the_first_step_gives_other_variables_no_event() {
    let mut run = simulation(CROWD, 0.2);
    run.start().unwrap();
    run.set("p", 1.0, None).unwrap();
    run.advance_to(0.2).unwrap();
    assert!(run.explain_value("n", 0.2).unwrap().event.is_none());
}

const EDGE: &str = "component edges
  variables
    x = {value = 0, priority = priority.high};
    h = {value = 0, priority = priority.high};
    f = 0;
    g = 0;
  end
  equations
    {1, 's'}*der(x) == 1;
    {1, 's'}*der(h) == f;
    f == (if x > 0.25, 5*h + x else -7 - h end);
    g == f + sign(x - 0.5)*3;
  end
end";

#[test]
fn a_value_at_the_moment_of_an_event_has_the_form_that_held() {
    let mut run = simulation(EDGE, 1.0);
    run.run().unwrap();
    for time in [0.25, 0.5] {
        for name in ["f", "g", "h"] {
            let why = run.explain_value(name, time).unwrap();
            let own = why.rate.as_deref().unwrap_or(&why);
            near(own.remainder, 0.0, 1e-6);
        }
    }
}

const WARM: &str = "component warm
  variables
    T = {value = {20, 'degC'}, priority = priority.high};
    outer = {20, 'degC'};
  end
  equations
    {1, 's'}*der(T) == {5, 'K'};
    outer == T + {10, 'K'};
  end
end";

#[test]
fn parts_of_a_temperature_are_in_kelvins() {
    let mut run = simulation(WARM, 1.0);
    run.run().unwrap();
    let text = run.explain_value("outer", 1.0).unwrap().to_string();
    assert!(text.starts_with("`outer` is 35 degC (308.15 K) at 1 s"), "{text}");
    assert!(text.contains("298.15 K  `T`") && text.contains("10 K  `10`"), "{text}");
    let text = run.explain_change("outer", 0.0, 1.0).unwrap().to_string();
    assert!(text.contains("changes by 5 K") && text.contains("to 35 degC"), "{text}");
}

/// The solver does not stop where the time passes 0.5 s.
const QUIET: &str = "component quiet
  variables
    x = {value = 1, priority = priority.high};
    s = 0;
    y = 0;
  end
  equations
    s == (if time >= {0.5, 's'}, 0.3 else 1 end);
    {0.5, 's'}*der(x) == nozc(min(max(s, 0), 1)) - x;
    y == x^2;
  end
end";

#[test]
fn a_rate_that_jumps_within_a_step_belongs_to_its_condition() {
    let mut run = simulation(QUIET, 1.5);
    run.run().unwrap();
    let change = run.explain_change("x", 0.1, 1.5).unwrap();
    near(part(&change, CauseKind::Event, "time >= 0.5"), -0.7 * (1.0 - (-2.0_f64).exp()), 2e-3);
    assert!(!change.doubtful, "{change}");
    let change = run.explain_change("y", 0.1, 1.5).unwrap();
    assert!(!change.doubtful && change.causes[0].kind == CauseKind::Event, "{change}");
}

const DECAY: &str = "component decay
  parameters
    G = {2, '1/s'};
  end
  inputs
    u = 0;
  end
  variables
    x = {value = 0, priority = priority.high};
  end
  equations
    der(x) == u*{1, '1/s'} - G*x;
  end
end";

#[test]
fn a_changed_parameter_has_its_share_as_in_closed_form() {
    let model = Project::from_text("decay.scape", DECAY).model(None, &[]).unwrap();
    let options = CompileOptions { adjustable: vec!["G".to_owned()], ..CompileOptions::default() };
    let compiled = model.compile(&options).unwrap();
    let mut run = compiled.simulate(&Options::until(3.0)).unwrap();
    run.set("u", 1.0, None).unwrap();
    run.advance_to(1.0).unwrap();
    run.set("G", 1.0, None).unwrap();
    run.advance_to(3.0).unwrap();
    let change = run.explain_change("x", 1.0, 3.0).unwrap();
    // At 1 s, x is (1 - exp(-2))/2 and rises at exp(-2). The rate grows by x, and all
    // of it fades with exp(-t).
    let (rest, faded) = ((-2.0_f64).exp(), 1.0 - (-2.0_f64).exp());
    near(part(&change, CauseKind::State, "x"), rest * faded, 1e-4);
    near(part(&change, CauseKind::Parameter, "G"), 0.5 * (1.0 - rest) * faded, 1e-4);
    near(change.remainder, 0.0, 1e-4);
}
