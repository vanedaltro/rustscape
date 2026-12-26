//! Events, modes and impacts at the ends of steps, and what is refused.
#![allow(clippy::unwrap_used, clippy::float_cmp)]

mod common;

use std::f64::consts::PI;
use std::sync::Arc;

use common::{close, model, stepper, text};
use rustscape_compile::{InputDerivative, Options, compile};
use rustscape_ir::{BinaryOp, ComponentBuilder, Expr, HostId, Library, Operator};
use rustscape_realtime::{Flags, Initial, Method, Settings, Stepper, prepare};
use rustscape_solve::Simulator;

/// Runs to a time and requires that every step is good.
fn advance(run: &mut Stepper, until: f64) {
    while run.time() < until - 1e-9 {
        let status = run.step();
        assert!(status.is_good(), "{status:?} at {}", run.time());
    }
}

/// Two bodies that a clutch joins at once.
const CLUTCH: &str = "
component clutch
  parameters
    m1 = {2, 'kg'};
    m2 = {3, 'kg'};
  end
  variables
    v1 = {value = {10, 'm/s'}, priority = priority.high};
    v2 = {value = {0, 'm/s'}, priority = priority.high};
    f = {0, 'N'};
  end
  modecharts
    grip = modechart
      modes
        mode open
          equations
            f == {0, 'N'};
          end
        end
        mode closed
          equations
            v1 == v2;
          end
        end
      end
      transitions
        open -> closed : time > {0.0305, 's'};
      end
    end
  end
  equations
    m1*der(v1) == {5, 'N'} - f;
    m2*der(v2) == f;
  end
end
";

#[test]
fn an_impact_keeps_momentum_within_its_own_limit() {
    let model = model(CLUTCH);
    for (method, impulse_iterations) in [(Method::BackwardEuler, 1), (Method::Trapezoidal, 4)] {
        let settings =
            Settings { method, impulse_iterations, event_iterations: 2, ..Settings::new(1e-3) };
        let mut run = stepper(&model, &settings);
        for k in 1..=100 {
            let before = run.work().impulse_iterations;
            let status = run.step();
            assert!(status.is_good(), "{status:?}");
            let spent = run.work().impulse_iterations - before;
            // For two events, each with three solutions for the conditions. In parts,
            // these linear equations need one solution with one iteration.
            let solutions = if common::in_parts() { 1 } else { 3 * impulse_iterations };
            assert_eq!(spent, 2 * u64::from(solutions));
            // The force adds momentum all the time; the impact adds none.
            let momentum = 2.0 * run.value("v1").unwrap() + 3.0 * run.value("v2").unwrap();
            close(momentum, 20.0 + 5.0 * run.time(), 1e-9);
            if k >= 31 {
                close(run.value("v1").unwrap(), run.value("v2").unwrap(), 1e-9);
                close(run.value("f").unwrap(), 3.0, 1e-6);
            }
        }
    }
}

/// The compiler's variable-step result needs `conserve_impulses` for the same.
#[test]
fn a_resting_body_that_is_hit_moves_off() {
    let model = model(
        "
component hit
  variables
    v1 = {value = {4, 'm/s'}, priority = priority.high};
    v2 = {value = {0, 'm/s'}, priority = priority.high};
    f = {0, 'N'};
    rub = {0, 'N'};
  end
  modecharts
    joint = modechart
      modes
        mode apart
          equations
            f == {0, 'N'};
          end
        end
        mode together
          equations
            v1 == v2;
          end
        end
      end
      transitions
        apart -> together : time > {0.1, 's'};
      end
    end
    floor = modechart
      modes
        mode stuck
          equations
            v2 == {0, 'm/s'};
          end
        end
        mode slides
          equations
            rub == {2, 'N'};
          end
        end
      end
      transitions
        stuck -> slides : rub > {3, 'N'};
        slides -> stuck : v2 < {0, 'm/s'};
      end
    end
  end
  equations
    {1, 'kg'}*der(v1) == -f;
    {1, 'kg'}*der(v2) == f - rub;
  end
end
",
    );
    let mut run = stepper(&model, &Settings::new(1e-3));
    advance(&mut run, 0.09);
    assert_eq!(run.value("floor"), Some(0.0));
    advance(&mut run, 0.15);
    assert_eq!((run.value("joint"), run.value("floor")), (Some(1.0), Some(1.0)));
    // Half of the speed remains, then 2 N slow down 2 kg for 0.05 s.
    close(run.value("v2").unwrap(), 2.0 - 0.05, 2e-3);
    advance(&mut run, 3.0);
    assert_eq!(run.value("floor"), Some(0.0));
    close(run.value("v1").unwrap(), 0.0, 1e-9);
}

