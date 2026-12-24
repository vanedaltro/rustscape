//! Events, and variables that keep their values between solutions.
//!
//! A variable of a module has the value of its last assignment, also if that
//! was made at an earlier solution. Where a program reads such a value, there
//! is a hidden variable for it. Events change it, and at the end of each
//! solution it takes over the value that the statements have calculated.

use std::rc::Rc;

use rustscape_ir::{BinaryOp, Crossing, Direction, Expr, ExprId, Message, Trigger};

use super::Lowering;
use super::frame::Frame;
use super::number::{Num, Truth, WHOLE};
use super::statement::Leave;
use crate::model::{Argument, Event, EventId, Statement, Type};
use crate::report::Outcome;
use crate::syntax::Place;

/// The hidden variable for the last value of an element of a variable.
#[derive(Debug, Clone)]
pub(super) struct Retained {
    pub id: ExprId,
    pub variable: Expr,
}

/// What an event assigns.
#[derive(Debug, Clone)]
pub(super) enum Assigned {
    /// An element of a variable of the module.
    Element(u32, u32),
    /// A variable that only the simulation has.
    Hidden(Expr),
}

/// An event of an instance with what happens then.
#[derive(Debug)]
pub(super) struct Reaction {
    pub trigger: Trigger<Expr>,
    pub updates: Vec<(Assigned, Num)>,
    pub messages: Vec<Message<Expr>>,
    pub place: Place,
}

/// The two hidden variables of a named event. It has just happened while they
/// differ.
#[derive(Debug, Clone)]
pub(super) struct Named {
    raised: Expr,
    seen: Expr,
}

impl<'a> Lowering<'a> {
    /// The value that an element of a variable had at the end of the last
    /// solution.
    pub(super) fn old(&mut self, slot: u32, element: u32) -> Num {
        if let Some(retained) = self.own.retained.get(&(slot, element)) {
            return Num::Id(retained.id);
        }
        let start = self.own.starts[slot as usize][element as usize];
        if let (false, Some(start)) = (self.own.survey.assigned.contains(&(slot as usize)), start) {
            return Num::Known(start);
        }
        let variable = &self.module().body.variables[slot as usize];
        let name = super::element_name(&variable.name, &variable.dimensions, element as usize);
        let hidden = self.hidden(&format!("{name}#old"), start.unwrap_or(0.0), variable.place);
        let id = self.kept(&hidden);
        if variable.ty != Type::Real {
            self.ranges.insert(id, WHOLE);
        }
        self.own.retained.insert((slot, element), Retained { id, variable: hidden });
        Num::Id(id)
    }

    /// `@(...)` with its statement.
    pub(super) fn event(
        &mut self,
        frame: &mut Frame<'a>,
        events: &'a [Event],
        list: &'a [Statement],
        place: Place,
    ) -> Outcome {
        self.locate(place);
        let mut triggers = Vec::new();
        for event in events {
            triggers.push(self.trigger(frame, event, place)?);
        }
        let first = matches!(events, [Event::InitialStep(names)] if names.is_empty());
        let mut trigger =
            if triggers.len() == 1 { triggers.remove(0) } else { Trigger::Any(triggers) };
        let path = self.here();
        if let Truth::Id(_) = path {
            trigger = Trigger::While(Box::new(trigger), self.condition_expr(path));
        }
        self.react(frame, trigger, first && path == Truth::YES, list, place)
    }

    /// Runs the statements of an event.
    pub(super) fn react(
        &mut self,
        frame: &mut Frame<'a>,
        trigger: Trigger<Expr>,
        first: bool,
        list: &'a [Statement],
        place: Place,
    ) -> Outcome {
        let before = frame.env.clone();
        if first {
            self.begin_from_start(frame);
        }
        let entered = frame.env.clone();
        let updates = std::mem::take(&mut self.own.answers);
        let reaction = Reaction { trigger, updates, messages: Vec::new(), place };
        let outer = self.own.reaction.replace(reaction);
        let start = std::mem::replace(&mut self.own.path_start, self.path.len());
        let flow = self.run(frame, list);
        let flow = flow.map(|flow| self.join(frame, flow, Leave::Return));
        self.own.path_start = start;
        let made = std::mem::replace(&mut self.own.reaction, outer);
        let after = std::mem::replace(&mut frame.env, before);
        flow?;
        let Some(mut made) = made else { return Ok(()) };
        for (slot, (new, old)) in after.iter().zip(&entered).enumerate() {
            if Rc::ptr_eq(new, old) || slot >= self.own.starts.len() {
                continue;
            }
            for (element, (new, old)) in new.iter().zip(&**old).enumerate() {
                if new.same(*old) {
                    continue;
                }
                self.event_assigns(frame, &mut made, (slot, element), *new, first);
            }
        }
        self.work += super::MESSAGE_STEPS;
        self.own.reactions.push(made);
        Ok(())
    }

