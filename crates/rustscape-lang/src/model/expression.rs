//! Expressions.

use std::rc::Rc;

use rustscape_ir::{BinaryOp, Expr, ExprKind, Origin};
use rustscape_units::Temperature;

use super::elaborate::Elaborator;
use super::lowering::{Call, Operand};
use super::reduction;
use super::report::{Outcome, Reported};
use super::tables::shared_arrays;
use super::term::{Needs, Run, Term, Varies, quantity, union};
use crate::syntax::Span;
use crate::syntax::ast::{self, BinaryOperator, UnaryOperator};
use crate::value::{self, Evaluator, Lowering, Problem, Value, Varying};

/// Elements up to which a value that depends on parameters stays adjustable.
const RUN_LIMIT: usize = 4096;

/// The function that does the same as an operator.
fn function_of(operator: BinaryOperator) -> (&'static str, value::BinaryOperator) {
    use value::BinaryOperator as Op;
    match operator {
        BinaryOperator::Add => ("plus", Op::Add),
        BinaryOperator::Subtract => ("minus", Op::Subtract),
        BinaryOperator::Multiply => ("mtimes", Op::Multiply),
        BinaryOperator::Divide => ("mrdivide", Op::Divide),
        BinaryOperator::LeftDivide => ("mldivide", Op::LeftDivide),
        BinaryOperator::Power => ("mpower", Op::Power),
        BinaryOperator::MultiplyElements => ("times", Op::ElementMultiply),
        BinaryOperator::DivideElements => ("rdivide", Op::ElementDivide),
        BinaryOperator::LeftDivideElements => ("ldivide", Op::ElementLeftDivide),
        BinaryOperator::PowerElements => ("power", Op::ElementPower),
        BinaryOperator::Equal => ("eq", Op::Equal),
        BinaryOperator::NotEqual => ("ne", Op::NotEqual),
        BinaryOperator::Less => ("lt", Op::Less),
        BinaryOperator::LessEqual => ("le", Op::LessEqual),
        BinaryOperator::Greater => ("gt", Op::Greater),
        BinaryOperator::GreaterEqual => ("ge", Op::GreaterEqual),
        BinaryOperator::AndElements => ("and", Op::And),
        BinaryOperator::OrElements => ("or", Op::Or),
        BinaryOperator::And => ("and", Op::ShortAnd),
        BinaryOperator::Or => ("or", Op::ShortOr),
    }
}

