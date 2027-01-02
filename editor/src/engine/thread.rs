//! The engine in a thread of the desktop program.

use std::any::Any;
use std::collections::HashSet;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::time::{Duration, Instant};

use futures::channel::mpsc::UnboundedSender;
use rustscape_web::Engine as Core;
use serde::Deserialize;
use serde_json::{Value, json};

use super::packages::{PACKAGES, Package, needed};
use super::{Engine, Event, Message, Opened, Part, Plan, Results, Shown, Trouble, Wish, reason};

/// Seconds that the engine works before it says how far it is.
const PART: f64 = 0.04;
/// Seconds between two looks at the curves of a run that goes on.
const CURVES: f64 = 0.1;
/// The longest time that a paused run does not look whether it should end.
const NAP: Duration = Duration::from_millis(50);
/// Bytes for the calls of the thread. Models with many levels need more than
/// a thread has usually.
const STACK: usize = 64 << 20;
/// The most bytes for the results of a run, which are kept in memory. A run
/// that somebody forgets would otherwise take all of the computer.
const MEMORY: usize = 1 << 30;

enum Task {
    File(String, Option<Arc<[u8]>>),
    /// A plan, and where wishes about its run arrive.
    Run(Box<Plan>, Receiver<Wish>),
    Column(usize),
    Table,
    Scene,
    /// The number of a question, its request, and whether it needs packages.
    Ask(u64, String, bool),
    #[cfg(test)]
    End,
}

#[cfg(test)]
thread_local! {
    /// The engines that this test has started.
    static STARTED: std::cell::RefCell<Vec<(Sender<Task>, Arc<AtomicBool>)>> = const { std::cell::RefCell::new(Vec::new()) };
}

/// Ends all engines that this test has started, also those of windows that are still there.
/// Each has a library of its own, and together those of all tests would need more memory
/// than many computers have.
#[cfg(test)]
pub fn end_all() {
    for (tasks, stopped) in STARTED.take() {
        stopped.store(true, Ordering::Relaxed);
        let _ = tasks.send(Task::End);
    }
}

/// A thread with the engine.
pub struct Thread {
    tasks: Sender<Task>,
    /// The wishes about the last run.
    wishes: Option<Sender<Wish>>,
    stopped: Arc<AtomicBool>,
    /// Ends a test, which hears nothing else before its end.
    end_tests: Box<dyn Fn()>,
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
    moves: bool,
    /// Seconds in which there is nothing to do, for a run with a pace.
    #[serde(default)]
    wait: Option<f64>,
    /// The newest picture, in JSON.
    #[serde(default)]
    picture: Option<String>,
    #[serde(default)]
    messages: Vec<Message>,
}

/// What the window has of a run that goes on. The worker of the page does the
/// same in `site/run/worker.js`.
struct Live {
    begin: Instant,
    moves: bool,
    /// Whether the window knows what there is to see.
    open: bool,
    /// Whether it has the last picture. The run never waits for it.
    free: bool,
    /// The columns that have a curve, with the count of values that are sent.
    sent: Vec<(usize, usize)>,
    /// When curves were sent, in seconds since the begin. Without a time there
    /// are some that also a paused run has to show.
    last: Option<f64>,
}

/// The answer to a wish for a scene.
#[derive(Default, Deserialize)]
#[serde(default)]
struct Scene {
    motion: Option<String>,
    messages: Vec<Message>,
}

struct Desk {
    core: Core,
    loaded: HashSet<&'static str>,
    events: UnboundedSender<Event>,
    stopped: Arc<AtomicBool>,
    /// The most bytes for the results of a run.
    memory: usize,
}

impl Desk {
    /// What the run has given up to now.
    fn results(&mut self) -> Result<Results, String> {
        serde_json::from_slice(&self.ask(&json!({"do": "results"})))
            .map_err(|problem| problem.to_string())
    }

    fn ask(&mut self, request: &Value) -> Vec<u8> {
        self.core.answer(request.to_string().as_bytes())
    }

    fn read(&mut self, request: &Value) -> Result<Answer, String> {
        serde_json::from_slice(&self.ask(request)).map_err(|problem| problem.to_string())
    }

