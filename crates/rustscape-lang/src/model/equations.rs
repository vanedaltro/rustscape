//! Equations.

use rustscape_ir::{Action, BinaryOp, Expr, ExprKind, Origin};
use rustscape_units::Unit;

use super::branching::Branches;
use super::definitions::statement_span;
use super::elaborate::Elaborator;
use super::plan::Scalar;
use super::report::Outcome;
use super::term::{Run, quantity, sizes, truth};
use crate::syntax::Span;
use crate::syntax::ast::{Conditional, Equation, Statement};

/// A condition that must hold.
#[derive(Debug, Clone)]
pub(super) struct Check {
    pub condition: Expr,
    pub message: String,
    pub action: Action,
}

/// What statements say about the values of a model.
#[derive(Debug, Default)]
pub(super) struct Relations {
    pub equations: Vec<Scalar>,
    pub checks: Vec<Check>,
}

impl<'p> Elaborator<'_, 'p> {
    /// Adds the equations of a statement to `out`, one for each element.
    pub fn statement(&mut self, statement: &'p Statement, out: &mut Relations) -> Outcome {
        let span = statement_span(statement);
        match statement {
            Statement::Equation(equation) => self.equation(equation, &mut out.equations),
            Statement::Named(named) => self.statement(&named.statement, out),
            Statement::Let(block) => {
                let found = self.with_definitions(&block.definitions, |this| {
                    this.nested(span, |this| this.statements(&block.items))
                })?;
                out.equations.extend(found.equations);
                out.checks.extend(found.checks);
                Ok(())
            }
            Statement::If(conditional) => {
                let found = self.nested(span, |this| this.conditional_equations(conditional))?;
                out.equations.extend(found.equations);
                out.checks.extend(found.checks);
                Ok(())
            }
            Statement::Assert(assert) => {
                out.checks.push(self.assertion(assert)?);
                Ok(())
            }
            Statement::Expression(_) => {
                let message = "this states no equation";
                let error = self.error("misplaced", span, message, "has no effect");
                Err(self.report(error.help("write `left == right`")))
            }
            Statement::Assignment(_) => {
                let error =
                    self.error("misplaced", span, "this states no equation", "is an assignment");
                Err(self.report(error.help("write `==`, or define the name with `let`")))
            }
            Statement::For(_) => {
                let message = "a loop can repeat only components, connections and nodes";
                let error = self.error("misplaced", span, message, "is in an equation section");
                Err(self.report(error.help("write one equation for whole arrays")))
            }
        }
    }

    /// All equations of a list. A mistake in one does not hide the others.
    fn statements(&mut self, items: &'p [Statement]) -> Outcome<Relations> {
        let mut found = Relations::default();
        let mut result = Ok(());
        for item in items {
            result = self.statement(item, &mut found).and(result);
        }
        result.map(|()| found)
    }

    fn equation(&mut self, equation: &'p Equation, out: &mut Vec<Scalar>) -> Outcome {
        let (left, right) = (self.expr(&equation.left), self.expr(&equation.right));
        let left = self.run(&left?, equation.left.span);
        let right = self.run(&right?, equation.right.span);
        let origins = [self.origin(equation.left.span), self.origin(equation.right.span)];
        let origin = self.origin(equation.span);
        let (left, unit) = Run::clone(&*left?).into_numbers(&origins[0]);
        let (right, other) = Run::clone(&*right?).into_numbers(&origins[1]);
        let (a, b) = (left.dims(), right.dims());
        if a != b && left.single().is_none() && right.single().is_none() {
            let message = format!("sizes {} and {} do not match", sizes(a), sizes(b));
            let error = self
                .error("size-mismatch", equation.left.span, message, format!("is {}", sizes(a)))
                .at(&origins[1], format!("is {}", sizes(b)));
            return Err(self.report(error));
        }
        let point = |unit: &Unit| {
            crate::value::Measure::new(unit.clone(), rustscape_units::Temperature::Absolute)
        };
        let fits = self.evaluator.commensurate("equate", (0, 1), &point(&unit), &point(&other));
        fits.map_err(|problem| self.problem(problem, equation.span, &origins))?;
        self.warnings(equation.span, &origins);
        let scalar = |left: &Expr, right: &Expr| Scalar {
            left: placed(left, &origin),
            right: right.clone(),
            unit: unit.clone(),
            origin: origin.clone(),
        };
        let equations = self.evaluator.zip(&left, &right, scalar);
        let equations =
            equations.map_err(|problem| self.problem(problem, equation.span, &origins))?;
        out.extend(equations.into_items());
        Ok(())
    }

    /// Equations that depend on conditions. Every branch must have the same
    /// number, so that there is always one for each unknown.
    fn conditional_equations(
        &mut self,
        conditional: &'p Conditional<Statement>,
    ) -> Outcome<Relations> {
        let mut found = self.branches(conditional, Self::statements)?;
        self.check_counts(conditional, &found)?;
        let mut result = Relations::default();
        // A check counts only while its branch is chosen, so that none before
        // it may be.
        let mut before: Vec<Expr> = Vec::new();
        for (condition, branch) in &mut found.used {
            for mut check in branch.checks.drain(..) {
                if let Some(condition) = &condition {
                    check.condition = guarded(condition, &check.condition, false);
                }
                for earlier in before.iter().rev() {
                    check.condition = guarded(earlier, &check.condition, true);
                }
                result.checks.push(check);
            }
            before.extend(condition.clone());
        }
        let mut branches = found.used.drain(..).rev();
        let Some((_, last)) = branches.next() else { return Ok(result) };
        result.equations = last.equations;
        for (condition, branch) in branches {
            let Some(condition) = condition else { continue };
            let pairs = branch.equations.into_iter().zip(result.equations);
            result.equations = pairs.map(|(yes, no)| choose(&condition, yes, &no)).collect();
        }
        Ok(result)
    }

    fn check_counts(
        &mut self,
        conditional: &Conditional<Statement>,
        found: &Branches<Relations>,
    ) -> Outcome {
        let used =
            found.places.iter().zip(&found.used).map(|(p, (_, list))| (*p, list.equations.len()));
        let others = found.others.iter().map(|(place, list)| (*place, list.equations.len()));
        let mut counts: Vec<(usize, usize)> = used.chain(others).collect();
        counts.sort_unstable();
        if counts.iter().all(|(_, count)| *count == counts[0].1) {
            return Ok(());
        }
        let message = "the branches of this conditional have different numbers of equations";
        let mut error = rustscape_ir::Diagnostic::error("equation-count", message);
        for (place, count) in counts {
            let (keyword, span) = match conditional.clauses.get(place) {
                Some(clause) if place == 0 => ("if", clause.span),
                Some(clause) => ("elseif", clause.span),
                None => ("else", else_span(conditional)),
            };
            let plural = if count == 1 { "" } else { "s" };
            let label = format!("the `{keyword}` branch has {count} equation{plural}");
            error = error.at(&self.origin(span), label);
        }
        Err(self.report(
            error.help(
                "every branch must have as many equations, counting each element of an array",
            ),
        ))
    }
}

