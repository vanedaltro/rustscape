//! What happens at an instant: event clauses, mode charts and impacts.
#![allow(clippy::unwrap_used, clippy::many_single_char_names, clippy::float_cmp)]

mod common;

use std::f64::consts::PI;

use common::{close, compiled, parts, simulator, single, text, tight};
use proptest::prelude::*;
use rustscape_compile::{Options, compile};
use rustscape_ir::{
    BinaryOp, ChartBuilder, ComponentBuilder, Diagnostic, Expr, Library, Model, Operator, Priority,
    Trigger, UnaryOp,
};
use rustscape_solve::{Method, Sample, Sampling, Settings, Simulator, Start};

fn q(value: f64, unit: &str) -> Expr {
    Expr::quantity(value, unit)
}

fn seconds(value: f64) -> Expr {
    q(value, "s")
}

fn above(a: impl Into<Expr>, b: impl Into<Expr>) -> Expr {
    a.into().combine(BinaryOp::Greater, b)
}

fn below(a: impl Into<Expr>, b: impl Into<Expr>) -> Expr {
    a.into().combine(BinaryOp::Less, b)
}

fn wave(period: f64) -> Expr {
    (Expr::time() * (2.0 * PI) / seconds(period)).apply(UnaryOp::Sin)
}

fn rises(condition: Expr) -> Trigger<Expr> {
    Trigger::BecomesTrue(condition)
}

/// Runs a model and returns the simulator.
fn run(model: &Model, until: f64) -> Simulator {
    let mut run = simulator(model, tight(1e-9));
    run.advance(until).unwrap();
    run
}

fn failure(model: &Model, settings: Settings, until: f64) -> String {
    let mut run = simulator(model, settings);
    text(&run.advance(until).unwrap_err())
}

/// Times and new values at which a recorded variable changes.
fn changes(run: &Simulator, name: &str) -> Vec<(f64, f64)> {
    let trace = run.trace();
    let values = trace.get(name).unwrap();
    let changed = (1..values.len()).filter(|k| values[*k] != values[k - 1]);
    changed.map(|k| (trace.times[k], values[k])).collect()
}

fn define_error(define: impl FnOnce(&mut ComponentBuilder) -> Result<(), Diagnostic>) -> String {
    let library = Library::new();
    let mut builder = ComponentBuilder::new(&library, "Test");
    define(&mut builder).unwrap_err().to_string()
}

// --- Discrete events

#[test]
fn a_sample_is_held_until_the_next_edge() {
    let model = single(|c| {
        let u = c.variable("u", "1")?;
        c.equation(&u, Expr::time() / seconds(1.0))?;
        let held = c.discrete("held", "1", 0.0)?;
        c.when(above(wave(0.4), 0.0), &[(&held, u)])
    });
    let run = run(&model, 1.5);
    // The wave is zero at the start, so its first edge is just after it.
    let changes = changes(&run, "held");
    let expected = [0.0, 0.4, 0.8, 1.2];
    assert_eq!(changes.len(), expected.len(), "{changes:?}");
    for ((time, value), expected) in changes.iter().zip(expected) {
        close(*time, expected, 1e-9);
        close(*value, *time, 1e-12);
    }
}

#[test]
fn a_condition_that_stays_true_causes_one_event() {
    let model = single(|c| {
        let count = c.discrete("count", "1", 0.0)?;
        let late = above(Expr::time(), seconds(1.0));
        let early = below(Expr::time(), seconds(2.0));
        c.when(late.combine(BinaryOp::And, early), &[(&count, count.previous() + 1.0)])
    });
    let run = run(&model, 3.0);
    let changes = changes(&run, "count");
    assert_eq!(changes.len(), 1);
    close(changes[0].0, 1.0, 1e-9);
    assert_eq!(changes[0].1, 1.0);
}

/// A value that jumps at the moment of an event is read as it was before,
/// whether or not something besides the event needs it.
#[test]
fn an_event_reads_values_from_before_a_jump_at_the_same_moment() {
    for needed in [false, true] {
        let model = single(|c| {
            let late = || Expr::time().combine(BinaryOp::GreaterEqual, seconds(0.5));
            let level = c.variable("level", "1")?;
            let further = c.variable("further", "1")?;
            let x = c.variable("x", "s")?;
            c.equation(&level, late().select(1.0, 5.0))?;
            c.equation(&further, Expr::from(&level) * 10.0)?;
            c.initial(&x, seconds(0.0), Priority::High)?;
            c.equation(x.der(), if needed { Expr::from(&level) } else { Expr::from(1.0) })?;
            let (a, b) = (c.discrete("a", "1", 0.0)?, c.discrete("b", "1", 0.0)?);
            c.when(late(), &[(&a, level), (&b, further)])
        });
        let run = run(&model, 1.0);
        for (name, wanted) in [("a", 5.0), ("b", 50.0), ("level", 1.0)] {
            assert_eq!(run.value(name), Some(wanted), "{name}, {needed}");
        }
    }
}

#[test]
fn events_are_located_although_their_condition_is_quiet() {
    for outside in [true, false] {
        let model = single(|c| {
            let at = c.discrete("at", "s", seconds(0.0))?;
            let late = above(Expr::time(), seconds(0.7));
            let quiet = if outside { late.quiet() } else { late.quiet().select(1.0, 0.0).quiet() };
            let quiet = if outside { quiet } else { above(quiet, 0.5) };
            c.when(quiet, &[(&at, Expr::time())])
        });
        close(run(&model, 1.0).value("at").unwrap(), 0.7, 1e-9);
    }
}

#[test]
fn the_start_event_sees_initial_values_and_happens_once() {
    let model = single(|c| {
        let x = c.variable("x", "1")?;
        c.initial(&x, 3.0, Priority::High)?;
        c.equation(x.der() * seconds(1.0), -&x)?;
        let (first, count) = (c.discrete("first", "1", 0.0)?, c.discrete("count", "1", 0.0)?);
        c.when_started(&[(&first, 2.0 * &x), (&count, count.previous() + 1.0)])
    });
    let mut run = run(&model, 1.0);
    close(run.value("first").unwrap(), 6.0, 1e-9);
    assert_eq!(run.value("count"), Some(1.0));
    // A run that continues from saved values does not start again.
    let saved = run.operating_point();
    run.start(&Start::From(saved)).unwrap();
    assert_eq!(run.value("count"), Some(1.0));
}

#[test]
fn an_edge_caused_by_the_start_event_counts() {
    let model = single(|c| {
        let (a, b) = (c.discrete("a", "1", 0.0)?, c.discrete("b", "1", 0.0)?);
        c.when_started(&[(&a, 1.0.into())])?;
        c.when(above(&a, 0.5), &[(&b, 5.0.into())])
    });
    assert_eq!(run(&model, 0.1).value("b"), Some(5.0));
}

#[test]
fn only_the_first_of_the_branches_runs() {
    let build = |reset_first: bool| {
        single(|c| {
            let count = c.discrete("count", "1", 10.0)?;
            let late = above(Expr::time(), seconds(1.0));
            let later = above(Expr::time(), seconds(2.0));
            // At 1 s both are triggered, at 2 s only the second one.
            let up = Trigger::Any(vec![rises(late.clone()), rises(later)]);
            let more = [(&count, count.previous() + 1.0)];
            let zero = [(&count, 0.0.into())];
            let reset: (_, &[_]) = (rises(late), &zero);
            let add: (_, &[_]) = (up, &more);
            if reset_first { c.clause(&[reset, add]) } else { c.clause(&[add, reset]) }
        })
    };
    let values = |model: &Model| changes(&run(model, 3.0), "count").iter().map(|c| c.1).collect();
    let (first, last): (Vec<f64>, Vec<f64>) = (values(&build(true)), values(&build(false)));
    assert_eq!(first, [0.0, 1.0]);
    assert_eq!(last, [11.0, 12.0]);
}