#[test]
fn a_ball_bounces_with_a_part_of_its_speed() {
    let model = model(
        "
component ball
  variables
    height = {value = {1, 'm'}, priority = priority.high};
    speed = {value = {0, 'm/s'}, priority = priority.high};
  end
  variables (Event = true)
    leaving = {0, 'm/s'};
    bounces = 0;
  end
  modecharts
    contact = modechart
      modes
        mode flight
          equations
            der(speed) == {-9.81, 'm/s^2'};
          end
        end
        mode impact
          entry
            leaving = -0.6*speed;
            bounces = bounces + 1;
          end
          equations
            speed == leaving;
          end
        end
      end
      transitions
        flight -> impact -> flight : height < {0, 'm'} && speed < {0, 'm/s'};
      end
    end
  end
  equations
    der(height) == speed;
  end
end
",
    );
    // The first impact is after sqrt(2/g), the time between bounces is
    // 2*0.6^n*v/g with the speed v of the first impact.
    let (g, step) = (9.81_f64, 1e-4);
    let first = (2.0 / g).sqrt();
    let mut run = stepper(&model, &Settings::new(step));
    let mut times = Vec::new();
    let mut count = 0.0;
    while times.len() < 4 {
        assert!(run.step().is_good());
        if run.value("bounces").unwrap() > count {
            count += 1.0;
            times.push(run.time());
            close(run.value("speed").unwrap(), 0.6_f64.powf(count) * g * first, 5e-3);
        }
    }
    let mut expected = first;
    for (k, time) in (1..).zip(times) {
        // An impact is noticed up to a step late and thus up to v*h below the
        // floor. Coming back from there takes h/0.6 of the next flight.
        close(time, expected, 3.0 * f64::from(k) * step);
        expected += 2.0 * 0.6_f64.powi(k) * first;
    }
}

#[test]
fn events_happen_at_the_end_of_the_step() {
    let model = model(
        "
component sampler
  variables
    wave = 0;
    x = {value = 0, priority = priority.high};
  end
  variables (Event = true)
    held = 0;
    count = 0;
    late = 0;
  end
  events
    when edge(sin(2*pi*time*{1, 'Hz'}) > 0.5)
      held = wave;
      count = count + 1;
    elsewhen edge(time > {0.55, 's'})
      late = count;
    end
  end
  equations
    wave == time*{1, '1/s'};
    der(x)*{1, 's'} == held;
  end
end
",
    );
    let step = 1e-2;
    let mut run = stepper(&model, &Settings::new(step));
    advance(&mut run, 0.05);
    assert_eq!(run.value("count"), Some(0.0));
    advance(&mut run, 0.7);
    // The sine passes one half at 1/12.
    let held = run.value("held").unwrap();
    assert!((1.0 / 12.0..1.0 / 12.0 + step).contains(&held), "{held}");
    assert_eq!((run.value("count"), run.value("late")), (Some(1.0), Some(1.0)));
    // The new value counts from the end of the step on.
    close(run.value("x").unwrap(), held * (0.7 - held), 1e-12);
    advance(&mut run, 1.5);
    assert_eq!(run.value("count"), Some(2.0));
}

