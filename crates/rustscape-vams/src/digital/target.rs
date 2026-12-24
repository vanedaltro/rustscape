//! What gets a value.

use rustscape_digital::{Declared, Edge, Op, Part, Term, Variable as Place, Watched};

use super::select::{Selected, Thing, plain};
use super::{Elaborator, Type};
use crate::report::{Outcome, Reported};
use crate::syntax::{Kind, Node};

/// How something gets its value.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Use {
    /// `=` in a procedure, or an argument for an output.
    Blocking,
    /// `<=` in a procedure.
    Later,
}

/// One or several places for a value, the highest bits first.
pub(super) struct Target<'t> {
    parts: Vec<Selected<'t>>,
}

impl Target<'_> {
    pub fn kind(&self) -> Type {
        match &self.parts[..] {
            [one] => one.kind(),
            parts => {
                let width = parts.iter().map(|part| part.kind().width()).sum();
                Type::Bits { width, signed: false }
            }
        }
    }
}

/// How a delayed assignment waits, besides a delay.
#[derive(Clone, Copy)]
pub(super) enum Waiting<'t> {
    /// Not at all, or for the delay that [`Op::Later`] has set.
    Until { delayed: bool },
    /// For an event of a list, perhaps several times.
    Event { watch: u32, count: Option<Node<'t>> },
}