    /// In `initial_step`, variables have the values from the start.
    fn begin_from_start(&mut self, frame: &mut Frame<'a>) {
        for (slot, values) in self.own.starts.clone().into_iter().enumerate() {
            let list = frame.env[slot].iter().zip(&values);
            let list = list.enumerate().map(|(element, (value, start))| {
                let own = value
                    .same(Num::Old(crate::source::to_u32(slot), crate::source::to_u32(element)));
                if own { start.map_or(*value, Num::Known) } else { *value }
            });
            frame.env[slot] = Rc::new(list.collect());
        }
    }

    fn event_assigns(
        &mut self,
        frame: &mut Frame<'a>,
        made: &mut Reaction,
        (slot, element): (usize, usize),
        value: Num,
        first: bool,
    ) {
        let key = (crate::source::to_u32(slot), crate::source::to_u32(element));
        if !self.is_old(frame.env[slot][element], key.0, key.1) {
            let variable = &self.module().body.variables[slot];
            let message = format!("`{}` loses the value that this event gives it", variable.name);
            let help = "the statements before the event calculate the variable again for every \
                solution; use another variable";
            self.warning(made.place, "lost-assignment", &message, help);
        }
        if first {
            // A statement before the event may have read the value from before.
            let unread = !self.own.retained.contains_key(&key);
            if let Num::Known(value) = value
                && self.own.starts[slot][element].is_some()
                && unread
            {
                // The simulation begins with it.
                self.own.starts[slot][element] = Some(value);
                if self.own.survey.once.contains(&slot) {
                    let list = Rc::make_mut(&mut frame.env[slot]);
                    list[element] = Num::Known(value);
                }
                return;
            }
            self.own.starts[slot][element] = None;
        }
        made.updates.push((Assigned::Element(key.0, key.1), value));
    }

    // --- Triggers

    fn trigger(
        &mut self,
        frame: &mut Frame<'a>,
        event: &'a Event,
        place: Place,
    ) -> Outcome<Trigger<Expr>> {
        Ok(match event {
            Event::InitialStep(names) => self.step_of(Trigger::Start, names),
            Event::FinalStep(names) => self.step_of(Trigger::End, names),
            Event::Cross(arguments) => {
                let direction = self.optional(frame, arguments, 1)?;
                self.crossing(frame, arguments, direction, (2, 3, 4))?.trigger()
            }
            Event::Above(arguments) => {
                let rising = Some(Num::Known(1.0));
                self.crossing(frame, arguments, rising, (1, 2, 3))?.or_above_at_start()
            }
            Event::Timer(arguments) => self.timer(frame, arguments)?,
            Event::Digital(number) => {
                let item = self.counts.get(*number as usize).copied().unwrap_or(0);
                let input = crate::DigitalInput {
                    input: format!("#count{number}"),
                    item,
                    element: 0,
                    offset: 0,
                    width: 32,
                    signed: false,
                    plane: crate::Plane::Value,
                };
                let count = Num::Id(self.digital_input(input, place));
                let seen = self.hidden(&format!("count{number}#seen"), 0.0, place);
                let old = Num::Id(self.kept(&seen));
                self.own.answers.push((Assigned::Hidden(seen), count));
                let differ = self.compare(BinaryOp::NotEqual, count, old);
                Trigger::BecomesTrue(self.condition_expr(differ))
            }
            Event::Named(id) => {
                let named = self.named(*id, place);
                let [raised, seen] = [&named.raised, &named.seen].map(|v| Num::Id(self.kept(v)));
                self.own.answers.push((Assigned::Hidden(named.seen), raised));
                let differ = self.compare(BinaryOp::NotEqual, raised, seen);
                Trigger::BecomesTrue(self.condition_expr(differ))
            }
        })
    }

    /// The first or last point of all analyses or those with some names.
    fn step_of(
        &mut self,
        trigger: Trigger<Expr>,
        names: &'a [std::sync::Arc<str>],
    ) -> Trigger<Expr> {
        if names.is_empty() {
            return trigger;
        }
        let analysis = self.analysis(names);
        Trigger::While(Box::new(trigger), self.condition_expr(analysis))
    }

    /// An argument that can be left out.
    pub(super) fn optional(
        &mut self,
        frame: &mut Frame<'a>,
        arguments: &'a [Argument],
        index: usize,
    ) -> Outcome<Option<Num>> {
        match arguments.get(index) {
            Some(Argument::Value(id)) => self.value(frame, *id).map(Some),
            _ => Ok(None),
        }
    }

