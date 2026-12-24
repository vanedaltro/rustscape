//! Delays and events.

use rustscape_digital::{Delay, Edge, Op, Term, Value, Watched};

use super::expression::typical;
use super::select::plain;
use super::target::signals_of;
use super::{Elaborator, Symbol, Type};
use crate::report::{Outcome, Reported};
use crate::syntax::{Kind, Node};

impl<'t> Elaborator<'_, 't> {
    /// How many ticks the unit and the precision of a module have.
    pub(super) fn ticks(&self, scope: usize) -> (u64, u64) {
        let (unit, precision) = self.scopes[scope].timescale;
        let ticks =
            |exponent: i32| 10_u64.saturating_pow(u32::try_from(exponent - self.tick).unwrap_or(0));
        (ticks(unit), ticks(precision))
    }

    /// Leaves a delay in ticks on the stack.
    fn delay_value(&mut self, scope: usize, node: Node<'t>) -> Outcome {
        self.natural(scope, node)?;
        let (unit, precision) = self.ticks(scope);
        self.op(Op::Delay { unit, precision });
        Ok(())
    }

    /// The only delay of `#` in a procedure.
    pub(super) fn procedural_delay(&mut self, scope: usize, node: Node<'t>) -> Outcome {
        let mut values = node.expressions();
        let (Some(value), None) = (values.next(), values.next()) else {
            let message = "a statement has one delay";
            return Err(self.error(node.place(), "wrong-arguments", message));
        };
        self.no_function(node, "a delay")?;
        self.reads(|own| own.delay_value(scope, value)).map(|_| ())
    }

    /// Rejects what would let a function wait.
    pub(super) fn no_function(&self, node: Node<'t>, what: &str) -> Outcome {
        if self.in_function {
            let message = format!("{what} cannot stand in a function, which takes no time");
            return Err(self.error(node.place(), "misplaced", message));
        }
        Ok(())
    }

    /// The constant delays of a net, a gate or `assign`, up to three.
    pub(super) fn delays(
        &mut self,
        scope: usize,
        node: Node<'t>,
        most: usize,
    ) -> Outcome<Vec<u64>> {
        let (unit, precision) = self.ticks(scope);
        // `#(1, 2)` after a name looks like the parameters of a module.
        let values: Vec<Node<'t>> = if node.kind() == Kind::ParameterValues {
            node.all(Kind::Connection).filter_map(|one| one.expressions().next()).collect()
        } else {
            node.expressions().collect()
        };
        if values.is_empty() || values.len() > most {
            let message = format!("there can be between 1 and {most} delays here");
            return Err(self.error(node.place(), "wrong-arguments", message));
        }
        let mut result = Vec::with_capacity(values.len());
        for value in values {
            let found = match self.quietly(|own| own.constant(scope, value)) {
                Some(found) => found,
                None if self.kind(scope, value).is_ok() => {
                    let what = "a delay outside of procedures that is not constant";
                    return Err(self.refuse(value.place(), what, "6.1.3"));
                }
                None => return Err(Reported),
            };
            let ticks = match &found.value {
                Value::Bits(bits) => bits.to_u64().and_then(|count| count.checked_mul(unit)),
                Value::Real(value) if *value >= 0.0 => {
                    #[expect(clippy::cast_precision_loss, reason = "a unit is a power of ten")]
                    let steps = value * (unit / precision) as f64;
                    let steps = rustscape_digital::from_real(steps, 128).to_u64();
                    steps.and_then(|steps| steps.checked_mul(precision))
                }
                Value::Real(_) => None,
            };
            result.push(ticks.ok_or_else(|| {
                let message = "a delay must be a known number that is not negative, and not more \
                    ticks than the time can count";
                self.error(value.place(), "invalid-value", message)
            })?);
        }
        Ok(result)
    }

    /// The delay of something that drives nets.
    pub(super) fn driver_delay(
        &mut self,
        scope: usize,
        node: Option<Node<'t>>,
        most: usize,
    ) -> Outcome<Delay> {
        let Some(node) = node else { return Ok(Delay::default()) };
        let values = self.delays(scope, node, most)?;
        Ok(match values[..] {
            [all] => Delay { rise: all, fall: all, off: all },
            [rise, fall] => Delay { rise, fall, off: rise.min(fall) },
            [rise, fall, off, ..] => Delay { rise, fall, off },
            [] => Delay::default(),
        })
    }

    // --- Events

    /// The number of a list of events, which can be written later.
    pub(super) fn new_watch(&mut self, terms: Vec<Term>) -> u32 {
        self.out.program.watches.push(terms);
        super::emit::position(self.out.program.watches.len() - 1)
    }

    /// The events after `@`, for [`Op::WaitEvent`].
    pub(super) fn events(&mut self, scope: usize, node: Node<'t>) -> Outcome<u32> {
        self.no_function(node, "an event")?;
        let list = node.child(Kind::Events).ok_or(Reported)?;
        if list.has("*") {
            let message = "`@*` needs a statement behind it";
            return Err(self.error(list.place(), "misplaced", message));
        }
        let (terms, _) = self.reads(|own| {
            let mut terms = Vec::new();
            for event in list.nodes() {
                terms.push(own.event(scope, event)?);
            }
            Ok(terms)
        })?;
        Ok(self.new_watch(terms))
    }

    pub(super) fn event(&mut self, scope: usize, node: Node<'t>) -> Outcome<Term> {
        let edge = match node.kind() {
            Kind::EdgeEvent if node.has("posedge") => Edge::Rising,
            Kind::EdgeEvent if node.has("negedge") => Edge::Falling,
            Kind::EdgeEvent | Kind::StepEvent if self.mixed.is_some() => {
                let message = format!("`{}` cannot stand in a digital procedure", node.text());
                let help = if node.kind() == Kind::StepEvent {
                    "use `initial`, or this event in an analog block"
                } else {
                    "rustscape has no access to single drivers"
                };
                return Err(self.error_help(node.place(), "unsupported", message, help));
            }
            Kind::EdgeEvent | Kind::StepEvent => {
                return Err(self.session.digital(node.place(), &format!("`{}`", node.text())));
            }
            _ => Edge::Any,
        };
        let node = if node.kind() == Kind::EdgeEvent {
            node.expressions().next().ok_or(Reported)?
        } else {
            node
        };
        let node = plain(typical(node));
        if edge == Edge::Any
            && let Some(term) = self.analog_event(scope, node)?
        {
            return Ok(term);
        }
        if node.kind() == Kind::Name
            && let Symbol::Variable(variable) = self.find(scope, node)?.symbol
            && self.variables[variable].shape.declared == rustscape_digital::Declared::Event
        {
            if edge != Edge::Any {
                let message = "a named event has no edges";
                return Err(self.error(node.place(), "type-mismatch", message));
            }
            return Ok(Self::any_change(self.variables[variable].signal));
        }
        let kind = self.kind(scope, node)?;
        if kind == Type::Real && edge != Edge::Any {
            let message = "a real number has no edges";
            return Err(self.error(node.place(), "type-mismatch", message));
        }
        if let Some([part]) = self.fixed_parts(scope, node)?.as_deref() {
            let whole = kind == Type::Real || self.signal_width(part.signal) == Some(part.width);
            let watched = if edge == Edge::Any && whole {
                Some(Watched::Signal)
            } else {
                (edge != Edge::Any || part.width == 1).then_some(Watched::Bit(part.offset))
            };
            if let Some(watched) = watched {
                return Ok(Term { edge, inputs: vec![part.signal], watched });
            }
        }
        let before = std::mem::replace(&mut self.out.reads_local, false);
        let procedure = self.in_procedure(false);
        let entry = self.reads(|own| own.aside(|own| own.natural(scope, node).map(|_| ())));
        self.in_procedure(procedure);
        let local = std::mem::replace(&mut self.out.reads_local, before);
        let (entry, inputs) = entry?;
        if local {
            let what = "an event with a variable of an automatic task";
            return Err(self.refuse(node.place(), what, "9.7.2"));
        }
        let inputs = signals_of(&inputs);
        Ok(Term { edge, inputs, watched: Watched::Code(entry) })
    }

    /// Leaves the number of repetitions on the stack.
    pub(super) fn count(&mut self, scope: usize, node: Node<'t>) -> Outcome {
        let mut kind = self.natural(scope, node)?;
        if kind == Type::Real {
            kind = Type::Bits { width: 64, signed: true };
            self.adapt(Type::Real, kind);
        }
        self.op(Op::Count(kind.is_signed()));
        Ok(())
    }

    /// Waits for events, perhaps as often as the count on the stack says.
    pub(super) fn wait_events(&mut self, watch: u32, repeated: bool) {
        if !repeated {
            self.op(Op::WaitEvent(watch));
            return;
        }
        let begin = self.here();
        let end = self.jump(Op::Again(0));
        self.op(Op::WaitEvent(watch));
        self.op(Op::Jump(begin));
        self.land(end);
    }
}
