//! Parameters, variables, signals, nodes and intermediates.
//!
//! The elements of an array become parts with names of their own, `x(1)` and
//! so on, because each can have another initial value and another equation.

use std::rc::Rc;
use std::sync::Arc;

use rustscape_ir::{BinaryOp, Diagnostic, Expr, ExprKind, Origin, Priority};
use rustscape_units::{Temperature, Unit};

use super::changes::same_kind;
use super::elaborate::{Declaration, Elaborator, State};
use super::plan::{Parameter, Variable, VariableClass};
use super::report::Outcome;
use super::scope::{Binding, element_names};
use super::session::GivenValue;
use super::term::{Needs, Run, Term, Varies, quantity, sizes};
use crate::spelling::closest;
use crate::syntax::Span;
use crate::syntax::ast::{self, MemberClass};
use crate::value::{Array, Measure, Quantity, Value};

/// Arrays with more elements than this are not adjustable: their elements get
/// no parameters of their own.
const ELEMENT_LIMIT: usize = 4096;

/// What a variable is declared with.
#[derive(Default)]
pub(super) struct Wanted {
    /// The value or the largest allowed size, with its place.
    pub value: Option<(Term, Span)>,
    pub nominal: Option<(f64, Unit)>,
    pub lower: Option<(f64, Unit)>,
    pub upper: Option<(f64, Unit)>,
    pub priority: Option<Priority>,
}