#[test]
fn triggers_can_be_combined() {
    let model = single(|c| {
        let at = |time: f64| rises(above(Expr::time(), seconds(time)));
        let armed = c.discrete("armed", "1", 0.0)?;
        c.when(above(Expr::time(), seconds(1.5)), &[(&armed, 1.0.into())])?;
        let mut count = |name: &str, trigger: Trigger<Expr>| {
            let count = c.discrete(name, "1", 0.0)?;
            c.clause(&[(trigger, &[(&count, count.previous() + 1.0)])])
        };
        count("any", Trigger::Any(vec![at(1.0), at(2.0), at(2.0)]))?;
        count("all", Trigger::All(vec![at(1.0), at(1.0)]))?;
        count("apart", Trigger::All(vec![at(1.0), at(2.0)]))?;
        let either = Trigger::Any(vec![at(1.0), at(2.0)]);
        count("ready", Trigger::While(Box::new(either.clone()), above(&armed, 0.5)))?;
        count("except", Trigger::Unless(Box::new(either), Box::new(at(2.0))))?;
        count("begun", Trigger::Any(vec![Trigger::Start, at(2.0)]))
    });
    let run = run(&model, 3.0);
    for (name, expected) in [
        ("any", 2.0),
        ("all", 1.0),
        ("apart", 0.0),
        ("ready", 1.0),
        ("except", 1.0),
        ("begun", 2.0),
    ] {
        assert_eq!(run.value(name), Some(expected), "{name}");
    }
}

#[test]
fn an_event_can_exchange_values() {
    let model = single(|c| {
        let (a, b) = (c.discrete("a", "1", 1.0)?, c.discrete("b", "1", 2.0)?);
        c.when(above(Expr::time(), seconds(1.0)), &[(&a, b.previous()), (&b, a.previous())])
    });
    let run = run(&model, 2.0);
    assert_eq!((run.value("a"), run.value("b")), (Some(2.0), Some(1.0)));
}

#[test]
fn events_of_different_clauses_read_the_same_values() {
    let model = single(|c| {
        let (a, b) = (c.discrete("a", "1", 1.0)?, c.discrete("b", "1", 2.0)?);
        let late = above(Expr::time(), seconds(1.0));
        c.when(late.clone(), &[(&a, b.previous())])?;
        c.when(late, &[(&b, a.previous())])
    });
    let run = run(&model, 2.0);
    assert_eq!((run.value("a"), run.value("b")), (Some(2.0), Some(1.0)));
}

#[test]
fn endless_events_are_reported_with_their_conditions() {
    let model = single(|c| {
        let (a, b) = (c.discrete("ping", "1", 0.0)?, c.discrete("pong", "1", 1.0)?);
        let same = a.combine(BinaryOp::Equal, &b);
        let late = above(Expr::time(), seconds(0.3));
        let differ = a.combine(BinaryOp::NotEqual, &b).combine(BinaryOp::And, late);
        c.when(same, &[(&a, 1.0 - a.previous())])?;
        c.when(differ, &[(&b, 1.0 - b.previous())])
    });
    let message = failure(&model, Settings { micro_step_limit: 20, ..Settings::default() }, 1.0);
    for part in ["never settle", "0.3", "20", "ping == pong", "ping != pong", "hybrid.rs"] {
        assert!(message.contains(part), "{part} is missing in {message}");
    }
}

#[test]
fn two_writers_are_refused_with_both_places() {
    let message = define_error(|c| {
        let x = c.discrete("shared", "1", 0.0)?;
        c.when(above(Expr::time(), seconds(1.0)), &[(&x, 1.0.into())])?;
        c.when(above(Expr::time(), seconds(2.0)), &[(&x, 2.0.into())])
    });
    assert!(message.contains("`shared`"), "{message}");
    assert_eq!(message.matches("hybrid.rs").count(), 2, "{message}");

    // The same in a model that was not made with the builder.
    let mut model = single(|c| {
        let (x, y) = (c.discrete("shared", "1", 0.0)?, c.discrete("other", "1", 0.0)?);
        c.when(above(Expr::time(), seconds(1.0)), &[(&x, 1.0.into())])?;
        c.when(above(Expr::time(), seconds(2.0)), &[(&y, 2.0.into())])
    });
    let target = model.events[0].updates[0].0;
    model.events[1].updates[0].0 = target;
    let message = text(&compile(&model, &Options::default()).err().unwrap());
    assert!(message.contains("`shared`"), "{message}");
    assert_eq!(message.matches("hybrid.rs").count(), 2, "{message}");
}

/// Counters that react to time and to each other. The order in which they are
/// declared must not matter.
fn counters(order: &[usize]) -> Model {
    single(|c| {
        let count = order.len();
        let mut all = Vec::new();
        for k in 0..count {
            all.push(c.discrete(&format!("n{k}"), "1", 0.0)?);
        }
        for &k in order {
            let own = &all[k];
            let period = 0.2 + 0.1 * f64::from(u32::try_from(k % 3).unwrap());
            let other = &all[(k + 1) % count];
            let edge = rises(above(wave(period), 0.5));
            let follow = rises(above(other - own, 1.5));
            let next = [(own, own.previous() + 1.0)];
            let jump = [(own, other.previous())];
            c.clause(&[(edge, &next), (follow, &jump)])?;
        }
        Ok(())
    })
}

proptest! {
    #![proptest_config(ProptestConfig { failure_persistence: None, ..ProptestConfig::with_cases(24) })]

    #[test]
    fn the_order_of_clauses_does_not_matter(
        order in Just((0..6).collect::<Vec<usize>>()).prop_shuffle()
    ) {
        let sorted: Vec<usize> = (0..6).collect();
        let (expected, shuffled) = (run(&counters(&sorted), 1.1), run(&counters(&order), 1.1));
        prop_assert!(expected.value("n0").unwrap() > 3.0);
        prop_assert_eq!(&expected.trace().times, &shuffled.trace().times);
        prop_assert_eq!(&expected.trace().values, &shuffled.trace().values);
    }
}

// --- Mode charts

/// A capacitor charged through a switch that opens at 1 s.
fn switched(
    setup: impl Fn(&mut ComponentBuilder, &mut ChartBuilder) -> Result<(), Diagnostic>,
) -> Model {
    single(|c| {
        let (v, i, u) = (c.variable("v", "V")?, c.variable("i", "A")?, c.variable("u", "V")?);
        c.initial(&v, q(0.0, "V"), Priority::High)?;
        c.equation(q(5.0, "V"), &u + q(2.0, "Ohm") * &i + &v)?;
        c.equation(&i, q(0.5, "F") * v.der())?;
        let mut chart = ChartBuilder::new();
        let closed = chart.mode("closed");
        let open = chart.mode("open");
        chart.equation(closed, u, q(0.0, "V"));
        chart.equation(open, i, q(0.0, "A"));
        chart.transition(closed, open, above(Expr::time(), seconds(1.0)));
        setup(c, &mut chart)?;
        c.chart("switch", &chart)?;
        Ok(())
    })
}

