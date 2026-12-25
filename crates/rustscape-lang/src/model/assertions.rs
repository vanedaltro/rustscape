//! `assert`: conditions that must hold.

use std::collections::BTreeSet;

use rustscape_ir::{Action, Diagnostic};

use super::elaborate::{Elaborator, Placed, State};
use super::equations::Check;
use super::report::{Attention, Outcome, Reported};
use super::scope::Binding;
use super::term::sizes;
use crate::syntax::ast::{Argument, Assert, Expr, Statement};
use crate::value::Value;

/// The built-in enumeration of actions.
const ACTIONS: &str = "simscape.enum.assert.action";

impl<'p> Elaborator<'_, 'p> {
    /// `assert(condition, message, Action = ...)`
    pub fn assertion(&mut self, assert: &'p Assert) -> Outcome<Check> {
        let (values, options) = self.arguments("assert", &assert.arguments, &["Action", "Warn"])?;
        let (condition, message) = match values.as_slice() {
            [condition] => (*condition, None),
            [condition, message] => (*condition, Some(*message)),
            _ => {
                let message = format!("`assert` takes 1 or 2 arguments, not {}", values.len());
                let error = self.error("argument-count", assert.span, message, "here");
                let help = "write `assert(condition, 'message')`";
                return Err(self.report(error.help(help)));
            }
        };
        let action = self.action(&options)?;
        let expr = self.condition(&condition.value);
        let message = match message {
            None => {
                let text = self.file().parse.text(condition.value.span);
                format!("the condition `{}` does not hold", one_line(text))
            }
            Some(message) => self.message(&message.value)?,
        };
        Ok(Check { condition: expr?, message, action })
    }

    /// A component that could not be compiled may only have a parameter with a
    /// value that its own assertions exclude, such as a number of parts of zero.
    /// Then this is what to report. `before` is how many messages there were.
    pub fn explain_failure(&mut self, before: usize) {
        let mut reasons = Vec::new();
        let mut blamed = BTreeSet::new();
        for (Placed { item, layer, scope }, _) in self.equations.clone() {
            if let Statement::Assert(assert) = item {
                let Some((needs, error)) = self.within(layer, scope, |this| this.violated(assert))
                else {
                    continue;
                };
                // Others about the same parameter may only follow from it.
                if needs.is_disjoint(&blamed) {
                    reasons.push(error);
                }
                blamed.extend(needs);
            }
        }
        if !reasons.is_empty() {
            self.session.reports.explain(before, reasons);
        }
    }

    /// The error of an assertion that does not hold for the parameters, and
    /// which these are.
    fn violated(&mut self, assert: &'p Assert) -> Option<(BTreeSet<usize>, Diagnostic)> {
        let condition = &assert.arguments.first()?.value;
        let attention = self.session.reports.attend(Attention::Nothing);
        let term = self.expr(condition);
        let check = self.assertion(assert);
        self.session.reports.attend(attention);
        let (term, check) = (term.ok()?, check.ok()?);
        self.settle(&term.needs.clone());
        let holds = self.evaluator.condition(term.known.as_ref()?);
        if holds.ok()? || check.action != Action::Error {
            return None;
        }
        let values = term.needs.iter().filter_map(|need| match &self.entries[*need].state {
            State::Ready(Binding::Value(term)) => {
                let text = short(term.known.as_ref()?);
                Some(format!("`{}` {text}", self.entries[*need].name))
            }
            _ => None,
        });
        let values: Vec<String> = values.take(3).collect();
        let label = if values.is_empty() { "does not hold".to_owned() } else { values.join(", ") };
        let message = format!("assertion violated: {}", check.message);
        let mut error = self.error("assertion", condition.span, message, label);
        for need in term.needs.iter() {
            if let Some(given) = self.given.parameters.get(self.entries[*need].name) {
                error = error.at(&given.origin, "is given here");
            }
        }
        Some((term.needs.iter().copied().collect(), self.session.index.with_line(error)))
    }

    fn message(&mut self, expr: &'p Expr) -> Outcome<String> {
        let term = self.expr(expr)?;
        let known = self.known(&term, expr.span)?;
        known.as_text().ok_or_else(|| {
            let label = format!("is {}", known.describe());
            self.fail("type-mismatch", expr.span, "the message of `assert` must be text", label)
        })
    }

    fn action(&mut self, options: &[(&'static str, &'p Argument)]) -> Outcome<Action> {
        let (name, argument) = match options {
            [] => return Ok(Action::Error),
            [one] => *one,
            [_, (_, second), ..] => {
                let message = "`Action` and `Warn` cannot be used together";
                return Err(self.fail("argument-count", second.span, message, "is the second"));
            }
        };
        let span = argument.value.span;
        let term = self.expr(&argument.value)?;
        let known = self.known(&term, span)?;
        if name == "Warn" {
            let warns = matches!(&known, Value::Logical(items) if items.len() == 1);
            if !warns {
                let label = format!("is {}", known.describe());
                let message = "`Warn` must be `true` or `false`";
                return Err(self.fail("type-mismatch", span, message, label));
            }
            let warns = self.evaluator.condition(&known).map_err(|_| Reported)?;
            return Ok(if warns { Action::Warn } else { Action::Error });
        }
        let member = match &known {
            Value::Members(members) if members.len() == 1 => Some(&members.items()[0]),
            _ => None,
        };
        let action = member.filter(|member| *member.enumeration == *ACTIONS);
        match action.map(|member| &*member.name) {
            Some("error") => Ok(Action::Error),
            Some("warn") => Ok(Action::Warn),
            Some("none") => Ok(Action::Ignore),
            _ => {
                let label = format!("is {}", known.describe());
                let message = format!("`Action` must be a member of `{ACTIONS}`");
                let error = self.error("type-mismatch", span, message, label);
                Err(self.report(error.help("its members are `error`, `warn` and `none`")))
            }
        }
    }
}

/// What a value is, or how large an array of values.
fn short(value: &Value) -> String {
    let single = value.as_quantity().filter(|quantity| quantity.values.len() == 1);
    match single {
        Some(quantity) => {
            let (number, unit) = (quantity.values.items()[0], quantity.measure.unit().to_string());
            if unit == "1" { format!("is {number}") } else { format!("is {number} {unit}") }
        }
        None if value.dims().iter().product::<usize>() == 1 => format!("is {}", value.describe()),
        None => format!("has size {}", sizes(value.dims())),
    }
}

/// Text that may span lines, for a message.
fn one_line(text: &str) -> String {
    text.split_whitespace().filter(|word| *word != "...").collect::<Vec<_>>().join(" ")
}
