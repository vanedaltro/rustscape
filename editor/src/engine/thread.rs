//! The engine in a thread of the desktop program.

use std::any::Any;
use std::collections::HashSet;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::time::Instant;

use futures::channel::mpsc::UnboundedSender;
use rustscape_web::Engine as Core;
use serde::Deserialize;
use serde_json::{Value, json};

use super::packages::needed;
use super::{Engine, Event, Message, Plan, Results};

/// Seconds that the engine works before it says how far it is.
const PART: f64 = 0.04;
/// Bytes for the calls of the thread. Models with many levels need more than
/// a thread has usually.
const STACK: usize = 64 << 20;

enum Task {
    Run(Plan),
    Column(usize),
}

/// A thread with the engine.
pub struct Thread {
    tasks: Sender<Task>,
    stopped: Arc<AtomicBool>,
}

/// The parts of answers that decide how a run goes on.
#[derive(Deserialize)]
struct Answer {
    ok: bool,
    #[serde(default)]
    done: bool,
    /// Without a time if a run did not begin.
    #[serde(default)]
    time: Option<f64>,
    #[serde(default)]
    stop: f64,
    #[serde(default)]
    messages: Vec<Message>,
}

struct Desk {
    core: Core,
    loaded: HashSet<&'static str>,
    events: UnboundedSender<Event>,
    stopped: Arc<AtomicBool>,
}

impl Desk {
    fn ask(&mut self, request: &Value) -> Vec<u8> {
        self.core.answer(request.to_string().as_bytes())
    }

    fn read(&mut self, request: &Value) -> Result<Answer, String> {
        serde_json::from_slice(&self.ask(request)).map_err(|problem| problem.to_string())
    }

    /// Runs a model in parts, so that it can be stopped between them. Where a
    /// part ends has no influence on the results.
    fn run(&mut self, plan: &Plan) -> Result<Event, String> {
        for own in needed(&plan.text) {
            if self.loaded.insert(own.name) {
                let files: serde_json::Map<_, _> = own
                    .files
                    .iter()
                    .map(|(path, text)| ((*path).to_owned(), json!(text)))
                    .collect();
                self.ask(&json!({"do": "package", "name": own.name, "files": files}));
            }
        }
        let _ = self.events.unbounded_send(Event::Begun);
        let begin = Instant::now();
        let started = self.read(&json!({"do": "start", "text": plan.text, "stop": plan.stop}))?;
        if !started.ok {
            return Ok(Event::Failed { messages: started.messages });
        }
        let mut steps = 10_u32;
        let (part, asked) = loop {
            let before = Instant::now();
            let part = self.read(&json!({"do": "advance", "steps": steps}))?;
            let took = before.elapsed().as_secs_f64();
            #[expect(clippy::cast_possible_truncation, clippy::cast_sign_loss, reason = "in range")]
            let next = (f64::from(steps) * (PART / took.max(1e-3)).min(4.0)).clamp(1.0, 1e6) as u32;
            steps = next;
            let asked = self.stopped.load(Ordering::Relaxed);
            if !part.ok || part.done || asked {
                break (part, asked);
            }
            if let Some(time) = part.time {
                let _ = self.events.unbounded_send(Event::Progress { time, stop: started.stop });
            }
        };
        let mut results: Results = serde_json::from_slice(&self.ask(&json!({"do": "results"})))
            .map_err(|problem| problem.to_string())?;
        for own in started.messages.into_iter().chain(part.messages) {
            if !results.messages.contains(&own) {
                results.messages.push(own);
            }
        }
        results.failed = !part.ok;
        results.why = (asked && part.ok && !part.done).then(|| "asked".to_owned());
        results.took = begin.elapsed().as_secs_f64();
        Ok(Event::Results(results))
    }

    fn work(&mut self, task: &Task) -> Event {
        match task {
            Task::Run(plan) => self.run(plan).unwrap_or_else(|text| Event::Broken {
                ended: false,
                full: false,
                text,
            }),
            Task::Column(index) => Event::Column {
                index: *index,
                values: self.core.column(*index).unwrap_or_default(),
            },
        }
    }

    fn serve(mut self, tasks: &Receiver<Task>) {
        while let Ok(task) = tasks.recv() {
            let event = catch_unwind(AssertUnwindSafe(|| self.work(&task)));
            let broken = event.is_err();
            let event = event.unwrap_or_else(|panic| Event::Broken {
                ended: true,
                full: false,
                text: said(&*panic),
            });
            if self.events.unbounded_send(event).is_err() || broken {
                return;
            }
        }
    }
}

