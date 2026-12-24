//! Checks units and shapes while adding expressions to a component.

use std::collections::HashMap;

use rustscape_units::{Base, Dimension, Ratio, Temperature, Unit};

use crate::diagnostic::{Diagnostic, Origin, Severity};
use crate::differentiate::DEFAULT_SIZE_LIMIT;
use crate::expr::{Expr, ExprKind, NetworkLookup};
use crate::graph::{BinaryOp, ExprId, NodeRef, Op, Shape, UnaryOp, VariableId, compact};
use crate::model::{Component, Equation, Library, Query, Variable, VariableKind};
use crate::table::{Extrapolation, MAX_AXES, Partial, Table};

/// A checked expression.
#[derive(Debug, Clone)]
pub(crate) struct Term {
    pub id: ExprId,
    pub unit: Unit,
    pub boolean: bool,
    pub origin: Origin,
}

type Checked = Result<Term, Diagnostic>;

pub(crate) fn second() -> Unit {
    Unit::si(Dimension::base(Base::Second))
}

fn too_large(origin: &Origin) -> Diagnostic {
    Diagnostic::error(
        "unit-too-large",
        "the unit of this expression has an exponent that is too large",
    )
    .at(origin, "here")
}

/// Checks that two quantities may be added, compared or equated. A result is a
/// warning about cycles and angle.
pub(crate) fn commensurate(
    action: &str,
    (left, left_at): (&Unit, &Origin),
    (right, right_at): (&Unit, &Origin),
) -> Result<Option<Diagnostic>, Diagnostic> {
    let describe = |unit: &Unit| {
        let (label, base) = (unit.to_string(), unit.dimension().to_string());
        if label == base {
            format!("has unit {label}")
        } else {
            format!("has unit {label} ({base})")
        }
    };
    if !left.is_commensurate(right) {
        return Err(Diagnostic::error(
            "unit-mismatch",
            format!("cannot {action} `{left}` and `{right}`"),
        )
        .at(left_at, describe(left))
        .at(right_at, describe(right)));
    }
    if left.mixes_cycles_and_angle(right) {
        return Ok(Some(
            Diagnostic::new(
                Severity::Warning,
                format!("`{left}` and `{right}` differ by a factor of 2*pi that is not applied"),
            )
            .at(left_at, describe(left))
            .at(right_at, describe(right))
            .help("multiply the frequency by 2*pi to get an angular velocity"),
        ));
    }
    Ok(None)
}

impl Component {
    /// Checks an expression and adds it to the graph.
    ///
    /// Works through an explicit list, so deep nesting cannot exhaust the
    /// stack, and checks shared parts once.
    pub(crate) fn lower(&mut self, library: &Library, root: &Expr) -> Checked {
        let mut done: HashMap<usize, Term> = HashMap::new();
        let mut pending = vec![root];
        while let Some(&expr) = pending.last() {
            let operands = expr.operands();
            let waiting = pending.len();
            pending.extend(operands.iter().filter(|e| !done.contains_key(&e.address())));
            if pending.len() == waiting {
                pending.pop();
                if !done.contains_key(&expr.address()) {
                    let terms: Vec<Term> =
                        operands.iter().map(|e| done[&e.address()].clone()).collect();
                    let term = self.check(library, expr, &terms)?;
                    done.insert(expr.address(), term);
                }
            }
        }
        Ok(done.remove(&root.address()).expect("the root was checked"))
    }

    /// Like [`Component::lower`], for a value that may use only parameters.
    pub(crate) fn lower_fixed(&mut self, library: &Library, expr: &Expr) -> Checked {
        let term = self.lower(library, expr)?;
        let fixed = self.graph.reachable(&[term.id]).into_iter().all(|id| {
            let mut op = self.graph.op(id);
            while let Op::Member(_, inner) = op {
                op = inner;
            }
            matches!(op, Op::Parameter(_)) || !op.is_atom()
        });
        if fixed {
            Ok(term)
        } else {
            Err(Diagnostic::error("not-fixed", "this value may depend only on parameters")
                .at(&term.origin, "depends on something that varies"))
        }
    }