impl<'p> Elaborator<'_, 'p> {
    /// Evaluates a member of a component.
    pub fn member(&mut self, id: usize) -> Outcome<Binding> {
        let class = self.entries[id].class;
        match class {
            MemberClass::Components => return self.parts(id),
            MemberClass::Nodes => return self.nodes(id),
            _ => {}
        }
        let declaration = self.entries[id].declarations[0].clone();
        if let Some(first) = declaration.index {
            let span = first.first().map_or(declaration.span, |argument| argument.span);
            let message = "only components and nodes are declared element by element";
            return Err(self.fail("invalid-name", span, message, "has an index"));
        }
        let (layer, scope) = (self.layer, declaration.scope.clone());
        self.within(layer, scope, |this| match class {
            MemberClass::Parameters => this.parameter(id, &declaration).map(Binding::Value),
            MemberClass::Intermediates => this.intermediate(id, &declaration).map(Binding::Value),
            MemberClass::Variables | MemberClass::Inputs | MemberClass::Outputs => {
                this.variable(id, &declaration).map(Binding::Value)
            }
            MemberClass::Components | MemberClass::Nodes => unreachable!("handled above"),
        })
    }

    /// The value written in a declaration.
    pub fn declared_value(&mut self, declaration: &Declaration<'p>) -> Outcome<(Term, Span)> {
        let Some(value) = &declaration.member.value else {
            let message = "this member needs a value";
            return Err(self.fail(
                "no-value",
                declaration.span,
                message,
                "is declared without one",
            ));
        };
        let term = match declaration.output {
            None => self.expr(value)?,
            Some((position, count)) => self.results(value, count)?.swap_remove(position),
        };
        Ok((term, value.span))
    }

    pub fn parameter(&mut self, id: usize, declaration: &Declaration<'p>) -> Outcome<Term> {
        let relative = self.entries[id].attributes.relative;
        let declared = self.declared_value(declaration)?;
        let (mut default, span) = self.changed_value(id, declared)?;
        if relative {
            default = self.difference(default, span);
        }
        let Some(value) = default.known.clone().filter(|_| default.varies == Varies::Never) else {
            let message = "a parameter may depend only on other parameters of its component";
            return Err(self.fail(
                "not-fixed",
                span,
                message,
                format!("is {}", default.describe()),
            ));
        };
        if default.is_constant() {
            default.run = None;
        }
        let name = self.entries[id].name;
        let given = self.given.parameters.get(name).filter(|_| self.outward(name) == Some(id));
        let given = given.cloned();
        let own: Needs = Rc::new([id].into());
        let (known, needs) = match &given {
            None => (Some(value.clone()), super::term::union(&own, &default.needs)),
            Some(given) => {
                let place = (declaration.span, self.origin(span));
                let any = self.entries[id].attributes.any_unit;
                (self.given_value(name, given, &value, (relative, any), &place)?, own)
            }
        };
        // Only numbers can be adjusted while the model stays as it is.
        let numeric = matches!(value, Value::Real(_)) && value.len() <= ELEMENT_LIMIT;
        if !numeric {
            return Ok(Term { known, needs, run: None, varies: Varies::Never });
        }
        let mut unit = value.as_quantity().map_or_else(Unit::one, |q| q.measure.unit().clone());
        if self.entries[id].attributes.any_unit
            && let Some(given) = &given
        {
            unit = given.unit.clone().unwrap_or_else(Unit::one);
        }
        let dims = given.as_ref().map_or(value.dims(), |given| given.dims.as_slice()).to_vec();
        if given.is_none() && default.run.is_none() {
            // The default is written into the model as it is now.
            self.settle(&default.needs.clone());
        }
        let shape = (dims.as_slice(), &unit);
        let defaults = self.defaults(&default, &value, span, given.as_ref(), known.as_ref(), shape);
        let origin = self.origin(declaration.span);
        let name = self.built_name(id);
        let mut items = Vec::with_capacity(defaults.len());
        for (name, default) in element_names(&name, &dims).into_iter().zip(defaults) {
            let (unit, origin) = (unit.clone(), origin.clone());
            items.push(self.plan.parameter(Parameter { member: id, name, unit, default, origin }));
        }
        let run = Run { items: Array::build(dims, items), unit: Some(unit) };
        Ok(Term { known, needs, run: Some(Rc::new(run)), varies: Varies::Never })
    }

    /// The expressions from which the elements of a parameter are computed if
    /// no parent sets them.
    fn defaults(
        &self,
        default: &Term,
        value: &Value,
        span: Span,
        given: Option<&GivenValue>,
        known: Option<&Value>,
        (dims, unit): (&[usize], &Unit),
    ) -> Vec<Expr> {
        let origin = self.origin(span);
        // The whole model keeps the values it was built with.
        if let (Some(given), true) = (given, self.given.outermost)
            && let Some(run) = known.and_then(|known| Run::constants(known, &given.origin))
        {
            return run.items.into_items();
        }
        let declared = value.as_quantity().map_or_else(Unit::one, |q| q.measure.unit().clone());
        if value.dims() == dims && declared.is_commensurate(unit) {
            let constants = || Run::constants(value, &origin).map(Rc::new);
            let run = default.run.clone().or_else(constants);
            return run.map_or_else(Vec::new, |run| run.items.items().to_vec());
        }
        // The parent gives another size or unit, so the default is never used.
        let zero = Expr::new(ExprKind::Quantity(0.0, unit.clone()), origin);
        vec![zero; dims.iter().product()]
    }

    /// Checks a value from outside against the declared one.
    fn given_value(
        &mut self,
        name: &str,
        given: &GivenValue,
        declared: &Value,
        (relative, any_unit): (bool, bool),
        (span, at): &(Span, Origin),
    ) -> Outcome<Option<Value>> {
        let wrong = |this: &mut Self, code, message: String, label: String| {
            let error = Diagnostic::error(code, message)
                .at(&given.origin, label)
                .at(at, format!("is declared as {}", declared.describe()));
            Err(this.report(error))
        };
        let Value::Real(quantity) = declared else {
            // Logical values, text and members have no other form.
            let Some(known) = &given.known else {
                let message = format!("the value of `{name}` must be known before the run");
                return wrong(self, "not-fixed", message, "depends on another component".into());
            };
            let known = match (declared, known) {
                (Value::Logical(_), Value::Real(_)) => self
                    .evaluator
                    .call("logical", std::slice::from_ref(known))
                    .map_err(|problem| self.problem(problem, *span, &[]))?,
                _ => known.clone(),
            };
            if !same_kind(declared, &known) {
                let label = format!("is {}", known.describe());
                return wrong(
                    self,
                    "type-mismatch",
                    format!("`{name}` cannot have this value"),
                    label,
                );
            }
            return Ok(Some(known));
        };
        let numeric =
            given.unit.is_some() || given.known.as_ref().is_some_and(|k| k.to_quantity().is_some());
        if !numeric {
            let label = given
                .known
                .as_ref()
                .map_or_else(|| "is no number".into(), |k| format!("is {}", k.describe()));
            return wrong(self, "type-mismatch", format!("`{name}` must be a number"), label);
        }
        let (unit, found) = (quantity.measure.unit(), given.unit.clone().unwrap_or_else(Unit::one));
        if !any_unit && !unit.is_commensurate(&found) {
            let message = format!("cannot set `{name}` in `{unit}` to a value in `{found}`");
            let error = Diagnostic::error("unit-mismatch", message)
                .at(&given.origin, format!("has unit {found}"))
                .at(at, format!("is declared with unit {unit}"));
            let error = if found.dimension().is_none() {
                error.help(format!("give the number a unit, as in `{{1, '{unit}'}}`"))
            } else {
                error
            };
            return Err(self.report(error));
        }
        if unit.is_commensurate(&found) {
            let points = (
                &Measure::new(unit.clone(), Temperature::Absolute),
                &Measure::new(found, Temperature::Absolute),
            );
            let _ = self.evaluator.commensurate("set", (0, 1), points.0, points.1);
            self.warnings(*span, &[at.clone(), given.origin.clone()]);
        }
        let known = given.known.clone();
        let known = if relative { known.map(as_difference) } else { known };
        Ok(known.map(|known| match known.to_quantity() {
            Some(quantity) => Value::Real(quantity),
            None => known,
        }))
    }

    /// Reads temperatures as differences, for `Conversion = relative`.
    pub fn difference(&mut self, term: Term, span: Span) -> Term {
        match (&term.known, &term.run) {
            (Some(Value::Real(found)), _) if found.measure.unit().offset() != 0.0 => {
                // Branches of a conditional may have other units, so that the
                // parameters behind the value cannot stay adjustable.
                self.settle(&term.needs);
                let known = term.known.map(as_difference);
                Term { known, run: None, ..term }
            }
            (None, Some(run)) => {
                let run = on_linear_scale(Run::clone(run), &self.origin(span));
                Term { run: Some(Rc::new(run)), ..term }
            }
            _ => term,
        }
    }

    fn intermediate(&mut self, id: usize, declaration: &Declaration<'p>) -> Outcome<Term> {
        let declared = self.declared_value(declaration)?;
        let healthy = self.changed_value(id, declared)?.0;
        self.faulty_intermediate(id, healthy)
    }

    /// Hands on what the component says about its energy.
    pub fn state_energies(&mut self) {
        for id in 0..self.entries.len() {
            let entry = &self.entries[id];
            let Some(kind) = entry.attributes.energy else { continue };
            let State::Ready(Binding::Value(term)) = &entry.state else { continue };
            let (term, name) = (term.clone(), entry.name);
            let (layer, span) = (entry.layer, entry.declarations[0].span);
            let result = self.within(layer, None, |this| {
                let run = this.run(&term, span)?;
                let origin = this.origin(span);
                let (items, _) = Run::clone(&run).into_numbers(&origin);
                if let [item] = items.items() {
                    if let Some(operator) = this.operator_in(item) {
                        let message = format!("what is stored or lost cannot use `{operator}`");
                        let label = "depends on the past";
                        let error = this.error("misplaced", span, message, label);
                        return Err(this.report(error.help(
                            "it would become a part of the simulated model, but a statement about \
                             energy has no influence on that; give the result to a variable in the \
                             equations and use this here",
                        )));
                    }
                    let item = Expr::new(item.kind().clone(), origin);
                    this.plan.energies.push((item, kind));
                    return Ok(());
                }
                let message = format!("`{name}` must be a single value to state an energy");
                let label = format!("is {}", term.describe());
                let error = this.error("type-mismatch", span, message, label);
                Err(this.report(error.help("use `sum` for the elements of an array")))
            });
            self.note(result);
        }
    }

    /// Variables, inputs and outputs.
    fn variable(&mut self, id: usize, declaration: &Declaration<'p>) -> Outcome<Term> {
        let (class, name) = (self.entries[id].class, self.entries[id].name);
        let mut wanted = self.wanted(class, name, declaration)?;
        self.changed_settings(id, &mut wanted)?;
        let (term, span) = match wanted.value {
            Some((term, span)) => (Some(term), span),
            None => (None, declaration.span),
        };
        let open = term.is_none();
        let term = match term {
            Some(term) => term,
            None => self.inferred(id, declaration)?,
        };
        let relative = self.entries[id].attributes.relative;
        let term = if relative { self.difference(term, span) } else { term };
        if term.varies != Varies::Never {
            let message = "an initial value may depend only on parameters";
            return Err(self.fail("not-fixed", span, message, format!("is {}", term.describe())));
        }
        let enumeration = self.enumeration_of(&term);
        let run = self.run(&term, span)?;
        let (mut values, unit) = Run::clone(&run).into_numbers(&self.origin(span));
        let mut priority = wanted.priority.unwrap_or(Priority::None);
        let mut start = !open;
        if let Some(target) = self.given.targets.get(name).cloned()
            && self.outward(name) == Some(id)
        {
            if let Some((dims, items, found)) = target.value {
                if dims != values.dims() || !found.is_commensurate(&unit) {
                    let message = format!("`{name}` cannot start with this value");
                    let error = Diagnostic::error("unit-mismatch", message)
                        .at(&target.origin, format!("has size {} and unit {found}", sizes(&dims)))
                        .at(
                            &self.origin(declaration.span),
                            format!("has size {} and unit {unit}", sizes(values.dims())),
                        );
                    return Err(self.report(error));
                }
                let mut given = Run { items: Array::build(dims, items), unit: Some(found) };
                if relative {
                    given = on_linear_scale(given, &target.origin);
                }
                values = given.items;
                start = true;
            }
            priority = target.priority.unwrap_or(priority);
        }
        let kind = match class {
            MemberClass::Inputs => VariableClass::Input,
            _ if self.entries[id].attributes.event => VariableClass::Discrete,
            _ => VariableClass::Continuous,
        };
        // Limits and typical sizes are differences too.
        let shift = |unit: &Unit| if relative { unit.offset() } else { 0.0 };
        let limit = |limit: Option<(f64, Unit)>, open: f64| {
            limit.map_or(open, |(value, unit)| value - shift(&unit))
        };
        let bounds = (wanted.lower.is_some() || wanted.upper.is_some()).then(|| {
            (
                limit(wanted.lower.clone(), f64::NEG_INFINITY),
                limit(wanted.upper.clone(), f64::INFINITY),
            )
        });
        for (_, found) in wanted.nominal.iter().chain(&wanted.lower).chain(&wanted.upper) {
            if !unit.is_commensurate(found) {
                let message = format!("the limits and typical size of `{name}` must have its unit");
                let label = format!("has unit {unit}, but one of them has {found}");
                return Err(self.fail("unit-mismatch", declaration.span, message, label));
            }
        }
        let origin = self.origin(declaration.span);
        let built = self.built_name(id);
        let mut items = Vec::with_capacity(values.len());
        for (name, value) in element_names(&built, values.dims()).into_iter().zip(values.items()) {
            items.push(self.plan.variable(Variable {
                name,
                unit: unit.clone(),
                class: kind,
                initial:
                    (start || kind != VariableClass::Continuous).then(|| (value.clone(), priority)),
                nominal: wanted.nominal.as_ref().map(|(value, unit)| value - shift(unit)),
                bounds,
                origin: origin.clone(),
            }));
        }
        let run = Run { items: Array::build(values.dims().to_vec(), items), unit: Some(unit) };
        let discrete = kind == VariableClass::Discrete;
        if let Some(enumeration) = enumeration.filter(|_| discrete) {
            for item in run.items.items() {
                if let ExprKind::Variable(id) = item.kind() {
                    self.enumerated.insert(id.index(), Arc::clone(&enumeration));
                }
            }
        }
        Ok(Term::running(run, if discrete { Varies::AtEvents } else { Varies::Always }))
    }

    /// Reads `{value = ..., priority = ..., nominal = ...}` or a plain value.
    pub fn wanted(
        &mut self,
        class: MemberClass,
        name: &str,
        declaration: &Declaration<'p>,
    ) -> Outcome<Wanted> {
        let mut wanted = Wanted::default();
        let Some(value) = &declaration.member.value else {
            if class == MemberClass::Variables {
                let message =
                    format!("the variable `{name}` needs a value, which gives its size and unit");
                return Err(self.fail(
                    "no-value",
                    declaration.span,
                    message,
                    "is declared without one",
                ));
            }
            return Ok(wanted);
        };
        let ast::ExprKind::Fields(fields) = &value.kind else {
            wanted.value = Some(self.declared_value(declaration)?);
            return Ok(wanted);
        };
        let mut result = Ok(());
        for field in fields {
            let name = field.name.as_ref().map_or_default(ast::Path::text);
            result =
                result.and(self.variable_setting(&mut wanted, &name, &field.value, field.span));
        }
        result?;
        if wanted.value.is_none() {
            let message = format!("`{name}` has no `value`, which gives its size and unit");
            return Err(self.fail("no-value", value.span, message, "here"));
        }
        Ok(wanted)
    }

    pub fn variable_setting(
        &mut self,
        wanted: &mut Wanted,
        name: &str,
        value: &'p ast::Expr,
        span: Span,
    ) -> Outcome {
        const FIELDS: [&str; 5] = ["value", "priority", "nominal", "imin", "imax"];
        match name {
            "value" => wanted.value = Some((self.expr(value)?, value.span)),
            "priority" => wanted.priority = Some(self.priority(value)?),
            "nominal" => wanted.nominal = Some(self.nominal(value)?),
            "imin" => wanted.lower = Some(self.single_number(value)?),
            "imax" => wanted.upper = Some(self.single_number(value)?),
            other => {
                let message = format!("a variable has no setting `{other}`");
                let error = self.error("unknown-name", span, message, "is not known");
                let help = match closest(other, FIELDS) {
                    Some(near) => format!("did you mean `{near}`?"),
                    None => format!("possible settings: {}", FIELDS.join(", ")),
                };
                return Err(self.report(error.help(help)));
            }
        }
        Ok(())
    }

    /// A number in SI units and its unit.
    pub fn single_number(&mut self, expr: &'p ast::Expr) -> Outcome<(f64, Unit)> {
        let term = self.expr(expr)?;
        let value = self.known(&term, expr.span)?;
        let number = value.to_quantity().filter(|_| value.is_scalar());
        // A difference has no offset any more.
        let unit = |q: &Quantity| match q.measure.unit() {
            unit if q.measure.is_point() || unit.offset() == 0.0 => unit.clone(),
            unit => Unit::si(unit.dimension()),
        };
        number.map(|q| (q.to_si().items()[0], unit(&q))).ok_or_else(|| {
            let label = format!("is {}", value.describe());
            self.fail("type-mismatch", expr.span, "expected a single number", label)
        })
    }

    /// The typical size of a variable.
    pub fn nominal(&mut self, expr: &'p ast::Expr) -> Outcome<(f64, Unit)> {
        let (value, unit) = self.single_number(expr)?;
        if value > 0.0 && value.is_finite() {
            return Ok((value, unit));
        }
        let message = "a nominal value must be positive and finite";
        Err(self.fail("invalid-nominal", expr.span, message, "here"))
    }

    /// `priority.high`, `priority.low` or `priority.none`.
    pub fn priority(&mut self, value: &ast::Expr) -> Outcome<Priority> {
        let path = value.as_path().map(|path| path.text());
        let path = path.as_deref().unwrap_or_default();
        match path.strip_prefix("simscape.").unwrap_or(path) {
            "priority.high" => Ok(Priority::High),
            "priority.low" => Ok(Priority::Low),
            "priority.none" => Ok(Priority::None),
            _ => {
                let error = self.error(
                    "type-mismatch",
                    value.span,
                    "a priority is needed here",
                    "is something else",
                );
                let help = "write `priority.high`, `priority.low` or `priority.none`";
                Err(self.report(error.help(help)))
            }
        }
    }
}

/// Reads temperatures as differences: 10 `degC` is 10 `K`.
fn as_difference(value: Value) -> Value {
    let Value::Real(quantity) = &value else { return value };
    let unit = quantity.measure.unit();
    if unit.offset() == 0.0 {
        return value;
    }
    let values = quantity.values.map(|value| value * unit.scale());
    Value::quantity(values, Unit::si(unit.dimension()))
}

/// The same for values that are not known yet.
pub(super) fn on_linear_scale(run: Run, origin: &Origin) -> Run {
    let Some(unit) = run.unit.as_ref().filter(|unit| unit.offset() != 0.0) else { return run };
    let base = Unit::si(unit.dimension());
    let items = run.items.map(|item| {
        if let ExprKind::Quantity(value, _) = item.kind() {
            return quantity(value - unit.offset(), &base, origin);
        }
        let zero = quantity(unit.offset(), &base, origin);
        let kind = ExprKind::Binary(BinaryOp::Subtract, item.clone(), zero);
        Expr::new(kind, origin.clone())
    });
    Run { items, unit: Some(base) }
}
