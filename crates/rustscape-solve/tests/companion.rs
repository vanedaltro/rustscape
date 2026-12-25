//! Things that move along with a run.
#![allow(clippy::unwrap_used)]

mod common;

use std::sync::{Arc, Mutex};

use common::{close, compiled, single, text};
use rustscape_ir::{Diagnostic, Expr, Level, Priority, Stop, UnaryOp};
use rustscape_solve::{Companion, ModelMessage, Place, Progress, Read, Said, Settings, Simulator};

/// Writes down what it is told, and lets no step pass a multiple of 0.3 s.
#[derive(Default)]
struct Diary(Mutex<Vec<f64>>);

impl Companion for Diary {
    fn begin(&self) {
        self.0.lock().unwrap().clear();
    }

    fn mark(&self) -> Place {
        Arc::new(self.0.lock().unwrap().len())
    }

    fn rewind(&self, place: &Place) -> Result<(), Diagnostic> {
        let count = *place.downcast_ref::<usize>().unwrap();
        let mut own = self.0.lock().unwrap();
        if count > own.len() {
            return Err(Diagnostic::error("test", "there is no such place"));
        }
        own.truncate(count);
        Ok(())
    }

    fn horizon(&self, time: f64, _read: Read<'_>) -> Result<f64, Diagnostic> {
        Ok((1..20).map(|k| f64::from(k) * 0.3).find(|own| *own > time + 1e-9).unwrap())
    }

    fn accept(&self, time: f64, read: Read<'_>) -> Result<bool, Diagnostic> {
        assert!(read("absent").is_nan());
        // The values are those at the end of the step: x = e^-t.
        close(read("x"), (-time).exp(), 1e-4);
        self.0.lock().unwrap().push(time);
        if time > 2.0 {
            return Err(Diagnostic::error("test", "enough"));
        }
        Ok(false)
    }
}

fn run() -> (Simulator, Arc<Diary>) {
    let model = single(|c| {
        let x = c.variable("x", "1")?;
        c.initial(&x, 1.0, Priority::High)?;
        c.equation(x.der() * Expr::quantity(1.0, "s"), 0.0 - x)
    });
    let diary = Arc::new(Diary::default());
    let mut run = Simulator::new(compiled(&model), Settings::default()).unwrap();
    run.set_companion(Arc::clone(&diary) as Arc<dyn Companion>);
    (run, diary)
}

#[test]
fn a_companion_hears_of_every_step_once_and_can_limit_it() {
    let (mut run, diary) = run();
    run.advance(1.0).unwrap();
    let times = diary.0.lock().unwrap().clone();
    let later: Vec<f64> = times.iter().copied().filter(|time| *time > 0.0).collect();
    assert!(later.windows(2).all(|pair| pair[0] < pair[1]), "{times:?}");
    for time in [0.3, 0.6, 0.9, 1.0] {
        assert!(later.iter().any(|own| (own - time).abs() < 1e-12), "{time}: {times:?}");
    }
}

#[test]
fn a_companion_returns_with_the_run() {
    let (mut run, diary) = run();
    run.advance(0.5).unwrap();
    let snapshot = run.snapshot();
    let before = diary.0.lock().unwrap().clone();
    run.advance(1.0).unwrap();
    assert!(diary.0.lock().unwrap().len() > before.len());
    run.restore(&snapshot).unwrap();
    assert_eq!(*diary.0.lock().unwrap(), before);
    // Its errors are those of the run.
    diary.0.lock().unwrap().clear();
    assert!(text(&run.restore(&snapshot).unwrap_err()).contains("no such place"));
}

#[test]
fn a_companion_can_end_a_run() {
    let (mut run, _) = run();
    assert!(text(&run.advance(3.0).unwrap_err()).contains("enough"));
    assert!(run.time() <= 2.1 + 1e-9);
}

/// Asks for an event after every step.
struct Eager(Mutex<usize>);

impl Companion for Eager {
    fn begin(&self) {}

    fn horizon(&self, _time: f64, _read: Read<'_>) -> Result<f64, Diagnostic> {
        Ok(f64::INFINITY)
    }

    fn mark(&self) -> Place {
        Arc::new(())
    }

    fn rewind(&self, _place: &Place) -> Result<(), Diagnostic> {
        Ok(())
    }

