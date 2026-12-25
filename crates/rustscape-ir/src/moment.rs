//! Moments at which a model does something, and what it can ask of the run.

use rustscape_units::Unit;

use crate::analog::{Phase, StepBound};
use crate::builder::{Built, Case, ComponentBuilder, Joint};
use crate::diagnostic::{Diagnostic, Origin};
use crate::expr::{Expr, ExprKind};
use crate::graph::{BinaryOp, UnaryOp};
use crate::lower::{Term, second};
use crate::model::{Action, Crossing, Direction, Stop, Trigger};

/// Zero with the unit of a value.
#[track_caller]
pub(crate) fn zero_like(value: &Expr) -> Expr {
    value * 0.0
}

/// A condition that is always, or never, true.
#[track_caller]
pub(crate) fn constant(truth: bool) -> Expr {
    Expr::from(1.0).combine(BinaryOp::Equal, f64::from(truth))
}

/// The larger of two values.
#[track_caller]
pub(crate) fn larger(a: &Expr, b: &Expr) -> Expr {
    a.combine(BinaryOp::Maximum, b)
}

impl Crossing<Expr> {
    /// Watches a value pass through zero in either direction.
    #[must_use]
    #[track_caller]
    pub fn of(value: &Expr) -> Self {
        let zero = zero_like(value);
        Self {
            above: value.combine(BinaryOp::Greater, &zero),
            below: value.combine(BinaryOp::Less, &zero),
            rising: constant(true),
            falling: constant(true),
            size: value.apply(UnaryOp::Abs),
            time_tolerance: None,
            value_tolerance: None,
            from_zero: false,
        }
    }

    /// Counts only crossings in one direction.
    #[must_use]
    #[track_caller]
    pub fn direction(mut self, direction: Direction) -> Self {
        self.rising = constant(direction != Direction::Falling);
        self.falling = constant(direction != Direction::Rising);
        self
    }

    /// Counts crossings in the direction that a value gives at that moment: 1
    /// for rising, -1 for falling and 0 for both. Others count nothing.
    #[must_use]
    #[track_caller]
    pub fn toward(mut self, direction: &Expr) -> Self {
        let is = |number: f64| direction.combine(BinaryOp::Equal, number);
        self.rising = is(1.0).combine(BinaryOp::Or, is(0.0));
        self.falling = is(-1.0).combine(BinaryOp::Or, is(0.0));
        self
    }

    /// Counts crossings only while a condition holds.
    #[must_use]
    #[track_caller]
    pub fn enabled(mut self, condition: &Expr) -> Self {
        self.rising = self.rising.combine(BinaryOp::And, condition);
        self.falling = self.falling.combine(BinaryOp::And, condition);
        self
    }

    /// Asks for the event at most this many seconds after the crossing.
    #[must_use]
    pub fn within(mut self, time: &Expr) -> Self {
        self.time_tolerance = Some(time.clone());
        self
    }

    /// Asks for the event while the value has at most this size, as far as it
    /// does not jump.
    #[must_use]
    pub fn closer_than(mut self, value: &Expr) -> Self {
        self.value_tolerance = Some(value.clone());
        self
    }

    /// The event.
    #[must_use]
    pub fn trigger(self) -> Trigger<Expr> {
        Trigger::Crosses(Box::new(self))
    }

    /// An event at the moment the value becomes positive and also at the
    /// start, if it is positive then.
    #[must_use]
    #[track_caller]
    pub fn or_above_at_start(self) -> Trigger<Expr> {
        let first = self.above.combine(BinaryOp::And, &self.rising);
        let first = Expr::new(first.kind().clone(), self.above.origin().clone());
        let crossing = Self { falling: constant(false), from_zero: true, ..self };
        Trigger::Any(vec![
            Trigger::While(Box::new(Trigger::Start), first),
            Trigger::Crosses(Box::new(crossing)),
        ])
    }
}

/// What an expression in a trigger must be.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Operand {
    Condition,
    /// A time or a time span.
    Time,
    /// Any number.
    Size,
    /// A number like the last size.
    SizeLimit,
}

impl<E> Trigger<E> {
    /// What each of the operands must be.
    pub(crate) fn operand_kinds(&self) -> Vec<Operand> {
        match self {
            Self::Start | Self::End | Self::Point => Vec::new(),
            Self::BecomesTrue(_) => vec![Operand::Condition],
            Self::Any(list) | Self::All(list) => {
                list.iter().flat_map(Self::operand_kinds).collect()
            }
            Self::While(trigger, _) => {
                trigger.operand_kinds().into_iter().chain([Operand::Condition]).collect()
            }
            Self::Unless(yes, no) => {
                yes.operand_kinds().into_iter().chain(no.operand_kinds()).collect()
            }
            Self::Timer(_, period) => vec![Operand::Time; 1 + usize::from(period.is_some())],
            Self::Crosses(crossing) => {
                let mut kinds = vec![Operand::Condition; 4];
                kinds.push(Operand::Size);
                kinds.extend(crossing.time_tolerance.iter().map(|_| Operand::Time));
                kinds.extend(crossing.value_tolerance.iter().map(|_| Operand::SizeLimit));
                kinds
            }
        }
    }
}