#[test]
fn a_switch_replaces_its_equations_at_once() {
    let run = run(&switched(|_, _| Ok(())), 2.0);
    let expected = 5.0 * (1.0 - (-1.0_f64).exp());
    close(run.value("v").unwrap(), expected, 1e-7);
    close(run.value("i").unwrap(), 0.0, 1e-12);
    close(run.value("u").unwrap(), 5.0 - expected, 1e-7);
    assert_eq!(run.active_mode("switch"), Some("open"));
    assert_eq!(run.active_mode("v"), None);
    let mode = changes(&run, "switch");
    assert_eq!(mode.len(), 1);
    close(mode[0].0, 1.0, 1e-9);
    let list = &run.trace().changes;
    assert_eq!(list.len(), 2);
    assert_eq!((list[0].time, list[0].from.as_deref(), list[0].to.as_str()), (0.0, None, "closed"));
    assert_eq!((list[1].from.as_deref(), list[1].to.as_str()), (Some("closed"), "open"));
    assert_eq!(list[1].chart, "switch");
}

#[test]
fn mode_changes_are_listed_whatever_is_recorded() {
    let mut run = simulator(&switched(|_, _| Ok(())), Settings::default());
    run.record(&["v"], Sampling::Every(0.5)).unwrap();
    run.advance(2.0).unwrap();
    assert_eq!(run.trace().changes.len(), 2);
}

#[test]
fn the_first_initial_condition_that_holds_decides() {
    let start = |limit: f64| {
        let model = switched(|c, chart| {
            let limit = c.parameter("limit", limit, "1")?;
            let mut other = ChartBuilder::new();
            let modes = ["low", "middle", "high"].map(|name| other.mode(name));
            other.initial(modes[2], above(&limit, 10.0));
            other.initial(modes[1], above(&limit, 1.0));
            c.chart("range", &other)?;
            let _ = chart;
            Ok(())
        });
        let mut run = simulator(&model, Settings::default());
        run.start(&Start::Targets).unwrap();
        run.active_mode("range").unwrap().to_owned()
    };
    assert_eq!(start(0.5), "low");
    assert_eq!(start(5.0), "middle");
    assert_eq!(start(50.0), "high");
}

#[test]
fn a_transition_that_is_true_at_the_start_is_taken() {
    let model = single(|c| {
        let x = c.variable("x", "1")?;
        c.initial(&x, 2.0, Priority::High)?;
        let mut chart = ChartBuilder::new();
        let (still, moving) = (chart.mode("still"), chart.mode("moving"));
        chart.equation(still, x.der(), q(0.0, "1/s"));
        chart.equation(moving, x.der(), q(1.0, "1/s"));
        chart.transition(still, moving, above(&x, 1.0));
        c.chart("motion", &chart)?;
        Ok(())
    });
    let mut run = simulator(&model, Settings::default());
    run.start(&Start::Targets).unwrap();
    assert_eq!(run.active_mode("motion"), Some("moving"));
    assert_eq!(run.trace().changes.len(), 1);
    assert_eq!(run.trace().get("motion"), Some(&[1.0][..]));
    run.advance(1.0).unwrap();
    close(run.value("x").unwrap(), 3.0, 1e-9);
}

#[test]
fn mistakes_in_charts_are_explained() {
    // An initial condition on a variable.
    let message = define_error(|c| {
        let speed = c.variable("speed", "m/s")?;
        let mut chart = ChartBuilder::new();
        let mode = chart.mode("any");
        chart.initial(mode, above(speed, q(1.0, "m/s")));
        c.chart("chart", &chart).map(|_| ())
    });
    assert!(message.contains("`speed`") && message.contains("parameters"), "{message}");

    // Different numbers of equations.
    let message = define_error(|c| {
        let x = c.variable("x", "1")?;
        let mut chart = ChartBuilder::new();
        let (one, _none) = (chart.mode("one"), chart.mode("none"));
        chart.equation(one, x, 1.0);
        c.chart("uneven", &chart).map(|_| ())
    });
    for part in ["`uneven`", "`one` has 1", "`none` has 0"] {
        assert!(message.contains(part), "{part} is missing in {message}");
    }

    // The active mode is not for users to assign.
    let message = define_error(|c| {
        let mut chart = ChartBuilder::new();
        chart.mode("only");
        let active = c.chart("mine", &chart)?;
        c.when_started(&[(&active, 1.0.into())])
    });
    assert!(message.contains("`mine`"), "{message}");

    // A chart and a clause that assign the same variable.
    let message = define_error(|c| {
        let n = c.discrete("n", "1", 0.0)?;
        c.when_started(&[(&n, 1.0.into())])?;
        let mut chart = ChartBuilder::new();
        let mode = chart.mode("only");
        chart.on_entry(mode, &n, 2.0);
        c.chart("chart", &chart).map(|_| ())
    });
    assert!(message.contains("`n`") && message.contains("independent"), "{message}");

    let empty = define_error(|c| c.chart("nothing", &ChartBuilder::new()).map(|_| ()));
    assert!(empty.contains("`nothing`"), "{empty}");
}

#[test]
fn a_mode_without_a_solution_is_named() {
    let model = single(|c| {
        let (x, y) = (c.variable("x", "1")?, c.variable("y", "1")?);
        c.equation(&x, 1.0)?;
        let mut chart = ChartBuilder::new();
        let (fine, broken) = (chart.mode("fine"), chart.mode("broken"));
        chart.equation(fine, y, 1.0);
        chart.equation(broken, x, 2.0);
        chart.transition(fine, broken, above(Expr::time(), seconds(1.0)));
        c.chart("state", &chart).map(|_| ())
    });
    let message = failure(&model, Settings::default(), 2.0);
    assert!(message.contains("mode `broken`"), "{message}");
}

#[test]
fn the_first_declared_transition_is_taken() {
    let build = |swap: bool| {
        single(|c| {
            let mut chart = ChartBuilder::new();
            let [a, b, d] = ["a", "b", "d"].map(|name| chart.mode(name));
            let late = above(Expr::time(), seconds(1.0));
            let (first, second) = if swap { (d, b) } else { (b, d) };
            chart.transition(a, first, late.clone());
            chart.transition(a, second, late);
            c.chart("chart", &chart).map(|_| ())
        })
    };
    for _ in 0..3 {
        assert_eq!(run(&build(false), 2.0).active_mode("chart"), Some("b"));
        assert_eq!(run(&build(true), 2.0).active_mode("chart"), Some("d"));
    }
}

#[test]
fn entry_actions_count_entries() {
    let model = single(|c| {
        let (count, seen) = (c.discrete("count", "1", 0.0)?, c.discrete("seen", "1", 0.0)?);
        let mut chart = ChartBuilder::new();
        let (low, high) = (chart.mode("low"), chart.mode("high"));
        chart.on_entry(high, &count, count.previous() + 1.0);
        chart.on_entry(high, &seen, count.previous());
        chart.transition(low, high, above(wave(1.0), 0.5));
        chart.transition(high, low, below(wave(1.0), -0.5));
        c.chart("level", &chart).map(|_| ())
    });
    let run = run(&model, 2.9);
    assert_eq!((run.value("count"), run.value("seen")), (Some(3.0), Some(2.0)));
}

/// A ball falling from 1 m onto a floor that returns a part of its speed.
fn ball(restitution: f64, moving_down: bool) -> Model {
    single(|c| {
        let (x, v) = (c.variable("x", "m")?, c.variable("v", "m/s")?);
        c.initial(&x, q(1.0, "m"), Priority::High)?;
        c.initial(&v, q(0.0, "m/s"), Priority::High)?;
        let leaving = c.discrete("leaving", "m/s", q(0.0, "m/s"))?;
        c.equation(x.der(), &v)?;
        let mut chart = ChartBuilder::new();
        let (flight, impact) = (chart.mode("flight"), chart.mode("impact"));
        chart.equation(flight, v.der(), q(-9.81, "m/s^2"));
        chart.equation(impact, &v, &leaving);
        chart.on_entry(impact, &leaving, -restitution * &v);
        let low = below(&x, q(0.0, "m"));
        let down = below(&v, q(0.0, "m/s"));
        let hit = if moving_down { low.combine(BinaryOp::And, down) } else { low };
        chart.transition_through(flight, impact, flight, hit);
        c.chart("contact", &chart).map(|_| ())
    })
}