    /// Checks that a term fits a declared unit.
    pub(crate) fn expect_unit(
        &mut self,
        what: &str,
        unit: &Unit,
        declared: &Origin,
        term: &Term,
    ) -> Result<(), Diagnostic> {
        Self::real(term)?;
        self.warnings.extend(commensurate(what, (unit, declared), (&term.unit, &term.origin))?);
        Ok(())
    }

    /// Checks `left = right` and returns the residual.
    pub(crate) fn residual(
        &mut self,
        library: &Library,
        left: &Expr,
        right: &Expr,
    ) -> Result<ExprId, Diagnostic> {
        let (left, right) = (self.lower(library, left)?, self.lower(library, right)?);
        let origin = left.origin.clone();
        let residual = self.additive("equate", BinaryOp::Subtract, &left, &right, &origin)?;
        self.reject_previous(&residual)?;
        Ok(residual.id)
    }

    pub(crate) fn reject_previous(&self, term: &Term) -> Result<(), Diagnostic> {
        let reachable = self.graph.reachable(&[term.id]);
        if reachable.iter().any(|id| matches!(self.graph.op(*id), Op::Previous(_))) {
            return Err(Diagnostic::error(
                "misplaced-previous",
                "a previous value may be used only in an event update",
            )
            .at(&term.origin, "used here"));
        }
        Ok(())
    }

    fn real(term: &Term) -> Result<(), Diagnostic> {
        if term.boolean {
            return Err(Diagnostic::error("type-mismatch", "expected a number, found a condition")
                .at(&term.origin, "is true or false")
                .help("use a conditional to turn it into a number"));
        }
        Ok(())
    }

    pub(crate) fn condition(&self, term: &Term) -> Result<(), Diagnostic> {
        if term.boolean && self.graph.shape(term.id).is_scalar() {
            return Ok(());
        }
        Err(Diagnostic::error("type-mismatch", "expected a single condition").at(
            &term.origin,
            if term.boolean { "is an array".to_owned() } else { format!("has unit {}", term.unit) },
        ))
    }

    fn dimensionless(what: &str, term: &Term) -> Result<(), Diagnostic> {
        Self::real(term)?;
        if term.unit.dimension().is_none() {
            return Ok(());
        }
        Err(Diagnostic::error("unit-mismatch", format!("{what} must be dimensionless"))
            .at(&term.origin, format!("has unit {}", term.unit)))
    }

    fn same_shape(&self, a: &Term, b: &Term) -> Result<(), Diagnostic> {
        let (left, right) = (self.graph.shape(a.id), self.graph.shape(b.id));
        if left == right || left.is_scalar() || right.is_scalar() {
            return Ok(());
        }
        Err(Diagnostic::error("size-mismatch", format!("sizes {left} and {right} do not match"))
            .at(&a.origin, format!("is {left}"))
            .at(&b.origin, format!("is {right}")))
    }

    fn additive(
        &mut self,
        action: &str,
        op: BinaryOp,
        a: &Term,
        b: &Term,
        origin: &Origin,
    ) -> Checked {
        Self::real(a)?;
        Self::real(b)?;
        self.same_shape(a, b)?;
        self.warnings.extend(commensurate(action, (&a.unit, &a.origin), (&b.unit, &b.origin))?);
        let id = self.graph.binary(op, a.id, b.id);
        Ok(Term { id, unit: a.unit.clone(), boolean: false, origin: origin.clone() })
    }