/// What a panic said.
fn said(panic: &(dyn Any + Send)) -> String {
    let text = panic.downcast_ref::<String>().map(String::as_str);
    text.or_else(|| panic.downcast_ref::<&str>().copied())
        .unwrap_or("no reason is known")
        .to_owned()
}

impl Thread {
    /// Starts a thread whose messages go to `events`.
    pub fn start(events: UnboundedSender<Event>) -> Self {
        let (tasks, received) = channel();
        let stopped = Arc::new(AtomicBool::new(false));
        let failed = events.clone();
        let desk =
            Desk { core: Core::new(), loaded: HashSet::new(), events, stopped: stopped.clone() };
        let thread = std::thread::Builder::new().name("engine".to_owned()).stack_size(STACK);
        if let Err(problem) = thread.spawn(move || desk.serve(&received)) {
            let text = format!("The engine could not be started: {problem}");
            let _ = failed.unbounded_send(Event::Broken { ended: true, full: false, text });
        }
        Self { tasks, stopped }
    }
}

impl Engine for Thread {
    fn run(&mut self, plan: Plan) {
        self.stopped.store(false, Ordering::Relaxed);
        let _ = self.tasks.send(Task::Run(plan));
    }

    fn stop(&mut self) {
        self.stopped.store(true, Ordering::Relaxed);
    }

    fn column(&mut self, index: usize) {
        let _ = self.tasks.send(Task::Column(index));
    }
}

impl Drop for Thread {
    fn drop(&mut self) {
        // It ends after the present part, since nobody sends tasks any more.
        self.stopped.store(true, Ordering::Relaxed);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::start;
    use futures::StreamExt as _;
    use futures::executor::{BlockingStream, block_on_stream};

    fn run(
        text: &str,
        stop: &str,
    ) -> (Box<dyn Engine>, Vec<Event>, BlockingStream<impl futures::Stream<Item = Event>>) {
        let (mut engine, events) = start();
        engine.run(Plan { text: text.to_owned(), stop: stop.to_owned() });
        let mut events = block_on_stream(events.fuse());
        let mut heard = Vec::new();
        for event in events.by_ref() {
            let last = !matches!(event, Event::Begun | Event::Progress { .. });
            heard.push(event);
            if last {
                break;
            }
        }
        (engine, heard, events)
    }

    #[test]
    fn the_first_model_runs_and_has_columns() {
        let (mut engine, heard, mut events) = run(crate::window::FIRST, crate::window::STOP);
        assert_eq!(heard.first(), Some(&Event::Begun));
        let Some(Event::Results(results)) = heard.last() else { panic!("{heard:?}") };
        assert!(!results.failed && results.why.is_none(), "{results:?}");
        for name in crate::window::SHOWN {
            assert!(results.columns.iter().any(|own| own.name == name), "{name}");
        }
        engine.column(0);
        let Some(Event::Column { index: 0, values }) = events.next() else { panic!() };
        assert_eq!(values.len(), results.rows);
        assert_eq!(values.last(), Some(&results.time));
    }

    #[test]
    fn mistakes_have_a_place_in_the_text() {
        let text = "component wrong\n  variables\n    x = {1, 'm'};\n  end\n  equations\n    \
                    x == {2, 's'};\n  end\nend\n";
        let (_engine, heard, _) = run(text, "1 s");
        let Some(Event::Failed { messages }) = heard.last() else { panic!("{heard:?}") };
        assert_eq!(messages[0].place().map(|own| own.line), Some(6));
    }

    #[test]
    fn a_model_of_a_package_runs() {
        let text = include_str!("../../../packs/electrical/examples/synchronous_buck.scape");
        let (_engine, heard, _) = run(text, "0.1 ms");
        assert!(matches!(heard.last(), Some(Event::Results(own)) if !own.failed), "{heard:?}");
    }

    #[test]
    fn a_long_run_can_be_stopped() {
        let text = "component endless\n variables\n x = {value = 1, priority = priority.high};\n \
                    y = {value = 0, priority = priority.high};\n end\n equations\n \
                    der(x) == {1e4, '1/s'}*y;\n der(y) == -{1e4, '1/s'}*x;\n end\nend\n";
        let (mut engine, events) = start();
        engine.run(Plan { text: text.to_owned(), stop: "1e6 s".to_owned() });
        let mut events = block_on_stream(events);
        let run = events.by_ref().find(|own| matches!(own, Event::Progress { .. }));
        assert!(run.is_some());
        engine.stop();
        let end = events.find(|own| !matches!(own, Event::Progress { .. }));
        let Some(Event::Results(results)) = end else { panic!("{end:?}") };
        assert_eq!(results.why.as_deref(), Some("asked"));
    }
}