#[test]
fn a_ball_leaves_at_a_part_of_its_speed() {
    let mut run = simulator(&ball(0.6, true), tight(1e-10));
    run.advance(0.7).unwrap();
    let speed = (2.0 * 9.81_f64).sqrt();
    let hit = speed / 9.81;
    let list = &run.trace().changes;
    assert_eq!(list.len(), 3, "{list:?}");
    assert_eq!((list[1].to.as_str(), list[2].to.as_str()), ("impact", "flight"));
    assert_eq!(list[1].time, list[2].time);
    close(list[1].time, hit, 1e-9);
    // Both modes are in the results, and the speed changes once.
    let (times, v) = (&run.trace().times, run.trace().get("v").unwrap());
    let at: Vec<usize> = (0..times.len()).filter(|k| times[*k] == list[1].time).collect();
    let modes: Vec<f64> = at.iter().map(|k| run.trace().get("contact").unwrap()[*k]).collect();
    assert_eq!(modes, [0.0, 1.0, 0.0]);
    assert_eq!(v[at[1]], -0.6 * v[at[0]]);
    assert_eq!(v[at[2]], v[at[1]]);
    close(run.value("v").unwrap(), 0.6 * speed - 9.81 * (0.7 - hit), 1e-7);
}

#[test]
fn every_method_handles_charts() {
    let hit = (2.0 / 9.81_f64).sqrt();
    for method in [Method::Trapezoidal, Method::BackwardEuler, Method::Bdf { max_order: 2 }] {
        for fixed_step in [None, Some(1e-4)] {
            let mut run =
                simulator(&ball(0.6, true), Settings { method, fixed_step, ..Settings::default() });
            run.advance(0.9).unwrap();
            let list = &run.trace().changes;
            assert_eq!(list.len(), 3, "{method:?}: {list:?}");
            close(list[1].time, hit, 1e-3);
        }
    }
}

#[test]
fn a_reset_that_triggers_itself_is_named() {
    let message = failure(&ball(0.6, false), Settings::default(), 1.0);
    for part in ["flight -> impact -> flight", "`contact`", "1000", "direction", "x < 0"] {
        assert!(message.contains(part), "{part} is missing in {message}");
    }
}

#[test]
fn a_ball_that_comes_to_rest_does_not_hang() {
    // Infinitely many impacts before 2 s; each takes less time than the last.
    let mut run = simulator(&ball(0.6, true), Settings::default());
    if let Err(errors) = run.advance(3.0) {
        let message = text(&errors);
        assert!(message.contains("flight -> impact -> flight"), "{message}");
    }
    assert!(run.trace().changes.len() > 20);
}

/// A block pulled over a surface by a spring whose end moves evenly.
#[test]
fn stick_slip_matches_its_closed_form() {
    let (mass, stiffness, pull, still, sliding) = (0.5, 200.0, 0.1, 6.0, 4.0);
    let model = single(|c| {
        let (x, v, f) = (c.variable("x", "m")?, c.variable("v", "m/s")?, c.variable("f", "N")?);
        c.initial(&x, q(0.0, "m"), Priority::High)?;
        c.equation(x.der(), &v)?;
        let stretch = q(pull, "m/s") * Expr::time() - &x;
        c.equation(q(mass, "kg") * v.der(), q(stiffness, "N/m") * stretch - &f)?;
        let mut chart = ChartBuilder::new();
        let (stick, slip) = (chart.mode("stick"), chart.mode("slip"));
        chart.equation(stick, &v, q(0.0, "m/s"));
        chart.equation(slip, &f, q(sliding, "N"));
        chart.transition(stick, slip, above(&f, q(still, "N")));
        chart.transition(slip, stick, below(&v, q(0.0, "m/s")));
        c.chart("friction", &chart).map(|_| ())
    });
    let run = run(&model, 2.0);

    let omega = f64::sqrt(stiffness / mass);
    let amplitude = (still - sliding) / stiffness;
    let length = 2.0 * (PI - (amplitude * omega / pull).atan()) / omega;
    let (sin, cos) = (omega * length).sin_cos();
    let left = sliding / stiffness + amplitude * cos + pull / omega * sin;
    let mut time = still / stiffness / pull;
    let list = &run.trace().changes[1..];
    assert!(list.len() >= 8, "{list:?}");
    for change in list {
        close(change.time, time, 1e-7);
        time += if change.to == "slip" { length } else { (still / stiffness - left) / pull };
    }
}

// --- Conserving impacts

/// Two inertias that slip against each other and lock at 0.5 s.
fn clutch(extra: bool) -> Model {
    single(|c| {
        let (a, b) = (c.variable("a", "rad/s")?, c.variable("b", "rad/s")?);
        let torque = c.variable("torque", "N*m")?;
        c.initial(&a, q(100.0, "rad/s"), Priority::High)?;
        c.initial(&b, q(-20.0, "rad/s"), Priority::High)?;
        let rad = q(1.0, "rad");
        c.equation(q(2.0, "kg*m^2") * a.der() / &rad, -&torque)?;
        c.equation(q(3.0, "kg*m^2") * b.der() / &rad, &torque)?;
        let mut chart = ChartBuilder::new();
        let (slip, lock) = (chart.mode("slip"), chart.mode("lock"));
        chart.equation(slip, &torque, q(1.0, "N*m"));
        chart.equation(lock, &a, &b);
        if extra {
            // A speed that nothing balances: the torque acts only inside.
            let turn = c.variable("turn", "1")?;
            c.initial(&turn, 0.0, Priority::High)?;
            chart.equation(slip, turn.der() * seconds(1.0), 1.0);
            chart.equation(lock, turn, 7.0);
        }
        chart.transition(slip, lock, above(Expr::time(), seconds(0.5)));
        c.chart("clutch", &chart).map(|_| ())
    })
}

fn conserving() -> Settings {
    Settings { conserve_impulses: true, ..tight(1e-9) }
}

#[test]
fn locking_inertias_keep_their_momentum() {
    let total = 2.0 * 100.0 - 3.0 * 20.0;
    for extra in [false, true] {
        let mut run = simulator(&clutch(extra), conserving());
        run.advance(1.0).unwrap();
        let (a, b) = (run.value("a").unwrap(), run.value("b").unwrap());
        assert_eq!(a, b);
        close((5.0 * a - total) / total, 0.0, 1e-9);
        assert!(run.warnings().is_empty(), "{}", text(run.warnings()));
    }
    // Without the option, the equations hold but momentum is not kept.
    let mut run = simulator(&clutch(false), tight(1e-9));
    run.advance(1.0).unwrap();
    assert_eq!(run.value("a"), run.value("b"));
    assert!((5.0 * run.value("a").unwrap() - total).abs() > 1.0);
}

#[test]
fn a_tally_includes_the_energy_of_a_jump() {
    let run = |settings: Settings| {
        let mut run = simulator(&clutch(false), settings);
        let model = run.model();
        let place = |name: &str| {
            let mut all = 0..model.symbol_count();
            all.find(|k| model.name(model.symbol_at(*k)) == name).unwrap()
        };
        let [torque, a, b] = ["torque", "a", "b"].map(place);
        // What the clutch turns into heat.
        let tally = move |samples: &[Sample<'_>], totals: &mut [f64]| {
            for Sample { weight, values, .. } in samples {
                totals[0] += weight * values[torque] * (values[a] - values[b]);
            }
        };
        run.set_tally(1, std::sync::Arc::new(tally));
        run.advance(1.0).unwrap();
        run
    };
    let locked = run(conserving());
    assert!(locked.warnings().is_empty(), "{}", text(locked.warnings()));
    let kinetic = |a: f64, b: f64| a * a + 1.5 * b * b;
    let end = locked.value("a").unwrap();
    let lost = kinetic(100.0, -20.0) - kinetic(end, end);
    close(locked.totals()[0] / lost, 1.0, 1e-7);

    // Speeds that no impulse explains leave the energy open.
    let guessed = run(tight(1e-9));
    let message = text(guessed.warnings());
    assert!(message.contains("impulses are not balanced in the jump at 0.5"), "{message}");
    assert!(message.contains("`conserve_impulses`"), "{message}");
}

