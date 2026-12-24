//! Hints that keep the search for a solution from going too far at once.

use rustscape_units::Unit;

use crate::analog::Limit;
use crate::builder::{Built, ComponentBuilder};
use crate::diagnostic::Origin;
use crate::expr::Expr;
use crate::graph::{BinaryOp, UnaryOp};
use crate::lower::Term;
use crate::moment::{larger, zero_like};

impl ComponentBuilder<'_> {
    /// Limits how far a value moves in one iteration of the search for a
    /// solution. `limited` makes the value to go to from the proposed one and
    /// the one before.
    ///
    /// The whole step is shortened so that no value goes further than its
    /// limit. A solution is accepted only where nothing had to be limited, so
    /// that it does not depend on limits.
    ///
    /// # Errors
    ///
    /// Fails if a value is no number or their units differ.
    #[track_caller]
    pub fn limit(
        &mut self,
        argument: &Expr,
        limited: impl FnOnce(&Expr, &Expr) -> Expr,
    ) -> Built<()> {
        let origin = self.here();
        let argument = self.number(argument)?;
        let unit = argument.unit.clone();
        let count = self.component.analog.limits.len();
        let proposed = self.hidden_discrete(&format!("proposed#{count}"), unit.clone(), &origin);
        let before = self.hidden_discrete(&format!("before#{count}"), unit.clone(), &origin);
        let limited = limited(&proposed, &before);
        self.push_limit(&argument, (&proposed, &before), &limited, origin)
    }

    /// Like [`ComponentBuilder::limit`] for a value to go to that was made
    /// before, from two discrete variables that stand for the proposed value
    /// and the one before. No event may assign them.
    ///
    /// # Errors
    ///
    /// Fails like [`ComponentBuilder::limit`], or if the two are no variables.
    #[track_caller]
    pub fn limit_with(
        &mut self,
        argument: &Expr,
        (proposed, before): (&Expr, &Expr),
        limited: &Expr,
    ) -> Built<()> {
        let origin = self.here();
        let argument = self.number(argument)?;
        self.push_limit(&argument, (proposed, before), limited, origin)
    }

    fn push_limit(
        &mut self,
        argument: &Term,
        (proposed, before): (&Expr, &Expr),
        limited: &Expr,
        origin: Origin,
    ) -> Built<()> {
        let limited = self.number(limited)?;
        self.component.expect_unit("limit to", &argument.unit, &argument.origin, &limited)?;
        let limit = Limit {
            argument: argument.id,
            proposed: self.variable_id(proposed)?,
            before: self.variable_id(before)?,
            limited: limited.id,
            origin,
        };
        self.component.analog.limits.push(limit);
        Ok(())
    }

    /// Limits the voltage of a junction whose current grows by a factor of e
    /// with each `thermal`. Above `critical`, the current instead of the
    /// voltage follows the proposed step.
    ///
    /// # Errors
    ///
    /// Fails if the units differ.
    #[track_caller]
    pub fn limit_junction(&mut self, voltage: &Expr, thermal: &Expr, critical: &Expr) -> Built<()> {
        self.limit(voltage, |new, old| {
            let zero = zero_like(new);
            let far = (new - old).apply(UnaryOp::Abs).combine(BinaryOp::Greater, thermal * 2.0);
            let limits = new.combine(BinaryOp::Greater, critical).combine(BinaryOp::And, far);
            let factor = 1.0 + (new - old) / thermal;
            let growing = factor.combine(BinaryOp::Greater, 0.0);
            // Both sides are computed, so the logarithm needs a valid argument.
            let safe = |x: &Expr| larger(x, &Expr::from(f64::MIN_POSITIVE)).apply(UnaryOp::Ln);
            let from_open = growing.select(old + thermal * safe(&factor), critical);
            let from_closed = thermal * safe(&(new / thermal));
            let value = old.combine(BinaryOp::Greater, zero).select(from_open, from_closed);
            limits.select(value, new)
        })
    }

    /// Limits the voltage at the gate of a field-effect transistor, in volts,
    /// around its threshold.
    ///
    /// # Errors
    ///
    /// Fails if a value is no voltage.
    #[track_caller]
    pub fn limit_gate(&mut self, voltage: &Expr, threshold: &Expr) -> Built<()> {
        use BinaryOp::{GreaterEqual, LessEqual, Maximum, Minimum};
        let volts = |x: f64| Expr::quantity(x, "V");
        self.limit(voltage, |new, old| {
            let wide = (old - threshold).apply(UnaryOp::Abs) * 2.0 + volts(2.0);
            let narrow = &wide / 2.0 + volts(2.0);
            let on = threshold + volts(3.5);
            let falls = new.combine(LessEqual, old);
            // Well above the threshold.
            let closing = new.combine(GreaterEqual, &on).select(
                new.combine(Maximum, old - &narrow),
                new.combine(Maximum, threshold + volts(2.0)),
            );
            let far = falls.select(closing, new.combine(Minimum, old + &wide));
            // Between the threshold and there.
            let middle = falls.select(
                new.combine(Maximum, threshold - volts(0.5)),
                new.combine(Minimum, threshold + volts(4.0)),
            );
            // Below the threshold.
            let edge = threshold + volts(0.5);
            let opening =
                new.combine(LessEqual, &edge).select(new.combine(Minimum, old + &narrow), &edge);
            let below = falls.select(new.combine(Maximum, old - &wide), opening);
            old.combine(GreaterEqual, threshold)
                .select(old.combine(GreaterEqual, &on).select(far, middle), below)
        })
    }

    /// The exponential function of a plain number, with a limit on how far its
    /// argument moves in one iteration. The solution is that of the
    /// exponential function itself.
    ///
    /// # Errors
    ///
    /// Fails if the argument is no plain number.
    #[track_caller]
    pub fn limited_exponential(&mut self, argument: &Expr) -> Built<Expr> {
        let term = self.number(argument)?;
        self.component.expect_unit("use as an exponent", &Unit::one(), &term.origin, &term)?;
        self.limit_junction(argument, &Expr::from(1.0), &Expr::from(10.0))?;
        Ok(argument.apply(UnaryOp::Exp))
    }
}