impl<'p> Elaborator<'_, 'p> {
    /// Evaluates an expression with one value.
    pub fn expr(&mut self, expr: &'p ast::Expr) -> Outcome<Term> {
        self.nested(expr.span, |this| this.evaluate(expr))
    }

    fn evaluate(&mut self, expr: &'p ast::Expr) -> Outcome<Term> {
        use ast::ExprKind as Kind;
        match &expr.kind {
            Kind::Number(number) => Ok(Term::constant(*number)),
            Kind::Text(text) => {
                Ok(Term::constant(if self.file().parse.text(expr.span).starts_with('"') {
                    Value::string(text)
                } else {
                    Value::characters(text)
                }))
            }
            Kind::Name(_) | Kind::Field(..) | Kind::Call(..) => {
                let thing = self.thing(expr)?;
                self.term_of(thing, expr.span)
            }
            Kind::Paren(inner) => self.expr(inner),
            Kind::Matrix(rows) => self.matrix(rows, expr.span),
            Kind::Quantity(value, unit) => self.with_unit(value, unit, expr.span),
            Kind::Unary(operator, operand) => {
                let name = match operator {
                    UnaryOperator::Plus => "uplus",
                    UnaryOperator::Minus => "uminus",
                    UnaryOperator::Not => "not",
                };
                let operands = self.operands([&**operand])?;
                self.call(name, &operands, expr.span)
            }
            Kind::Transpose(operand) => {
                let operands = self.operands([&**operand])?;
                self.call("transpose", &operands, expr.span)
            }
            Kind::Binary(operator, left, right) => self.binary(*operator, left, right, expr.span),
            Kind::Range { start, step, stop } => {
                self.range(start, step.as_deref(), stop, expr.span)
            }
            Kind::If(_) | Kind::Let(_) => Ok(self.results(expr, 1)?.swap_remove(0)),
            Kind::Last => match self.ends.last() {
                Some((dims, position, count)) => {
                    let like = reduction::positions(dims);
                    Ok(Term::constant(value::end(&like, *position, *count)))
                }
                None => {
                    Err(self.fail("misplaced", expr.span, "`end` is only an index", "used here"))
                }
            },
            Kind::All => {
                Err(self.fail("misplaced", expr.span, "`:` is only an index", "used here"))
            }
            Kind::Reference => {
                let message = "`*` stands for the reference only in branches and connections";
                Err(self.fail("misplaced", expr.span, message, "used here"))
            }
            Kind::Placeholder | Kind::Missing => {
                Err(self.fail("misplaced", expr.span, "expected a value", "is none"))
            }
            Kind::Fields(_) | Kind::Cell(_) => {
                let message = "braces give a value a unit here, as in `{1, 'V'}`";
                Err(self.fail("misplaced", expr.span, message, "is something else"))
            }
        }
    }

    /// Evaluates an expression with several values, one for each name in
    /// `[a, b] = expr`.
    pub fn results(&mut self, expr: &'p ast::Expr, count: usize) -> Outcome<Vec<Term>> {
        let results = match &expr.kind {
            ast::ExprKind::If(conditional) => self.choose_values(conditional, count)?,
            ast::ExprKind::Let(block) => self.let_values(block, count)?,
            ast::ExprKind::Paren(inner) if count > 1 => self.results(inner, count)?,
            ast::ExprKind::Call(callee, arguments) if count > 1 => {
                self.call_for_several(callee, arguments, expr.span, count)?
            }
            _ => vec![self.expr(expr)?],
        };
        if results.len() == count {
            return Ok(results);
        }
        let message = format!("{count} values are needed here, not {}", results.len());
        Err(self.fail("argument-count", expr.span, message, format!("gives {}", results.len())))
    }

    /// The values of a list such as `a; b` in a branch.
    pub fn list(&mut self, items: &'p [ast::Expr], count: usize) -> Outcome<Vec<Term>> {
        if let [one] = items {
            return self.results(one, count);
        }
        let terms: Vec<Outcome<Term>> = items.iter().map(|item| self.expr(item)).collect();
        terms.into_iter().collect()
    }

    pub fn operands<'e>(
        &mut self,
        exprs: impl IntoIterator<Item = &'e ast::Expr>,
    ) -> Outcome<Vec<Operand>>
    where
        'p: 'e,
        'e: 'p,
    {
        // All are evaluated, so that each reports its own mistakes.
        let evaluate = |expr: &'p ast::Expr| {
            let origin = self.origin(expr.span);
            Ok(Operand { term: self.expr(expr)?, origin })
        };
        let operands: Vec<Outcome<Operand>> = exprs.into_iter().map(evaluate).collect();
        operands.into_iter().collect()
    }

    /// Calls a function that both sides know: the constant evaluator and the
    /// equation model.
    pub fn call(&mut self, name: &str, operands: &[Operand], span: Span) -> Outcome<Term> {
        self.apply(name, operands, span, |evaluator, values| evaluator.call(name, values))
    }

    /// Computes both forms of a result: its current value with `constant`, and
    /// its expressions with the function `name`.
    pub fn apply(
        &mut self,
        name: &str,
        operands: &[Operand],
        span: Span,
        constant: impl FnOnce(&mut Evaluator<'static>, &[Value]) -> Result<Value, Problem>,
    ) -> Outcome<Term> {
        let origins: Vec<Origin> = operands.iter().map(|operand| operand.origin.clone()).collect();
        let needs = operands.iter().fold(Needs::default(), |all, o| union(&all, &o.term.needs));
        let varies = operands.iter().map(|o| o.term.varies).max().unwrap_or(Varies::Never);
        let values: Option<Vec<Value>> = operands.iter().map(|o| o.term.known.clone()).collect();
        let known = match values {
            None => None,
            Some(values) => {
                let value = constant(&mut self.evaluator, &values);
                let value = value.map_err(|problem| self.problem(problem, span, &origins));
                self.warnings(span, &origins);
                Some(value?)
            }
        };
        let adjustable = known.as_ref().is_none_or(|value| value.len() <= RUN_LIMIT);
        if known.is_some() && (needs.is_empty() || !adjustable) {
            return Ok(Term { known, needs, run: None, varies: Varies::Never });
        }
        let lowered = self.lower(name, operands, &self.origin(span));
        if known.is_some() {
            // A result without expressions is still a value.
            let _ = self.evaluator.take_warnings();
            let run = lowered.ok().flatten().map(Rc::new);
            return Ok(Term { known, needs, run, varies });
        }
        match lowered {
            Ok(Some(run)) => {
                self.warnings(span, &origins);
                Ok(Term::running(run, varies))
            }
            Ok(None) => self.of_sizes(name, operands, span, &origins),
            Err(problem) => {
                let _ = self.evaluator.take_warnings();
                Err(self.problem(problem, span, &origins))
            }
        }
    }

    /// Expresses a function with operations of the equation model, or returns
    /// nothing if its result depends only on sizes.
    fn lower(
        &mut self,
        name: &str,
        operands: &[Operand],
        origin: &Origin,
    ) -> Result<Option<Run>, Problem> {
        // The evaluator reports unknown names and wrong numbers of arguments.
        let function = value::function(name);
        let count = function.map_or((0, None), value::Function::arguments);
        if function.is_none()
            || operands.len() < count.0
            || count.1.is_some_and(|most| operands.len() > most)
        {
            let nothing = vec![Value::empty(); operands.len()];
            return self.evaluator.call(name, &nothing).map(|_| None);
        }
        let varying = function.map(value::Function::varying);
        let Some(Varying::Allowed { lowering, .. }) = varying else {
            let problem = Problem::new(format!(
                "`{name}` can be used only on values that are known before the run"
            ));
            let varying = operands.iter().position(|operand| operand.term.known.is_none());
            return Err(problem.code("not-fixed").on(varying.unwrap_or(0), "varies"));
        };
        if matches!(lowering, Lowering::Size) {
            return Ok(None);
        }
        let mut call = Call {
            evaluator: &mut self.evaluator,
            name,
            operands,
            origin,
            consulted: std::collections::BTreeSet::new(),
        };
        let run = call.check_divisor().and_then(|()| call.lower(lowering))?;
        let consulted = call.consulted;
        self.settle(&consulted);
        Ok(Some(run))
    }

    /// `size(x)` and similar, for a value that varies.
    fn of_sizes(
        &mut self,
        name: &str,
        operands: &[Operand],
        span: Span,
        origins: &[Origin],
    ) -> Outcome<Term> {
        let mut needs = Needs::default();
        let mut values = Vec::new();
        for operand in operands {
            values.push(if let Some(known) = &operand.term.known {
                needs = union(&needs, &operand.term.needs);
                known.clone()
            } else {
                self.rely_on_size(operand);
                reduction::positions(operand.term.dims())
            });
        }
        let known = self.evaluator.call(name, &values);
        let known = known.map_err(|problem| self.problem(problem, span, origins))?;
        Ok(Term { known: Some(known), needs, run: None, varies: Varies::Never })
    }

    /// Notes that the size of a value was used, which a network can change if
    /// it comes from an array of its domain.
    pub fn rely_on_size(&mut self, operand: &Operand) {
        let Some(run) = operand.term.run.as_ref().filter(|_| !self.idle) else { return };
        for array in shared_arrays(run.items.items()) {
            let array = Expr::new(array.kind().clone(), operand.origin.clone());
            self.plan.sized.push(array);
        }
    }

    /// The expressions of a term. A value without them becomes constants, and
    /// the parameters behind it can no longer change.
    pub fn run(&mut self, term: &Term, span: Span) -> Outcome<Rc<Run>> {
        if let Some(run) = &term.run {
            return Ok(Rc::clone(run));
        }
        self.settle(&term.needs.clone());
        let origin = self.origin(span);
        let run = term.known.as_ref().and_then(|known| Run::constants(known, &origin));
        run.map(Rc::new).ok_or_else(|| {
            let label = format!("is {}", term.describe());
            self.fail("type-mismatch", span, "expected a number", label)
        })
    }

    fn binary(
        &mut self,
        operator: BinaryOperator,
        left: &'p ast::Expr,
        right: &'p ast::Expr,
        span: Span,
    ) -> Outcome<Term> {
        let (name, operator) = function_of(operator);
        let short =
            matches!(operator, value::BinaryOperator::ShortAnd | value::BinaryOperator::ShortOr);
        if !short {
            let operands = self.operands([left, right])?;
            if matches!(name, "eq" | "ne" | "lt" | "le" | "gt" | "ge") {
                self.check_members(&operands)?;
            }
            return self.apply(name, &operands, span, |evaluator, values| {
                evaluator.binary(operator, &values[0], &values[1])
            });
        }
        let first = self.expr(left)?;
        let origin = self.origin(left.span);
        let mut other = None;
        if let Some(known) = &first.known {
            let decided = self.evaluator.short_circuit(operator, known);
            let origins = std::slice::from_ref(&origin);
            let decided = decided.map_err(|problem| self.problem(problem, span, origins))?;
            if decided.is_some() {
                // The other side may make no sense, which is why it is second. But each
                // network has its own values for the parameters of a domain, so there it
                // must stay, unless it makes no sense for the defaults.
                let open = self.in_domain && !first.needs.is_empty();
                if open {
                    other = self.unused(|this| this.expr(right)).ok();
                } else {
                    let _ = self.dropped(|this| this.expr(right));
                }
                if other.is_none() {
                    let needs = Rc::clone(&first.needs);
                    return Ok(Term { known: decided, needs, run: None, varies: Varies::Never });
                }
            }
        }
        let second = match other {
            Some(term) => term,
            None => self.expr(right)?,
        };
        let second = Operand { term: second, origin: self.origin(right.span) };
        let operands = [Operand { term: first, origin }, second];
        for (operand, side) in operands.iter().zip([left, right]) {
            if operand.term.dims() != [1, 1] {
                let error = self.error(
                    "size-mismatch",
                    side.span,
                    format!("`{}` needs single conditions", operator.symbol()),
                    format!("is {}", operand.term.describe()),
                );
                let help = "use `all` or `any` to combine the elements";
                return Err(self.report(error.help(help)));
            }
        }
        self.apply(name, &operands, span, |evaluator, values| {
            evaluator.binary(operator, &values[0], &values[1])
        })
    }

    fn range(
        &mut self,
        start: &'p ast::Expr,
        step: Option<&'p ast::Expr>,
        last: &'p ast::Expr,
        span: Span,
    ) -> Outcome<Term> {
        let exprs = [Some(start), step, Some(last)].into_iter().flatten();
        let operands = self.operands(exprs)?;
        let mut needs = Needs::default();
        let mut values = Vec::new();
        for operand in &operands {
            needs = union(&needs, &operand.term.needs);
            let Some(known) = &operand.term.known else {
                let message = "the limits of a range must be known before the run";
                let label = format!("contains {}", operand.term.describe());
                return Err(self.fail("not-fixed", span, message, label));
            };
            values.push(known.clone());
        }
        let result = match values.as_slice() {
            [first, step, last] => self.evaluator.range(first, Some(step), last),
            [first, last] => self.evaluator.range(first, None, last),
            _ => return Err(Reported),
        };
        let origins: Vec<Origin> = operands.into_iter().map(|operand| operand.origin).collect();
        let known = result.map_err(|problem| self.problem(problem, span, &origins))?;
        self.warnings(span, &origins);
        Ok(Term { known: Some(known), needs, run: None, varies: Varies::Never })
    }

    /// `[a, b; c, d]`
    fn matrix(&mut self, rows: &'p [Vec<ast::Expr>], span: Span) -> Outcome<Term> {
        let mut joined = Vec::with_capacity(rows.len());
        let mut failed = false;
        for row in rows {
            let mut operands = Vec::with_capacity(row.len());
            for item in row {
                let origin = self.origin(item.span);
                match self.elements(item) {
                    Ok(terms) => operands.extend(
                        terms.into_iter().map(|term| Operand { term, origin: origin.clone() }),
                    ),
                    Err(Reported) => failed = true,
                }
            }
            if failed {
                continue;
            }
            let origin = operands.first().map_or_else(|| self.origin(span), |o| o.origin.clone());
            let term = match operands.len() {
                1 => operands.swap_remove(0).term,
                _ => self.call("horzcat", &operands, span)?,
            };
            joined.push(Operand { term, origin });
        }
        match (failed, joined.len()) {
            (true, _) => Err(Reported),
            (_, 0) => Ok(Term::constant(Value::empty())),
            (_, 1) => Ok(joined.swap_remove(0).term),
            _ => self.call("vertcat", &joined, span),
        }
    }

    /// `{value, 'unit'}`
    fn with_unit(
        &mut self,
        value: &'p ast::Expr,
        unit: &'p ast::Expr,
        span: Span,
    ) -> Outcome<Term> {
        let term = self.expr(value)?;
        let text = self.expr(unit)?;
        let text = self.known(&text, unit.span)?.as_text().ok_or_else(|| {
            let message = "a unit is given as text, as in `{1, 'V'}`";
            self.fail("invalid-unit", unit.span, message, "is no text")
        })?;
        let origins = [self.origin(value.span), self.origin(unit.span)];
        let known = match &term.known {
            None => None,
            Some(known) => {
                let result = self.evaluator.with_unit(known, &text, Temperature::Absolute);
                Some(result.map_err(|problem| self.problem(problem, span, &origins))?)
            }
        };
        let Some(run) = term.run.as_ref().filter(|_| !term.is_constant()) else {
            return Ok(Term { known, run: None, ..term });
        };
        let unit = super::units().parse(&text).map_err(|error| {
            let problem = Problem::new(error.to_string()).code("invalid-unit");
            self.problem(problem.on(1, "is not a valid unit"), span, &origins)
        })?;
        let (items, found) = Run::clone(run).into_numbers(&origins[0]);
        if !found.dimension().is_none() {
            let problem = Problem::new("only a pure number can be given a unit")
                .code("unit-mismatch")
                .on(0, format!("has unit {found}"))
                .help("use `value` to convert a quantity to a pure number first");
            return Err(self.problem(problem, span, &origins));
        }
        let origin = self.origin(span);
        let (one, zero) =
            (quantity(unit.scale(), &unit, &origin), quantity(unit.offset(), &unit, &origin));
        let items = items.map(|item| {
            let kind = ExprKind::Binary(BinaryOp::Multiply, item.clone(), one.clone());
            let product = Expr::new(kind, origin.clone());
            if unit.offset() == 0.0 {
                product
            } else {
                Expr::new(ExprKind::Binary(BinaryOp::Add, product, zero.clone()), origin.clone())
            }
        });
        Ok(Term { known, run: Some(Rc::new(Run { items, unit: Some(unit) })), ..term })
    }
}