/// The first thing after `else`, or the whole conditional.
fn else_span(conditional: &Conditional<Statement>) -> Span {
    let first = conditional.otherwise.as_deref().and_then(|items| items.first());
    first.map_or(conditional.span, statement_span)
}

/// `check` where `condition` holds, or where it does not if `inverted`, and
/// true elsewhere.
pub(super) fn guarded(condition: &Expr, check: &Expr, inverted: bool) -> Expr {
    let origin = check.origin();
    let (yes, no) = (check.clone(), truth(true, origin));
    let (yes, no) = if inverted { (no, yes) } else { (yes, no) };
    Expr::new(ExprKind::Select(condition.clone(), yes, no), origin.clone())
}

/// The same expression at another place, where messages will point.
fn placed(expr: &Expr, origin: &Origin) -> Expr {
    Expr::new(expr.kind().clone(), origin.clone())
}

/// One equation that holds the first if the condition is true, else the second.
fn choose(condition: &Expr, yes: Scalar, no: &Scalar) -> Scalar {
    let node = |kind| Expr::new(kind, yes.origin.clone());
    let select = |yes: &Expr, no: &Expr| match (yes.kind(), no.kind()) {
        // A variable on one side of all branches stays one that can be seen,
        // which initial equations for event variables need.
        (ExprKind::Variable(a), ExprKind::Variable(b)) if a == b => yes.clone(),
        _ => node(ExprKind::Select(condition.clone(), yes.clone(), no.clone())),
    };
    if yes.unit.is_commensurate(&no.unit) {
        let (left, right) = (select(&yes.left, &no.left), select(&yes.right, &no.right));
        return Scalar { left, right, unit: yes.unit, origin: yes.origin };
    }
    // Different branches may state equations of different kinds.
    let plain = |side: &Expr, unit: &Unit| {
        let one = quantity(1.0, &Unit::si(unit.dimension()), &yes.origin);
        node(ExprKind::Binary(BinaryOp::Divide, side.clone(), one))
    };
    let left = select(&plain(&yes.left, &yes.unit), &plain(&no.left, &no.unit));
    let right = select(&plain(&yes.right, &yes.unit), &plain(&no.right, &no.unit));
    Scalar { left, right, unit: Unit::one(), origin: yes.origin }
}
