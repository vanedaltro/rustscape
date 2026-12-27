//! A run of the model with an engine of its own, from its beginning to its
//! results.
//!
//! The window has two of them: one runs the model as it is, and the other one
//! with the faults that somebody has chosen. They do not wait for each other.

use std::time::Duration;

use futures::StreamExt as _;
use gpui::{Context, EventEmitter, SharedString, Task};

use crate::document::Shapes;
use crate::engine::{self, Engine, Event, Message, Plan, Results};
use crate::results::number;

/// How long a run may need to end by itself after it was stopped.
const PATIENCE: Duration = Duration::from_secs(3);

/// One of the two runs of a model.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Which {
    /// The model as it is in the text.
    Healthy,
    /// The model with the chosen faults.
    Faulty,
}

impl Which {
    /// Both, with the one first whose results the other one is compared with.
    pub const BOTH: [Self; 2] = [Self::Healthy, Self::Faulty];

    pub fn title(self) -> &'static str {
        match self {
            Self::Healthy => "Healthy",
            Self::Faulty => "With faults",
        }
    }
}

/// What a run gives.
#[derive(Clone, Debug)]
pub enum Gave {
    /// The model could not be run.
    Failed(Vec<Message>),
    Results(Box<Results>),
    /// The values of a column of the results.
    Column(usize, Vec<f64>),
    /// How the mechanisms move, or why this cannot be shown.
    Scene(Result<String, String>),
    /// The results as a file.
    Table(Vec<u8>),
    /// The engine has the last results no longer.
    Released,
}

/// What the engine is doing.
#[derive(Clone, Copy, Debug, PartialEq)]
enum State {
    Idle,
    /// It is loaded and compiles the model.
    Beginning,
    Running,
    Stopping,
}

/// An engine with its last run.
pub struct Runner {
    /// It starts with the first run and again after it had to be ended.
    engine: Option<Box<dyn Engine>>,
    /// The CAD files that it has.
    given: Shapes,
    listening: Task<()>,
    state: State,
    /// Whether the next run needs a new engine.
    heavy: bool,
    /// Counts the runs, so that an old wish to stop does not end a new one.
    run: usize,
    /// What was run last, if this gave whole results that are still there.
    ran: Option<Plan>,
    plan: Plan,
    said: SharedString,
    /// How much of the run is done, from 0 to 1.
    done: f32,
}

impl EventEmitter<Gave> for Runner {}

impl Default for Runner {
    fn default() -> Self {
        Self {
            engine: None,
            given: Shapes::default(),
            listening: Task::ready(()),
            state: State::Idle,
            heavy: false,
            run: 0,
            ran: None,
            plan: Plan::default(),
            said: "Ready".into(),
            done: 0.0,
        }
    }
}

impl Runner {
    /// How many runs there were.
    #[cfg(test)]
    pub fn count(&self) -> usize {
        self.run
    }

    /// Whether nothing runs.
    pub fn is_idle(&self) -> bool {
        self.state == State::Idle
    }

    /// Whether the run has heard that it should end.
    pub fn is_stopping(&self) -> bool {
        self.state == State::Stopping
    }

    /// How the run goes or how it ended, in words.
    pub fn said(&self) -> &SharedString {
        &self.said
    }

    /// How much of the run is done, from 0 to 1.
    pub fn done(&self) -> f32 {
        self.done
    }

    /// Whether the last results are those of this plan.
    pub fn has(&self, plan: &Plan) -> bool {
        self.ran.as_ref() == Some(plan)
    }

    /// Begins a run, unless there is one.
    pub fn start(&mut self, plan: Plan, cx: &mut Context<Self>) {
        if !self.is_idle() {
            return;
        }
        if std::mem::take(&mut self.heavy) {
            self.engine = None;
        }
        if self.engine.is_none() {
            let (engine, mut events) = engine::start();
            self.given = Shapes::default();
            self.engine = Some(engine);
            self.listening = cx.spawn(async move |own, cx| {
                while let Some(event) = events.next().await {
                    if own.update(cx, |own, cx| own.hear(event, cx)).is_err() {
                        return;
                    }
                }
            });
            self.said = "Loading the engine".into();
        } else {
            self.said = "Compiling".into();
        }
        self.plan.clone_from(&plan);
        self.ran = None;
        cx.emit(Gave::Released);
        self.run += 1;
        self.done = 0.0;
        self.state = State::Beginning;
        if let Some(engine) = &mut self.engine {
            for (path, bytes) in self.given.changes(&plan.model.shapes) {
                engine.file(path, bytes);
            }
            self.given.clone_from(&plan.model.shapes);
            engine.run(plan);
        }
        cx.notify();
    }

