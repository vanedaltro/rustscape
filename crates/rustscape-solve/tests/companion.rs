//! Things that move along with a run.
#![allow(clippy::unwrap_used)]

mod common;

use std::sync::{Arc, Mutex};

use common::{close, compiled, single, text};
use rustscape_ir::{Diagnostic, Expr, Priority};
use rustscape_solve::{Companion, Place, Read, Settings, Simulator};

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