    #[allow(clippy::too_many_lines)]
    fn check(&mut self, library: &Library, expr: &Expr, terms: &[Term]) -> Checked {
        let origin = expr.origin();
        let term = |id, unit| Term { id, unit, boolean: false, origin: origin.clone() };
        let foreign = || {
            Diagnostic::error("foreign-name", "this name belongs to another component")
                .at(origin, "used here")
        };
        Ok(match expr.kind() {
            ExprKind::Number { value, unit, difference } => {
                let unit = match unit {
                    None => Unit::one(),
                    Some(text) => library.units.parse(text).map_err(|e| {
                        Diagnostic::error("invalid-unit", e.to_string()).at(origin, text.clone())
                    })?,
                };
                let kind =
                    if *difference { Temperature::Difference } else { Temperature::Absolute };
                term(self.graph.constant(unit.to_si(*value, kind)), unit)
            }
            ExprKind::Quantity(value, unit) => term(self.graph.constant(*value), unit.clone()),
            ExprKind::Time => term(self.graph.time(), second()),
            ExprKind::Variable(_)
            | ExprKind::Parameter(_)
            | ExprKind::Across(..)
            | ExprKind::DomainParameter(..)
            | ExprKind::DomainData(..)
            | ExprKind::Member(..) => {
                let (op, unit, shape) =
                    self.quantity(library, expr).ok_or_else(|| match expr.kind() {
                        ExprKind::DomainData(..) => Diagnostic::error(
                            "misplaced",
                            "an array of a domain has values only in the network of a node",
                        )
                        .at(origin, "used in the domain itself"),
                        _ => foreign(),
                    })?;
                term(self.graph.insert(op, shape), unit)
            }
            ExprKind::Derivative(_) => {
                Self::real(&terms[0])?;
                let per_second = second().power(Ratio::MINUS_ONE);
                let unit = per_second.and_then(|u| terms[0].unit.multiply(&u));
                term(self.derivative(library, &terms[0])?, unit.ok_or_else(|| too_large(origin))?)
            }
            ExprKind::Previous(_) => {
                if !matches!(self.graph.op(terms[0].id), Op::Variable(_)) {
                    return Err(Diagnostic::error(
                        "misplaced-previous",
                        "only a variable has a previous value",
                    )
                    .at(&terms[0].origin, "is not a variable"));
                }
                term(self.graph.previous(terms[0].id), terms[0].unit.clone())
            }
            ExprKind::Unary(op, _) => self.check_unary(*op, &terms[0], origin)?,
            ExprKind::Binary(op, ..) => self.check_binary(*op, &terms[0], &terms[1], origin)?,
            ExprKind::Product(..) => {
                let (a, b) = (&terms[0], &terms[1]);
                let (left, right) = (self.graph.shape(a.id), self.graph.shape(b.id));
                if left.is_scalar() || right.is_scalar() {
                    return self.check_binary(BinaryOp::Multiply, a, b, origin);
                }
                Self::real(a)?;
                Self::real(b)?;
                if left.columns != right.rows {
                    return Err(Diagnostic::error(
                        "size-mismatch",
                        format!("cannot multiply matrices of sizes {left} and {right}"),
                    )
                    .at(&a.origin, format!("has {} columns", left.columns))
                    .at(&b.origin, format!("has {} rows", right.rows)));
                }
                let unit = a.unit.multiply(&b.unit).ok_or_else(|| too_large(origin))?;
                term(self.graph.matrix_product(a.id, b.id), Unit::si(unit.dimension()))
            }
            ExprKind::Select(..) => {
                let (condition, yes, no) = (&terms[0], &terms[1], &terms[2]);
                self.condition(condition)?;
                self.same_shape(yes, no)?;
                if yes.boolean != no.boolean {
                    return Err(Diagnostic::error(
                        "type-mismatch",
                        "both sides must be numbers or both conditions",
                    )
                    .at(&yes.origin, "one side")
                    .at(&no.origin, "other side"));
                }
                self.warnings.extend(commensurate(
                    "choose between",
                    (&yes.unit, &yes.origin),
                    (&no.unit, &no.origin),
                )?);
                let id = self.graph.select(condition.id, yes.id, no.id);
                Term { boolean: yes.boolean, ..term(id, yes.unit.clone()) }
            }
            ExprKind::Array(rows) => {
                let columns = rows.first().map_or(0, Vec::len);
                if columns == 0 || rows.iter().any(|row| row.len() != columns) {
                    return Err(Diagnostic::error(
                        "size-mismatch",
                        "array rows must have the same length, at least 1",
                    )
                    .at(origin, "this array"));
                }
                for item in terms {
                    Self::real(item)?;
                    if !self.graph.shape(item.id).is_scalar() {
                        return Err(Diagnostic::error(
                            "size-mismatch",
                            "array elements must be single values",
                        )
                        .at(&item.origin, "is an array"));
                    }
                    self.warnings.extend(commensurate(
                        "put in one array",
                        (&terms[0].unit, &terms[0].origin),
                        (&item.unit, &item.origin),
                    )?);
                }
                let shape = Shape { rows: compact(rows.len()), columns: compact(columns) };
                let items = terms.iter().map(|item| item.id).collect();
                term(self.graph.array(shape, items), terms[0].unit.clone())
            }
            ExprKind::Element(_, row, column) => {
                let shape = self.graph.shape(terms[0].id);
                if *row >= shape.rows || *column >= shape.columns {
                    return Err(Diagnostic::error("index-out-of-range", format!(
                        "element ({row}, {column}), counted from zero, is outside a {shape} array"
                    ))
                    .at(origin, "used here"));
                }
                let id = self.graph.element(terms[0].id, row * shape.columns + column);
                Term { boolean: terms[0].boolean, ..term(id, terms[0].unit.clone()) }
            }
            ExprKind::Transpose(_) => {
                let id = self.graph.transpose(terms[0].id);
                Term { boolean: terms[0].boolean, ..term(id, terms[0].unit.clone()) }
            }
            ExprKind::Call(host, _) => {
                let function = library.hosts().get(host.index()).ok_or_else(foreign)?;
                if function.arguments.len() != terms.len() {
                    return Err(Diagnostic::error(
                        "argument-count",
                        format!(
                            "`{}` takes {} arguments, not {}",
                            function.name,
                            function.arguments.len(),
                            terms.len()
                        ),
                    )
                    .at(origin, "called here"));
                }
                for (unit, argument) in function.arguments.iter().zip(terms) {
                    self.expect_unit("pass between", unit, origin, argument)?;
                    if !self.graph.shape(argument.id).is_scalar() {
                        return Err(Diagnostic::error(
                            "size-mismatch",
                            "host functions take single values",
                        )
                        .at(&argument.origin, "is an array"));
                    }
                }
                let arguments = terms.iter().map(|argument| argument.id).collect();
                term(self.graph.call(*host, arguments), function.result.clone())
            }
            ExprKind::Partial(..) => self.partial(library, &terms[0], &terms[1], origin)?,
            ExprKind::Kept(id, unit, boolean) => {
                if id.index() >= self.graph.len() {
                    return Err(foreign());
                }
                Term { boolean: *boolean, ..term(*id, unit.clone()) }
            }
            ExprKind::Lookup(table, _) => self.check_lookup(table, terms, origin)?,
            ExprKind::Draw(draw, _) => {
                let count = draw.law.arguments() + 1;
                if terms.len() != count {
                    let text = format!("a draw needs {count} values, not {}", terms.len());
                    return Err(Diagnostic::error("argument-count", text).at(origin, "used here"));
                }
                for value in terms {
                    Self::dimensionless("a seed or an argument of a distribution", value)?;
                    if !self.graph.shape(value.id).is_scalar() {
                        return Err(Diagnostic::error("size-mismatch", "expected a single value")
                            .at(&value.origin, "is an array"));
                    }
                }
                let operands = terms.iter().map(|value| value.id).collect();
                term(self.graph.draw(*draw, operands), Unit::one())
            }
            ExprKind::NetworkLookup(lookup) => self.check_network_lookup(lookup, terms, origin)?,
        })
    }