/// Each body has its position twice, so the solver may integrate a rate that
/// the model does not contain.
#[test]
fn momentum_is_kept_although_other_rates_are_integrated() {
    let model = single(|c| {
        let force = c.variable("force", "N")?;
        let mut speeds = Vec::new();
        for (name, mass, start, sign) in [("a", 2.0, 4.0, -1.0), ("b", 3.0, -1.0, 1.0)] {
            let own = c.variable(&format!("x_{name}"), "m")?;
            let shared = c.variable(&format!("place_{name}"), "m")?;
            let v = c.variable(&format!("v_{name}"), "m/s")?;
            let speed = c.variable(&format!("speed_{name}"), "m/s")?;
            c.initial(&own, q(0.0, "m"), Priority::High)?;
            c.initial(&v, q(start, "m/s"), Priority::High)?;
            c.equation(&own, &shared)?;
            c.equation(&speed, shared.der())?;
            c.equation(&v, &speed)?;
            c.equation(q(mass, "kg") * v.der(), &force * sign)?;
            speeds.push(speed);
        }
        let mut chart = ChartBuilder::new();
        let (free, joined) = (chart.mode("free"), chart.mode("joined"));
        chart.equation(free, &force, q(0.0, "N"));
        chart.equation(joined, &speeds[1], &speeds[0]);
        chart.transition(free, joined, above(Expr::time(), seconds(0.5)));
        c.chart("joint", &chart).map(|_| ())
    });
    let mut run = simulator(&model, conserving());
    run.advance(1.0).unwrap();
    close(run.value("v_a").unwrap(), 1.0, 1e-9);
    close(run.value("v_b").unwrap(), 1.0, 1e-9);
    close(run.value("x_a").unwrap(), 2.5, 1e-7);
    assert!(run.warnings().is_empty(), "{}", text(run.warnings()));
}

/// A lock that holds only a certain torque cannot stop anything at once.
#[test]
fn a_weak_lock_slips_instead_of_causing_a_jump() {
    let model = single(|c| {
        let (a, b) = (c.variable("a", "rad/s")?, c.variable("b", "rad/s")?);
        let torque = c.variable("torque", "N*m")?;
        c.initial(&a, q(100.0, "rad/s"), Priority::High)?;
        c.initial(&b, q(-20.0, "rad/s"), Priority::High)?;
        let rad = q(1.0, "rad");
        c.equation(q(2.0, "kg*m^2") * a.der() / &rad, -&torque)?;
        c.equation(q(3.0, "kg*m^2") * b.der() / &rad, &torque)?;
        let mut chart = ChartBuilder::new();
        let modes = ["open", "locked", "slipping"].map(|name| chart.mode(name));
        let [open, locked, slipping] = modes;
        chart.equation(open, &torque, q(0.0, "N*m"));
        chart.equation(locked, &a, &b);
        chart.equation(slipping, &torque, q(6.0, "N*m"));
        chart.transition(open, locked, above(Expr::time(), seconds(0.5)));
        chart.transition(locked, slipping, above(&torque, q(5.0, "N*m")));
        c.chart("clutch", &chart).map(|_| ())
    });
    for settings in [tight(1e-9), conserving()] {
        let mut run = simulator(&model, settings);
        run.advance(1.5).unwrap();
        close(run.value("a").unwrap(), 100.0 - 3.0, 1e-7);
        close(run.value("b").unwrap(), -20.0 + 2.0, 1e-7);
        assert_eq!(run.active_mode("clutch"), Some("slipping"));
        assert!(run.warnings().is_empty(), "{}", text(run.warnings()));
    }
}

/// The first inertia consists of two that are joined at equal angles.
#[test]
fn joined_parts_share_an_impulse() {
    let model = single(|c| {
        let mut inertia = |name: &str, speed: f64, angle: f64| {
            let w = c.variable(&format!("w_{name}"), "rad/s")?;
            let phi = c.variable(&format!("phi_{name}"), "rad")?;
            let torque = c.variable(&format!("t_{name}"), "N*m")?;
            c.initial(&w, q(speed, "rad/s"), Priority::High)?;
            c.initial(&phi, q(angle, "rad"), Priority::High)?;
            c.equation(phi.der(), &w)?;
            c.equation(q(1.0, "kg*m^2/rad") * w.der(), &torque)?;
            Ok::<_, Diagnostic>((w, phi, torque))
        };
        let (a, b) = (inertia("a", 100.0, 0.3)?, inertia("b", 100.0, 0.1)?);
        let d = inertia("d", -20.0, 0.0)?;
        // A gear between the first two, which doubles the angle.
        c.equation(&a.1 - q(0.1, "rad"), 2.0 * &b.1)?;
        let inner = c.variable("inner", "N*m")?;
        c.equation(b.2, 2.0 * &inner)?;
        let torque = c.variable("torque", "N*m")?;
        c.equation(a.2, -inner - &torque)?;
        c.equation(d.2, &torque)?;
        let mut chart = ChartBuilder::new();
        let (slip, lock) = (chart.mode("slip"), chart.mode("lock"));
        chart.equation(slip, torque, q(0.0, "N*m"));
        chart.equation(lock, &a.0, d.0);
        chart.transition(slip, lock, above(Expr::time(), seconds(0.5)));
        c.chart("clutch", &chart).map(|_| ())
    });
    let mut run = simulator(&model, conserving());
    run.advance(0.4).unwrap();
    // Seen from the first shaft, the second inertia counts a quarter.
    let (a, d) = (run.value("w_a").unwrap(), run.value("w_d").unwrap());
    let common = (1.25 * a + d) / 2.25;
    run.advance(1.0).unwrap();
    assert!(run.warnings().iter().all(|w| !w.message.contains("impulses")));
    for (name, expected) in [("w_a", common), ("w_b", common / 2.0), ("w_d", common)] {
        close(run.value(name).unwrap() / expected, 1.0, 1e-9);
    }
}

#[test]
fn an_impulse_without_balance_is_reported() {
    // The position has to jump, which no finite impulse can cause.
    let model = single(|c| {
        let (x, v, f) = (c.variable("x", "m")?, c.variable("v", "m/s")?, c.variable("f", "N")?);
        c.initial(&x, q(1.0, "m"), Priority::High)?;
        c.initial(&v, q(0.0, "m/s"), Priority::High)?;
        c.equation(x.der(), &v)?;
        c.equation(q(2.0, "kg") * v.der(), &f)?;
        let mut chart = ChartBuilder::new();
        let (free, fixed) = (chart.mode("free"), chart.mode("fixed"));
        chart.equation(free, f, q(0.0, "N"));
        chart.equation(fixed, x, q(3.0, "m"));
        chart.transition(free, fixed, above(Expr::time(), seconds(0.5)));
        c.chart("clamp", &chart).map(|_| ())
    });
    let mut run = simulator(&model, conserving());
    run.advance(1.0).unwrap();
    close(run.value("x").unwrap(), 3.0, 1e-9);
    let message = text(run.warnings());
    for part in ["impulses", "0.5", "`x`", "mode `fixed`"] {
        assert!(message.contains(part), "{part} is missing in {message}");
    }
}