    /// Gives packages to the engine, unless it has them.
    fn load(&mut self, packages: impl IntoIterator<Item = &'static Package>) {
        for own in packages {
            if self.loaded.insert(own.name) {
                let files: serde_json::Map<_, _> = own
                    .files
                    .iter()
                    .map(|(path, text)| ((*path).to_owned(), json!(text)))
                    .collect();
                self.ask(&json!({"do": "package", "name": own.name, "files": files}));
            }
        }
    }

    /// Does what somebody wants of the run.
    fn hear(&mut self, live: &mut Live, wish: &Wish) -> Result<(), String> {
        let mut steer = match wish {
            Wish::Seen(_) => {
                live.free = true;
                return Ok(());
            }
            Wish::Curves(all) => {
                let sent = |index: &usize| {
                    let own = live.sent.iter().find(|own| own.0 == *index);
                    own.copied().unwrap_or((*index, 0))
                };
                live.sent = [0].iter().chain(all).map(sent).collect();
                live.last = None;
                return Ok(());
            }
            other => json!(other),
        };
        steer["do"] = json!("steer");
        let answer = self.read(&steer)?;
        if !answer.ok {
            let _ = self.events.unbounded_send(Event::Refused { messages: answer.messages });
        }
        Ok(())
    }

    /// Shows a run that goes on.
    fn show(&mut self, live: &mut Live, picture: Option<String>) -> Result<(), String> {
        if picture.is_none() && !(live.open && live.last.is_none()) {
            return Ok(());
        }
        if !live.open {
            let opened: Opened = serde_json::from_slice(&self.ask(&json!({"do": "open"})))
                .map_err(|problem| problem.to_string())?;
            let _ =
                self.events.unbounded_send(Event::Opened(Opened { moves: live.moves, ..opened }));
            live.open = true;
        }
        let picture: Option<super::Picture> =
            picture.and_then(|own| serde_json::from_str(&own).ok());
        let now = live.begin.elapsed().as_secs_f64();
        let mut parts = Vec::new();
        let rests = picture.as_ref().is_some_and(|own| own.state != "running");
        if rests || live.last.is_none_or(|own| now - own >= CURVES) {
            live.last = Some(now);
            for (index, from) in &mut live.sent {
                let values = self.core.tail(*index, *from).unwrap_or_default();
                let count = values.len();
                parts.push(Part { index: *index, from: *from, values });
                *from += count;
            }
        }
        live.free &= picture.is_none();
        let _ = self.events.unbounded_send(Event::Picture(Shown { picture, parts }));
        Ok(())
    }

    /// Runs a model in parts, so that it can be stopped between them. Where a
    /// part ends has no influence on the results.
    fn run(&mut self, plan: &Plan, wishes: &Receiver<Wish>) -> Result<Event, String> {
        for text in plan.model.files.values().chain([&plan.model.text]) {
            self.load(needed(text));
        }
        let _ = self.events.unbounded_send(Event::Begun);
        let begin = Instant::now();
        let mut start = json!(plan);
        start["do"] = json!("start");
        let started = self.read(&start)?;
        if !started.ok {
            return Ok(Event::Failed { messages: started.messages });
        }
        let mut steps = 10_u32;
        // Bytes of a row, and steps since rows were counted.
        let row = 8 * (self.results()?.columns.len() + 1);
        let mut since = 0_usize;
        let mut live = Live {
            begin,
            moves: started.moves,
            open: false,
            free: true,
            sent: vec![(0, 0)],
            last: None,
        };
        let (part, why) = loop {
            while let Ok(wish) = wishes.try_recv() {
                self.hear(&mut live, &wish)?;
            }
            let before = Instant::now();
            let now = begin.elapsed().as_secs_f64();
            let request = json!({"do": "advance", "steps": steps, "now": now, "look": live.free});
            let mut part = self.read(&request)?;
            let took = before.elapsed().as_secs_f64();
            #[expect(clippy::cast_possible_truncation, clippy::cast_sign_loss, reason = "in range")]
            let next = (f64::from(steps) * (PART / took.max(1e-3)).min(4.0)).clamp(1.0, 1e6) as u32;
            since = since.saturating_add(usize::try_from(steps).unwrap_or(usize::MAX));
            // A part that ended early says nothing about the time for its steps.
            if part.wait.is_none() {
                steps = next;
            }
            if !part.ok || part.done {
                break (part, None);
            }
            if self.stopped.load(Ordering::Relaxed) {
                break (part, Some("asked"));
            }
            // Counting asks for more than the count, so it is not done each time.
            if since.saturating_mul(row) > self.memory / 16 {
                since = 0;
                if self.results()?.rows.saturating_mul(row) > self.memory {
                    break (part, Some("memory"));
                }
            }
            if let Some(time) = part.time {
                let _ = self.events.unbounded_send(Event::Progress { time, stop: started.stop });
            }
            // The last picture comes with the results.
            self.show(&mut live, part.picture.take())?;
            if let Some(wait) = part.wait {
                let wait = Duration::try_from_secs_f64(wait).unwrap_or(NAP).min(NAP);
                if let Ok(wish) = wishes.recv_timeout(wait) {
                    self.hear(&mut live, &wish)?;
                }
            }
        };
        let mut results = self.results()?;
        for own in started.messages.into_iter().chain(part.messages) {
            if !results.messages.contains(&own) {
                results.messages.push(own);
            }
        }
        results.moves = started.moves;
        results.failed = !part.ok;
        results.why = why.map(str::to_owned);
        results.took = begin.elapsed().as_secs_f64();
        Ok(Event::Results(results))
    }

