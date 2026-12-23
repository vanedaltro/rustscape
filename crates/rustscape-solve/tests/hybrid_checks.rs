//! Tables and assertions together with mode charts, delays and events.
#![allow(clippy::unwrap_used)]

mod common;

use common::{close, simulator, single, text};
use rustscape_compile::{Options, compile};
use rustscape_ir::{
    Action, BinaryOp, ChartBuilder, Expr, Extrapolation, Interpolation, Library, Model, Operator,
    Priority, Table, Trigger,
};
use rustscape_solve::Settings;

fn second() -> Expr {
    Expr::quantity(1.0, "s")
}

fn now() -> Expr {
    Expr::time() / second()
}

fn above(a: impl Into<Expr>, b: impl Into<Expr>) -> Expr {
    b.into().combine(BinaryOp::Less, a)
}

/// Twice its argument, from 0 to 1 only.
fn short() -> Table {
    let axis: &[f64] = &[0.0, 1.0];
    Library::new()
        .gridded_table(
            &[(axis, "1")],
            (&[0.0, 2.0], "1"),
            Interpolation::Linear,
            Extrapolation::Error,
        )
        .unwrap()
}

fn look(at: impl Into<Expr>) -> Expr {
    Expr::lookup(&short(), vec![at.into()])
}

/// Looks the time up in one mode and leaves it at `change`.
fn table_in_a_mode(change: f64) -> Model {
    single(|c| {
        let y = c.variable("y", "1")?;
        let mut chart = ChartBuilder::new();
        let (inside, outside) = (chart.mode("inside"), chart.mode("outside"));
        chart.equation(inside, &y, look(now()));
        chart.equation(outside, &y, 5.0);
        chart.transition(inside, outside, above(now(), change));
        c.chart("phase", &chart)?;
        Ok(())
    })
}

#[test]
fn only_the_active_mode_must_stay_within_its_table() {
    let mut run = simulator(&table_in_a_mode(0.75), Settings::default());
    run.advance(0.5).unwrap();
    close(run.value("y").unwrap(), 1.0, 1e-9);
    run.advance(3.0).unwrap();
    close(run.value("y").unwrap(), 5.0, 1e-12);

    let mut run = simulator(&table_in_a_mode(2.0), Settings::default());
    let message = text(&run.advance(3.0).unwrap_err());
    assert!(message.contains("a table was used outside its data at 1"), "{message}");
    close(run.time(), 1.0, 1e-6);
}

#[test]
fn only_transitions_from_the_active_mode_must_stay_within_their_table() {
    let model = |start_late: bool| {
        single(move |c| {
            let y = c.variable("y", "1")?;
            let mut chart = ChartBuilder::new();
            let (early, late) = (chart.mode("early"), chart.mode("late"));
            chart.equation(early, &y, 1.0);
            chart.equation(late, &y, 2.0);
            if start_late {
                chart.initial(late, Expr::from(1.0).combine(BinaryOp::Less, 2.0));
            }
            chart.transition(early, late, above(look(now()), 1.0));
            c.chart("phase", &chart)?;
            Ok(())
        })
    };
    for start_late in [false, true] {
        let mut run = simulator(&model(start_late), Settings::default());
        run.advance(3.0).unwrap();
        close(run.value("y").unwrap(), 2.0, 1e-12);
    }
}

#[test]
fn entry_actions_check_the_values_they_look_up() {
    let model = |change: f64| {
        single(move |c| {
            let held = c.discrete("held", "1", 0.0)?;
            let mut chart = ChartBuilder::new();
            let (before, after) = (chart.mode("before"), chart.mode("after"));
            chart.on_entry(after, &held, look(now()));
            chart.transition(before, after, above(now(), change));
            c.chart("phase", &chart)?;
            Ok(())
        })
    };
    let mut run = simulator(&model(0.25), Settings::default());
    run.advance(3.0).unwrap();
    close(run.value("held").unwrap(), 0.5, 1e-9);

    let mut run = simulator(&model(2.0), Settings::default());
    let message = text(&run.advance(3.0).unwrap_err());
    assert!(message.contains("a table was used outside its data at 2"), "{message}");
    // The failed event has not changed anything.
    close(run.value("held").unwrap(), 0.0, 0.0);
    assert_eq!(run.active_mode("phase"), Some("before"));
}

