//! Statements, which become values.
//!
//! The statements are run once with values that stand for whatever the
//! simulation will bring. Both branches of a condition are run, and every
//! variable then has the value of one or the other. A loop is run pass by pass
//! until its condition is known to fail.

use std::rc::Rc;

use rustscape_ir::BinaryOp;

use super::Lowering;
use super::frame::{Env, Frame};
use super::number::{Num, Truth};
use crate::model::{BlockId, ExpressionId, Statement, StatementKind as S, Target};
use crate::report::Outcome;
use crate::syntax::Place;

/// Passes of a loop whose end depends on the simulation.
const MOST_PASSES: usize = 10_000;

/// How statements are left before their end.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Leave {
    Block(BlockId),
    Break,
    Continue,
    Return,
    /// The condition of the loop fails.
    Done,
}

/// A way out of statements.
#[derive(Debug, Clone)]
pub(super) struct Exit {
    how: Leave,
    /// It is taken if this holds and no way before it is taken.
    when: Truth,
    env: Env,
}

/// How statements end. If none of the ways out is taken and they are `open`,
/// the program goes on after them with the variables of the frame.
#[derive(Debug, Clone)]
pub(super) struct Flow {
    open: bool,
    exits: Vec<Exit>,
}

/// The conditions of several branches, of which the first counts.
pub(super) enum Conditions<'a> {
    Plain(&'a [(ExpressionId, Vec<Statement>)]),
    Labels(Num, &'a [(Vec<ExpressionId>, Vec<Statement>)]),
}

impl Flow {
    const fn next() -> Self {
        Self { open: true, exits: Vec::new() }
    }

    fn leave(how: Leave, frame: &Frame<'_>) -> Self {
        Self { open: false, exits: vec![Exit { how, when: Truth::YES, env: frame.env.clone() }] }
    }
}

/// Entries for each element that an index which is not known can mean: its
/// number, the comparison and the choice.
const ELEMENT_ENTRIES: usize = 3;

impl<'a> Lowering<'a> {
    /// One of two sets of variables.
    pub(super) fn merge(&mut self, condition: Truth, yes: &Env, no: &Env) -> Env {
        let mut result = Vec::with_capacity(yes.len());
        for (a, b) in yes.iter().zip(no) {
            if Rc::ptr_eq(a, b) || a.iter().zip(&**b).all(|(a, b)| a.same(*b)) {
                result.push(Rc::clone(a));
                continue;
            }
            self.work += a.len() as u64;
            let list: Vec<Num> =
                a.iter().zip(&**b).map(|(a, b)| self.select(condition, *a, *b)).collect();
            result.push(Rc::new(list));
        }
        result
    }

    /// Lets the ways out of one kind join what comes after the statements.
    pub(super) fn join(&mut self, frame: &mut Frame<'a>, flow: Flow, how: Leave) -> Flow {
        let Flow { mut open, exits } = flow;
        let mut left = Vec::new();
        let mut caught: Vec<(Truth, Env)> = Vec::new();
        for mut exit in exits {
            if exit.how == how {
                caught.push((exit.when, exit.env));
                continue;
            }
            for (when, _) in &caught {
                let other = self.not(*when);
                exit.when = self.and(other, exit.when);
            }
            if exit.when != Truth::Known(false) {
                left.push(exit);
            }
        }
        for (when, env) in caught.into_iter().rev() {
            frame.env = if open { self.merge(when, &env, &frame.env) } else { env };
            open = true;
        }
        Flow { open, exits: left }
    }

    /// Runs statements one after another.
    pub(super) fn run(&mut self, frame: &mut Frame<'a>, list: &'a [Statement]) -> Outcome<Flow> {
        let mark = self.mark();
        let mut result = Flow::next();
        let mut failed = Ok(());
        for statement in list {
            self.spend(1, statement.place)?;
            let before = self.mark();
            match self.statement(frame, statement) {
                Ok(flow) => {
                    for exit in flow.exits {
                        self.assume(exit.when, false);
                        result.exits.push(exit);
                    }
                    if !flow.open {
                        result.open = false;
                        break;
                    }
                }
                // Other statements may have mistakes of their own.
                Err(reported) => {
                    failed = Err(reported);
                    self.forget(before);
                    if self.aborted {
                        break;
                    }
                }
            }
        }
        self.forget(mark);
        failed.map(|()| result)
    }

    fn statement(&mut self, frame: &mut Frame<'a>, statement: &'a Statement) -> Outcome<Flow> {
        let place = statement.place;
        match &statement.kind {
            S::Block(id, list) => {
                let flow = self.run(frame, list)?;
                return Ok(self.join(frame, flow, Leave::Block(*id)));
            }
            S::Assign(target, value) => {
                let value = self.value(frame, *value)?;
                self.assign(frame, target, value, place)?;
            }
            S::AssignArray(targets, values) => {
                let values: Outcome<Vec<Num>> =
                    values.iter().map(|value| self.value(frame, *value)).collect();
                for (target, value) in targets.iter().zip(values?) {
                    self.assign(frame, target, value, place)?;
                }
            }
            S::Contribute(access, value) => {
                let value = self.value(frame, *value)?;
                self.contribute(frame, *access, value);
            }
            S::Indirect { target, left, right } => {
                let (left, right) = (self.value(frame, *left)?, self.value(frame, *right)?);
                self.contribute_indirectly(*target, (left, right), place)?;
            }
            S::If(arms, otherwise) => {
                return self.branch(frame, &Conditions::Plain(arms), otherwise);
            }
            S::Case(value, items, otherwise) => {
                let value = self.value(frame, *value)?;
                return self.branch(frame, &Conditions::Labels(value, items), otherwise);
            }
            S::Repeat(count, list) => return self.repeat(frame, *count, list, place),
            S::While(condition, list) => {
                return self.passes(frame, place, list, None, |lowering, frame, _| {
                    let value = lowering.value(frame, *condition)?;
                    Ok(lowering.truth(value))
                });
            }
            S::For(first, condition, next, list) => {
                self.statement(frame, first)?;
                return self.passes(frame, place, list, Some(next), |lowering, frame, _| {
                    let value = lowering.value(frame, *condition)?;
                    Ok(lowering.truth(value))
                });
            }
            S::Event(events, list) => self.event(frame, events, list, place)?,
            S::Task(task, arguments) => self.task(frame, *task, arguments, place)?,
            S::Trigger(event) => self.raise(*event, place)?,
            S::Disable(id) => return Ok(Flow::leave(Leave::Block(*id), frame)),
            S::Break => return Ok(Flow::leave(Leave::Break, frame)),
            S::Continue => return Ok(Flow::leave(Leave::Continue, frame)),
            S::Return(value) => {
                if let (Some(value), Some(result)) = (value, frame.result) {
                    let value = self.value(frame, *value)?;
                    frame.env[result.index()] = Rc::new(vec![value]);
                }
                return Ok(Flow::leave(Leave::Return, frame));
            }
        }
        Ok(Flow::next())
    }

    fn condition(
        &mut self,
        frame: &mut Frame<'a>,
        conditions: &Conditions<'a>,
        index: usize,
    ) -> Outcome<Option<(Truth, &'a [Statement])>> {
        match conditions {
            Conditions::Plain(arms) => {
                let Some((condition, list)) = arms.get(index) else { return Ok(None) };
                let value = self.value(frame, *condition)?;
                Ok(Some((self.truth(value), list)))
            }
            Conditions::Labels(value, items) => {
                let Some((labels, list)) = items.get(index) else { return Ok(None) };
                let mut any = Truth::Known(false);
                for label in labels {
                    let other = self.value(frame, *label)?;
                    let equal = self.compare(BinaryOp::Equal, *value, other);
                    any = self.or(any, equal);
                }
                Ok(Some((any, list)))
            }
        }
    }

    /// Runs the first branch whose condition holds.
    fn branch(
        &mut self,
        frame: &mut Frame<'a>,
        conditions: &Conditions<'a>,
        otherwise: &'a [Statement],
    ) -> Outcome<Flow> {
        let mark = self.mark();
        let mut found: Vec<(Truth, Flow, Env)> = Vec::new();
        let mut last = None;
        for index in 0.. {
            let Some((condition, body)) = self.condition(frame, conditions, index)? else { break };
            match condition {
                Truth::Known(false) => {}
                Truth::Known(true) => {
                    last = Some(body);
                    break;
                }
                Truth::Id(_) => {
                    let rest = frame.env.clone();
                    let inner = self.mark();
                    self.assume(condition, true);
                    let flow = self.run(frame, body)?;
                    self.forget(inner);
                    let env = std::mem::replace(&mut frame.env, rest);
                    found.push((condition, flow, env));
                    self.assume(condition, false);
                }
            }
        }
        let mut result = self.run(frame, last.unwrap_or(otherwise))?;
        self.forget(mark);
        for (condition, flow, env) in found.into_iter().rev() {
            let mut exits = flow.exits;
            for exit in &mut exits {
                exit.when = self.and(condition, exit.when);
            }
            let other = self.not(condition);
            for mut exit in result.exits {
                exit.when = self.and(other, exit.when);
                exits.push(exit);
            }
            frame.env = match (flow.open, result.open) {
                (true, true) => self.merge(condition, &env, &frame.env),
                (true, false) => env,
                _ => std::mem::take(&mut frame.env),
            };
            result = Flow { open: flow.open || result.open, exits };
        }
        Ok(result)
    }

    fn repeat(
        &mut self,
        frame: &mut Frame<'a>,
        count: ExpressionId,
        list: &'a [Statement],
        place: Place,
    ) -> Outcome<Flow> {
        let count = self.value(frame, count)?;
        self.passes(frame, place, list, None, |lowering, _, pass| {
            #[expect(clippy::cast_precision_loss, reason = "there are few passes")]
            let pass = Num::Known(pass as f64);
            Ok(lowering.compare(BinaryOp::Less, pass, count))
        })
    }

    /// Runs the passes of a loop.
    fn passes(
        &mut self,
        frame: &mut Frame<'a>,
        place: Place,
        list: &'a [Statement],
        next: Option<&'a Statement>,
        mut condition: impl FnMut(&mut Self, &mut Frame<'a>, usize) -> Outcome<Truth>,
    ) -> Outcome<Flow> {
        let mark = self.mark();
        let mut result = Flow { open: false, exits: Vec::new() };
        let mut unknown = 0;
        for pass in 0.. {
            self.spend(1, place)?;
            let holds = condition(self, frame, pass)?;
            let fails = self.not(holds);
            if fails != Truth::Known(false) {
                let env = frame.env.clone();
                result.exits.push(Exit { how: Leave::Done, when: fails, env });
            }
            if holds == Truth::Known(false) {
                break;
            }
            unknown += usize::from(holds != Truth::YES);
            if unknown > MOST_PASSES {
                self.aborted = true;
                let message = format!("the loop has more than {MOST_PASSES} passes");
                let help = "how often it runs depends on the simulation; let it end after a \
                    fixed number of passes";
                return Err(self.error_help(place, "endless-loop", message, help));
            }
            self.assume(holds, true);
            let flow = self.run(frame, list)?;
            let flow = self.join(frame, flow, Leave::Continue);
            for mut exit in flow.exits {
                if exit.how == Leave::Break {
                    exit.how = Leave::Done;
                }
                self.assume(exit.when, false);
                result.exits.push(exit);
            }
            if !flow.open {
                break;
            }
            if let Some(next) = next {
                self.statement(frame, next)?;
            }
        }
        self.forget(mark);
        Ok(self.join(frame, result, Leave::Done))
    }

    // --- Variables

    /// Gives an element of a variable a value.
    pub(super) fn assign(
        &mut self,
        frame: &mut Frame<'a>,
        target: &Target,
        value: Num,
        place: Place,
    ) -> Outcome {
        let slot = target.variable.index();
        let dimensions = &frame.body.variables[slot].dimensions;
        let indices = target.indices.iter().map(|index| self.value(frame, *index));
        let indices = indices.collect::<Outcome<Vec<Num>>>()?;
        let elements = self.elements(dimensions, &indices, place)?;
        if let [(element, Truth::Known(true))] = elements[..] {
            Rc::make_mut(&mut frame.env[slot])[element] = value;
            return Ok(());
        }
        self.work += frame.env[slot].len() as u64;
        let old = Rc::clone(&frame.env[slot]);
        let list = Rc::make_mut(&mut frame.env[slot]);
        for (element, condition) in elements {
            list[element] = self.select(condition, value, old[element]);
        }
        Ok(())
    }

    /// The elements that indices can mean, with the condition for each.
    pub(super) fn elements(
        &mut self,
        dimensions: &[crate::model::Range],
        indices: &[Num],
        place: Place,
    ) -> Outcome<Vec<(usize, Truth)>> {
        let mut result = vec![(0, Truth::YES)];
        let mut inside = Truth::YES;
        for (range, index) in dimensions.iter().zip(indices) {
            let index = self.read(*index);
            let count = range.len();
            if let Some(number) = index.known() {
                #[expect(clippy::cast_possible_truncation, reason = "whole numbers of 32 bits")]
                let Some(position) = range.position(number as i32) else {
                    let message = format!("the index {number} is outside the range {range}");
                    return Err(self.error(place, "index-range", message));
                };
                for (element, _) in &mut result {
                    *element = *element * count + position;
                }
                continue;
            }
            let combinations = count.saturating_mul(result.len());
            self.room(combinations.saturating_mul(ELEMENT_ENTRIES), place)?;
            self.spend(combinations as u64, place)?;
            let mut next = Vec::with_capacity(count * result.len());
            for position in 0..count {
                let number = Num::Known(f64::from(range.index(position)));
                let this = self.compare(BinaryOp::Equal, index, number);
                for (element, condition) in &result {
                    let both = self.and(*condition, this);
                    if both != Truth::Known(false) {
                        next.push((element * count + position, both));
                    }
                }
            }
            result = next;
            let (low, high) = (range.first.min(range.last), range.first.max(range.last));
            let above = self.compare(BinaryOp::GreaterEqual, index, Num::Known(low.into()));
            let below = self.compare(BinaryOp::LessEqual, index, Num::Known(high.into()));
            let within = self.and(above, below);
            inside = self.and(inside, within);
        }
        self.demand(inside, "an index is outside the range of its array", place);
        Ok(result)
    }

    /// One of several elements.
    pub(super) fn pick(&mut self, list: &[Num], elements: &[(usize, Truth)]) -> Num {
        let Some(((end, _), others)) = elements.split_last() else { return Num::Known(0.0) };
        let mut result = list[*end];
        for (element, condition) in others.iter().rev() {
            result = self.select(*condition, list[*element], result);
        }
        self.read(result)
    }
}