#[test]
fn ideal_diodes_switch_within_the_step() {
    let model = model(
        "
component rectifier
  variables
    v = {0, 'V'};
    i = {0, 'A'};
    out = {value = {0, 'V'}, priority = priority.high};
    s = 0;
  end
  equations
    {10, 'V'}*sin(2*pi*time*{50, 'Hz'}) == v + {1, 'Ohm'}*i + out;
    {1, 'mF'}*der(out) == i - out/{100, 'Ohm'};
    if s > 0
      v == {0, 'V'};
      i == s*{1, 'A'};
    else
      v == s*{1, 'V'};
      i == {0, 'A'};
    end
  end
end
",
    );
    let mut run = stepper(&model, &Settings::new(1e-5));
    let mut reference = Simulator::new(model.clone(), common::tight(1e-9)).unwrap();
    for k in 1..=40 {
        let time = 1e-3 * f64::from(k);
        advance(&mut run, time);
        reference.advance(time).unwrap();
        close(run.value("out").unwrap(), reference.value("out").unwrap(), 0.02);
        assert!(run.value("v").unwrap() < 1e-9 && run.value("i").unwrap() > -1e-9);
    }
}

/// A switch that an event opens hands the current of a coil to a diode. The
/// conditions of the diode have to be found again within the jump, or the coil
/// loses its current.
#[test]
fn a_coil_keeps_its_current_when_a_switch_opens() {
    let model = model(
        "
component freewheel
  variables
    i = {value = {0, 'A'}, priority = priority.high};
    vs = {0, 'V'};
    is = {0, 'A'};
    vd = {0, 'V'};
    id = {0, 'A'};
    s = 0;
  end
  variables (Event = true)
    on = 1;
  end
  events
    when edge(time > {0.1005, 's'})
      on = 0;
    end
  end
  equations
    if on > 0.5
      vs == {0, 'V'};
    else
      is == {0, 'A'};
    end
    {24, 'V'} == vs - vd;
    is + id == i;
    {10, 'mH'}*der(i) == -vd - {2, 'Ohm'}*i;
    if s > 0
      vd == {0, 'V'};
      id == s*{1, 'A'};
    else
      vd == s*{1, 'V'};
      id == {0, 'A'};
    end
  end
end
",
    );
    for method in [Method::BackwardEuler, Method::Trapezoidal] {
        let mut run = stepper(&model, &Settings { method, ..Settings::new(1e-3) });
        advance(&mut run, 0.1);
        // 24 V at 2 Ohm, long after the time constant of 5 ms.
        close(run.value("i").unwrap(), 12.0, 1e-5);
        advance(&mut run, 0.101);
        close(run.value("i").unwrap(), 12.0, 1e-3);
        // This one belongs to the end of two short steps of 1/1024 ms, in which
        // the coil loses 2400 A/s.
        close(run.value("id").unwrap(), 12.0, 5e-3);
        close(run.value("is").unwrap(), 0.0, 1e-9);
        // It then decays. The first step after an event is backward Euler, which
        // divides by 1 + h/T.
        advance(&mut run, 0.102);
        close(run.value("i").unwrap(), 12.0 / 1.2, 1e-3);
    }
}

/// Both unknowns change places when the parameter does, and neither value
/// leaves anything open.
#[test]
fn a_parameter_can_switch_between_two_forms() {
    let source = |on: &str| {
        format!(
            "
component forms
  parameters
    on = {on};
  end
  variables
    a = 0;
    b = 0;
  end
  equations
    on*a + (1 - on)*b == 1;
    on*b + (1 - on)*a == 8;
  end
end
"
        )
    };
    for (on, other) in [("0", 1.0), ("1", 0.0)] {
        let model = common::adjustable(&source(on), &["on"]);
        let mut run = stepper(&model, &Settings::new(0.1));
        assert!(run.step().is_good());
        run.set_parameter("on", other).unwrap();
        let status = run.step();
        assert!(status.is_good(), "{status:?}");
        let (a, b) = if other > 0.5 { (1.0, 8.0) } else { (8.0, 1.0) };
        close(run.value("a").unwrap(), a, 1e-12);
        close(run.value("b").unwrap(), b, 1e-12);
    }
}