    /// Does a task. Only a file has no answer.
    fn work(&mut self, task: &Task) -> Option<Event> {
        Some(match task {
            Task::File(path, bytes) => {
                self.core.file(path, bytes.as_ref().map(|own| own.to_vec()));
                return None;
            }
            Task::Run(plan, wishes) => self
                .run(plan, wishes)
                .unwrap_or_else(|text| Event::Broken(Trouble { text, ..Trouble::default() })),
            Task::Column(index) => Event::Column {
                index: *index,
                values: self.core.column(*index).unwrap_or_default(),
            },
            Task::Table => {
                let table = self.ask(&json!({"do": "table"}));
                // The answer is JSON if there is no table.
                Event::Table(if table.starts_with(b"{") { Vec::new() } else { table })
            }
            Task::Scene => {
                let answer = self.ask(&json!({"do": "scene"}));
                let answer: Scene = serde_json::from_slice(&answer).unwrap_or_default();
                Event::Scene(answer.motion.ok_or_else(|| reason(answer.messages)))
            }
            #[cfg(test)]
            Task::End => return None,
            Task::Ask(number, request, packages) => {
                // Somebody who writes wants to see also what the text does not use yet.
                if *packages {
                    self.load(PACKAGES);
                }
                let answer = self.core.answer(request.as_bytes());
                Event::Answer {
                    number: *number,
                    text: String::from_utf8_lossy(&answer).into_owned(),
                }
            }
        })
    }

    fn serve(mut self, tasks: &Receiver<Task>) {
        while let Ok(task) = tasks.recv() {
            #[cfg(test)]
            if matches!(task, Task::End) {
                return;
            }
            let event = catch_unwind(AssertUnwindSafe(|| self.work(&task)));
            let broken = event.is_err();
            let event = event.unwrap_or_else(|panic| {
                let text = format!("The engine has ended: {}", said(&*panic));
                Some(Event::Broken(Trouble { ended: true, text, ..Trouble::default() }))
            });
            let Some(event) = event else { continue };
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
        let mut core = Core::new();
        let end_tests = Box::new(core.end_of_tests());
        let desk =
            Desk { core, loaded: HashSet::new(), events, stopped: stopped.clone(), memory: MEMORY };
        let thread = std::thread::Builder::new().name("engine".to_owned()).stack_size(STACK);
        if let Err(problem) = thread.spawn(move || desk.serve(&received)) {
            let text = format!("The engine could not be started: {problem}");
            let trouble = Trouble { ended: true, text, ..Trouble::default() };
            let _ = failed.unbounded_send(Event::Broken(trouble));
        }
        #[cfg(test)]
        STARTED.with_borrow_mut(|own| own.push((tasks.clone(), stopped.clone())));
        Self { tasks, wishes: None, stopped, end_tests }
    }
}

impl Engine for Thread {
    fn file(&mut self, path: String, bytes: Option<Arc<[u8]>>) {
        let _ = self.tasks.send(Task::File(path, bytes));
    }