/// A later case that is not chosen must not be checked.
#[test]
fn only_the_chosen_case_of_a_clause_is_checked() {
    let model = single(|c| {
        let held = c.discrete("held", "1", 0.0)?;
        let due = Trigger::BecomesTrue(above(now(), 2.0));
        c.clause(&[(due.clone(), &[(&held, 7.0.into())]), (due, &[(&held, look(now()))])])
    });
    let mut run = simulator(&model, Settings::default());
    run.advance(3.0).unwrap();
    close(run.value("held").unwrap(), 7.0, 0.0);
}

/// Resets are numbered among all integrals, including those over a window.
#[test]
fn resets_after_a_moving_integral_are_checked() {
    let model = single(|c| {
        c.operator("recent", &Operator::MovingIntegral { input: 1.0.into(), window: second() })?;
        let reset = Some(above(now(), 2.0));
        let initial = look(above(now(), 1.5).select(now(), 0.5)) * second();
        c.operator("total", &Operator::Integral { input: 1.0.into(), initial, reset })?;
        Ok(())
    });
    let mut run = simulator(&model, Settings::default());
    let message = text(&run.advance(3.0).unwrap_err());
    assert!(message.contains("a table was used outside its data at 2"), "{message}");
}

/// A run that an assertion stopped goes on after a correction, and delayed
/// values from around the stop are right.
#[test]
fn delays_survive_a_stop() {
    let model = single(|c| {
        let limit = c.parameter("limit", 1.3, "1")?;
        let x = c.variable("x", "1")?;
        c.initial(&x, 0.0, Priority::High)?;
        c.equation(x.der() * second(), 1.0)?;
        let delay = Expr::quantity(0.5, "s");
        c.operator(
            "late",
            &Operator::Delay {
                input: x.clone() * &x,
                delay,
                maximum: None,
                history: Some(0.0.into()),
            },
        )?;
        c.assert(above(limit, &x), "too far", Action::Error)
    });
    let options = Options { adjustable: vec!["limit".to_owned()], ..Options::default() };
    let compiled = compile(&model, &options).unwrap();
    let mut run =
        rustscape_solve::Simulator::new(std::sync::Arc::new(compiled), Settings::default())
            .unwrap();
    let message = text(&run.advance(3.0).unwrap_err());
    assert!(message.contains("too far"), "{message}");
    close(run.time(), 1.3, 1e-6);
    run.set_parameter("limit", 100.0).unwrap();
    for time in [1.5, 1.75, 1.8, 1.85, 2.5] {
        run.advance(time).unwrap();
        close(run.value("late").unwrap(), (time - 0.5) * (time - 0.5), 1e-6);
    }
}

#[test]
fn warnings_come_with_mode_changes() {
    let model = single(|c| {
        let y = c.variable("y", "1")?;
        let mut chart = ChartBuilder::new();
        let (low, high) = (chart.mode("low"), chart.mode("high"));
        chart.equation(low, &y, 1.0);
        chart.equation(high, &y, 3.0);
        chart.transition(low, high, above(now(), 1.0));
        c.chart("phase", &chart)?;
        c.assert(above(2.0, &y), "too high", Action::Warn)
    });
    let mut run = simulator(&model, Settings::default());
    run.advance(3.0).unwrap();
    let message = text(run.warnings());
    assert_eq!(message.matches("too high").count(), 1, "{message}");
    assert!(message.contains("violated at 1"), "{message}");
}

#[test]
fn histories_need_tables_without_an_end() {
    let model = single(|c| {
        let (input, delay) = (now(), second());
        let history = Some(look(now()));
        c.operator("late", &Operator::Delay { input, delay, maximum: None, history })?;
        Ok(())
    });
    let message = text(&compile(&model, &Options::default()).unwrap_err());
    assert!(message.contains("the history of a delay"), "{message}");
}