    fn partial(&mut self, library: &Library, of: &Term, by: &Term, origin: &Origin) -> Checked {
        Self::real(of)?;
        let scalar = |id| self.graph.shape(id).is_scalar();
        if !(self.graph.op(by.id).is_atom() && scalar(by.id) && scalar(of.id)) {
            let text = "a partial derivative needs a single value and a single variable";
            return Err(Diagnostic::error("not-a-variable", text).at(&by.origin, "is no variable"));
        }
        let whole =
            |op: &Op| matches!(op, Op::Array(..) | Op::MatrixProduct(..) | Op::Transpose(_));
        if self.graph.reachable(&[of.id]).iter().any(|id| whole(self.graph.op(*id))) {
            let text = "a partial derivative cannot be taken of something made from arrays";
            return Err(Diagnostic::error("size-mismatch", text).at(&of.origin, "uses an array"));
        }
        let per = by.unit.power(Ratio::MINUS_ONE);
        let unit = per.and_then(|per| of.unit.multiply(&per)).ok_or_else(|| too_large(origin))?;
        let made = self.graph.differentiate(of.id, by.id, library.hosts(), DEFAULT_SIZE_LIMIT);
        let made = made.map_err(|error| error.at(origin, "taken here"))?;
        let id = made.expression.unwrap_or_else(|| self.graph.constant(0.0));
        Ok(Term { id, unit, boolean: false, origin: origin.clone() })
    }

