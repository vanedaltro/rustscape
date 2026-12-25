//! Running the statements of an instance, and what follows from them.

use std::collections::HashMap;
use std::rc::Rc;

use rustscape_ir::{BinaryOp, Expr, ExprId, ExprKind, Message, Part, Trigger};
use rustscape_units::Unit;

use super::event::{Assigned, Reaction};
use super::expression::text_steps;
use super::frame::{Env, Frame};
use super::number::{Num, Truth};
use super::statement::Leave;
use super::survey::Survey;
use super::{Lowering, Own, element_name};
use crate::model::{Type, Variable, VariableId};
use crate::report::{Outcome, Reported};
use crate::source::to_u32;
use crate::syntax::Place;

/// A step that is longer than every simulation.
pub(super) const NO_LIMIT: f64 = 1e30;

impl<'a> Lowering<'a> {
    /// Brings one instance into the model.
    pub(super) fn instance(&mut self, index: usize, prefix: String, survey: Rc<Survey>) -> Outcome {
        let module = &self.design.instances[index].module;
        let texts = &mut self.texts;
        let starts: Vec<Vec<Option<f64>>> = module
            .body
            .variables
            .iter()
            .map(|variable| {
                let values = variable.initial.iter();
                values.map(|v| Some(super::frame::number(v, &mut |t| texts.code(t)))).collect()
            })
            .collect();
        self.own = Own::new(index, prefix, survey, starts);
        // What was assumed does not reach beyond an instance.
        self.lazies.clear();
        let elements: usize = self.own.starts.iter().map(Vec::len).sum();
        self.spend(elements as u64, module.place)?;
        let mut frame = Frame {
            body: &module.body,
            parameters: &module.parameters,
            functions: &module.functions,
            env: self.module_values(),
            result: None,
            outer: None,
        };
        self.before(&mut frame)?;
        let flow = self.run(&mut frame, &module.body.statements)?;
        self.join(&mut frame, flow, Leave::Return);
        self.equations(&frame)?;
        self.outputs(&frame)?;
        self.longest_step(&frame)?;
        self.sequence(&frame)
    }

    /// The variables of the module at the begin of its statements.
    fn module_values(&mut self) -> Env {
        let survey = Rc::clone(&self.own.survey);
        let mut env = Env::new();
        for (slot, starts) in self.own.starts.iter().enumerate() {
            let changes = survey.assigned.contains(&slot) || survey.once.contains(&slot);
            let values = starts.iter().enumerate().map(|(element, start)| match start {
                Some(start) if !changes => Num::Known(*start),
                _ => Num::Old(to_u32(slot), to_u32(element)),
            });
            env.push(Rc::new(values.collect()));
        }
        env.extend(self.branch_slots());
        env
    }

    // --- What is shown

    /// The variables that results show.
    fn outputs(&mut self, frame: &Frame<'a>) -> Outcome {
        let instance = self.instance_now();
        let module = self.module();
        let mut env = frame.env.clone();
        let mut hidden = Vec::new();
        // The paramset that is next to the module comes last.
        for set in instance.paramsets.iter().rev() {
            let mut own = Frame {
                body: &set.body,
                parameters: &set.parameters,
                functions: &[],
                env: self.initial_values(&set.body),
                result: None,
                outer: Some(env.clone()),
            };
            let flow = self.run(&mut own, &set.body.statements)?;
            self.join(&mut own, flow, Leave::Return);
            for (variable, value) in &set.outputs {
                let from = set.body[*value].ty;
                let value = self.value(&mut own, *value)?;
                let to = module.body.variables[variable.index()].ty;
                let value = self.convert(value, from, to, set.place);
                env[variable.index()] = Rc::new(vec![value]);
            }
            hidden.extend(&set.hidden);
            for (variable, values) in set.body.variables.iter().zip(&own.env) {
                if variable.output {
                    self.output(variable, values)?;
                }
            }
        }
        for (slot, variable) in module.body.variables.iter().enumerate() {
            if variable.output && !hidden.contains(&VariableId::new(slot)) {
                let values = Rc::clone(&env[slot]);
                self.output(variable, &values)?;
            }
        }
        Ok(())
    }