    fn accept(&self, _time: f64, _read: Read<'_>) -> Result<bool, Diagnostic> {
        *self.0.lock().unwrap() += 1;
        if *self.0.lock().unwrap() > 3000 {
            return Err(Diagnostic::error("test", "too many steps"));
        }
        Ok(true)
    }
}

/// If each step after an event began with a part of the rest, the end would
/// never be reached.
#[test]
fn an_event_after_every_step_does_not_stop_a_run() {
    let (mut run, _) = run();
    let eager = Arc::new(Eager(Mutex::new(0)));
    run.set_companion(Arc::clone(&eager) as Arc<dyn Companion>);
    run.advance(1.0).unwrap();
    close(run.time(), 1.0, 0.0);
    close(run.value("x").unwrap(), (-1.0_f64).exp(), 1e-2);
    assert!(*eager.0.lock().unwrap() > 10);
}

/// Says something at the start and after each step, and wants to end the run
/// after a time.
struct Speaker {
    name: &'static str,
    end: f64,
    said: Mutex<Said>,
}

impl Speaker {
    fn new(name: &'static str, end: f64) -> Arc<Self> {
        Arc::new(Self { name, end, said: Mutex::default() })
    }

    fn say(&self, time: f64, what: &str) {
        let text = format!("{} {what}", self.name);
        let origin = rustscape_ir::Origin::Source { file: "speaker".into(), line: 1, column: 1 };
        let message = ModelMessage { time, level: Level::Info, text, origin };
        self.said.lock().unwrap().messages.push(message);
    }
}

impl Companion for Speaker {
    fn begin(&self) {}

    fn horizon(&self, _time: f64, _read: Read<'_>) -> Result<f64, Diagnostic> {
        Ok(self.end)
    }

    fn mark(&self) -> Place {
        Arc::new(self.name)
    }

    fn rewind(&self, place: &Place) -> Result<(), Diagnostic> {
        assert_eq!(*place.downcast_ref::<&str>().unwrap(), self.name);
        Ok(())
    }

    fn accept(&self, time: f64, _read: Read<'_>) -> Result<bool, Diagnostic> {
        if time >= self.end {
            self.say(time, "ends");
            self.said.lock().unwrap().stop = Some(Stop::Finish);
        }
        Ok(false)
    }

    fn started(&self, time: f64, read: Read<'_>) -> Result<(), Diagnostic> {
        close(read("x"), 1.0, 1e-9);
        self.say(time, "starts");
        Ok(())
    }

    fn said(&self) -> Said {
        std::mem::take(&mut self.said.lock().unwrap())
    }
}

#[test]
fn companions_can_speak_and_end_a_run_beside_each_other() {
    let (mut run, diary) = run();
    run.add_companion(Speaker::new("one", 0.5));
    run.add_companion(Speaker::new("two", 9.0));
    run.advance(0.1).unwrap();
    let snapshot = run.snapshot();
    let before = diary.0.lock().unwrap().len();
    assert_eq!(run.advance(1.0).unwrap(), Progress::Finished);
    close(run.time(), 0.5, 1e-9);
    let texts: Vec<_> = run.take_messages().into_iter().map(|own| (own.text, own.time)).collect();
    let expected = [("one starts", 0.0), ("two starts", 0.0), ("one ends", 0.5)];
    assert_eq!(texts, expected.map(|(text, time)| (text.to_owned(), time)));
    // Each returns to a place of its own.
    run.restore(&snapshot).unwrap();
    assert_eq!(diary.0.lock().unwrap().len(), before);
}

/// Has events at given times, and notes when it hears of each.
struct Agenda {
    events: Vec<f64>,
    heard: Mutex<Vec<f64>>,
}

impl Companion for Agenda {
    fn begin(&self) {
        self.heard.lock().unwrap().clear();
    }

    fn mark(&self) -> Place {
        Arc::new(self.heard.lock().unwrap().len())
    }

    fn rewind(&self, place: &Place) -> Result<(), Diagnostic> {
        self.heard.lock().unwrap().truncate(*place.downcast_ref::<usize>().unwrap());
        Ok(())
    }

    fn horizon(&self, _time: f64, _read: Read<'_>) -> Result<f64, Diagnostic> {
        let next = self.heard.lock().unwrap().len();
        Ok(self.events.get(next).copied().unwrap_or(f64::INFINITY))
    }