    fn check_lookup(&mut self, table: &Table, point: &[Term], origin: &Origin) -> Checked {
        let axes = table.axes();
        if axes.len() != point.len() {
            return Err(Diagnostic::error(
                "argument-count",
                format!("this table has {} coordinates, not {}", axes.len(), point.len()),
            )
            .at(origin, "used here"));
        }
        for (axis, coordinate) in axes.iter().zip(point) {
            self.expect_unit("look up between", &axis.unit, origin, coordinate)?;
        }
        for (index, a) in point.iter().enumerate() {
            for b in &point[index + 1..] {
                self.same_shape(a, b)?;
            }
        }
        let id = self.graph.add_table(table);
        let coordinates = point.iter().map(|coordinate| coordinate.id).collect();
        let lookup = self.graph.lookup(id, Partial::VALUE, coordinates);
        if table.extrapolation() == Extrapolation::Error {
            self.add_query(lookup, origin);
        }
        let unit = table.values().unit.clone();
        Ok(Term { id: lookup, unit, boolean: false, origin: origin.clone() })
    }

    /// The data are not known yet, so only units can be checked.
    fn check_network_lookup(
        &mut self,
        lookup: &NetworkLookup,
        terms: &[Term],
        origin: &Origin,
    ) -> Checked {
        let count = lookup.axes.len();
        if lookup.point.len() != count || !(1..=MAX_AXES).contains(&count) {
            return Err(Diagnostic::error(
                "argument-count",
                format!("this table has {count} coordinates, not {}", lookup.point.len()),
            )
            .at(origin, "used here"));
        }
        let (data, point) = terms.split_at(count + 1);
        for term in data {
            let mut op = self.graph.op(term.id);
            while let Op::Member(_, inner) = op {
                op = inner;
            }
            if !matches!(op, Op::DomainData(..)) {
                let message = "the data of this table must be arrays of a network";
                return Err(
                    Diagnostic::error("not-fixed", message).at(&term.origin, "is something else")
                );
            }
        }
        for (axis, coordinate) in data.iter().zip(point) {
            self.expect_unit("look up between", &axis.unit, origin, coordinate)?;
        }
        for (index, a) in point.iter().enumerate() {
            for b in &point[index + 1..] {
                self.same_shape(a, b)?;
            }
        }
        let methods = (lookup.interpolation, lookup.extrapolation);
        let ids = |terms: &[Term]| terms.iter().map(|term| term.id).collect();
        let id = self.graph.network_lookup(methods, ids(data), ids(point));
        if lookup.extrapolation == Extrapolation::Error {
            self.add_query(id, origin);
        }
        Ok(Term { id, unit: data[count].unit.clone(), boolean: false, origin: origin.clone() })
    }

    fn add_query(&mut self, lookup: ExprId, origin: &Origin) {
        let query = Query { owner: String::new(), lookup, origin: origin.clone() };
        if !self.queries.contains(&query) {
            self.queries.push(query);
        }
    }

    fn check_unary(&mut self, op: UnaryOp, a: &Term, origin: &Origin) -> Checked {
        let mut unit = Unit::one();
        match op {
            UnaryOp::Quiet => unit = a.unit.clone(),
            UnaryOp::Not => {
                if !a.boolean {
                    return Err(Diagnostic::error("type-mismatch", "expected a condition")
                        .at(&a.origin, format!("has unit {}", a.unit)));
                }
            }
            UnaryOp::Negate | UnaryOp::Abs => {
                Self::real(a)?;
                unit = a.unit.clone();
            }
            UnaryOp::Sign => Self::real(a)?,
            UnaryOp::Sqrt => {
                Self::real(a)?;
                let half = Ratio::new(1, 2).and_then(|half| a.unit.dimension().power(half));
                unit = Unit::si(half.ok_or_else(|| too_large(origin))?);
            }
            _ => Self::dimensionless("the argument of this function", a)?,
        }
        let id = match (op, self.graph.as_constant(a.id)) {
            // Keeps `-1` a plain number, for example as an exponent.
            (UnaryOp::Negate, Some(value)) => self.graph.constant(-value),
            _ => self.graph.unary(op, a.id),
        };
        let boolean = op == UnaryOp::Not || (op == UnaryOp::Quiet && a.boolean);
        Ok(Term { id, unit, boolean, origin: origin.clone() })
    }