    fn output(&mut self, variable: &Variable, values: &[Num]) -> Outcome {
        if variable.ty == Type::String {
            // Results hold numbers only.
            return Ok(());
        }
        self.locate(variable.place);
        self.spend(values.len() as u64, variable.place)?;
        // Values are written in the unit that the program gives.
        let units = variable.units.as_deref().unwrap_or("1");
        let unit = self.library.units.parse(units).ok().filter(|unit| unit.offset() == 0.0);
        let (units, scale) = unit.map_or(("1", 1.0), |unit| (units, unit.scale()));
        for (element, value) in values.iter().enumerate() {
            if variable.name.starts_with('#') {
                // Only the digital part of the program reads it.
                let made = self.c.variable(&variable.name, "1");
                let hidden = self.built(variable.place, made)?;
                let (left, right) = (Num::Id(self.kept(&hidden)), self.read(*value));
                let (left, right) = (self.plain(left), self.plain(right));
                let made = self.c.equation(&left, &right);
                self.built(variable.place, made)?;
                continue;
            }
            let name = element_name(&variable.name, &variable.dimensions, element);
            let name = self.unique(&format!("{}{name}", self.own.prefix));
            let made = self.c.variable(&name, units);
            let shown = self.built(variable.place, made)?;
            let left = Num::Id(self.kept(&shown));
            let right = self.multiply(*value, Num::Known(scale));
            let (left, right) = (self.plain(left), self.plain(right));
            let made = self.c.equation(&left, &right);
            self.built(variable.place, made)?;
        }
        Ok(())
    }

    // --- Steps

    fn longest_step(&mut self, frame: &Frame<'a>) -> Outcome {
        let last = frame.env.last().map_or(Num::Known(NO_LIMIT), |slot| slot[0]);
        let mut bounds = std::mem::take(&mut self.own.bounds);
        bounds.push(last);
        for bound in bounds {
            let bound = self.read(bound);
            if bound.known() == Some(NO_LIMIT) {
                continue;
            }
            let bound = self.seconds(bound);
            let made = self.c.bound_step(bound);
            self.built(self.module().place, made)?;
        }
        Ok(())
    }

    // --- Events

