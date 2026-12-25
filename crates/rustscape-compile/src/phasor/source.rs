//! The original model with known parameters filled in, as scalar equations.

use std::collections::HashMap;

use rustscape_ir::{
    BinaryOp, Diagnostic, Equation, ExprId, Graph, Model, Op, Operator, Shape, VariableId,
};

use super::{Place, is_unknown};
use crate::fold::simplify;
use crate::hybrid::expand_laplace;

/// What a row was made from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum From {
    Equation(usize),
    /// A row of a chart, with one expression for each mode.
    Chart(usize),
    /// An operator whose result is as smooth as its input.
    Operator(usize),
}

/// A scalar equation, or its forms in the modes of a chart.
#[derive(Debug)]
pub(super) struct Row {
    pub from: From,
    pub place: Place,
    pub residuals: Vec<ExprId>,
}

/// How an expression refers to a variable.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Use {
    Value,
    Rate,
    Previous,
}

#[derive(Debug)]
pub(super) struct Source {
    /// The original, with transfer functions written as equations.
    pub model: Model,
    /// Scalar expressions without known parameters.
    pub graph: Graph,
    pub rows: Vec<Row>,
    parameters: Vec<Option<ExprId>>,
    /// The scalar elements of other expressions of the model.
    others: HashMap<ExprId, Vec<ExprId>>,
}

/// Copies expressions, filling in parameters. Tables stay, because checks of
/// their limits refer to them.
fn fill(
    graph: &mut Graph,
    source: &Graph,
    roots: &[ExprId],
    parameters: &[Option<ExprId>],
) -> Vec<ExprId> {
    graph.rewrite_from(source, roots, |graph, op, _| match op {
        Op::Parameter(id) => parameters.get(id.index()).copied().flatten(),
        Op::Lookup(..) | Op::Inside(..) => None,
        op => simplify(graph, op),
    })
}

impl Source {
    /// With a frequency, integrals over whole periods of it do not alternate.
    pub fn new(
        model: &Model,
        adjustable: &[String],
        frequency: Option<f64>,
    ) -> Result<Self, Vec<Diagnostic>> {
        let mut model = model.clone();
        for instance in std::mem::take(&mut model.operators) {
            if let Operator::Laplace { input, numerator, denominator } = &instance.operator {
                let polynomials = (&numerator[..], &denominator[..]);
                let _ = expand_laplace(
                    &mut model,
                    instance.output,
                    *input,
                    polynomials,
                    &instance.origin,
                );
            } else {
                model.operators.push(instance);
            }
        }
        let mut graph = Graph::default();
        let mut parameters = Vec::new();
        for parameter in &model.parameters {
            // One without a value is reported when the result is compiled.
            let known = parameter.value.filter(|_| !adjustable.contains(&parameter.name));
            let value = known.map(|value| fill(&mut graph, &model.graph, &[value], &parameters)[0]);
            parameters.push(value);
        }
        let mut source =
            Self { model, graph, rows: Vec::new(), parameters, others: HashMap::new() };
        source.collect_equations();
        source.collect_charts()?;
        source.collect_operators(frequency);
        for root in other_roots(&source.model) {
            let _ = source.scalars(root);
        }
        Ok(source)
    }

    /// Copies the scalar elements of an expression of the model.
    fn scalars(&mut self, id: ExprId) -> Vec<ExprId> {
        if let Some(known) = self.others.get(&id) {
            return known.clone();
        }
        let elements = self.model.graph.elements(id);
        let copies = fill(&mut self.graph, &self.model.graph, &elements, &self.parameters);
        self.others.insert(id, copies.clone());
        copies
    }

    /// The scalar elements of an expression outside the equations.
    pub fn elements(&self, id: ExprId) -> &[ExprId] {
        self.others.get(&id).map_or(&[], Vec::as_slice)
    }

    /// Scalar equations with the position of their origin, all at once, so that
    /// shared parts are copied once.
    fn split(&mut self, equations: &[Equation]) -> Vec<(ExprId, usize)> {
        let mut elements = Vec::new();
        for (index, equation) in equations.iter().enumerate() {
            let list = self.model.graph.elements(equation.residual);
            elements.extend(list.into_iter().map(|id| (id, index)));
        }
        let roots: Vec<ExprId> = elements.iter().map(|(id, _)| *id).collect();
        let copies = fill(&mut self.graph, &self.model.graph, &roots, &self.parameters);
        copies.into_iter().zip(elements).map(|(copy, (_, index))| (copy, index)).collect()
    }

    fn collect_equations(&mut self) {
        let equations = std::mem::take(&mut self.model.equations);
        for (residual, index) in self.split(&equations) {
            let place = place_of(&equations[index]);
            let from = From::Equation(index);
            self.rows.push(Row { from, place, residuals: vec![residual] });
        }
        self.model.equations = equations;
    }

    fn collect_charts(&mut self) -> Result<(), Vec<Diagnostic>> {
        let charts = std::mem::take(&mut self.model.charts);
        for (index, chart) in charts.iter().enumerate() {
            let modes: Vec<Vec<(ExprId, usize)>> =
                chart.modes.iter().map(|mode| self.split(&mode.equations)).collect();
            let count = modes.first().map_or(0, Vec::len);
            if let Some(other) = modes.iter().position(|list| list.len() != count) {
                let text = "all modes of a chart must have the same number of equations";
                return Err(vec![
                    Diagnostic::error("equation-count", text)
                        .at(&chart.modes[other].origin, "this mode has another number"),
                ]);
            }
            for k in 0..count {
                let place = place_of(&chart.modes[0].equations[modes[0][k].1]);
                let residuals = modes.iter().map(|list| list[k].0).collect();
                self.rows.push(Row { from: From::Chart(index), place, residuals });
            }
        }
        self.model.charts = charts;
        Ok(())
    }