/// Charge flows at once between capacitors of a network when a switch closes.
#[test]
fn connected_capacitors_share_their_charge() {
    let parts::Electrical { mut library, domain, capacitor, ground, .. } =
        parts::electrical().unwrap();
    let mut c = ComponentBuilder::new(&library, "Switch");
    let (p, n) = (c.node("p", domain).unwrap(), c.node("n", domain).unwrap());
    let i = c.branch("i", "i", p, Some(n)).unwrap();
    let u = c.across(p, "v").unwrap() - c.across(n, "v").unwrap();
    let mut chart = ChartBuilder::new();
    let (open, closed) = (chart.mode("open"), chart.mode("closed"));
    chart.equation(open, i, q(0.0, "A"));
    chart.equation(closed, u, q(0.0, "V"));
    chart.transition(open, closed, above(Expr::time(), seconds(1e-3)));
    c.chart("state", &chart).unwrap();
    let component = c.finish().unwrap();
    let switch = library.add(component);

    let mut c = ComponentBuilder::new(&library, "Circuit");
    let mut place = |name: &str, id, list: &[(&str, f64, &str)]| {
        let child = c.child(name, id).unwrap();
        for (parameter, value, unit) in list {
            c.set(child, parameter, q(*value, unit)).unwrap();
        }
        child
    };
    let first = place("first", capacitor, &[("C", 1.0, "uF")]);
    let second = place("second", capacitor, &[("C", 4.0, "uF")]);
    let (switch, ground) = (place("switch", switch, &[]), place("ground", ground, &[]));
    for ((a, m), (b, n)) in [
        ((first, "p"), (switch, "p")),
        ((second, "p"), (switch, "n")),
        ((first, "n"), (ground, "p")),
        ((second, "n"), (ground, "p")),
    ] {
        c.connect(c.port(a, m).unwrap(), c.port(b, n).unwrap()).unwrap();
    }
    let component = c.finish().unwrap();
    let id = library.add(component);
    let mut model = library.flatten(id).unwrap();
    // The first capacitor starts with 10 V.
    let ten = model.graph.constant(10.0);
    let v = model.variable("first.v").unwrap();
    model.variables[v.index()].initial.as_mut().unwrap().value = ten;

    let mut run = simulator(&model, conserving());
    run.advance(2e-3).unwrap();
    assert!(run.warnings().is_empty(), "{}", text(run.warnings()));
    close(run.value("first.v").unwrap() / 2.0, 1.0, 1e-9);
    close(run.value("second.v").unwrap() / 2.0, 1.0, 1e-9);
    assert_eq!(run.active_mode("switch.state"), Some("closed"));
}

/// Two stores in series take equal charges from a step of the source, though no
/// mode changes. The second one leaks.
#[test]
fn stores_in_series_share_a_step() {
    let model = |event: bool, bend: f64| {
        single(|c| {
            let (a, b) = (c.variable("a", "V")?, c.variable("b", "V")?);
            let (first, second) = (c.variable("first", "C")?, c.variable("second", "C")?);
            let late = above(Expr::time(), seconds(0.5));
            let source = if event {
                let u = c.discrete("u", "1", 0.0)?;
                c.when(late, &[(&u, 1.0.into())])?;
                u
            } else {
                late.select(1.0, 0.0)
            };
            c.equation(&a, source * q(1.0, "V"))?;
            let bent = |v: Expr| v.clone() * (1.0 + v * q(bend, "1/V"));
            c.equation(&first, q(1.0, "F") * bent(&a - &b))?;
            c.equation(&second, q(3.0, "F") * bent(b.clone()))?;
            c.equation(first.der(), second.der() + &b / q(1000.0, "Ohm"))
        })
    };
    // With a bend of 1/3, 1 * (1 - b) * (1 + (1 - b) / 3) = 3 * b * (1 + b / 3),
    // so 2 b^2 + 14 b - 4 = 0.
    for (event, bend, expected) in [
        (true, 0.0, 0.25),
        (false, 0.0, 0.25),
        (true, 1.0 / 3.0, (-14.0 + 228.0_f64.sqrt()) / 4.0),
        (false, 1.0 / 3.0, (-14.0 + 228.0_f64.sqrt()) / 4.0),
    ] {
        let mut run = simulator(&model(event, bend), conserving());
        run.advance(0.5 + 1e-6).unwrap();
        assert!(run.warnings().is_empty(), "{}", text(run.warnings()));
        let value = run.value("b").unwrap();
        assert!((value - expected).abs() < 1e-6, "{event}, {bend}: {value}, not {expected}");
    }
}

// --- Larger models and control of a run

/// Six diodes that feed a resistor from three phases.
fn rectifier() -> Model {
    single(|c| {
        let (high, low) = (c.variable("high", "V")?, c.variable("low", "V")?);
        let load = c.variable("load", "V")?;
        c.equation(&load, &high - &low)?;
        let current = &load / q(10.0, "Ohm");
        let (mut into, mut out) = (Vec::new(), Vec::new());
        for phase in 0..3 {
            let angle = 2.0 * PI * (Expr::time() / seconds(0.02) - f64::from(phase) / 3.0 + 0.05);
            let source = q(100.0, "V") * angle.apply(UnaryOp::Sin);
            for upper in [true, false] {
                let side = if upper { "up" } else { "down" };
                let i = c.variable(&format!("i_{side}{phase}"), "A")?;
                let u = c.variable(&format!("u_{side}{phase}"), "V")?;
                let (from, to) = if upper {
                    (source.clone(), high.clone())
                } else {
                    (low.clone(), source.clone())
                };
                c.equation(&u, from - to)?;
                let mut chart = ChartBuilder::new();
                let (off, on) = (chart.mode("off"), chart.mode("on"));
                chart.equation(off, &i, &u * q(1e-8, "1/Ohm"));
                chart.equation(on, &u, &i * q(1e-6, "Ohm"));
                chart.transition(off, on, above(&u, q(0.0, "V")));
                chart.transition(on, off, below(&i, q(0.0, "A")));
                c.chart(&format!("d_{side}{phase}"), &chart)?;
                if upper { into.push(i) } else { out.push(i) }
            }
        }
        let sum = |list: Vec<Expr>| list.into_iter().reduce(|a, b| a + b).unwrap();
        c.equation(sum(into), &current)?;
        c.equation(sum(out), current)?;
        let total = c.variable("total", "V*s")?;
        c.initial(&total, q(0.0, "V*s"), Priority::High)?;
        c.equation(total.der(), load)
    })
}

#[test]
fn a_six_pulse_rectifier_runs_for_a_hundred_cycles() {
    let settings = Settings { micro_step_limit: 12, ..Settings::default() };
    let mut run = simulator(&rectifier(), settings);
    run.record(&["load"], Sampling::Steps).unwrap();
    run.advance(2.0).unwrap();
    let mean = run.value("total").unwrap() / 2.0;
    let expected = 3.0 * 3.0_f64.sqrt() / PI * 100.0;
    close(mean / expected, 1.0, 1e-4);
    let lowest = run.trace().get("load").unwrap().iter().fold(f64::INFINITY, |m, v| m.min(*v));
    close(lowest, 150.0, 1e-2);
    // Two diodes change six times in each of 100 cycles.
    let changes = run.trace().changes.len();
    assert!((1190..=1230).contains(&changes), "{changes}");
}

