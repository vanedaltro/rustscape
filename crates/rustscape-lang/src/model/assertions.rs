//! `assert`: conditions that must hold.

use rustscape_ir::Action;

use super::elaborate::Elaborator;
use super::equations::Check;
use super::report::{Outcome, Reported};
use crate::syntax::ast::{Argument, Assert, Expr};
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

/// Text that may span lines, for a message.
fn one_line(text: &str) -> String {
    text.split_whitespace().filter(|word| *word != "...").collect::<Vec<_>>().join(" ")
}