    /// Operators that pass on what alternates count as equations between their
    /// input and their result.
    fn collect_operators(&mut self, frequency: Option<f64>) {
        for (index, instance) in self.model.operators.clone().into_iter().enumerate() {
            let output = self.graph.variable(instance.output, Shape::SCALAR);
            let (output, input) = match &instance.operator {
                Operator::Integral { input, .. } => {
                    (self.graph.derivative(output), self.scalars(*input)[0])
                }
                Operator::MovingIntegral { window, .. }
                    if frequency.is_some_and(|own| self.counts_periods(*window, own)) =>
                {
                    // Nothing is left of an oscillation in whole periods.
                    (output, self.graph.constant(1.0))
                }
                Operator::Delay { input, .. } | Operator::MovingIntegral { input, .. } => {
                    (output, self.scalars(*input)[0])
                }
                // The others give ordinary quantities, like any number.
                Operator::Transition { .. }
                | Operator::Slew { .. }
                | Operator::LastCrossing { .. }
                | Operator::Laplace { .. } => (output, self.graph.constant(1.0)),
            };
            let residual = self.graph.binary(BinaryOp::Subtract, output, input);
            let name = &self.model.variables[instance.output.index()].name;
            let owner = name.rsplit_once('.').map_or("", |(owner, _)| owner).to_owned();
            let place = Place { owner, origin: instance.origin };
            self.rows.push(Row { from: From::Operator(index), place, residuals: vec![residual] });
        }
    }

    /// Whether a window is a whole number of periods.
    fn counts_periods(&mut self, window: ExprId, frequency: f64) -> bool {
        let window = self.scalars(window)[0];
        self.graph.as_constant(window).is_some_and(|window| {
            let periods = window * frequency;
            periods > 0.5 && (periods - periods.round()).abs() < 1e-6 * periods
        })
    }

    /// Scalar expressions that are read at single moments, decide what happens,
    /// or go into an operator that is not linear in them.
    pub fn deciding(&self) -> Vec<ExprId> {
        let mut roots = deciding_roots(&self.model);
        for instance in &self.model.operators {
            let linear = match &instance.operator {
                Operator::Integral { input, .. }
                | Operator::Delay { input, .. }
                | Operator::MovingIntegral { input, .. } => Some(*input),
                _ => None,
            };
            let all = instance.operator.operands().into_iter();
            roots.extend(all.filter(|id| Some(*id) != linear.as_ref()));
        }
        roots.into_iter().flat_map(|id| self.elements(id)).copied().collect()
    }

    /// The variable that an expression names, with the element.
    pub fn atom(&self, id: ExprId) -> Option<(VariableId, u32, Use)> {
        atom(&self.graph, id)
    }

    /// Like [`Source::atom`], for what the equations determine.
    pub fn unknown(&self, id: ExprId) -> Option<(VariableId, u32, Use)> {
        self.atom(id).filter(|(id, _, way)| *way != Use::Previous && is_unknown(&self.model, *id))
    }
}

fn place_of(equation: &Equation) -> Place {
    Place { owner: equation.owner.clone(), origin: equation.origin.clone() }
}

fn atom(graph: &Graph, id: ExprId) -> Option<(VariableId, u32, Use)> {
    let (whole, element) = match graph.op(id) {
        Op::Element(whole, element) => (*whole, *element),
        _ if graph.shape(id).is_scalar() => (id, 0),
        _ => return None,
    };
    let of = |inner: ExprId| match graph.op(inner) {
        Op::Variable(id) => Some(*id),
        _ => None,
    };
    match graph.op(whole) {
        Op::Variable(id) => Some((*id, element, Use::Value)),
        Op::Derivative(inner) => Some((of(*inner)?, element, Use::Rate)),
        Op::Previous(inner) => Some((of(*inner)?, element, Use::Previous)),
        _ => None,
    }
}

/// Every expression of a model outside its equations.
fn other_roots(model: &Model) -> Vec<ExprId> {
    let mut roots: Vec<ExprId> = deciding_roots(model);
    roots.extend(model.initial_equations.iter().map(|own| own.residual));
    roots.extend(model.variables.iter().filter_map(|own| own.initial).map(|own| own.value));
    roots.extend(model.operators.iter().flat_map(|own| own.operator.operands()));
    roots
}

/// Expressions that are read at single moments or decide what happens.
fn deciding_roots(model: &Model) -> Vec<ExprId> {
    let mut roots: Vec<ExprId> = Vec::new();
    roots.extend(model.assertions.iter().map(|own| own.condition));
    roots.extend(model.energies.iter().map(|own| own.value));
    for query in &model.queries {
        if let Op::Lookup(_, _, point) = model.graph.op(query.lookup) {
            roots.extend(point);
        }
    }
    for event in &model.events {
        roots.extend(event.trigger.operands());
        roots.extend(event.updates.iter().map(|(_, value)| *value));
        for message in &event.messages {
            let Ok(_) = message.try_map(|id| {
                roots.push(*id);
                Ok::<_, std::convert::Infallible>(())
            });
        }
    }
    for chart in &model.charts {
        roots.extend(chart.initial.iter().map(|(_, condition)| *condition));
        roots.extend(chart.transitions.iter().map(|own| own.condition));
        roots.extend(chart.modes.iter().flat_map(|mode| &mode.entry).map(|(_, value)| *value));
    }
    roots.extend(model.analog.step_bounds.iter().map(|own| own.longest));
    roots.extend(model.analog.restarts.iter().map(|(_, value)| *value));
    roots
}