impl<'t> Elaborator<'_, 't> {
    /// Finds out what an assignment in a procedure changes.
    pub(super) fn target(
        &mut self,
        scope: usize,
        node: Node<'t>,
        usage: Use,
    ) -> Outcome<Target<'t>> {
        let mut parts = Vec::new();
        self.target_parts(scope, node, usage, &mut parts)?;
        if parts.is_empty() {
            return Err(Reported);
        }
        Ok(Target { parts })
    }

    fn target_parts(
        &mut self,
        scope: usize,
        node: Node<'t>,
        usage: Use,
        parts: &mut Vec<Selected<'t>>,
    ) -> Outcome {
        let node = plain(node);
        if node.kind() == Kind::Concat {
            for part in node.expressions() {
                let first = parts.len();
                self.target_parts(scope, part, usage, parts)?;
                if parts[first..].iter().any(|part| part.kind() == Type::Real) {
                    let message = "a real variable cannot stand within `{ }`";
                    return Err(self.error(part.place(), "type-mismatch", message));
                }
            }
            return Ok(());
        }
        if node.kind() != Kind::Name {
            let message = format!("`{}` cannot get a value", crate::report::shorten(&node.text()));
            return Err(self.error(node.place(), "invalid-target", message));
        }
        let own = self.select(scope, node)?;
        let variable = match own.thing {
            Thing::Variable(variable) => variable,
            Thing::Net(net) => {
                let message = format!(
                    "`{}` is a net, which cannot get a value in a procedure",
                    self.nets[net].name
                );
                let help = "declare it as `reg`, or use `assign` outside of the procedure";
                return Err(self.error_help(node.place(), "invalid-target", message, help));
            }
        };
        if own.shape.declared == Declared::Event {
            let message = format!("the event `{}` has no value", node.text());
            return Err(self.error(node.place(), "invalid-target", message));
        }
        if usage == Use::Later && self.scopes[self.variables[variable].scope].automatic {
            let message = format!(
                "`{}` may not exist any more when the assignment happens",
                self.variables[variable].name
            );
            let help = "use `=` for variables of an automatic task";
            return Err(self.error_help(node.place(), "invalid-target", message, help));
        }
        parts.push(own);
        Ok(())
    }

    /// Takes the value from the stack and stores it now.
    pub(super) fn store(&mut self, scope: usize, target: &Target<'t>) -> Outcome {
        self.each_part(target, |own, part| {
            let place = own.variable_place(part)?;
            let (element, bits) = own.positions(scope, part)?;
            own.op(Op::Store { variable: place, element, part: bits });
            Ok(())
        })
    }

    /// Takes the value from the stack and stores it after everything else at
    /// the present time or later.
    pub(super) fn schedule(
        &mut self,
        scope: usize,
        target: &Target<'t>,
        waiting: Waiting<'t>,
    ) -> Outcome {
        if let Waiting::Event { watch, count } = waiting {
            return self.schedule_event(scope, target, watch, count);
        }
        let delayed = matches!(waiting, Waiting::Until { delayed: true });
        self.each_part(target, |own, part| {
            let Place::Signal(signal) = own.variable_place(part)? else { return Err(Reported) };
            let (element, bits) = own.positions(scope, part)?;
            own.op(Op::Schedule { signal, element, part: bits, delayed });
            Ok(())
        })
    }

    /// Another process waits for the event and then stores the value.
    fn schedule_event(
        &mut self,
        scope: usize,
        target: &Target<'t>,
        watch: u32,
        count: Option<Node<'t>>,
    ) -> Outcome {
        self.each_part(target, |own, part| {
            let Place::Signal(signal) = own.variable_place(part)? else { return Err(Reported) };
            let (element, bits) = own.positions(scope, part)?;
            if let Some(count) = count {
                own.count(scope, count)?;
            }
            let entry = own.aside(|own| {
                own.wait_events(watch, count.is_some());
                own.op(Op::Schedule { signal, element, part: bits, delayed: false });
                Ok(())
            })?;
            let values =
                1 + u32::from(element) + u32::from(bits.is_some()) + u32::from(count.is_some());
            own.op(Op::Detach { entry, values });
            Ok(())
        })
    }

    /// Runs `inner` for each part with its value on the stack.
    fn each_part(
        &mut self,
        target: &Target<'t>,
        mut inner: impl FnMut(&mut Self, &Selected<'t>) -> Outcome,
    ) -> Outcome {
        if let [one] = &target.parts[..] {
            return inner(self, one);
        }
        let mut offset = target.kind().width();
        for part in &target.parts {
            let width = part.kind().width();
            offset -= width;
            self.op(Op::Slice { offset, width });
            inner(self, part)?;
        }
        self.op(Op::Drop(1));
        Ok(())
    }

    fn variable_place(&mut self, part: &Selected<'t>) -> Outcome<Place> {
        let Thing::Variable(variable) = part.thing else { return Err(Reported) };
        self.place_of(variable, part.place)
    }

    /// Puts the positions of an element and of a bit on the stack, as far as
    /// there are.
    fn positions(&mut self, scope: usize, part: &Selected<'t>) -> Outcome<(bool, Option<u32>)> {
        self.element_index(scope, &part.elements, &part.dimensions)?;
        let bits = self.bit_index(scope, part.bits, part.shape)?;
        Ok((!part.elements.is_empty(), bits))
    }

    /// The parts of signals that `assign` or `force` in a procedure holds.
    pub(super) fn held(
        &mut self,
        scope: usize,
        node: Node<'t>,
        force: bool,
    ) -> Outcome<(Vec<Part>, Type)> {
        let node = plain(node);
        let nodes: Vec<Node<'t>> =
            if node.kind() == Kind::Concat { node.expressions().collect() } else { vec![node] };
        let mut kind = None;
        for node in &nodes {
            if plain(*node).kind() != Kind::Name {
                continue;
            }
            let own = self.select(scope, plain(*node))?;
            let wrong = match own.thing {
                Thing::Net(_) => !force,
                Thing::Variable(_) => !own.is_whole(),
            };
            if wrong || own.shape.declared == Declared::Event {
                let message = if force {
                    "`force` and `release` need whole variables, or nets"
                } else {
                    "`assign` and `deassign` in a procedure need whole variables"
                };
                return Err(self.error(node.place(), "invalid-target", message));
            }
            kind = Some(own.kind()).filter(|_| nodes.len() == 1);
        }
        let Some(parts) = self.fixed_parts(scope, node)? else {
            let message = "the target must be known before the run";
            return Err(self.error(node.place(), "invalid-target", message));
        };
        let width = parts.iter().map(|part| part.width).sum();
        Ok((parts, kind.unwrap_or(Type::Bits { width, signed: false })))
    }

    /// The term that waits for any change of a signal.
    /// Terms for all signals of which something is read.
    pub(super) fn changes_of(inputs: &[Part]) -> Vec<Term> {
        signals_of(inputs).into_iter().map(Self::any_change).collect()
    }

    pub(super) fn any_change(signal: u32) -> Term {
        Term { edge: Edge::Any, inputs: vec![signal], watched: Watched::Signal }
    }
}

/// The signals of some parts in rising order, each one once.
pub(super) fn signals_of(parts: &[Part]) -> Vec<u32> {
    let mut result: Vec<u32> = parts.iter().map(|part| part.signal).collect();
    result.dedup();
    result
}