impl ComponentBuilder<'_> {
    /// Adds events that happen one after another. Unlike in
    /// [`ComponentBuilder::clause`], each case that is triggered makes its
    /// assignments, and computes them from the values that the cases before it
    /// left. Cases of one sequence may assign the same variables. Continuous variables
    /// keep their values from before the first case.
    ///
    /// # Errors
    ///
    /// Fails like [`ComponentBuilder::when`].
    #[track_caller]
    pub fn sequence(&mut self, cases: &[Case]) -> Built<()> {
        let origin = self.here();
        self.whole_clause(cases, &origin, Joint::Sequence)
    }

    /// Whether the present analysis goes by one of some names: `dc`, `ac`,
    /// `noise`, `tran`, `ic` for the start of a simulation in time, and
    /// `static` for every operating point. Other names never fit.
    ///
    /// The simulator sets this; see [`Phase`].
    #[must_use]
    #[track_caller]
    pub fn analysis(&mut self, names: &[&str]) -> Expr {
        let origin = self.here();
        let phase = self.phase(&origin);
        let fits = Phase::ALL.into_iter().filter(|p| names.iter().any(|name| p.is_called(name)));
        let is = |p: Phase| {
            let code = Expr::new(ExprKind::Quantity(p.code(), Unit::one()), origin.clone());
            Expr::new(ExprKind::Binary(BinaryOp::Equal, phase.clone(), code), origin.clone())
        };
        let any = |a, b| Expr::new(ExprKind::Binary(BinaryOp::Or, a, b), origin.clone());
        fits.map(is).reduce(any).unwrap_or_else(|| constant(false))
    }

    fn phase(&mut self, origin: &Origin) -> Expr {
        if let Some(id) = self.component.analog.phases.first() {
            return Expr::new(ExprKind::Variable(*id), origin.clone());
        }
        let phase = self.hidden_discrete("analysis#", Unit::one(), origin);
        let id = self.variable_id(&phase).expect("the variable was just declared");
        self.component.analog.phases.push(id);
        phase
    }

    /// Stops the simulation at an event, after all that happens at the same
    /// moment. After [`Stop::Finish`], events at the end of the simulation
    /// follow.
    ///
    /// # Errors
    ///
    /// Fails if a condition of the trigger is none.
    #[track_caller]
    pub fn stop_on(&mut self, trigger: &Trigger<Expr>, how: Stop) -> Built<()> {
        let origin = self.here();
        self.whole_clause(&[(trigger.clone(), &[])], &origin, Joint::Clause)?;
        if let Some(event) = self.component.events.last_mut() {
            event.stop = Some(how);
        }
        Ok(())
    }

    /// Tells the simulator that something jumps or bends at an event, although
    /// no variable is assigned. The integration starts again there.
    ///
    /// Jumps that follow from events, conditions and operators are known
    /// without this.
    ///
    /// # Errors
    ///
    /// Fails if a condition of the trigger is none.
    #[track_caller]
    pub fn discontinuity(&mut self, trigger: &Trigger<Expr>) -> Built<()> {
        let origin = self.here();
        self.whole_clause(&[(trigger.clone(), &[])], &origin, Joint::Clause)
    }

    /// Limits the length of the next step to a time that may change during the
    /// simulation. The smallest of several limits counts. A limit below the
    /// shortest possible step asks for that step, and a run that would never end with
    /// such steps fails. Use an infinite time where nothing is asked for.
    ///
    /// # Errors
    ///
    /// Fails if the value is not a time.
    #[track_caller]
    pub fn bound_step(&mut self, longest: impl Into<Expr>) -> Built<()> {
        let origin = self.here();
        let longest = self.number(&longest.into())?;
        self.component.expect_unit("use as a step", &second(), &origin, &longest)?;
        self.component.analog.step_bounds.push(StepBound { longest: longest.id, origin });
        Ok(())
    }

    /// Adds one equation that is the first of two while a condition holds, and
    /// the second otherwise. Each is given by its two sides, and the units of
    /// the two equations may differ.
    ///
    /// A switch, for example, has either a given potential or a given flow.
    ///
    /// # Errors
    ///
    /// Fails if the condition is none or the sides of an equation do not fit
    /// each other.
    #[track_caller]
    pub fn either(
        &mut self,
        condition: impl Into<Expr>,
        first: (&Expr, &Expr),
        second: (&Expr, &Expr),
    ) -> Built<()> {
        let origin = self.here();
        let condition = condition.into();
        let mut residual = |(left, right): (&Expr, &Expr)| -> Built<Expr> {
            let difference = left - right;
            let unit = self.number(&difference)?.unit;
            // One SI unit, so that both residuals are plain numbers.
            let one = ExprKind::Quantity(1.0, Unit::si(unit.dimension()));
            Ok(difference / Expr::new(one, left.origin().clone()))
        };
        let (first, second) = (residual(first)?, residual(second)?);
        self.relate(&condition.select(first, second), &Expr::from(0.0), &origin)
    }

    /// Adds an equation that messages place at an origin.
    pub(crate) fn relate(&mut self, left: &Expr, right: &Expr, origin: &Origin) -> Built<()> {
        self.equation(Expr::new(left.kind().clone(), origin.clone()), right)
    }

    /// Adds an assertion that messages place at an origin.
    pub(crate) fn demand(&mut self, condition: &Expr, text: &str, origin: &Origin) -> Built<()> {
        let condition = Expr::new(condition.kind().clone(), origin.clone());
        self.assert(condition, text, Action::Error)
    }

    /// Checks that an expression is a single number.
    pub(crate) fn number(&mut self, expr: &Expr) -> Built<Term> {
        let term = self.component.lower(self.library, expr)?;
        self.component.reject_previous(&term)?;
        self.scalar(&term)?;
        if term.boolean {
            return Err(Diagnostic::error("type-mismatch", "expected a number, found a condition")
                .at(&term.origin, "is true or false"));
        }
        Ok(term)
    }
}