/// Two switches that close together leave open how the current divides. Then
/// the unknowns keep their values, and the run goes on when one opens again.
#[test]
fn parallel_ideal_switches_are_flagged() {
    let switch = |name: &str, condition: &str| {
        format!("if {condition}\n v{name} == {{0,'V'}};\n else\n i{name} == {{0,'A'}};\n end\n")
    };
    let model = model(&format!(
        "
component switches
  variables
    va = {{0, 'V'}};
    vb = {{0, 'V'}};
    ia = {{0, 'A'}};
    ib = {{0, 'A'}};
    square = 0;
  end
  equations
    va == vb;
    {{10, 'V'}} == va + (ia + ib)*{{2, 'Ohm'}};
    square == time*{{1, '1/s'}};
    {}{}
  end
end
",
        switch("a", "square < 1.5"),
        switch("b", "square > 1"),
    ));
    let mut run = stepper(&model, &Settings::new(0.1));
    advance(&mut run, 0.9);
    close(run.value("ia").unwrap(), 5.0, 1e-9);
    let flags: Vec<Flags> = (10..=20).map(|_| run.step().flags).collect();
    assert!(flags[3].contains(Flags::SINGULAR), "{flags:?}");
    assert!(flags.last().unwrap().is_empty(), "{flags:?}");
    close(run.value("ib").unwrap(), 5.0, 1e-9);
    assert!(run.values().iter().all(|value| value.is_finite()));
}

/// The equations change places, so that no order of pivots suits both cases.
#[test]
fn equations_can_change_places() {
    let model = model(
        "
component places
  variables
    a = 0;
    b = 0;
    x = {value = 0, priority = priority.high};
  end
  equations
    if x < 0.55
      a == 1 + x;
      b == 2;
    else
      b == 1 + x;
      a == 4;
    end
    der(x) == {1, '1/s'};
  end
end
",
    );
    let mut run = stepper(&model, &Settings::new(0.1));
    assert_eq!(run.plan().elimination.kernel.rows.len(), 2);
    for k in 1..=10 {
        assert!(run.step().is_good());
        let x = 0.1 * f64::from(k);
        let (a, b) = if k <= 5 { (1.0 + x, 2.0) } else { (4.0, 1.0 + x) };
        close(run.value("a").unwrap(), a, 1e-13);
        close(run.value("b").unwrap(), b, 1e-13);
    }
}

/// At the start `on` is zero, and the entry of `i` in the switch disappears as
/// soon as an event sets it to one.
#[test]
fn events_can_switch_off_what_seemed_a_good_pivot() {
    let model = model(
        "
component switched
  variables
    v = {0, 'V'};
    i = {0, 'A'};
  end
  variables (Event = true)
    on = 0;
  end
  events
    when edge(time > {0.25, 's'})
      on = 1;
    end
  end
  equations
    on*v/{1, 'V'} == (1 - on)*i/{1, 'A'};
    {6, 'V'}*(1 + time/{1, 's'}) == v + {2, 'Ohm'}*i;
  end
end
",
    );
    let mut run = stepper(&model, &Settings::new(0.1));
    for k in 1..=10 {
        assert!(run.step().is_good());
        let source = 6.0 * (1.0 + run.time());
        let (v, i) = if k < 3 { (source, 0.0) } else { (0.0, source / 2.0) };
        close(run.value("v").unwrap(), v, 1e-12);
        close(run.value("i").unwrap(), i, 1e-12);
    }
}

#[test]
fn too_many_events_continue_in_the_next_step() {
    let model = model(
        "
component chain
  variables (Event = true)
    a = 0;
    b = 0;
    c = 0;
    d = 0;
  end
  events
    when edge(time > {0.15, 's'})
      a = 1;
    end
    when edge(a > 0)
      b = 1;
    end
    when edge(b > 0)
      c = 1;
    end
    when edge(c > 0)
      d = 1;
    end
  end
end
",
    );
    let settings = Settings { event_iterations: 2, ..Settings::new(0.1) };
    let mut run = stepper(&model, &settings);
    let state = |run: &Stepper| ["a", "b", "c", "d"].map(|name| run.value(name).unwrap());
    assert!(run.step().is_good());
    assert_eq!(run.step().flags, Flags::EVENTS_OPEN);
    assert_eq!(state(&run), [1.0, 1.0, 0.0, 0.0]);
    assert!(run.step().is_good());
    assert_eq!(state(&run), [1.0; 4]);
    let mut run = stepper(&model, &Settings { event_iterations: 4, ..settings });
    advance(&mut run, 0.2);
    assert_eq!(state(&run), [1.0; 4]);
}