    /// A crossing of the first argument in a direction. The others are the
    /// positions of the tolerances of time and value and of the condition.
    fn crossing(
        &mut self,
        frame: &mut Frame<'a>,
        arguments: &'a [Argument],
        direction: Option<Num>,
        (time, size, enable): (usize, usize, usize),
    ) -> Outcome<Crossing<Expr>> {
        let value = self.optional(frame, arguments, 0)?.unwrap_or(Num::Known(0.0));
        let crossing = Crossing::of(&self.watched_expr(value));
        // The direction replaces all conditions before it.
        let mut crossing = self.directed(crossing, direction);
        crossing.above = self.placed_here(&crossing.above);
        if let Some(time) = self.optional(frame, arguments, time)? {
            crossing = crossing.within(&self.seconds(time));
        }
        if let Some(size) = self.optional(frame, arguments, size)? {
            crossing = crossing.closer_than(&self.plain(size));
        }
        if let Some(enable) = self.optional(frame, arguments, enable)? {
            let enable = self.truth(enable);
            if enable != Truth::YES {
                crossing = crossing.enabled(&self.condition_expr(enable));
            }
        }
        Ok(crossing)
    }

    pub(super) fn directed(
        &mut self,
        crossing: Crossing<Expr>,
        direction: Option<Num>,
    ) -> Crossing<Expr> {
        match direction {
            None | Some(Num::Known(0.0)) => crossing,
            Some(Num::Known(1.0)) => crossing.direction(Direction::Rising),
            Some(Num::Known(-1.0)) => crossing.direction(Direction::Falling),
            Some(other) => crossing.toward(&self.plain(other)),
        }
    }

    fn timer(
        &mut self,
        frame: &mut Frame<'a>,
        arguments: &'a [Argument],
    ) -> Outcome<Trigger<Expr>> {
        let first = self.optional(frame, arguments, 0)?.unwrap_or(Num::Known(0.0));
        let period = self.optional(frame, arguments, 1)?.unwrap_or(Num::Known(0.0));
        let first = self.seconds(first);
        let positive = self.compare(BinaryOp::Greater, period, Num::Known(0.0));
        let period = match positive {
            Truth::Known(false) => None,
            // A time beyond the end of every simulation.
            _ => Some(self.select(positive, period, Num::Known(1e30))),
        };
        let period = period.map(|period| self.seconds(period));
        let trigger = Trigger::Timer(first, period);
        // The tolerance of the third argument is not needed: the time is met.
        let Some(enable) = self.optional(frame, arguments, 3)? else { return Ok(trigger) };
        let enable = self.truth(enable);
        if enable == Truth::YES {
            return Ok(trigger);
        }
        Ok(Trigger::While(Box::new(trigger), self.condition_expr(enable)))
    }

    // --- Named events

    fn named(&mut self, id: EventId, place: Place) -> Named {
        let slot = id.0 as usize;
        if let Some(Some(named)) = self.own.named.get(slot) {
            return named.clone();
        }
        let name = &self.module().events[slot];
        let raised = self.hidden(&format!("{name}#raised"), 0.0, place);
        let seen = self.hidden(&format!("{name}#seen"), 0.0, place);
        let named = Named { raised, seen };
        if self.own.named.len() <= slot {
            self.own.named.resize(slot + 1, None);
        }
        self.own.named[slot] = Some(named.clone());
        named
    }

    /// `->`: the statements that wait for the event run right after this one.
    pub(super) fn raise(&mut self, id: EventId, place: Place) -> Outcome {
        if self.own.reaction.is_none() {
            let name = &self.module().events[id.0 as usize];
            let message = format!("`{name}` would happen at every solution");
            let help = "use `->` in the statement of another event, such as `@(cross(...))`";
            return Err(self.error_help(place, "unsupported", message, help));
        }
        let named = self.named(id, place);
        let [raised, seen] = [&named.raised, &named.seen].map(|v| Num::Id(self.kept(v)));
        let other = self.subtract(Num::Known(1.0), seen);
        let when = self.here();
        let value = match when {
            Truth::Known(_) => other,
            when @ Truth::Id(_) => {
                // Not simplified by what is assumed here.
                let (yes, no) = (self.id(other), self.id(raised));
                let when = self.truth_id(when);
                Num::Id(self.c.graph_mut().select(when, yes, no))
            }
        };
        if let Some(reaction) = &mut self.own.reaction {
            reaction.updates.push((Assigned::Hidden(named.raised), value));
        }
        Ok(())
    }
}
