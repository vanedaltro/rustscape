//! Explains what a run did: why a variable has its value, where a change comes
//! from, and what makes a run slow.
//!
//! A run keeps nothing for such questions. Runs repeat to the last bit, so the
//! run is made again and watched: by a [`MomentRecorder`] for a value at one
//! moment, by a [`SpanRecorder`] for a change, and by a [`WorkRecorder`] for the
//! work of a span.
//!
//! "Because" has two meanings here, and answers do not mix them. For a value at
//! a moment, it is the equation that determines the variable, with its terms. For
//! a change, it is the share that the linear model of the run gives to each state,
//! input and event.

mod blame;
mod change;
mod lines;
mod moment;
mod record;
mod slow;
mod terms;
mod whole;

use std::fmt;

use rustscape_ir::{Diagnostic, Model};
use rustscape_units::{Base, Dimension, Ratio, Temperature, Unit};

pub use change::{CauseKind, ChangeCause, ExplainedChange};
pub use moment::{
    ActiveCondition, Assignment, Determination, ExplainedValue, LinkedGroup, MomentRecorder,
    ValueEquation, ValueTerm,
};
pub use record::SpanRecorder;
pub(crate) use slow::Failures;
pub use slow::{FailedIteration, SlowStretch, StepLimit, WorkRecorder};

use crate::simulator::{Outcome, Simulator};
use lines::Key;

/// A variable that was asked about.
#[derive(Debug, Clone, PartialEq)]
pub struct AskedVariable {
    /// Its name.
    pub name: String,
    /// The component that it belongs to; the name of the model for the outermost.
    pub component: String,
    /// The unit that it was declared with. A derivative has SI units.
    pub unit: Unit,
    /// Its typical size in SI units.
    pub size: f64,
}

/// Sorts a list by a number, the largest first. Those with equal numbers keep their
/// order. There is one function that sorts for all lists, since each more is large.
#[inline]
pub(crate) fn largest_first<T>(list: &mut Vec<T>, size: impl Fn(&T) -> u64) {
    let mut order: Vec<(u64, usize)> =
        list.iter().enumerate().map(|(place, own)| (u64::MAX - size(own), place)).collect();
    order.sort_unstable();
    let mut old: Vec<Option<T>> = list.drain(..).map(Some).collect();
    list.extend(order.into_iter().filter_map(|(_, place)| old[place].take()));
}

/// The size of a number without its sign, for [`largest_first`]. Positive floats have
/// the order of their bits.
#[inline]
fn magnitude(value: f64) -> u64 {
    value.abs().to_bits()
}

/// Six digits are enough to read.
#[inline]
fn number(value: f64) -> String {
    let short: f64 = format!("{value:.5e}").parse().unwrap_or(value);
    let size = short.abs();
    if short == 0.0 || (1e-4..1e7).contains(&size) || !short.is_finite() {
        // Without the sign of a negative zero.
        (short + 0.0).to_string()
    } else {
        format!("{short:e}")
    }
}

#[inline]
fn with_unit(value: f64, unit: &Unit) -> String {
    match unit.to_string().as_str() {
        "1" => number(value),
        unit => format!("{} {unit}", number(value)),
    }
}

impl AskedVariable {
    #[inline]
    fn of(run: &Simulator, (variable, element, order): Key) -> Self {
        let model = run.model.model();
        let own = &model.variables[variable];
        let base = run.model.symbol(&own.name, element);
        let name = base.map_or_else(|| own.name.clone(), |id| run.model.name(id));
        let name = (0..order).fold(name, |name, _| format!("der({name})"));
        let unit = (0..order).fold(own.unit.clone(), |unit, _| {
            let second = Ratio::new(-1, 1).and_then(|p| Dimension::base(Base::Second).power(p));
            let rate = second.and_then(|second| unit.dimension().multiply(&second));
            Unit::si(rate.unwrap_or(Dimension::NONE))
        });
        let component = model.component_of(&own.name);
        Self { name, component, unit, size: own.nominal.unwrap_or(1.0) }
    }

    /// Writes a value in SI units in the unit of the variable.
    #[must_use]
    #[inline]
    pub fn shown(&self, value: f64) -> String {
        with_unit(self.unit.from_si(value, Temperature::Absolute), &self.unit)
    }

    /// Writes a difference or a part of values in SI units in the unit of the
    /// variable. If this unit has an offset, as `degC`, parts of a value do not add up
    /// in it, so they are written in kelvins.
    #[must_use]
    #[inline]
    pub fn difference(&self, value: f64) -> String {
        let own = Unit::si(self.unit.dimension());
        let unit = if self.unit.offset() == 0.0 { &self.unit } else { &own };
        with_unit(unit.from_si(value, Temperature::Difference), unit)
    }
}

impl fmt::Display for AskedVariable {
    #[inline]
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.name)
    }
}

/// Fails if a run that has not gone on yet can never go through a span.
#[inline]
fn check_span(run: &Simulator, from: f64, to: f64) -> Outcome<()> {
    let text = if !(from.is_finite() && to.is_finite() && from < to) {
        format!("a span from {from} s to {to} s does not go forward")
    } else if from < run.time() {
        format!("a span cannot begin at {from} s, because the run begins at {} s", run.time())
    } else {
        return Ok(());
    };
    Err(vec![Diagnostic::error("invalid-request", text)])
}

/// The component that an equation belongs to.
#[inline]
fn owner(model: &Model, name: &str) -> String {
    let known = model.variable(name).is_some() || name.contains('#');
    if name.is_empty() || known { model.component_of(name) } else { name.to_owned() }
}
