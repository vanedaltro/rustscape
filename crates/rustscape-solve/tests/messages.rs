//! Events at each solution, and messages that models write.
#![allow(clippy::unwrap_used, clippy::float_cmp)]

mod common;

use common::{close, simulator, single, tight};
use rustscape_ir::{
    BinaryOp, ComponentBuilder, Diagnostic, Expr, Format, Level, Message, Model, Notation, Origin,
    Part, Stop, Trigger,
};
use rustscape_solve::{Progress, Simulator, Start};

fn seconds(value: f64) -> Expr {
    Expr::quantity(value, "s")
}

fn after(time: f64) -> Expr {
    Expr::time().combine(BinaryOp::GreaterEqual, seconds(time))
}

fn always() -> Expr {
    Expr::from(1.0).combine(BinaryOp::Greater, 0.0)
}

fn say(when: Expr, level: Level, parts: Vec<Part<Expr>>) -> Message<Expr> {
    Message { when, level, parts, changes_only: false, stop: None, origin: Origin::caller() }
}

fn text(text: &str) -> Part<Expr> {
    Part::Text(text.to_owned())
}

fn whole(value: &Expr) -> Part<Expr> {
    let format = Format { notation: Notation::Whole, ..Format::default() };
    Part::Number(value.clone(), format)
}

fn started(model: &Model) -> Simulator {
    let mut run = simulator(model, tight(1e-6));
    run.start(&Start::Steady).unwrap();
    run
}

fn texts(run: &Simulator) -> Vec<&str> {
    run.messages().iter().map(|message| message.text.as_str()).collect()
}

/// A decaying value and a count of the solutions.
fn counted(c: &mut ComponentBuilder) -> Result<Expr, Diagnostic> {
    let x = c.variable("x", "1")?;
    c.initial(&x, 1.0, rustscape_ir::Priority::High)?;
    c.equation(x.der(), -x / seconds(1.0))?;
    let count = c.discrete("count", "1", 0.0)?;
    c.clause(&[(Trigger::Point, &[(&count, count.previous() + 1.0)])])?;
    Ok(count)
}

#[test]
fn a_point_happens_once_after_the_start_and_each_step() {
    let model = single(|c| counted(c).map(|_| ()));
    let mut run = simulator(&model, tight(1e-6));
    run.start(&Start::Targets).unwrap();
    assert_eq!(run.value("count"), Some(1.0));
    while run.time() < 1.0 {
        run.step(1.0).unwrap();
        // An advance that goes nowhere is no new point.
        run.advance(run.time()).unwrap();
    }
    let steps = run.statistics().steps;
    assert!(steps > 3);
    #[allow(clippy::cast_precision_loss)]
    let expected = steps as f64 + 1.0;
    assert_eq!(run.value("count"), Some(expected));
}

#[test]
fn an_event_and_a_step_at_one_moment_are_one_point() {
    let model = single(|c| {
        let count = counted(c)?;
        let flag = c.discrete("flag", "1", 0.0)?;
        c.clause(&[(Trigger::Timer(seconds(0.5), None), &[(&flag, 1.0.into())])])?;
        c.clause(&[(Trigger::Point, &[])])?;
        c.say(0, &say(flag.combine(BinaryOp::Greater, 0.5), Level::Output, vec![whole(&count)]))
    });
    let mut run = simulator(&model, tight(1e-6));
    run.advance(1.0).unwrap();
    // The message sees the flag already at the moment of the event.
    assert_eq!(run.messages()[0].time, 0.5);
    let times: Vec<f64> = run.messages().iter().map(|message| message.time).collect();
    assert!(times.windows(2).all(|pair| pair[0] < pair[1]), "{times:?}");
}

#[test]
fn what_a_point_changes_holds_from_the_next_step_on() {
    // `y` follows `held`, which becomes 3 at the first solution from 0.5 s on.
    let model = single(|c| {
        let held = c.discrete("held", "1", 1.0)?;
        c.clause(&[(Trigger::Point, &[(&held, after(0.5).select(3.0, 1.0))])])?;
        let y = c.variable("y", "1")?;
        c.equation(&y, held * 2.0)
    });
    let mut run = started(&model);
    run.advance(0.4).unwrap();
    assert_eq!(run.value("y"), Some(2.0));
    run.advance(0.5).unwrap();
    assert_eq!((run.value("held"), run.value("y")), (Some(3.0), Some(2.0)));
    run.advance(0.6).unwrap();
    close(run.value("y").unwrap(), 6.0, 1e-12);
}