#[test]
fn conditions_that_never_settle_are_flagged() {
    // Whatever x is, the equation then asks for the other sign.
    let model = model(
        "
component restless
  variables
    x = 2;
    on = 0;
  end
  equations
    on == time*{1, '1/s'};
    if on < 0.15
      x == 2;
    elseif x > 0
      x == -1;
    else
      x == 1;
    end
  end
end
",
    );
    let mut run = stepper(&model, &Settings::new(0.1));
    assert!(run.step().is_good());
    for _ in 0..5 {
        assert!(run.step().flags.contains(Flags::CONDITIONS_OPEN));
        close(run.value("x").unwrap().abs(), 1.0, 1e-12);
    }
}

#[test]
fn violated_assertions_are_flagged_and_the_run_goes_on() {
    let model = model(
        "
component watched
  variables
    x = {value = 0, priority = priority.high};
  end
  equations
    der(x) == {1, '1/s'};
    assert(x < 0.25 || x > 0.45, 'keep away');
  end
end
",
    );
    let mut run = stepper(&model, &Settings::new(0.1));
    let statuses: Vec<_> = (0..6).map(|_| run.step()).collect();
    let violated: Vec<bool> =
        statuses.iter().map(|status| status.flags.contains(Flags::VIOLATED)).collect();
    assert_eq!(violated, [false, false, true, true, false, false]);
    let check = &run.plan().checks[statuses[2].violated.unwrap()];
    assert!(check.message.contains("keep away"), "{}", check.message);
    close(run.value("x").unwrap(), 0.6, 1e-12);
}

/// The friction model of a block on a belt: long sticking, short slips.
#[test]
fn sticking_and_slipping_follow_the_variable_step_result() {
    let model = model(
        "
component stiction
  variables
    x = {value = {0, 'm'}, priority = priority.high};
    v = {0, 'm/s'};
    f = {0, 'N'};
  end
  variables (Event = true)
    slips = 0;
  end
  modecharts
    friction = modechart
      modes
        mode stick
          equations
            v == {0, 'm/s'};
          end
        end
        mode slip
          entry
            slips = slips + 1;
          end
          equations
            f == {4, 'N'};
          end
        end
      end
      transitions
        stick -> slip : f > {6, 'N'};
        slip -> stick : v < {0, 'm/s'};
      end
    end
  end
  equations
    der(x) == v;
    {0.5, 'kg'}*der(v) == {200, 'N/m'}*({0.1, 'm/s'}*time - x) - f;
  end
end
",
    );
    let mut run = stepper(&model, &Settings::new(1e-4));
    let mut reference = Simulator::new(model.clone(), common::tight(1e-9)).unwrap();
    for k in 1..=30 {
        let time = 0.05 * f64::from(k);
        advance(&mut run, time);
        reference.advance(time).unwrap();
        close(run.value("x").unwrap(), reference.value("x").unwrap(), 1e-3);
    }
    assert_eq!(run.value("slips"), reference.value("slips"));
    assert!(run.value("slips").unwrap() >= 3.0);
}

// --- What has no fixed cost

fn refused(text: &str, settings: &Settings, code: &str) -> String {
    let errors = prepare(&model(text), settings, &Initial::default()).unwrap_err();
    assert!(errors.iter().all(|error| error.code.as_deref() == Some(code)), "{errors:?}");
    self::text(&errors)
}

#[test]
fn parts_without_a_fixed_cost_are_named() {
    let with = |equation: &str| {
        format!(
            "component wrong\n variables\n u = 0;\n y = 0;\n end\n equations\n \
             u == time*{{1, '1/s'}};\n {equation}\n end\nend\n"
        )
    };
    for (equation, words) in [
        ("y == delay(u, {1, 's'});", "the delayed signal `delay_1`"),
        ("y == integ(u, {1, 's'})/{1, 's'};", "the integral over a moving window `integ_1`"),
    ] {
        let message = refused(&with(equation), &Settings::new(0.1), "no-fixed-cost");
        assert!(message.contains(words), "{message}");
        assert!(message.contains("wrong.scape:8"), "{message}");
    }
}