    fn check_binary(&mut self, op: BinaryOp, a: &Term, b: &Term, origin: &Origin) -> Checked {
        let term = |id, unit, boolean| Term { id, unit, boolean, origin: origin.clone() };
        match op {
            BinaryOp::Add => self.additive("add", op, a, b, origin),
            BinaryOp::Subtract => self.additive("subtract", op, a, b, origin),
            BinaryOp::Minimum | BinaryOp::Maximum | BinaryOp::Modulo => {
                self.additive("combine", op, a, b, origin)
            }
            BinaryOp::Less
            | BinaryOp::LessEqual
            | BinaryOp::Greater
            | BinaryOp::GreaterEqual
            | BinaryOp::Equal
            | BinaryOp::NotEqual => {
                let result = self.additive("compare", op, a, b, origin)?;
                Ok(term(result.id, Unit::one(), true))
            }
            BinaryOp::Atan2 => {
                let result = self.additive("combine", op, a, b, origin)?;
                Ok(term(result.id, Unit::one(), false))
            }
            BinaryOp::And | BinaryOp::Or => {
                self.condition(a)?;
                self.condition(b)?;
                Ok(term(self.graph.binary(op, a.id, b.id), Unit::one(), true))
            }
            BinaryOp::Multiply | BinaryOp::Divide => {
                Self::real(a)?;
                Self::real(b)?;
                self.same_shape(a, b)?;
                let sign = if op == BinaryOp::Divide { Ratio::MINUS_ONE } else { Ratio::ONE };
                let right = b.unit.dimension().power(sign);
                let dimension = right.and_then(|right| a.unit.dimension().multiply(&right));
                // Rebuilt from the dimension: scaling a frequency may well
                // apply the missing 2*pi, so it is no longer flagged.
                let unit = Unit::si(dimension.ok_or_else(|| too_large(origin))?);
                let id = match (op, self.graph.as_constant(a.id), self.graph.as_constant(b.id)) {
                    // Keeps `1/3` a plain number, for example as an exponent.
                    (BinaryOp::Divide, Some(a), Some(b)) => self.graph.constant(a / b),
                    _ => self.graph.binary(op, a.id, b.id),
                };
                Ok(term(id, unit, false))
            }
            BinaryOp::Power => {
                Self::real(a)?;
                self.same_shape(a, b)?;
                Self::dimensionless("an exponent", b)?;
                let unit = if a.unit.dimension().is_none() {
                    Unit::one()
                } else {
                    let exponent = self.graph.as_constant(b.id).and_then(Ratio::from_f64);
                    let exponent = exponent.ok_or_else(|| {
                        Diagnostic::error("invalid-exponent", 
                            "a quantity with a unit can be raised only to a constant simple fraction",
                        )
                        .at(&a.origin, format!("has unit {}", a.unit))
                        .at(&b.origin, "is not a constant simple fraction")
                    })?;
                    let dimension = a.unit.dimension().power(exponent);
                    Unit::si(dimension.ok_or_else(|| too_large(origin))?)
                };
                Ok(term(self.graph.binary(op, a.id, b.id), unit, false))
            }
        }
    }

    /// Differentiates by time. Anything but a variable gets a variable of its
    /// own, so that a stored quantity such as charge is conserved exactly.
    fn derivative(&mut self, library: &Library, term: &Term) -> Result<ExprId, Diagnostic> {
        let (atom, element) = match self.graph.op(term.id) {
            Op::Element(atom, index) => (*atom, Some(*index)),
            _ => (term.id, None),
        };
        match self.graph.op(atom) {
            Op::Variable(id) if self.variables[id.index()].kind == VariableKind::Discrete => Err(
                Diagnostic::error("no-derivative", "a discrete variable has no time derivative")
                    .at(&term.origin, "changes only at events"),
            ),
            Op::Member(..) if self.changes_at_events(library, atom) => Err(Diagnostic::error(
                "no-derivative",
                "a discrete variable has no time derivative",
            )
            .at(&term.origin, "changes only at events")),
            Op::Variable(_) | Op::Across(..) | Op::Member(..) => {
                let derivative = self.graph.derivative(atom);
                Ok(element.map_or(derivative, |i| self.graph.element(derivative, i)))
            }
            _ => {
                let shape = self.graph.shape(term.id);
                let id = self.hidden("der", term.unit.clone(), shape, &term.origin);
                let state = self.graph.variable(id, shape);
                let residual = self.graph.binary(BinaryOp::Subtract, state, term.id);
                let origin = term.origin.clone();
                self.equations.push(Equation { owner: String::new(), residual, origin });
                Ok(self.graph.derivative(state))
            }
        }
    }

