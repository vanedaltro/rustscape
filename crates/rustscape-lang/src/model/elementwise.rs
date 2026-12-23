//! `.if`: a conditional that chooses separately for each element.
//!
//! All branches are evaluated. Each gives an array of the size of the
//! conditions, or one value for all elements.

use std::rc::Rc;

use rustscape_ir::{Expr, ExprKind};
use rustscape_units::Unit;

use super::elaborate::Elaborator;
use super::report::{Outcome, Reported};
use super::term::{Needs, Run, Term, Varies, sizes, union};
use crate::syntax::Span;
use crate::syntax::ast::{Conditional, Expr as Source};
use crate::value::{Array, Value};

/// The conditions of the branches.
pub(super) struct Choices {
    dims: Vec<usize>,
    /// Every condition with its elements as expressions.
    conditions: Vec<(Term, Array<Expr>)>,
}

impl<'p> Elaborator<'_, 'p> {
    /// Evaluates the conditions, which must have one size.
    pub fn choices(&mut self, conditional: &'p Conditional<Source>) -> Outcome<Choices> {
        let mut found: Vec<(Term, Array<Expr>, Span)> = Vec::new();
        for clause in &conditional.clauses {
            let span = clause.condition.span;
            let term = self.expr(&clause.condition)?;
            let truths = self.truths(term.clone(), span)?;
            if let Some((_, first, at)) = found.first()
                && first.dims() != truths.dims()
            {
                let (a, b) = (sizes(first.dims()), sizes(truths.dims()));
                let message = format!("the conditions of `.if` have sizes {a} and {b}");
                let first = self.origin(*at);
                let error = self.error("size-mismatch", span, message, format!("is {b}"));
                return Err(self.report(error.at(&first, format!("is {a}"))));
            }
            found.push((term, truths, span));
        }
        let dims = found.first().map(|(_, truths, _)| truths.dims().to_vec()).ok_or(Reported)?;
        let conditions = found.into_iter().map(|(term, truths, _)| (term, truths)).collect();
        Ok(Choices { dims, conditions })
    }

    /// The contents of all branches, `else` last.
    pub fn all_branches<T>(
        &mut self,
        conditional: &'p Conditional<Source>,
        mut evaluate: impl FnMut(&mut Self, &'p [Source]) -> Outcome<T>,
    ) -> Outcome<Vec<T>> {
        let branches = conditional.clauses.iter().map(|clause| clause.items.as_slice());
        let last = conditional.otherwise.as_deref().unwrap_or_default();
        // All are evaluated, so that each reports its own mistakes.
        let found: Vec<Outcome<T>> =
            branches.chain([last]).map(|items| evaluate(self, items)).collect();
        found.into_iter().collect()
    }

    /// One array from the values that each branch gives it.
    pub fn choose_elements(
        &mut self,
        choices: &Choices,
        branches: &[&Term],
        span: Span,
    ) -> Outcome<Term> {
        for term in branches {
            if term.dims() != choices.dims && term.dims() != [1, 1] {
                let (a, b) = (sizes(&choices.dims), sizes(term.dims()));
                let message =
                    format!("a branch of `.if` has size {b}, but its conditions have size {a}");
                let error = self.error("size-mismatch", span, message, "in this conditional");
                return Err(self.report(error.help("use a single value for all elements")));
            }
        }
        let conditions = choices.conditions.iter().map(|(term, _)| term);
        let all = || conditions.clone().chain(branches.iter().copied());
        let varies = all().map(|term| term.varies).max().unwrap_or(Varies::Never);
        let needs = all().fold(Needs::default(), |needs, term| union(&needs, &term.needs));
        let known = self.known_elements(choices, branches, span)?;
        if known.is_some() && (needs.is_empty() || branches.iter().any(|b| is_text(b))) {
            return Ok(Term { known, needs, run: None, varies: Varies::Never });
        }
        let run = self.running_elements(choices, branches, span)?;
        let needs = if known.is_some() { needs } else { Needs::default() };
        Ok(Term { known, needs, run: Some(Rc::new(run)), varies })
    }

    /// The result if all conditions and branches are known.
    fn known_elements(
        &mut self,
        choices: &Choices,
        branches: &[&Term],
        span: Span,
    ) -> Outcome<Option<Value>> {
        let values: Option<Vec<&Value>> = branches.iter().map(|b| b.known.as_ref()).collect();
        let conditions = choices.conditions.iter().map(|(term, _)| term.known.as_ref());
        let conditions: Option<Vec<&Value>> = conditions.collect();
        let (Some(values), Some(conditions)) = (values, conditions) else { return Ok(None) };
        let count: usize = choices.dims.iter().product();
        let mut elements = Vec::with_capacity(count);
        for position in 0..count {
            let mut chosen = values.len() - 1;
            for (branch, condition) in conditions.iter().enumerate() {
                let element = condition.gather(vec![1, 1], &[position]);
                let holds = self.evaluator.condition(&element);
                if holds.map_err(|problem| self.problem(problem, span, &[]))? {
                    chosen = branch;
                    break;
                }
            }
            let value = values[chosen];
            let from = if value.is_scalar() { 0 } else { position };
            elements.push(value.gather(vec![1, 1], &[from]));
        }
        // Units and kinds are joined as in brackets. One element of each
        // branch comes first, so that all units are checked.
        let samples = values.iter().filter(|value| !value.is_empty());
        let mut joined: Vec<Value> = samples.map(|v| v.gather(vec![1, 1], &[0])).collect();
        let skipped = joined.len();
        joined.append(&mut elements);
        let joined = self.evaluator.call("horzcat", &joined);
        let joined = joined.map_err(|problem| self.problem(problem, span, &[]))?;
        self.warnings(span, &[]);
        let order: Vec<usize> = (skipped..skipped + count).collect();
        Ok(Some(joined.gather(choices.dims.clone(), &order)))
    }

    fn running_elements(
        &mut self,
        choices: &Choices,
        branches: &[&Term],
        span: Span,
    ) -> Outcome<Run> {
        let origin = self.origin(span);
        let mut runs = Vec::with_capacity(branches.len());
        for term in branches {
            runs.push(Run::clone(&*self.run(term, span)?));
        }
        let mut unit: Option<Unit> = None;
        let mut arrays = Vec::with_capacity(runs.len());
        let logical = runs.iter().all(|run| run.unit.is_none());
        for run in runs {
            if logical {
                arrays.push(run.items);
                continue;
            }
            let (items, found) = run.into_numbers(&origin);
            let first = unit.get_or_insert_with(|| found.clone()).clone();
            if !first.is_commensurate(&found) {
                let message =
                    format!("the branches of this conditional have units `{first}` and `{found}`");
                return Err(self.fail("unit-mismatch", span, message, "in this conditional"));
            }
            arrays.push(items);
        }
        let count: usize = choices.dims.iter().product();
        let item = |array: &Array<Expr>, position: usize| {
            array.single().unwrap_or_else(|| &array.items()[position]).clone()
        };
        let items = (0..count).map(|position| {
            let last = item(&arrays[arrays.len() - 1], position);
            let choices = choices.conditions.iter().zip(&arrays).rev();
            choices.fold(last, |other, ((_, condition), array)| {
                let condition = condition.items()[position].clone();
                let kind = ExprKind::Select(condition, item(array, position), other);
                Expr::new(kind, origin.clone())
            })
        });
        Ok(Run { items: Array::build(choices.dims.clone(), items.collect()), unit })
    }
}

fn is_text(term: &Term) -> bool {
    term.known.as_ref().is_some_and(|known| known.to_quantity().is_none())
}
