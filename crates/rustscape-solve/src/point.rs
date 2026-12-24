//! What happens at each solution, and messages that models write.

use std::collections::BTreeSet;
use std::sync::Arc;

use rustscape_compile::CompiledModel;
use rustscape_ir::{Diagnostic, ExprId, Level, Message, Origin, Stop, Trigger};

use crate::constrained::symbols_in;
use crate::event::{Moment, caused};
use crate::simulator::Simulator;
use crate::tape::Tape;

/// Something that a model wrote while it ran.
#[derive(Debug, Clone, PartialEq)]
pub struct ModelMessage {
    /// The time in seconds.
    pub time: f64,
    /// How serious it is.
    pub level: Level,
    /// What it says. Ordinary output has its own line breaks, others have none
    /// at the end.
    pub text: String,
    /// Where the model has it.
    pub origin: Origin,
}

/// An event that happens at each solution.
struct Point {
    event: usize,
    /// The new values of its assignments.
    values: Tape,
    /// Whether something else than such events reads a variable it assigns.
    read: Vec<bool>,
}

/// The events that happen at each solution, and prepared messages.
pub(crate) struct Points {
    list: Vec<Point>,
    /// Everything that reads a variable which such an event assigns.
    readers: Tape,
    /// For each event, one for each of its messages.
    messages: Vec<Vec<Tape>>,
}

/// Whether a trigger waits for each solution.
fn has_point(trigger: &Trigger) -> bool {
    match trigger {
        Trigger::Point => true,
        Trigger::Any(items) | Trigger::All(items) => items.iter().any(has_point),
        Trigger::While(trigger, _) => has_point(trigger),
        Trigger::Unless(yes, no) => has_point(yes) || has_point(no),
        Trigger::Start
        | Trigger::BecomesTrue(_)
        | Trigger::Crosses(_)
        | Trigger::End
        | Trigger::Timer(..) => false,
    }
}

impl Points {
    pub fn new(model: &CompiledModel) -> Self {
        let (graph, runtime) = (model.graph(), model.runtime());
        let (symbols, parameters) = (model.symbol_count(), model.adjustable().len());
        let tape = |roots: &[ExprId]| Tape::new(graph, roots, symbols, parameters, &[]);
        let events = || runtime.events.iter().enumerate();
        let messages = events()
            .map(|(_, event)| {
                let operands = |m: &Message| m.operands().into_iter().copied().collect::<Vec<_>>();
                event.messages.iter().map(|message| tape(&operands(message))).collect()
            })
            .collect();
        let own: BTreeSet<usize> =
            events().filter(|(_, event)| has_point(&event.trigger)).map(|(k, _)| k).collect();
        // What only these events read cannot disturb anything else.
        let mut others = model.residuals();
        if !own.is_empty() {
            let mut runtime = runtime.clone();
            runtime.events.retain(|event| !has_point(&event.trigger));
            others.extend(runtime.expressions());
        }
        others.extend(model.conditions());
        let assigned: BTreeSet<usize> = own
            .iter()
            .flat_map(|event| runtime.events[*event].updates.iter().map(|(id, _)| id.index()))
            .collect();
        others.retain(|root| symbols_in(graph, *root).iter().any(|k| assigned.contains(k)));
        others.sort_unstable();
        others.dedup();
        let read: BTreeSet<usize> =
            others.iter().flat_map(|root| symbols_in(graph, *root)).collect();
        let list = own
            .into_iter()
            .map(|event| {
                let updates = &runtime.events[event].updates;
                Point {
                    event,
                    values: tape(&updates.iter().map(|(_, value)| *value).collect::<Vec<_>>()),
                    read: updates.iter().map(|(id, _)| read.contains(&id.index())).collect(),
                }
            })
            .collect();
        Self { list, readers: tape(&others), messages }
    }

    /// Whether something happens at each solution.
    pub fn is_empty(&self) -> bool {
        self.list.is_empty()
    }
}

impl Simulator {
    /// What the model has written since the start, or since
    /// [`Simulator::take_messages`].
    #[must_use]
    pub fn messages(&self) -> &[ModelMessage] {
        &self.written
    }

    /// Takes what the model has written so far out of the simulator, so that
    /// the list does not grow in a long run.
    pub fn take_messages(&mut self) -> Vec<ModelMessage> {
        std::mem::take(&mut self.written)
    }

    /// Lets the events happen that belong to each solution. The equations are
    /// solved again only before the next step, and only if that makes a
    /// difference. It makes none if a variable takes over a value that the
    /// equations had calculated from the one before.
    pub(crate) fn finish_point(&mut self) {
        let now = self.state.time;
        if self.points.is_empty() || self.state.point == Some(now.to_bits()) {
            return;
        }
        self.state.point = Some(now.to_bits());
        let model = Arc::clone(&self.model);
        let events = &model.runtime().events;
        let truth = self.read_signals(now, &self.state.values);
        let mut before = None;
        let rising = vec![false; truth.len()];
        for k in 0..self.points.list.len() {
            let index = self.points.list[k].event;
            let mut position = self.signals.events[index];
            let trigger = &events[index].trigger;
            if !caused(trigger, &mut position, (&rising, &truth), Moment::Point) {
                continue;
            }
            self.write_messages(index);
            if let Some(stop) = events[index].stop {
                self.ask_to_stop(stop);
            }
            let updates = &events[index].updates;
            let point = &self.points.list[k];
            let values = self.run_base(&point.values, now, &self.state.values);
            let changed =
                updates.iter().zip(&point.read).zip(&values).any(|(((id, _), read), v)| {
                    *read && self.state.values[id.index()].to_bits() != v.to_bits()
                });
            if changed && before.is_none() {
                before = Some(self.run_base(&self.points.readers, now, &self.state.values));
            }
            if self.state.slopes.is_empty() {
                for ((id, _), value) in updates.iter().zip(values) {
                    self.state.values[id.index()] = value;
                }
            } else {
                self.assign(updates);
            }
        }
        if let Some(before) = before {
            let after = self.run_base(&self.points.readers, now, &self.state.values);
            let same = before.iter().zip(&after).all(|(a, b)| a.to_bits() == b.to_bits());
            self.state.disturbed |= !same;
        }
    }

    pub(crate) fn ask_to_stop(&mut self, stop: Stop) {
        if self.state.stop != Some(Stop::Finish) {
            self.state.stop = Some(stop);
        }
    }

    /// Writes the messages of an event with the present values.
    pub(crate) fn write_messages(&mut self, event: usize) {
        let model = Arc::clone(&self.model);
        for (k, message) in model.runtime().events[event].messages.iter().enumerate() {
            let tape = &self.points.messages[event][k];
            let values = self.run_base(tape, self.state.time, &self.state.values);
            if values.first().is_none_or(|when| *when == 0.0) {
                continue;
            }
            let text = message.text(&values[1..]);
            if message.changes_only {
                let text: Arc<str> = text.as_str().into();
                let before = self.state.said.insert((event, k), Arc::clone(&text));
                if before.as_ref() == Some(&text) {
                    continue;
                }
            }
            if let Some(stop) = message.stop {
                self.ask_to_stop(stop);
            }
            let (time, level, origin) = (self.state.time, message.level, message.origin.clone());
            if level == Level::Fatal {
                let error = format!("the model ended the simulation at {time} s: {text}");
                let error = Diagnostic::error("stopped-by-model", error).at(&origin, "here");
                self.state.fatal.get_or_insert(error);
            }
            if !(text.is_empty() && level == Level::Output) {
                self.written.push(ModelMessage { time, level, text, origin });
            }
        }
    }
}
