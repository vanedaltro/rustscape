//! Mode charts.

use rustscape_ir::{ExprKind, Priority};
use rustscape_units::Unit;

use super::attributes::Place;
use super::elaborate::Elaborator;
use super::equations::guarded;
use super::plan::{self, Variable, VariableClass};
use super::report::{Outcome, Reported};
use super::term::number;
use crate::spelling::closest;
use crate::syntax::ast::{Mode, ModeChart, Name};

impl<'p> Elaborator<'_, 'p> {
    /// Translates one chart. Its name becomes a variable with the number of
    /// the active mode.
    pub fn chart(&mut self, chart: &'p ModeChart) -> Outcome {
        let origin = self.origin(chart.name.span);
        if let Some(id) = self.visible(&chart.name.text) {
            let declared = self.declared_at(id);
            let message = format!("`{}` is declared twice", chart.name.text);
            let error =
                self.error("duplicate-name", chart.name.span, message, "declared again here");
            return Err(self.report(error.at(&declared, "first declared here")));
        }
        if chart.modes.is_empty() {
            let message = format!("mode chart `{}` has no modes", chart.name.text);
            return Err(self.fail("empty-chart", chart.span, message, "here"));
        }
        let writer = self.next_writer();
        let active = self.plan.variable(Variable {
            name: chart.name.text.clone(),
            unit: Unit::one(),
            class: VariableClass::Discrete,
            initial: Some((number(0.0, &origin), Priority::High)),
            nominal: None,
            bounds: None,
            origin: origin.clone(),
        });
        // The number is reserved, so that a mistake in one chart does not
        // change who writes what in the next.
        let place = self.plan.charts.len();
        self.plan.charts.push(plan::Chart::new(active, origin));
        let mut failed = false;
        for (position, mode) in chart.modes.iter().enumerate() {
            match self.mode(mode, position, place, writer) {
                Ok(mode) => self.plan.charts[place].modes.push(mode),
                Err(Reported) => failed = true,
            }
        }
        for initial in &chart.initial {
            let mode = self.mode_named(chart, &initial.mode);
            let condition = self.condition(&initial.condition);
            match (mode, condition) {
                (Ok(mode), Ok(condition)) => {
                    let origin = self.origin(initial.span);
                    self.plan.charts[place].initial.push((mode, condition, origin));
                }
                _ => failed = true,
            }
        }
        for transition in &chart.transitions {
            let from = self.mode_named(chart, &transition.from);
            let through = transition.through.as_ref().map(|name| self.mode_named(chart, name));
            let to = self.mode_named(chart, &transition.to);
            let condition = self.condition(&transition.condition);
            let origin = self.origin(transition.span);
            match (from, through.transpose(), to, condition) {
                (Ok(from), Ok(through), Ok(to), Ok(condition)) => {
                    let step = plan::Step { from, through, to, condition, origin };
                    self.plan.charts[place].transitions.push(step);
                }
                _ => failed = true,
            }
        }
        if failed { Err(Reported) } else { Ok(()) }
    }

    fn mode_named(&mut self, chart: &ModeChart, name: &Name) -> Outcome<usize> {
        if let Some(found) = chart.modes.iter().position(|mode| mode.name.text == name.text) {
            return Ok(found);
        }
        let message = format!("mode chart `{}` has no mode `{}`", chart.name.text, name.text);
        let error = self.error("unknown-name", name.span, message, "is not known");
        let names = || chart.modes.iter().map(|mode| mode.name.text.as_str());
        let help = match closest(&name.text, names()) {
            Some(near) => format!("did you mean `{near}`?"),
            None => format!("it has: {}", names().collect::<Vec<_>>().join(", ")),
        };
        Err(self.report(error.help(help)))
    }

    fn mode(
        &mut self,
        mode: &'p Mode,
        position: usize,
        chart: usize,
        writer: usize,
    ) -> Outcome<plan::Mode> {
        let mut found = super::equations::Relations::default();
        let mut result = Ok(());
        for block in &mode.equations {
            if self.read_attributes(&block.attributes, Place::Equations).initial {
                let message = "the equations of a mode hold while it is active, not at the start";
                self.fail("misplaced", block.span, message, "are initial equations");
                result = Err(Reported);
            }
            for statement in &block.items {
                result = self.statement(statement, &mut found).and(result);
            }
        }
        let entry = self.updates(&mode.entry, writer);
        result?;
        // Checks count only while the mode is active.
        let active = self.plan.charts[chart].active.clone();
        #[allow(clippy::cast_precision_loss)] // There are never that many modes.
        let this = number(position as f64, active.origin());
        let equal = ExprKind::Binary(rustscape_ir::BinaryOp::Equal, active.clone(), this);
        let equal = rustscape_ir::Expr::new(equal, active.origin().clone());
        for check in &mut found.checks {
            check.condition = guarded(&equal, &check.condition, false);
        }
        self.plan.checks.extend(found.checks.into_iter().map(|check| (check, false)));
        Ok(plan::Mode {
            name: mode.name.text.clone(),
            equations: found.equations,
            entry: entry?,
            origin: self.origin(mode.name.span),
        })
    }
}