    fn accept(&self, time: f64, _read: Read<'_>) -> Result<bool, Diagnostic> {
        let mut heard = self.heard.lock().unwrap();
        let before = heard.len();
        while self.events.get(heard.len()).is_some_and(|event| *event <= time) {
            heard.push(time);
        }
        Ok(heard.len() > before)
    }
}

/// Late in a run, neighbouring numbers for the time are far apart. Events at
/// such neighbours are heard one after the other, also where an advance ends.
#[test]
fn events_that_are_one_digit_apart_all_happen() {
    let later = |time: f64, digits: u32| (0..digits).fold(time, |time, _| time.next_up());
    for begin in [0.7_f64, 100.0, 12_345.678] {
        for digits in [1, 2, 3, 5, 9, 17, 40] {
            let events: Vec<f64> = (0..5).map(|k| later(begin, k * digits)).collect();
            let agenda = Arc::new(Agenda { events: events.clone(), heard: Mutex::default() });
            let model = single(|c| {
                let x = c.variable("x", "1")?;
                c.initial(&x, 0.0, Priority::High)?;
                let wave = (Expr::time() / Expr::quantity(begin, "s")).apply(UnaryOp::Sin);
                c.equation(x.der() * Expr::quantity(begin, "s"), wave - x)
            });
            let mut run = Simulator::new(compiled(&model), Settings::default()).unwrap();
            run.set_companion(Arc::clone(&agenda) as Arc<dyn Companion>);
            run.advance(events[3]).unwrap();
            assert_eq!(*agenda.heard.lock().unwrap(), events[..4], "{digits} digits at {begin}");
            run.advance(1.5 * begin).unwrap();
            assert_eq!(*agenda.heard.lock().unwrap(), events, "{digits} digits at {begin}");
            // x' = sin t - x has the solution (sin t - cos t + e^-t)/2.
            let expected = f64::midpoint(1.5_f64.sin() - 1.5_f64.cos(), (-1.5_f64).exp());
            close(run.value("x").unwrap(), expected, 1e-4);
            assert!(run.statistics().steps < 500, "{}", run.statistics().steps);
        }
    }
}

/// Nothing happens in it, and it may or may not be able to end a run.
struct Idle(bool);

impl Companion for Idle {
    fn begin(&self) {}

    fn mark(&self) -> Place {
        Arc::new(())
    }

    fn rewind(&self, _place: &Place) -> Result<(), Diagnostic> {
        Ok(())
    }

    fn horizon(&self, _time: f64, _read: Read<'_>) -> Result<f64, Diagnostic> {
        Ok(f64::INFINITY)
    }

    fn accept(&self, _time: f64, _read: Read<'_>) -> Result<bool, Diagnostic> {
        Ok(false)
    }

    fn can_stop(&self) -> bool {
        self.0
    }
}

/// 1e13 steps and more would be needed. That is a mistake only if nothing can
/// end the run before, as a companion can and one that measures cannot.
#[test]
fn endless_short_steps_are_named_beside_a_companion_that_cannot_end_them() {
    let run = |companions: &[bool]| {
        let model = single(|c| {
            let x = c.variable("x", "1")?;
            c.initial(&x, 0.0, Priority::High)?;
            let wave = (Expr::time() / Expr::quantity(1e-14, "s")).apply(UnaryOp::Sin);
            c.equation(x.der() * Expr::quantity(1e-14, "s"), wave)
        });
        let mut run = Simulator::new(compiled(&model), Settings::default()).unwrap();
        run.set_tally(1, Arc::new(|_, _| ()));
        for can_stop in companions {
            run.add_companion(Arc::new(Idle(*can_stop)));
        }
        let mut steps = 0;
        let mut stop = |_: &mut rustscape_solve::Trace| {
            steps += 1;
            if steps < 400_000 { Ok(()) } else { Err(vec![Diagnostic::error("test", "enough")]) }
        };
        run.advance_with(1.0, &mut stop).unwrap_err()[0].code.clone().unwrap()
    };
    assert_eq!(run(&[]), "too-many-steps");
    assert_eq!(run(&[false]), "too-many-steps");
    assert_eq!(run(&[false, false]), "too-many-steps");
    assert_eq!(run(&[false, true]), "test");
}