    /// Brings all that happens at moments into one sequence.
    fn sequence(&mut self, frame: &Frame<'a>) -> Outcome {
        let place = self.module().place;
        let reactions = std::mem::take(&mut self.own.reactions);
        let updates = std::mem::take(&mut self.own.updates);
        // Reading a value can need the last one of another variable.
        let mut done: HashMap<(u32, u32), Option<ExprId>> = HashMap::new();
        let mut assigned: Vec<Vec<Option<ExprId>>> =
            reactions.iter().map(|reaction| vec![None; reaction.updates.len()]).collect();
        loop {
            let keys: Vec<(u32, u32)> =
                self.own.retained.keys().filter(|key| !done.contains_key(key)).copied().collect();
            let mut more = false;
            for (reaction, ids) in reactions.iter().zip(&mut assigned) {
                for ((target, value), id) in reaction.updates.iter().zip(ids) {
                    let needed = match target {
                        Assigned::Hidden(_) => true,
                        Assigned::Element(slot, element) => {
                            self.own.retained.contains_key(&(*slot, *element))
                        }
                    };
                    if needed && id.is_none() {
                        *id = Some(self.id(*value));
                        more = true;
                    }
                }
            }
            for key in &keys {
                let value = frame.env[key.0 as usize][key.1 as usize];
                let id = self.id(value);
                let own = self.own.retained[key].id;
                done.insert(*key, (id != own).then_some(id));
            }
            if keys.is_empty() && !more {
                break;
            }
            self.spend(1, place)?;
        }
        let mut cases = Vec::new();
        let mut messages = Vec::new();
        let mut places = Vec::new();
        for (reaction, ids) in reactions.into_iter().zip(assigned) {
            let Reaction { trigger, updates, messages: own, place } = reaction;
            let updates = updates.into_iter().zip(ids).filter_map(|((target, _), id)| {
                let target = match target {
                    Assigned::Hidden(variable) => variable,
                    Assigned::Element(slot, element) => {
                        self.own.retained.get(&(slot, element))?.variable.clone()
                    }
                };
                Some((target, self.entry(id?, Unit::one(), false)))
            });
            cases.push((trigger, updates.collect::<Vec<_>>()));
            messages.push(own);
            places.push(place);
        }
        let mut last: Vec<(Expr, Expr)> = Vec::new();
        for (key, id) in &done {
            if let Some(id) = id {
                last.push((
                    self.own.retained[key].variable.clone(),
                    self.entry(*id, Unit::one(), false),
                ));
            }
        }
        // The order in a table of hashes is different each time.
        last.sort_by_key(|(variable, _)| match variable.kind() {
            ExprKind::Variable(id) => id.index(),
            _ => 0,
        });
        for (target, value) in updates {
            if let Assigned::Hidden(variable) = target {
                last.push((variable, self.plain(value)));
            }
        }
        let own = std::mem::take(&mut self.own.messages);
        if !(last.is_empty() && own.is_empty()) {
            cases.push((Trigger::Point, last));
            messages.push(own);
            places.push(place);
        }
        if cases.is_empty() {
            return Ok(());
        }
        self.locate(place);
        let borrowed: Vec<Vec<(&Expr, Expr)>> = cases
            .iter()
            .map(|(_, updates)| updates.iter().map(|(a, b)| (a, b.clone())).collect())
            .collect();
        let clauses: Vec<_> = cases
            .iter()
            .zip(&borrowed)
            .map(|((trigger, _), updates)| (trigger.clone(), &updates[..]))
            .collect();
        let made = self.c.sequence(&clauses);
        self.built(place, made)?;
        for (case, own) in messages.into_iter().enumerate() {
            for message in own {
                let message = self.with_texts(message, places[case])?;
                let made = self.c.say(case, &message);
                self.built(places[case], made)?;
            }
        }
        Ok(())
    }

    /// Fills in the texts among which a message chooses. Only now all of them
    /// are known.
    fn with_texts(&mut self, mut message: Message<Expr>, place: Place) -> Outcome<Message<Expr>> {
        for part in &mut message.parts {
            if let Part::Choice(_, texts) = part {
                // The first one tells how it is padded.
                let format = texts.first().map(|text| super::message::padding(text));
                let format = format.unwrap_or_default();
                let size =
                    |text: &std::sync::Arc<str>| 4 * text_steps(text.len().max(format.width));
                let steps = self.texts.list.iter().map(size).sum();
                self.spend(steps, place)?;
                *texts = self.texts.list.iter().map(|text| format.pad(text)).collect();
            }
        }
        Ok(message)
    }

    // --- Conditions

    /// A condition in which nothing stops a step, for an equation.
    pub(super) fn calm_condition(&mut self, condition: ExprId) -> Expr {
        let id = if self.moves(condition) {
            self.c.graph_mut().unary(rustscape_ir::UnaryOp::Quiet, condition)
        } else {
            condition
        };
        self.entry(id, Unit::one(), true)
    }

    /// Both conditions, without a look at what is assumed.
    pub(super) fn and_all(&mut self, a: Truth, b: Truth) -> Truth {
        match (a, b) {
            (Truth::Known(true), other) | (other, Truth::Known(true)) => other,
            (Truth::Known(false), _) | (_, Truth::Known(false)) => Truth::Known(false),
            (Truth::Id(a), Truth::Id(b)) => {
                Truth::Id(self.c.graph_mut().binary(BinaryOp::And, a, b))
            }
        }
    }

    /// `analog initial`, which runs before everything else.
    fn before(&mut self, frame: &mut Frame<'a>) -> Outcome {
        let list = &self.module().initial;
        if list.is_empty() {
            return Ok(());
        }
        let place: Place = list[0].place;
        self.react(frame, Trigger::Start, true, list, place)
    }

    /// Reports something that this release cannot do.
    pub(super) fn unsupported(&mut self, place: Place, message: &str, help: &str) -> Reported {
        self.error_help(place, "unsupported", message, help)
    }
}