#[test]
fn operations_without_a_fixed_cost_are_named() {
    let second = || Expr::quantity(1.0, "s");
    let now = || Expr::time() / second();
    let build = |part: &str, define: &dyn Fn(&mut ComponentBuilder, HostId)| {
        let mut library = Library::new();
        let host = library.add_host_function("square", &["1"], "1", &[None]).unwrap();
        let mut c = ComponentBuilder::new(&library, "Part");
        define(&mut c, host);
        let component = c.finish().unwrap();
        let component = library.add(component);
        let mut c = ComponentBuilder::new(&library, "Top");
        c.child(part, component).unwrap();
        let top = c.finish().unwrap();
        let top = library.add(top);
        let model = compile(&library.flatten(top).unwrap(), &Options::default()).unwrap();
        let settings = Settings::new(0.1);
        let errors = prepare(&Arc::new(model), &settings, &Initial::default()).unwrap_err();
        assert!(errors.iter().all(|error| error.code.as_deref() == Some("no-fixed-cost")));
        text(&errors)
    };
    let message = build("shaper", &|c, _| {
        let rate = || Expr::from(1.0) / second();
        let step = Expr::time().combine(BinaryOp::Greater, second()).select(1.0, 0.0);
        let (delay, rise, fall) = (Expr::quantity(0.0, "s"), second(), second());
        c.operator("ramp", &Operator::Transition { input: step, delay, rise, fall }).unwrap();
        let slew = Operator::Slew { input: now(), rise: rate(), fall: rate() };
        c.operator("slew", &slew).unwrap();
    });
    assert!(message.contains("the signal with ramps `shaper.ramp`"), "{message}");
    assert!(message.contains("the signal with a limited rate `shaper.slew`"), "{message}");
    let message = build("called", &|c, host| {
        let y = c.variable("y", "1").unwrap();
        c.equation(y, Expr::call(host, vec![now()])).unwrap();
    });
    assert!(message.contains("the host function `square` in `called`"), "{message}");
    let message = build("counted", &|c, host| {
        let y = c.discrete("y", "1", 0.0).unwrap();
        let late = Expr::time().combine(BinaryOp::Greater, second());
        c.when(late, &[(&y, Expr::call(host, vec![now()]))]).unwrap();
    });
    assert!(message.contains("`square` in the event that sets `counted.y`"), "{message}");
}

/// All of them are listed, wherever they are.
#[test]
fn scattered_tables_are_named_in_charts_assertions_and_events() {
    let table = "scatteredlookup([0, 1, 0], [0, 0, 1], [1, 2, 3], x, x)";
    let message = refused(
        &format!(
            "
component places
  variables
    x = {{value = 0.1, priority = priority.high}};
  end
  variables (Event = true)
    seen = 0;
  end
  modecharts
    course = modechart
      modes
        mode up
          equations
            der(x) == {{0.1, '1/s'}};
          end
        end
        mode down
          equations
            der(x) == {{-0.1, '1/s'}};
          end
        end
      end
      transitions
        up -> down : {table} > 2;
      end
    end
  end
  events
    when edge(time > {{1, 's'}})
      seen = {table};
    end
  end
  equations
    assert({table} < 9, 'too much');
  end
end
"
        ),
        &Settings::new(0.1),
        "no-fixed-cost",
    );
    for place in
        ["the mode chart `course`", "the event that sets `seen`", "an assertion of `places`"]
    {
        let words = format!("a table of scattered points in {place} cannot run");
        assert!(message.contains(&words), "{words} is missing in {message}");
    }
    assert_eq!(message.matches("places.scape:").count(), 3, "{message}");
}