    /// Adds a variable that the user did not declare. The name cannot clash
    /// because `#` is not allowed in names.
    fn hidden(&mut self, purpose: &str, unit: Unit, shape: Shape, origin: &Origin) -> VariableId {
        let id = VariableId::new(self.variables.len());
        self.variables.push(Variable {
            name: format!("{purpose}#{}", id.index()),
            nominal: None,
            bounds: None,
            unit,
            shape,
            kind: VariableKind::Continuous,
            initial: None,
            origin: origin.clone(),
        });
        id
    }

    /// Resolves a name of this component or of a child to its operation, unit
    /// and shape.
    fn quantity(&self, library: &Library, expr: &Expr) -> Option<(Op, Unit, Shape)> {
        let at_node = |at: &NodeRef| {
            self.nodes.get(at.node.index())?;
            Some(library.domain(library.domain_at(&self.nodes, *at)))
        };
        Some(match expr.kind() {
            ExprKind::Variable(id) => {
                let variable = self.variables.get(id.index())?;
                (Op::Variable(*id), variable.unit.clone(), variable.shape)
            }
            ExprKind::Parameter(id) => {
                let parameter = self.parameters.get(id.index())?;
                (Op::Parameter(*id), parameter.unit.clone(), Shape::SCALAR)
            }
            ExprKind::Across(at, index) => {
                let across = at_node(at)?.across.get(*index as usize)?;
                (Op::Across(*at, *index), across.unit.clone(), across.shape)
            }
            ExprKind::DomainParameter(at, index) => {
                let parameter = at_node(at)?.parameters.get(*index as usize)?;
                (Op::DomainParameter(*at, *index), parameter.unit.clone(), Shape::SCALAR)
            }
            ExprKind::DomainData(at, index) => {
                let data = at_node(at)?.data.get(*index as usize)?;
                (Op::DomainData(*at, *index), data.unit.clone(), data.default.shape())
            }
            ExprKind::Member(child, inner) => {
                let child_component = self.children.get(child.index())?.component;
                let (op, unit, shape) =
                    library.component(child_component).quantity(library, inner)?;
                (Op::Member(*child, Box::new(op)), unit, shape)
            }
            _ => return None,
        })
    }

    /// The variable of a child that an operation names.
    pub(crate) fn child_variable<'l>(&self, library: &'l Library, op: &Op) -> Option<&'l Variable> {
        let Op::Member(child, inner) = op else { return None };
        let component = library.component(self.children.get(child.index())?.component);
        match inner.as_ref() {
            Op::Variable(id) => component.variables.get(id.index()),
            inner => component.child_variable(library, inner),
        }
    }

    fn changes_at_events(&self, library: &Library, atom: ExprId) -> bool {
        self.child_variable(library, self.graph.op(atom))
            .is_some_and(|variable| variable.kind == VariableKind::Discrete)
    }

    /// Checks that a node exists here and is not a whole bundle.
    pub(crate) fn single(&self, library: &Library, at: NodeRef) -> Result<(), Diagnostic> {
        let domain = library.domain(library.domain_at(&self.nodes, at));
        if domain.members.is_empty() {
            return Ok(());
        }
        let names: Vec<&str> = domain.members.iter().map(|(name, _)| name.as_str()).collect();
        Err(Diagnostic::error(
            "bundle",
            format!(
                "node `{}` bundles several domains; choose one of: {}",
                library.node_name(&self.nodes, at),
                names.join(", ")
            ),
        )
        .at(&self.nodes[at.node.index()].origin, "declared here"))
    }
}