#[test]
fn inputs_and_snapshots_work_with_charts() {
    let model = single(|c| {
        let x = c.variable("x", "1")?;
        c.initial(&x, 0.0, Priority::High)?;
        let on = c.input("on", "1", 0.0)?;
        let count = c.discrete("count", "1", 0.0)?;
        let mut chart = ChartBuilder::new();
        let (idle, busy) = (chart.mode("idle"), chart.mode("busy"));
        chart.equation(idle, x.der() * seconds(1.0), -&x);
        chart.equation(busy, x.der() * seconds(1.0), 1.0 - &x);
        chart.on_entry(busy, &count, count.previous() + 1.0);
        chart.transition(idle, busy, above(&on, 0.5));
        chart.transition(busy, idle, above(&x, 0.9));
        c.chart("work", &chart).map(|_| ())
    });
    let shared = compiled(&model);
    let mut first = Simulator::new(shared.clone(), tight(1e-9)).unwrap();
    first.advance(1.0).unwrap();
    assert_eq!(first.active_mode("work"), Some("idle"));
    first.set_input("on", 1.0).unwrap();
    first.advance(2.0).unwrap();
    assert_eq!(first.active_mode("work"), Some("busy"));
    close(first.value("x").unwrap(), 1.0 - (-1.0_f64).exp(), 1e-7);
    first.set_input("on", 0.0).unwrap();
    let saved = first.snapshot();
    first.advance(5.0).unwrap();
    assert_eq!(first.active_mode("work"), Some("idle"));
    let expected = first.trace().changes.clone();

    let mut other = Simulator::new(shared.clone(), tight(1e-9)).unwrap();
    other.restore(&saved).unwrap();
    assert_eq!(other.active_mode("work"), Some("busy"));
    other.advance(5.0).unwrap();
    close(other.value("x").unwrap(), first.value("x").unwrap(), 1e-9);
    first.restore(&saved).unwrap();
    assert_eq!(first.trace().changes.len(), 2);
    first.advance(5.0).unwrap();
    assert_eq!(first.trace().changes, expected);

    // An operating point brings back the mode as well.
    first.restore(&saved).unwrap();
    let mut third = Simulator::new(shared, tight(1e-9)).unwrap();
    third.start(&Start::From(first.operating_point())).unwrap();
    assert_eq!(third.active_mode("work"), Some("busy"));
    assert_eq!(third.value("count"), Some(1.0));
}

#[test]
fn a_reset_integral_and_a_chart_work_together() {
    // A sawtooth from an integral that a chart switches between two slopes.
    let model = single(|c| {
        let mut chart = ChartBuilder::new();
        let (slow, fast) = (chart.mode("slow"), chart.mode("fast"));
        chart.transition(slow, fast, above(Expr::time(), seconds(2.5)));
        let mode = c.chart("gear", &chart)?;
        let rate = c.variable("rate", "1/s")?;
        c.equation(&rate, fast.is_active(&mode).select(q(4.0, "1/s"), q(1.0, "1/s")))?;
        let late = above(wave(1.0), 0.0);
        let input = rate;
        c.operator("saw", &Operator::Integral { input, initial: 0.0.into(), reset: Some(late) })?;
        Ok(())
    });
    let run = run(&model, 2.75);
    close(run.value("saw").unwrap(), 0.5 + 4.0 * 0.25, 1e-7);
}

/// Two masses that move freely along a line until they meet.
fn masses(speed: f64, meet: impl Fn(&mut ChartBuilder, [&Expr; 4], &Expr)) -> Model {
    single(|c| {
        let (x, y) = (c.variable("x", "m")?, c.variable("y", "m")?);
        let (v, w) = (c.variable("v", "m/s")?, c.variable("w", "m/s")?);
        let f = c.variable("f", "N")?;
        for (variable, value, unit) in
            [(&x, -1.0, "m"), (&y, 0.0, "m"), (&v, speed, "m/s"), (&w, 0.0, "m/s")]
        {
            c.initial(variable, q(value, unit), Priority::High)?;
        }
        c.equation(x.der(), &v)?;
        c.equation(y.der(), &w)?;
        c.equation(q(1.0, "kg") * v.der(), -&f)?;
        c.equation(q(3.0, "kg") * w.der(), &f)?;
        let leaving = c.discrete("leaving", "m/s", q(0.0, "m/s"))?;
        let mut chart = ChartBuilder::new();
        let free = chart.mode("free");
        chart.equation(free, f, q(0.0, "N"));
        meet(&mut chart, [&x, &y, &v, &w], &leaving);
        c.chart("contact", &chart).map(|_| ())
    })
}

#[test]
fn an_elastic_impact_keeps_momentum_and_energy() {
    let model = masses(4.0, |chart, [x, y, v, w], leaving| {
        let free = rustscape_ir::ModeId::from_index(0);
        let impact = chart.mode("impact");
        chart.equation(impact, v - w, leaving);
        chart.on_entry(impact, leaving, w - v);
        let hit = above(x, y).combine(BinaryOp::And, above(v, w));
        chart.transition_through(free, impact, free, hit);
    });
    let mut run = simulator(&model, conserving());
    run.advance(1.0).unwrap();
    assert!(run.warnings().is_empty(), "{}", text(run.warnings()));
    close(run.value("v").unwrap(), -2.0, 1e-9);
    close(run.value("w").unwrap(), 2.0, 1e-9);
}

#[test]
fn fast_parts_that_join_keep_their_momentum() {
    // The faster they are, the further they pass each other before the event
    // is found.
    for speed in [1.0, 30.0, 1e3, 1e4] {
        let model = masses(speed, |chart, [x, y, ..], _| {
            let free = rustscape_ir::ModeId::from_index(0);
            let joined = chart.mode("joined");
            chart.equation(joined, x, y);
            chart.transition(free, joined, above(x, y));
        });
        let mut run = simulator(&model, conserving());
        run.advance(2.0 / speed).unwrap();
        assert!(run.warnings().is_empty(), "{speed}: {}", text(run.warnings()));
        for name in ["v", "w"] {
            close(4.0 * run.value(name).unwrap() / speed, 1.0, 1e-9);
        }
    }
}

#[test]
fn a_failed_event_leaves_no_results_behind() {
    for sampling in [Sampling::Steps, Sampling::Every(0.01)] {
        let model = single(|c| {
            let early = c.discrete("early", "1", 0.0)?;
            c.when(above(Expr::time(), seconds(0.1)), &[(&early, 1.0.into())])?;
            let on = above(c.input("on", "1", 1.0)?, 0.5);
            let mut chart = ChartBuilder::new();
            let (a, b) = (chart.mode("a"), chart.mode("b"));
            let late = above(Expr::time(), seconds(0.3));
            chart.transition(a, b, late.combine(BinaryOp::And, on.clone()));
            chart.transition(b, a, on);
            c.chart("chart", &chart).map(|_| ())
        });
        let mut run = simulator(&model, Settings { micro_step_limit: 10, ..Settings::default() });
        run.record(&[], sampling).unwrap();
        let message = text(&run.advance(1.0).unwrap_err());
        // The event at 0.1 s has nothing to do with it.
        assert!(message.contains("a -> b") && message.contains("b -> a"), "{message}");
        assert!(!message.contains("time > 0.1"), "{message}");
        assert!(run.trace().times.iter().all(|time| *time <= run.time()));
        // After a correction the run goes on, and time never goes back.
        run.set_input("on", 0.0).unwrap();
        run.advance(1.0).unwrap();
        assert!(run.trace().times.windows(2).all(|pair| pair[0] <= pair[1]));
        assert_eq!(run.trace().changes.len(), 1);
    }
}

