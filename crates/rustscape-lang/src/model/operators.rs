//! `delay` and `integ`: values that depend on the past.
//!
//! Each is an operator of the equation model with a variable for its result,
//! which appears in results under a name such as `delay_1`.

use std::cell::{Cell, RefCell};
use std::collections::BTreeSet;

use rustscape_ir::{Expr, ExprKind, Operator, Origin};
use rustscape_units::{Ratio, Unit};

use super::elaborate::Elaborator;
use super::plan::{Variable, VariableClass};
use super::report::{Outcome, Reported};
use super::scope::element_names;
use super::term::{Run, Term, Varies, quantity};
use crate::spelling::closest;
use crate::syntax::Span;
use crate::syntax::ast::Argument;
use crate::value::Array;

/// The arguments of an operator: those by position, then those by name.
pub(super) type Arguments<'p> = (Vec<&'p Argument>, Vec<(&'static str, &'p Argument)>);

fn second() -> Unit {
    super::units().parse("s").unwrap_or_else(|_| Unit::one())
}

impl<'p> Elaborator<'_, 'p> {
    /// Separates arguments with names from the others.
    pub fn arguments(
        &mut self,
        function: &str,
        arguments: &'p [Argument],
        options: &[&'static str],
    ) -> Outcome<Arguments<'p>> {
        let mut found = (Vec::new(), Vec::new());
        for argument in arguments {
            let Some(path) = &argument.name else {
                if found.1.is_empty() {
                    found.0.push(argument);
                    continue;
                }
                let message = "an argument without a name cannot follow one with a name";
                return Err(self.fail("argument-count", argument.span, message, "has no name"));
            };
            let name = path.text();
            let Some(option) = options.iter().copied().find(|option| *option == name) else {
                let message = format!("`{function}` has no option `{name}`");
                let error = self.error("unknown-name", path.span, message, "is not known");
                let help = match closest(&name, options.iter().copied()) {
                    Some(near) => format!("did you mean `{near}`?"),
                    None if options.is_empty() => "its arguments have no names".to_owned(),
                    None => format!("possible options: {}", options.join(", ")),
                };
                return Err(self.report(error.help(help)));
            };
            if found.1.iter().any(|(other, _)| *other == option) {
                let message = format!("`{option}` is given twice");
                return Err(self.fail("duplicate-name", path.span, message, "given again here"));
            }
            found.1.push((option, argument));
        }
        Ok(found)
    }

    /// The expressions of an argument and their unit.
    fn quantities(&mut self, argument: &'p Argument) -> Outcome<(Array<Expr>, Unit, Term)> {
        let term = self.expr(&argument.value)?;
        let run = self.run(&term, argument.value.span)?;
        let (items, unit) = Run::clone(&run).into_numbers(&self.origin(argument.value.span));
        Ok((items, unit, term))
    }

    /// A single time.
    fn duration(&mut self, argument: &'p Argument, what: &str) -> Outcome<(Expr, Term)> {
        let (items, unit, term) = self.quantities(argument)?;
        let span = argument.value.span;
        if !unit.is_commensurate(&second()) {
            let message = format!("{what} must be a time");
            let error = self.error("unit-mismatch", span, message, format!("has unit {unit}"));
            return Err(self.report(error.help("give it a unit, as in `{1, 's'}`")));
        }
        let Some(item) = items.single() else {
            let message = format!("{what} must be a single time");
            return Err(self.fail("size-mismatch", span, message, term.describe()));
        };
        Ok((item.clone(), term))
    }

    /// Checks a time that is known before the run.
    fn check_duration(&mut self, term: &Term, span: Span, what: &str, zero: bool) -> Outcome {
        let known = term.known.as_ref().and_then(crate::value::Value::to_quantity);
        let Some(value) = known.and_then(|q| q.to_si().single().copied()) else { return Ok(()) };
        if value > 0.0 && value.is_finite() || zero && value == 0.0 {
            return Ok(());
        }
        let wanted = if zero { "finite and not negative" } else { "finite and greater than zero" };
        let message = format!("{what} must be {wanted}");
        Err(self.fail("invalid-time", span, message, format!("is {value} s")))
    }

    /// `delay(u, tau, History = u0, MaximumDelay = longest)`
    pub fn delay(&mut self, arguments: &'p [Argument], span: Span) -> Outcome<Term> {
        self.running_operator("delay", span)?;
        let options = ["History", "MaximumDelay"];
        let (values, options) = self.arguments("delay", arguments, &options)?;
        let [input, time] = values.as_slice() else {
            let message = format!("`delay` takes 2 arguments and options, not {}", values.len());
            let error = self.error("argument-count", span, message, "here");
            return Err(self.report(error.help("write `delay(value, time, History = start)`")));
        };
        let option = |name| options.iter().find(|(other, _)| *other == name).map(|(_, a)| *a);
        let (items, unit, _) = self.quantities(input)?;
        let (delay, fixed) = self.duration(time, "a delay")?;
        self.check_duration(&fixed, time.value.span, "a delay", false)?;
        let maximum = match option("MaximumDelay") {
            Some(maximum) => {
                let (expr, term) = self.duration(maximum, "`MaximumDelay`")?;
                if term.varies != Varies::Never {
                    let message = "`MaximumDelay` must be known before the run";
                    let label = format!("is {} that varies", term.describe());
                    return Err(self.fail("not-fixed", maximum.value.span, message, label));
                }
                self.check_duration(&term, maximum.value.span, "`MaximumDelay`", false)?;
                Some(expr)
            }
            None if fixed.varies != Varies::Never => {
                let message = "a delay that varies needs a largest value";
                let label = "can change during the run";
                let error = self.error("not-fixed", time.value.span, message, label);
                return Err(self.report(error.help("add `MaximumDelay = {..., 's'}`")));
            }
            None => None,
        };
        let origin = self.origin(span);
        let history = match option("History") {
            None => Array::scalar(quantity(0.0, &unit, &origin)),
            Some(history) => self.history(history, &unit, items.dims(), input.value.span)?,
        };
        let operators = items.items().iter().enumerate().map(|(position, input)| Operator::Delay {
            input: input.clone(),
            delay: delay.clone(),
            maximum: maximum.clone(),
            history: history.single().or(history.items().get(position)).cloned(),
        });
        let operators = Array::build(items.dims().to_vec(), operators.collect());
        self.remember("delay", &operators, &unit, span)
    }

    /// The value of a delayed signal before the start.
    fn history(
        &mut self,
        argument: &'p Argument,
        unit: &Unit,
        dims: &[usize],
        input: Span,
    ) -> Outcome<Array<Expr>> {
        let (items, found, _) = self.quantities(argument)?;
        let (span, input) = (argument.value.span, self.origin(input));
        if !unit.is_commensurate(&found) {
            let message = "the history of a delay must have the unit of the delayed value";
            let error = self
                .error("unit-mismatch", span, message, format!("has unit {found}"))
                .at(&input, format!("has unit {unit}"));
            return Err(self.report(error));
        }
        if items.single().is_none() && items.dims() != dims {
            let (a, b) = (super::term::sizes(items.dims()), super::term::sizes(dims));
            let error = self
                .error(
                    "size-mismatch",
                    span,
                    format!("sizes {a} and {b} do not match"),
                    format!("is {a}"),
                )
                .at(&input, format!("is {b}"));
            return Err(self.report(error));
        }
        Ok(items)
    }

    /// `integ(x)` from the start, or `integ(x, window)`
    pub fn integral(&mut self, arguments: &'p [Argument], span: Span) -> Outcome<Term> {
        self.running_operator("integ", span)?;
        let (values, _) = self.arguments("integ", arguments, &[])?;
        let (input, window) = match values.as_slice() {
            [input] => (input, None),
            [input, window] => (input, Some(window)),
            _ => {
                let message = format!("`integ` takes 1 or 2 arguments, not {}", values.len());
                return Err(self.fail("argument-count", span, message, "here"));
            }
        };
        let (items, unit, _) = self.quantities(input)?;
        let origin = self.origin(span);
        let result = super::lowering::combined(&unit, &second(), Ratio::ONE)
            .map_err(|problem| self.problem(problem, span, std::slice::from_ref(&origin)))?;
        let window = match window {
            None => None,
            Some(window) => {
                let (expr, term) = self.duration(window, "the window of an integral")?;
                let at = window.value.span;
                if term.varies != Varies::Never {
                    let message = "the window of an integral must be known before the run";
                    return Err(self.fail("not-fixed", at, message, "can change during the run"));
                }
                self.check_duration(&term, at, "the window of an integral", true)?;
                let known = term.known.as_ref().and_then(crate::value::Value::to_quantity);
                if known.and_then(|q| q.to_si().single().copied()) == Some(0.0) {
                    // Nothing happens in no time.
                    self.settle(&term.needs);
                    let zero = items.map(|_| quantity(0.0, &result, &origin));
                    let run = Run { items: zero, unit: Some(result) };
                    return Ok(Term::running(run, Varies::Never));
                }
                Some(expr)
            }
        };
        let operators = items.map(|input| match &window {
            None => Operator::Integral {
                input: input.clone(),
                initial: quantity(0.0, &result, &origin),
                reset: None,
            },
            Some(window) => {
                Operator::MovingIntegral { input: input.clone(), window: window.clone() }
            }
        });
        self.remember("integ", &operators, &result, span)
    }

    /// The name of an operator on the past whose result is a part of a value.
    pub fn operator_in(&self, value: &Expr) -> Option<&'static str> {
        let found = Cell::new(None);
        // This visits every name once. The copy is not needed.
        let _ = Expr::rename(std::slice::from_ref(value), |name| {
            let mut operators = self.plan.operators.iter();
            let own = operators.find(|(output, ..)| match (output.kind(), name.kind()) {
                (ExprKind::Variable(a), ExprKind::Variable(b)) => a == b,
                _ => false,
            });
            if let Some((_, operator, _)) = own {
                let delay = matches!(operator, Operator::Delay { .. });
                found.set(Some(if delay { "delay" } else { "integ" }));
            }
            name.clone()
        });
        found.get()
    }

    /// Plans an operator and a variable for each element.
    fn remember(
        &mut self,
        name: &str,
        operators: &Array<Operator<Expr>>,
        unit: &Unit,
        span: Span,
    ) -> Outcome<Term> {
        let origin = self.origin(span);
        if self.in_domain {
            let message = format!("`{name}` cannot be used in a domain");
            return Err(self.fail("misplaced", span, message, "is in a domain"));
        }
        let dims = operators.dims().to_vec();
        if self.idle {
            // Only its type matters, or the mistakes around it.
            let items = operators.map(|_| quantity(0.0, unit, &origin));
            return Ok(Term::running(Run { items, unit: Some(unit.clone()) }, Varies::Always));
        }
        let name = self.unused_name(name);
        let mut items = Vec::with_capacity(operators.len());
        for (name, operator) in element_names(&name, &dims).into_iter().zip(operators.items()) {
            let variable = self.plan.variable(Variable {
                name,
                unit: unit.clone(),
                class: VariableClass::Continuous,
                initial: None,
                nominal: None,
                bounds: None,
                origin: origin.clone(),
            });
            self.plan.operators.push((variable.clone(), operator.clone(), origin.clone()));
            items.push(variable);
        }
        let run = Run { items: Array::build(dims, items), unit: Some(unit.clone()) };
        Ok(Term::running(run, Varies::Always))
    }

    /// A name such as `delay_1` that no member has.
    fn unused_name(&mut self, name: &str) -> String {
        loop {
            self.generated += 1;
            let candidate = format!("{name}_{}", self.generated);
            if !self.names.contains_key(candidate.as_str())
                && !self.modes.contains_key(candidate.as_str())
            {
                return candidate;
            }
        }
    }

    /// Where a delay is that one of these expressions reads directly.
    pub fn delayed(&self, items: &[Expr]) -> Option<Origin> {
        let used = RefCell::new(BTreeSet::new());
        let _ = Expr::rename(items, |name| {
            if let ExprKind::Variable(id) = name.kind() {
                used.borrow_mut().insert(id.index());
            }
            name.clone()
        });
        let used = used.into_inner();
        let delays = self.plan.operators.iter().filter(|(output, operator, _)| {
            matches!(operator, Operator::Delay { .. })
                && matches!(output.kind(), ExprKind::Variable(id) if used.contains(&id.index()))
        });
        delays.map(|(_, _, origin)| origin.clone()).next()
    }

    /// The error for a derivative of something delayed: the past is known only
    /// between steps, without a slope that could be solved for.
    pub fn no_delayed_derivative(&mut self, delay: &Origin, span: Span) -> Reported {
        let message = "a delayed signal has no time derivative here";
        let error = self
            .error("no-derivative", span, message, "is asked for here")
            .at(delay, "is delayed here");
        self.report(error.help("delay the derivative instead: `delay(der(x), time)`"))
    }
}