#[test]
fn messages_tell_the_values_before_the_assignments_of_their_event() {
    let model = single(|c| {
        let n = c.discrete("n", "1", 0.0)?;
        let trigger = Trigger::Timer(seconds(0.25), Some(seconds(0.25)));
        c.clause(&[(trigger, &[(&n, n.previous() + 1.0)])])?;
        let choice = Part::Choice(n.clone(), vec!["none".to_owned(), "one".to_owned()]);
        c.say(0, &say(always(), Level::Info, vec![text("n="), whole(&n), text(" "), choice]))
    });
    let mut run = started(&model);
    run.advance(0.9).unwrap();
    assert_eq!(texts(&run), ["n=0 none", "n=1 one", "n=2 "]);
    assert_eq!(run.messages()[1].time, 0.5);
    assert_eq!(run.take_messages().len(), 3);
    assert_eq!(run.messages(), []);
}

#[test]
fn some_messages_appear_only_when_they_change() {
    let model = single(|c| {
        let late = after(0.5).select(1.0, 0.0);
        c.clause(&[(Trigger::Point, &[])])?;
        let message = say(always(), Level::Output, vec![whole(&late)]);
        c.say(0, &Message { changes_only: true, ..message })
    });
    let mut run = started(&model);
    run.advance(1.0).unwrap();
    assert_eq!(texts(&run), ["0", "1"]);
}

#[test]
fn a_fatal_message_fails_the_run_and_stays() {
    let model = single(|c| {
        c.clause(&[(Trigger::Timer(seconds(0.5), None), &[])])?;
        c.say(0, &say(always(), Level::Fatal, vec![text("too hot")]))
    });
    let mut run = started(&model);
    for _ in 0..2 {
        let errors = run.advance(1.0).unwrap_err();
        assert_eq!(errors[0].code.as_deref(), Some("stopped-by-model"));
        assert!(errors[0].to_string().contains("too hot"), "{}", errors[0]);
    }
    assert_eq!((run.time(), texts(&run)), (0.5, vec!["too hot"]));
}

#[test]
fn a_message_can_stop_the_run() {
    let stopping = |stop| {
        single(|c| {
            c.clause(&[(Trigger::Point, &[])])?;
            let message = say(after(0.5), Level::Output, Vec::new());
            c.say(0, &Message { stop: Some(stop), ..message })?;
            c.clause(&[(Trigger::End, &[])])?;
            c.say(0, &say(always(), Level::Output, vec![text("end")]))
        })
    };
    let mut run = started(&stopping(Stop::Finish));
    assert_eq!(run.advance(1.0).unwrap(), Progress::Finished);
    assert!((0.5..1.0).contains(&run.time()));
    assert_eq!(texts(&run), ["end"]);
    let mut run = started(&stopping(Stop::Pause));
    assert_eq!(run.advance(1.0).unwrap(), Progress::Paused);
    assert_eq!(texts(&run), [""; 0]);
}

/// The largest value so far. After each solution it is the new one, which
/// changes nothing, so the integration goes on with long steps.
#[test]
fn a_latch_does_not_restart_the_integration() {
    let model = single(|c| {
        let x = c.variable("x", "1")?;
        c.initial(&x, 0.0, rustscape_ir::Priority::High)?;
        c.equation(x.der(), (1.0 - &x) / seconds(1.0))?;
        let held = c.discrete("held", "1", 0.0)?;
        let above = x.combine(BinaryOp::Greater, &held).apply(rustscape_ir::UnaryOp::Quiet);
        let largest = c.variable("largest", "1")?;
        let now = above.select(&x, &held);
        c.equation(&largest, &now)?;
        c.clause(&[(Trigger::Point, &[(&held, now)])])
    });
    let mut run = simulator(&model, tight(1e-6));
    run.advance(5.0).unwrap();
    close(run.value("largest").unwrap(), 1.0 - (-5.0_f64).exp(), 1e-5);
    let counts = run.statistics();
    assert!(counts.events <= 2 && counts.steps < 200, "{counts:?}");
}
