//! Conditionals: which branches a model needs, and one value from several.

use std::rc::Rc;

use rustscape_ir::{BinaryOp, Expr, ExprKind, Origin};

use super::elaborate::Elaborator;
use super::lowering::{Call, Operand};
use super::report::{Outcome, Reported};
use super::term::{Needs, Run, Term, Varies, union};
use crate::syntax::Span;
use crate::syntax::ast::{self, Conditional};
use crate::value::{Array, Problem, Value};

/// Whether a branch of a conditional is used.
pub(super) enum Decision {
    /// Known for good.
    Fixed(bool),
    /// Decided during the run, or by a parameter that can still change.
    Open(Expr),
}

/// The branches of a conditional that a model needs.
pub(super) struct Branches<T> {
    /// What each contains, with its condition; the last has none.
    pub used: Vec<(Option<Expr>, T)>,
    /// Which of them holds for the current parameter values.
    pub active: Option<usize>,
    /// The clause or `else` branch that each of `used` comes from.
    pub places: Vec<usize>,
    /// Contents of the other branches by the same numbers, as far as they
    /// make sense with the current parameter values.
    pub others: Vec<(usize, T)>,
    /// Parameters that the choice depends on.
    pub needs: Needs,
    pub varies: Varies,
}

impl<'p> Elaborator<'_, 'p> {
    /// Whether a condition holds, and if that can still change.
    pub fn decide(&mut self, condition: &'p ast::Expr) -> Outcome<(Decision, Term)> {
        let term = self.expr(condition)?;
        let origin = self.origin(condition.span);
        let origins = std::slice::from_ref(&origin);
        let holds = match &term.known {
            None => None,
            Some(known) => {
                let holds = self.evaluator.condition(known);
                Some(holds.map_err(|problem| self.problem(problem, condition.span, origins))?)
            }
        };
        let term = Term { known: holds.map(Value::from), ..term };
        if let Some(holds) = holds
            && (term.run.is_none() || term.needs.is_subset(&self.settled))
        {
            self.settle(&term.needs.clone());
            return Ok((Decision::Fixed(holds), term));
        }
        // A condition on an array holds if it holds for all elements.
        let operand =
            [Operand { term: Term { known: None, ..term.clone() }, origin: origin.clone() }];
        let mut call = Call {
            evaluator: &mut self.evaluator,
            name: "all",
            operands: &operand,
            origin: &origin,
            consulted: std::collections::BTreeSet::new(),
        };
        let truths = call.truths(0);
        let joined = truths.map(|truths| call.join(BinaryOp::And, truths.items()));
        let joined = joined.map_err(|problem| self.problem(problem, condition.span, origins))?;
        Ok(match joined {
            Some(joined) => (Decision::Open(joined), term),
            None => (Decision::Fixed(false), term),
        })
    }

    /// Goes through the branches of a conditional. Conditions that can no
    /// longer change choose a branch now; the others are left to the run.
    pub fn branches<X, T>(
        &mut self,
        conditional: &'p Conditional<X>,
        mut evaluate: impl FnMut(&mut Self, &'p [X]) -> Outcome<T>,
    ) -> Outcome<Branches<T>> {
        let mut found = Branches {
            used: Vec::new(),
            active: None,
            places: Vec::new(),
            others: Vec::new(),
            needs: Needs::default(),
            varies: Varies::Never,
        };
        let (mut decided, mut failed, mut unknown) = (false, false, false);
        for (place, clause) in conditional.clauses.iter().enumerate() {
            let mut decision = None;
            if !decided {
                match self.decide(&clause.condition) {
                    Err(Reported) => failed = true,
                    Ok((choice, term)) => {
                        found.needs = union(&found.needs, &term.needs);
                        found.varies = found.varies.max(term.varies);
                        let holds = term.known.as_ref().map(|known| *known == Value::from(true));
                        unknown |= holds.is_none();
                        decision = Some((choice, holds, term.needs));
                    }
                }
            }
            let (condition, holds) = match decision {
                None | Some((Decision::Fixed(false), ..)) => {
                    if let Ok(content) = self.dropped(|this| evaluate(this, &clause.items)) {
                        found.others.push((place, content));
                    }
                    continue;
                }
                Some((Decision::Fixed(true), ..)) => {
                    decided = true;
                    (None, true)
                }
                Some((Decision::Open(condition), Some(false), needs)) => {
                    // What makes no sense for the current values can only
                    // stay out if they can no longer change.
                    match self.unused(|this| evaluate(this, &clause.items)) {
                        Ok(content) => {
                            found.used.push((Some(condition), content));
                            found.places.push(place);
                        }
                        Err(Reported) => self.settle(&needs),
                    }
                    continue;
                }
                Some((Decision::Open(condition), holds, _)) => {
                    (Some(condition), holds == Some(true))
                }
            };
            match evaluate(self, &clause.items) {
                Err(Reported) => failed = true,
                Ok(content) => {
                    if holds && !unknown && found.active.is_none() {
                        found.active = Some(found.used.len());
                    }
                    found.used.push((condition, content));
                    found.places.push(place);
                }
            }
        }
        let last = conditional.otherwise.as_deref().unwrap_or_default();
        let place = conditional.clauses.len();
        if decided || failed {
            if let Ok(content) = self.dropped(|this| evaluate(this, last)) {
                found.others.push((place, content));
            }
        } else {
            let content = evaluate(self, last)?;
            if !unknown && found.active.is_none() {
                found.active = Some(found.used.len());
            }
            found.used.push((None, content));
            found.places.push(place);
        }
        if failed { Err(Reported) } else { Ok(found) }
    }

    pub fn choose_values(
        &mut self,
        conditional: &'p Conditional<ast::Expr>,
        count: usize,
    ) -> Outcome<Vec<Term>> {
        if conditional.elementwise {
            let choices = self.choices(conditional)?;
            let branches = self.all_branches(conditional, |this, items| this.list(items, count))?;
            if branches.iter().any(|terms| terms.len() != count) {
                return Err(self.wrong_number(count, conditional.span));
            }
            return (0..count)
                .map(|position| {
                    let terms: Vec<&Term> = branches.iter().map(|b| &b[position]).collect();
                    self.choose_elements(&choices, &terms, conditional.span)
                })
                .collect();
        }
        let mut found = self.branches(conditional, |this, items| this.list(items, count))?;
        if found.used.iter().any(|(_, terms)| terms.len() != count) {
            return Err(self.wrong_number(count, conditional.span));
        }
        if let [(None, _)] = found.used.as_slice() {
            // The choice is made; only the parameters behind it matter.
            let (_, terms) = found.used.swap_remove(0);
            let with = |term: Term| Term { needs: union(&term.needs, &found.needs), ..term };
            return Ok(terms
                .into_iter()
                .map(|term| if term.known.is_some() { with(term) } else { term })
                .collect());
        }
        (0..count).map(|position| self.merge(&found, position, conditional.span)).collect()
    }

    fn wrong_number(&mut self, count: usize, span: Span) -> Reported {
        let plural = if count == 1 { " is" } else { "s are" };
        let message = format!("{count} value{plural} needed from each branch");
        self.fail("argument-count", span, message, "in this conditional")
    }

    /// One value from the branches of a conditional.
    pub fn merge(
        &mut self,
        found: &Branches<Vec<Term>>,
        position: usize,
        span: Span,
    ) -> Outcome<Term> {
        let origin = self.origin(span);
        let mut varies = found.varies;
        let mut needs = Rc::clone(&found.needs);
        let known = found.active.and_then(|active| found.used[active].1[position].known.clone());
        let text = |known: &Value| known.to_quantity().is_none();
        if known.as_ref().is_some_and(text) {
            // Text cannot change during a run.
            let all = found
                .used
                .iter()
                .fold(needs, |all, (_, terms)| union(&all, &terms[position].needs));
            return Ok(Term { known, needs: all, run: None, varies: Varies::Never });
        }
        let mut result: Option<Run> = None;
        for (condition, terms) in found.used.iter().rev() {
            let term = &terms[position];
            varies = varies.max(term.varies);
            needs = union(&needs, &term.needs);
            let run = self.run(term, span)?;
            let (Some(condition), Some(other)) = (condition, &result) else {
                result = Some(Run::clone(&run));
                continue;
            };
            result = Some(self.select(condition, &run, other, &origin, span)?);
        }
        let needs = if known.is_some() { needs } else { Needs::default() };
        Ok(Term { known, needs, run: result.map(Rc::new), varies })
    }

    /// `yes` if the condition holds, else `no`, element by element.
    fn select(
        &mut self,
        condition: &Expr,
        yes: &Run,
        no: &Run,
        origin: &Origin,
        span: Span,
    ) -> Outcome<Run> {
        let (yes, no, unit) = if yes.unit.is_none() && no.unit.is_none() {
            (yes.items.clone(), no.items.clone(), None)
        } else {
            let (yes, unit) = yes.clone().into_numbers(origin);
            let (no, other) = no.clone().into_numbers(origin);
            if !unit.is_commensurate(&other) {
                let message =
                    format!("the branches of this conditional have units `{unit}` and `{other}`");
                return Err(self.fail("unit-mismatch", span, message, "in this conditional"));
            }
            (yes, no, Some(unit))
        };
        let choose = |yes: &Expr, no: &Expr| {
            Expr::new(ExprKind::Select(condition.clone(), yes.clone(), no.clone()), origin.clone())
        };
        let items: Result<Array<Expr>, Problem> = self.evaluator.zip(&yes, &no, choose);
        let items = items.map_err(|problem| self.problem(problem, span, &[]))?;
        Ok(Run { items, unit })
    }
}