    /// Ends the run. What it has given up to then stays.
    pub fn halt(&mut self, cx: &mut Context<Self>) {
        if self.is_idle() {
            return;
        }
        let Some(engine) = &mut self.engine else { return };
        engine.stop();
        self.state = State::Stopping;
        self.said = "Stopping".into();
        let run = self.run;
        // A compiler that takes long does not hear the wish.
        cx.spawn(async move |own, cx| {
            cx.background_executor().timer(PATIENCE).await;
            let _ = own.update(cx, |own, cx| {
                if own.state == State::Stopping && own.run == run {
                    own.end("Ended before there were results".into(), cx);
                }
            });
        })
        .detach();
        cx.notify();
    }

    /// Ends a run whose results nobody wants, since another model is open.
    pub fn abandon(&mut self, cx: &mut Context<Self>) {
        if !self.is_idle() {
            self.end("Ready".into(), cx);
        }
    }

    /// Asks for the values of a column of the last results.
    pub fn column(&mut self, index: usize) {
        if let Some(engine) = &mut self.engine {
            engine.column(index);
        }
    }

    /// Asks for the motion of the last results.
    pub fn scene(&mut self) {
        if let Some(engine) = &mut self.engine {
            engine.scene();
        }
    }

    /// Asks for the last results as a file.
    pub fn table(&mut self) {
        if let Some(engine) = &mut self.engine {
            engine.table();
        }
    }

    /// Gives the engine up. The next run starts a new one.
    fn end(&mut self, said: SharedString, cx: &mut Context<Self>) {
        self.engine = None;
        self.ran = None;
        self.listening = Task::ready(());
        self.state = State::Idle;
        self.said = said;
        cx.emit(Gave::Released);
        cx.notify();
    }

    fn hear(&mut self, event: Event, cx: &mut Context<Self>) {
        match event {
            Event::Begun => {
                if self.state == State::Beginning {
                    self.said = "Compiling".into();
                }
            }
            Event::Progress { time, stop } => {
                if self.state != State::Stopping {
                    self.state = State::Running;
                    self.said = format!("{} of {} s", number(time), number(stop)).into();
                }
                #[expect(clippy::cast_possible_truncation, reason = "a part for the eye")]
                let done = (time / stop) as f32;
                self.done = done.clamp(0.0, 1.0);
            }
            Event::Failed { messages } => {
                self.state = State::Idle;
                // A mistake outside of the text, such as in the time, has no place.
                self.said = if messages.iter().all(|own| own.places.is_empty()) {
                    "The model did not run".into()
                } else {
                    "The model has a mistake".into()
                };
                cx.emit(Gave::Failed(messages));
            }
            Event::Results(results) => {
                self.state = State::Idle;
                self.said = ending(&results).into();
                self.heavy = results.is_heavy();
                if results.why.is_none() && !results.failed {
                    self.ran = Some(self.plan.clone());
                }
                cx.emit(Gave::Results(Box::new(results)));
            }
            Event::Column { index, values } => cx.emit(Gave::Column(index, values)),
            Event::Scene(own) => cx.emit(Gave::Scene(own)),
            Event::Table(own) => cx.emit(Gave::Table(own)),
            // Nobody asks this engine.
            Event::Answer { .. } => return,
            Event::Broken(trouble) => {
                let ended = trouble.ended;
                self.state = State::Idle;
                self.said = trouble.said().into();
                if ended {
                    self.end(self.said.clone(), cx);
                }
            }
        }
        cx.notify();
    }
}

/// How a run ended, in words.
fn ending(results: &Results) -> String {
    let time = number(results.time);
    match results.why.as_deref() {
        _ if results.failed => format!("The solver gave up at {time} s"),
        Some("memory") => format!("Ended at {time} s, since the memory was used up"),
        Some(_) => format!("Stopped at {time} s"),
        None => format!(
            "Ended at {time} s with {} rows, after {} s",
            results.rows,
            number(results.took)
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn endings_say_why() {
        let own = Results { rows: 3, time: 0.5, took: 0.012, ..Results::default() };
        assert_eq!(ending(&own), "Ended at 0.5 s with 3 rows, after 0.012 s");
        assert_eq!(
            ending(&Results { why: Some("asked".into()), ..own.clone() }),
            "Stopped at 0.5 s"
        );
        assert_eq!(ending(&Results { failed: true, ..own }), "The solver gave up at 0.5 s");
    }
}