#[test]
fn restoring_drops_what_happened_later_at_the_same_time() {
    let model = single(|c| {
        let on = c.input("on", "1", 0.0)?;
        let mut chart = ChartBuilder::new();
        let (a, b) = (chart.mode("a"), chart.mode("b"));
        chart.transition(a, b, above(on, 0.5));
        c.chart("chart", &chart).map(|_| ())
    });
    let mut run = simulator(&model, Settings::default());
    run.advance(1.0).unwrap();
    let (saved, expected) = (run.snapshot(), run.trace().clone());
    run.set_input("on", 1.0).unwrap();
    run.advance(2.0).unwrap();
    assert_eq!(run.trace().changes[1].time, 1.0);
    run.restore(&saved).unwrap();
    assert_eq!(run.trace(), &expected);
}

#[test]
fn the_limit_counts_events_only() {
    let outcome = |limit: usize| {
        let model = single(|c| {
            let mut condition = above(Expr::time(), seconds(0.5));
            for k in 0..3 {
                let n = c.discrete(&format!("n{k}"), "1", 0.0)?;
                c.when(condition, &[(&n, 1.0.into())])?;
                condition = above(&n, 0.5);
                let rate = || q(4.0, "1/s");
                let slew = Operator::Slew { input: n, rise: rate(), fall: rate() };
                c.operator(&format!("y{k}"), &slew)?;
            }
            Ok(())
        });
        let mut run =
            simulator(&model, Settings { micro_step_limit: limit, ..Settings::default() });
        run.advance(1.0).map(|_| run.value("y2").unwrap())
    };
    assert!(outcome(2).is_err());
    close(outcome(3).unwrap(), 1.0, 1e-9);
}

#[test]
fn a_clause_with_a_mistake_is_not_added() {
    let library = Library::new();
    let mut c = ComponentBuilder::new(&library, "Test");
    let (n, x) = (c.discrete("n", "1", 0.0).unwrap(), c.variable("x", "1").unwrap());
    let late = |time: f64| above(Expr::time(), seconds(time));
    let (good, bad) = ([(&n, 1.0.into())], [(&x, 1.0.into())]);
    assert!(c.clause(&[(rises(late(1.0)), &good), (rises(late(2.0)), &bad)]).is_err());
    c.when(late(3.0), &good).unwrap();
}

const SOURCES: [f64; 3] = [10.0, -250.0, 240.0];
const OPENINGS: [f64; 3] = [0.267e-3, 0.07e-3, 0.4e-3];

/// Three inductors of 3 mH and a capacitor of 1 mF without a ground, behind
/// switches of 10 mOhm, by the method of Runge and Kutta: the currents, whose
/// sum is zero, and the voltage at the end of a millisecond.
fn bridge_by_hand() -> [f64; 4] {
    let mut x = [0.0, 0.0, 0.0, 600.0];
    let mut begin = 0.0;
    for end in [0.07e-3, 0.267e-3, 0.4e-3, 1e-3] {
        let upper = OPENINGS.map(|time| if begin < time { 1.0 } else { 0.0 });
        let slope = |x: [f64; 4]| {
            let drop = [0, 1, 2].map(|k| SOURCES[k] - upper[k] * x[3] - 0.01 * x[k]);
            let middle = drop.iter().sum::<f64>() / 3.0;
            let charge: f64 = (0..3).map(|k| upper[k] * x[k]).sum();
            let rate = |k: usize| (drop[k] - middle) / 3e-3;
            [rate(0), rate(1), rate(2), charge / 1e-3]
        };
        let step = (end - begin) / 1000.0;
        for _ in 0..1000 {
            let along = |s: [f64; 4], h: f64| [0, 1, 2, 3].map(|k| x[k] + h * s[k]);
            let a = slope(x);
            let b = slope(along(a, step / 2.0));
            let c = slope(along(b, step / 2.0));
            let d = slope(along(c, step));
            x = [0, 1, 2, 3].map(|k| x[k] + step / 6.0 * (a[k] + 2.0 * b[k] + 2.0 * c[k] + d[k]));
        }
        begin = end;
    }
    x
}

/// The current `s*i` of a switch jumps, and the current of the inductor behind
/// it does not. Only the latter may be integrated.
#[test]
fn switches_leave_the_currents_of_inductors_as_they_are() {
    let model = single(|c| {
        let (link, low) = (c.variable("link", "V")?, c.variable("low", "V")?);
        c.initial(&link, q(600.0, "V"), Priority::High)?;
        let charging = c.variable("charging", "A")?;
        let (mut into_top, mut into_bottom) = (q(0.0, "A"), q(0.0, "A"));
        for (k, (volts, end)) in SOURCES.into_iter().zip(OPENINGS).enumerate() {
            let i = c.variable(&format!("i{k}"), "A")?;
            c.initial(&i, q(0.0, "A"), Priority::High)?;
            let (top, bottom) =
                (c.variable(&format!("top{k}"), "A")?, c.variable(&format!("bottom{k}"), "A")?);
            let upper = above(Expr::time(), seconds(end)).select(0.0, 1.0);
            let own = &low + upper.clone() * &link + q(0.01, "Ohm") * &i;
            c.equation(q(3e-3, "H") * i.der(), q(volts, "V") - own)?;
            c.equation(&top, upper * &i)?;
            c.equation(&bottom, &i - &top)?;
            into_top = into_top + top;
            into_bottom = into_bottom + bottom;
        }
        c.equation(&charging, q(1e-3, "F") * link.der())?;
        c.equation(&charging, into_top)?;
        c.equation(&charging, -into_bottom)
    });
    let settings =
        Settings { relative_tolerance: 1e-8, absolute_tolerance: 1e-10, ..Settings::default() };
    let mut run = simulator(&model, settings);
    run.advance(1e-3).unwrap_or_else(|errors| panic!("{}", text(&errors)));
    assert!(run.warnings().is_empty(), "{}", text(run.warnings()));
    let wanted = bridge_by_hand();
    for (name, wanted) in ["i0", "i1", "i2", "link"].into_iter().zip(wanted) {
        close(run.value(name).unwrap(), wanted, 1e-4);
    }
}

/// The voltage `u` of a coil does not depend on the capacitor at first. Then it is
/// that of the capacitor, which must not take the value that `u` had before.
#[test]
fn a_mode_that_joins_a_coil_and_a_capacitor_moves_neither() {
    for known in [q(2.0, "V"), q(2.0, "V") + q(0.5, "V/s") * Expr::time()] {
        let model = single(|c| {
            let (i, v) = (c.variable("i", "A")?, c.variable("v", "V")?);
            c.initial(&i, q(0.0, "A"), Priority::High)?;
            c.initial(&v, q(5.0, "V"), Priority::High)?;
            let (u, charging) = (c.variable("u", "V")?, c.variable("charging", "A")?);
            c.equation(q(1.0, "H") * i.der(), &u)?;
            c.equation(q(1.0, "F") * v.der(), &charging)?;
            let mut chart = ChartBuilder::new();
            let apart = chart.mode("apart");
            let joined = chart.mode("joined");
            chart.equation(apart, &u, known.clone());
            chart.equation(apart, &charging, q(0.0, "A"));
            chart.equation(joined, &u, -&v);
            chart.equation(joined, &charging, &i);
            chart.transition(apart, joined, above(Expr::time(), seconds(1.0)));
            c.chart("switch", &chart)?;
            Ok(())
        });
        let mut run = simulator(&model, tight(1e-9));
        run.advance(1.0).unwrap();
        let start = run.value("i").unwrap();
        run.advance(3.0).unwrap();
        assert!(run.warnings().is_empty(), "{}", text(run.warnings()));
        // Both swing with 1 rad/s from where they were.
        let (sine, cosine) = 2.0_f64.sin_cos();
        close(run.value("i").unwrap(), start * cosine - 5.0 * sine, 1e-6);
        close(run.value("v").unwrap(), 5.0 * cosine + start * sine, 1e-6);
    }
}