#[test]
fn the_trapezoidal_rule_refuses_limited_positions() {
    let pendulum = "
component pendulum
  variables
    x = {value = {1, 'm'}, priority = priority.high};
    y = {0, 'm'};
    vx = {0, 'm/s'};
    vy = {0, 'm/s'};
    f = {0, '1/s^2'};
  end
  equations
    der(x) == vx;
    der(y) == vy;
    der(vx) == -f*x;
    der(vy) == -f*y - {9.81, 'm/s^2'};
    x^2 + y^2 == {1, 'm^2'};
  end
end
";
    let settings = Settings { method: Method::Trapezoidal, ..Settings::new(1e-3) };
    let message = refused(pendulum, &settings, "constrained-motion");
    assert!(message.contains("equation of `pendulum`") && message.contains("pendulum.scape:15"));
    // Backward Euler keeps the length exactly. A quarter swing takes
    // K(1/2)*sqrt(1/g), with K = 1.854074677301372 for a start at 90 degrees.
    let settings = Settings { newton_iterations: 5, ..Settings::new(1e-4) };
    let mut run = stepper(&model(pendulum), &settings);
    let quarter = 1.854_074_677_301_372 / 9.81_f64.sqrt();
    while run.value("x").unwrap() > 0.0 {
        let status = run.step();
        assert!(status.is_good() || run.time() < 3e-4, "{status:?}");
        let (x, y) = (run.value("x").unwrap(), run.value("y").unwrap());
        close(x.hypot(y), 1.0, 1e-9);
        // The force that keeps the length, after the first two steps.
        if run.time() > 2.5e-4 {
            let speed = run.value("vx").unwrap().hypot(run.value("vy").unwrap());
            close(run.value("f").unwrap(), speed * speed - 9.81 * y, 0.02);
        }
    }
    close(run.time(), quarter, 1e-3);
}

#[test]
fn periodic_signals_stay_periodic() {
    let model = model(
        "
component saw
  variables
    y = 0;
  end
  equations
    y == mod(time*{3, '1/s'}, 1);
  end
end
",
    );
    let mut run = stepper(&model, &Settings::new(1e-3));
    advance(&mut run, 10.0 + PI / 10.0);
    close(run.value("y").unwrap(), (3.0 * run.time()).fract(), 1e-9);
}

/// A capacitor directly at an input: its current is the input's derivative,
/// which has to be supplied with the value.
#[test]
fn rates_of_inputs_are_supplied_with_them() {
    let library = Library::new();
    let mut c = ComponentBuilder::new(&library, "Tied");
    let (v, i) = (c.variable("v", "V").unwrap(), c.variable("i", "A").unwrap());
    let u = c.input("u", "V", Expr::quantity(1.0, "V")).unwrap();
    c.equation(&v, u).unwrap();
    c.equation(i, Expr::quantity(2.0, "F") * v.der()).unwrap();
    let component = c.finish().unwrap();
    let mut library = library;
    let id = library.add(component);
    let input_derivatives = [("u".to_owned(), InputDerivative::Supplied)].into();
    let options = Options { input_derivatives, ..Options::default() };
    let model = Arc::new(compile(&library.flatten(id).unwrap(), &options).unwrap());
    let mut run = stepper(&model, &Settings::new(0.1));
    run.set_input_with_rate("u", 1.3, 3.0).unwrap();
    assert!(run.step().is_good());
    close(run.value("v").unwrap(), 1.3, 1e-14);
    close(run.value("i").unwrap(), 6.0, 1e-13);
}

/// An edge that is much shorter than a step. Conditions belong to the end of the
/// step, so its straight line does not go on beyond it, and the edge counts from
/// the beginning of the step in which it happens.
#[test]
fn an_edge_shorter_than_a_step_is_at_most_one_step_off() {
    let model = model(
        "
component edge
  variables
    u = 0; x = {value = 0, priority = priority.high};
  end
  equations
    if time <= {0.1, 's'}
      u == 0;
    elseif time < {0.101, 's'}
      u == (time - {0.1, 's'})/{1, 'ms'};
    else
      u == 1;
    end
    {1, 's'}*der(x) == u;
  end
end
",
    );
    for method in [Method::BackwardEuler, Method::Trapezoidal] {
        for (step, steps) in [(0.2, 5), (0.03, 33)] {
            let mut run = stepper(&model, &Settings { method, ..Settings::new(step) });
            for _ in 0..steps {
                assert!(run.step().is_good());
            }
            let exact = run.time() - 0.1005;
            assert!((run.value("x").unwrap() - exact).abs() <= step, "{method:?} {step}");
        }
    }
}