    fn run(&mut self, plan: Plan) {
        self.stopped.store(false, Ordering::Relaxed);
        // Those about the last run, which came too late, are gone with this.
        let (wishes, wanted) = channel();
        self.wishes = Some(wishes);
        let _ = self.tasks.send(Task::Run(Box::new(plan), wanted));
    }

    fn stop(&mut self) {
        self.stopped.store(true, Ordering::Relaxed);
    }

    fn wish(&mut self, wish: Wish) {
        if let Some(own) = &self.wishes {
            let _ = own.send(wish);
        }
    }

    fn column(&mut self, index: usize) {
        let _ = self.tasks.send(Task::Column(index));
    }

    fn table(&mut self) {
        let _ = self.tasks.send(Task::Table);
    }

    fn scene(&mut self) {
        let _ = self.tasks.send(Task::Scene);
    }

    fn ask(&mut self, number: u64, request: String, packages: bool) {
        let _ = self.tasks.send(Task::Ask(number, request, packages));
    }
}

impl Drop for Thread {
    fn drop(&mut self) {
        // It ends after the present part, since nobody sends tasks any more.
        self.stopped.store(true, Ordering::Relaxed);
        (self.end_tests)();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::Model;
    use crate::engine::start;
    use futures::StreamExt as _;
    use futures::executor::{BlockingStream, block_on_stream};

    fn model(text: &str) -> Model {
        Model { text: text.to_owned(), ..Model::default() }
    }

    fn run(
        text: &str,
        stop: &str,
    ) -> (Box<dyn Engine>, Vec<Event>, BlockingStream<impl futures::Stream<Item = Event>>) {
        let (mut engine, events) = start(crate::engine::Kind::Usual);
        engine.run(Plan { model: model(text), stop: stop.to_owned(), ..Plan::default() });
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
        let (mut engine, heard, mut events) = run(crate::work::FIRST, crate::work::STOP);
        assert_eq!(heard.first(), Some(&Event::Begun));
        let Some(Event::Results(results)) = heard.last() else { panic!("{heard:?}") };
        assert!(!results.failed && results.why.is_none(), "{results:?}");
        for name in crate::work::SHOWN {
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
        assert_eq!(messages[0].places.first().map(|own| own.line), Some(6));
    }

    #[test]
    fn a_model_of_a_package_runs() {
        let text = include_str!("../../../packs/electrical/examples/synchronous_buck.scape");
        let (_engine, heard, _) = run(text, "0.1 ms");
        assert!(matches!(heard.last(), Some(Event::Results(own)) if !own.failed), "{heard:?}");
    }

    const ENDLESS: &str = "component endless\n variables\n \
        x = {value = 1, priority = priority.high};\n y = {value = 0, priority = priority.high};\n \
        end\n equations\n der(x) == {1e4, '1/s'}*y;\n der(y) == -{1e4, '1/s'}*x;\n end\nend\n";

    #[test]
    fn a_run_ends_before_its_results_fill_the_memory() {
        let (events, _heard) = futures::channel::mpsc::unbounded();
        let mut desk = Desk {
            core: Core::new(),
            loaded: HashSet::new(),
            events,
            stopped: Arc::default(),
            memory: 1 << 20,
        };
        // It has an end, so that the test ends without the limit too.
        let plan = Plan { model: model(ENDLESS), stop: "2 s".to_owned(), ..Plan::default() };
        let Ok(Event::Results(results)) = desk.run(&plan, &channel().1) else { panic!() };
        assert_eq!(results.why.as_deref(), Some("memory"));
        assert!(results.time < 2.0 && results.rows * 24 > 1 << 20, "{results:?}");
    }

    #[test]
    fn a_long_run_can_be_stopped() {
        let (mut engine, events) = start(crate::engine::Kind::Usual);
        let stop = "1e6 s".to_owned();
        engine.run(Plan { model: model(ENDLESS), stop, ..Plan::default() });
        let mut events = block_on_stream(events);
        let run = events.by_ref().find(|own| matches!(own, Event::Progress { .. }));
        assert!(run.is_some());
        engine.stop();
        let end = events.find(|own| !matches!(own, Event::Progress { .. }));
        let Some(Event::Results(results)) = end else { panic!("{end:?}") };
        assert_eq!(results.why.as_deref(), Some("asked"));
    }
}
