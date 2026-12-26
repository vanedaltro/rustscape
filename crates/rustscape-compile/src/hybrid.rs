//! Prepares mode charts, events and operators that remember the past.

use std::collections::BTreeMap;

use rustscape_ir::{
    BinaryOp, Diagnostic, Direction, Equation, Event, ExprId, Initial, Model, Operator, Origin,
    Priority, Shape, Trigger, Variable, VariableId, VariableKind,
};

use crate::runtime::{
    ChartPlan, DelayPlan, EventPlan, IntegralPlan, LimitPlan, NoisePlan, RampPlan, SamplerPlan,
    SlewPlan, StimulusPlan, TransitionPlan,
};
use crate::scalar::{Base, Scalar, SymbolId};

/// What operators were turned into.
#[derive(Debug, Default)]
pub(crate) struct Expanded {
    /// Variables computed outside the equations.
    pub external: Vec<VariableId>,
    /// For each operator, the variables added for it.
    added: Vec<Vec<VariableId>>,
}

/// Which model equations a scalar equation stands for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Alternatives {
    /// The chart that decides.
    pub chart: usize,
    /// The equation of each of its modes.
    pub sources: Vec<usize>,
}

fn equate(model: &mut Model, a: ExprId, b: ExprId, of: VariableId, origin: &Origin) {
    let residual = model.graph.binary(BinaryOp::Subtract, a, b);
    let owner = model.variables[of.index()].name.clone();
    model.equations.push(Equation { owner, residual, origin: origin.clone() });
}

/// Adds a variable for something inside an operator, like the result unless
/// changed later. `#` keeps its name apart from user names.
fn add(model: &mut Model, output: VariableId, what: &str) -> VariableId {
    let variable = model.variables[output.index()].clone();
    let name = format!("{}#{what}", variable.name);
    let index = u32::try_from(model.variables.len()).expect("fewer than 2^32 variables");
    model.variables.push(Variable { name, initial: None, bounds: None, ..variable });
    VariableId::from_index(index)
}

/// Writes operators as equations and events as far as possible.
pub(crate) fn expand_operators(model: &mut Model) -> Expanded {
    let mut expanded = Expanded::default();
    for instance in model.operators.clone() {
        let (id, origin) = (instance.output, &instance.origin);
        let output = model.graph.variable(id, Shape::SCALAR);
        let mut added = Vec::new();
        match instance.operator {
            Operator::Integral { input, .. } => {
                let rate = model.graph.derivative(output);
                equate(model, rate, input, id, origin);
            }
            Operator::MovingIntegral { input, .. } => {
                // The integral from the start minus what it was a window ago.
                added = vec![add(model, id, "sum"), add(model, id, "left")];
                expanded.external.push(added[1]);
                let [sum, left] =
                    [added[0], added[1]].map(|id| model.graph.variable(id, Shape::SCALAR));
                let rate = model.graph.derivative(sum);
                equate(model, rate, input, id, origin);
                let difference = model.graph.binary(BinaryOp::Subtract, sum, left);
                equate(model, output, difference, id, origin);
            }
            Operator::Laplace { input, numerator, denominator } => {
                added = expand_laplace(model, id, input, (&numerator, &denominator), origin);
            }
            Operator::Slew { input, .. } => {
                // Equal to the input, or to a level that moves at the limit.
                added = vec![add(model, id, "limited"), add(model, id, "level")];
                expanded.external.extend(&added);
                let [limited, level] =
                    [added[0], added[1]].map(|id| model.graph.variable(id, Shape::SCALAR));
                let zero = model.graph.constant(0.0);
                let free = model.graph.binary(BinaryOp::Equal, limited, zero);
                let value = model.graph.select(free, input, level);
                equate(model, output, value, id, origin);
            }
            Operator::LastCrossing { input, direction } => {
                expand_crossing(model, id, input, direction, origin);
            }
            Operator::Delay { .. } | Operator::Transition { .. } => expanded.external.push(id),
        }
        expanded.added.push(added);
    }
    expanded
}

/// Writes a transfer function as equations. Returns the variables added for it.
pub(crate) fn expand_laplace(
    model: &mut Model,
    id: VariableId,
    input: ExprId,
    (numerator, denominator): (&[ExprId], &[ExprId]),
    origin: &Origin,
) -> Vec<VariableId> {
    // N(s)/D(s) u: let D z = u and y = N z, with the derivatives of z as
    // variables.
    let output = model.graph.variable(id, Shape::SCALAR);
    let count = numerator.len().max(denominator.len());
    let added: Vec<VariableId> = (0..count).map(|k| add(model, id, &k.to_string())).collect();
    let chain: Vec<ExprId> =
        added.iter().map(|z| model.graph.variable(*z, Shape::SCALAR)).collect();
    for pair in chain.windows(2) {
        let rate = model.graph.derivative(pair[0]);
        equate(model, rate, pair[1], id, origin);
    }
    for (coefficients, result) in [(denominator, input), (numerator, output)] {
        let terms: Vec<ExprId> = coefficients
            .iter()
            .zip(&chain)
            .map(|(c, z)| model.graph.binary(BinaryOp::Multiply, *c, *z))
            .collect();
        let sum = model.graph.sum(&terms);
        equate(model, sum, result, id, origin);
    }
    added
}

/// Turns the time of the last crossing into a discrete variable with events.
fn expand_crossing(
    model: &mut Model,
    output: VariableId,
    input: ExprId,
    direction: Direction,
    origin: &Origin,
) {
    let never = model.graph.constant(-1.0);
    let variable = &mut model.variables[output.index()];
    variable.kind = VariableKind::Discrete;
    variable.initial = Some(Initial { value: never, priority: Priority::High });
    let (zero, time) = (model.graph.constant(0.0), model.graph.time());
    let sides: &[BinaryOp] = match direction {
        Direction::Rising => &[BinaryOp::Greater],
        Direction::Falling => &[BinaryOp::Less],
        Direction::Either => &[BinaryOp::Greater, BinaryOp::Less],
    };
    for (position, side) in sides.iter().enumerate() {
        let passed = model.graph.binary(*side, input, zero);
        model.events.push(Event {
            trigger: Trigger::BecomesTrue(passed),
            otherwise: position > 0,
            then: false,
            stop: None,
            initial: false,
            updates: vec![(output, time)],
            messages: Vec::new(),
            origin: origin.clone(),
        });
    }
}

/// Copies one expression.
fn one(base: &mut Base, root: ExprId, parameters: &[ExprId]) -> Result<ExprId, Vec<Diagnostic>> {
    Ok(base.import(&[root], parameters)?[0])
}

impl Base {
    /// Adds the equations of mode charts. The equations of all modes of a chart
    /// share their place, and the active mode chooses among them.
    pub(crate) fn add_charts(&mut self, parameters: &[ExprId]) -> Result<(), Vec<Diagnostic>> {
        for (index, chart) in self.model.charts.clone().iter().enumerate() {
            let active = self.model.graph.variable(chart.active, Shape::SCALAR);
            let mut columns: Vec<Vec<(ExprId, usize)>> = Vec::new();
            let mut conditions = Vec::new();
            for (number, mode) in (0..).map(f64::from).zip(&chart.modes) {
                let mut list = Vec::new();
                for equation in &mode.equations {
                    let source = self.model.equations.len();
                    self.model.equations.push(equation.clone());
                    let elements = self.model.graph.elements(equation.residual);
                    list.extend(elements.into_iter().map(|residual| (residual, source)));
                }
                columns.push(list);
                let number = self.model.graph.constant(number);
                conditions.push(self.model.graph.binary(BinaryOp::Equal, active, number));
            }
            // The last mode needs no condition of its own.
            conditions.pop();
            let count = columns.first().map_or(0, Vec::len);
            if let Some(other) = columns.iter().position(|list| list.len() != count) {
                return Err(vec![
                    Diagnostic::error(
                        "equation-count",
                        "all modes of a chart must have the same number of equations",
                    )
                    .at(&chart.modes[other].origin, "this mode has another number"),
                ]);
            }
            for row in 0..count {
                let mut modes = columns.iter().map(|list| list[row].0).rev();
                let Some(last) = modes.next() else { continue };
                let graph = &mut self.model.graph;
                let choose = |other, (mode, condition): (ExprId, &ExprId)| {
                    graph.select(*condition, mode, other)
                };
                let residual = modes.zip(conditions.iter().rev()).fold(last, choose);
                let residual = one(self, residual, parameters)?;
                let sources: Vec<usize> = columns.iter().map(|list| list[row].1).collect();
                let source = sources.first().copied();
                let place = self.equations.len();
                self.alternatives.insert(place, Alternatives { chart: index, sources });
                self.equations.push(Scalar { residual, source });
            }
            let conditions = self.import(&conditions, parameters)?;
            self.chart_conditions.push(conditions);
        }
        Ok(())
    }

    /// Prepares events, charts and operators for the simulation.
    pub(crate) fn plan_hybrid(
        &mut self,
        expanded: &Expanded,
        parameters: &[ExprId],
    ) -> Result<(), Vec<Diagnostic>> {
        for event in self.model.events.clone() {
            let trigger =
                event.trigger.try_map(&mut |condition| one(self, *condition, parameters))?;
            let updates = self.plan_updates(&event.updates, parameters)?;
            let Event { otherwise, then, stop, initial, origin, messages, .. } = event;
            let messages = messages.iter().map(|m| m.try_map(|id| one(self, *id, parameters)));
            let messages = messages.collect::<Result<_, _>>()?;
            let plan =
                EventPlan { trigger, otherwise, then, stop, initial, updates, messages, origin };
            self.runtime.events.push(plan);
        }
        for chart in self.model.charts.clone() {
            let mut plan = ChartPlan {
                active: self.symbols.find(chart.active, 0),
                initial: Vec::new(),
                entry: Vec::new(),
                transitions: Vec::new(),
            };
            for (mode, condition) in chart.initial {
                plan.initial.push((mode, one(self, condition, parameters)?));
            }
            for mode in &chart.modes {
                plan.entry.push(self.plan_updates(&mode.entry, parameters)?);
            }
            for t in chart.transitions {
                let condition = one(self, t.condition, parameters)?;
                let (from, through, to) = (t.from, t.through, t.to);
                plan.transitions.push(TransitionPlan { from, through, to, condition });
            }
            self.runtime.charts.push(plan);
        }
        for (instance, added) in self.model.operators.clone().into_iter().zip(&expanded.added) {
            let output = self.symbols.find(instance.output, 0);
            let added: Vec<SymbolId> = added.iter().map(|id| self.symbols.find(*id, 0)).collect();
            self.plan_operator(&instance.operator, output, &added, instance.origin, parameters)?;
        }
        self.plan_analog(parameters)
    }

    /// Prepares requests to the simulator, and refines operators.
    fn plan_analog(&mut self, parameters: &[ExprId]) -> Result<(), Vec<Diagnostic>> {
        let analog = self.model.analog.clone();
        for id in &analog.anchored {
            let output = self.symbols.find(*id, 0);
            let integrals = self.runtime.integrals.iter_mut();
            integrals.filter(|i| i.output == output).for_each(|i| i.anchored = true);
        }
        for (id, value) in &analog.restarts {
            let (output, value) = (self.symbols.find(*id, 0), one(self, *value, parameters)?);
            let integrals = self.runtime.integrals.iter_mut();
            integrals.filter(|i| i.output == output).for_each(|i| i.restart = Some(value));
        }
        for id in &analog.proportional {
            let output = self.symbols.find(*id, 0);
            let ramps = self.runtime.ramps.iter_mut();
            ramps.filter(|ramp| ramp.output == output).for_each(|ramp| ramp.proportional = true);
        }
        for sampler in analog.samplers {
            let plan = SamplerPlan {
                output: self.symbols.find(sampler.output, 0),
                input: one(self, sampler.input, parameters)?,
                period: one(self, sampler.period, parameters)?,
                numerator: self.import(&sampler.numerator, parameters)?,
                denominator: self.import(&sampler.denominator, parameters)?,
                origin: sampler.origin,
            };
            self.runtime.samplers.push(plan);
        }
        self.runtime.phases = analog.phases.iter().map(|id| self.symbols.find(*id, 0)).collect();
        for bound in analog.step_bounds {
            let longest = one(self, bound.longest, parameters)?;
            self.runtime.step_bounds.push((longest, bound.origin));
        }
        for noise in analog.noises {
            let kind = noise.kind.try_map(|id| one(self, *id, parameters))?;
            let symbol = self.symbols.find(noise.variable, 0);
            let (owner, label, origin) = (noise.owner, noise.label, noise.origin);
            self.runtime.noises.push(NoisePlan { symbol, owner, label, kind, origin });
        }
        for stimulus in analog.stimuli {
            let plan = StimulusPlan {
                symbol: self.symbols.find(stimulus.variable, 0),
                analysis: stimulus.analysis,
                magnitude: one(self, stimulus.magnitude, parameters)?,
                phase: one(self, stimulus.phase, parameters)?,
            };
            self.runtime.stimuli.push(plan);
        }
        for limit in analog.limits {
            let plan = LimitPlan {
                argument: one(self, limit.argument, parameters)?,
                proposed: self.symbols.find(limit.proposed, 0),
                before: self.symbols.find(limit.before, 0),
                limited: one(self, limit.limited, parameters)?,
            };
            self.runtime.limits.push(plan);
        }
        Ok(())
    }

    fn plan_updates(
        &mut self,
        updates: &[(VariableId, ExprId)],
        parameters: &[ExprId],
    ) -> Result<Vec<(SymbolId, ExprId)>, Vec<Diagnostic>> {
        let values: Vec<ExprId> = updates.iter().map(|(_, value)| *value).collect();
        let values = self.import(&values, parameters)?;
        Ok(updates.iter().map(|(id, _)| self.symbols.find(*id, 0)).zip(values).collect())
    }

    fn plan_operator(
        &mut self,
        operator: &Operator<ExprId>,
        output: SymbolId,
        added: &[SymbolId],
        origin: Origin,
        parameters: &[ExprId],
    ) -> Result<(), Vec<Diagnostic>> {
        match operator {
            Operator::Integral { initial, reset, .. } => {
                let initial = one(self, *initial, parameters)?;
                let reset = reset.map(|reset| one(self, reset, parameters)).transpose()?;
                let moving = false;
                self.runtime.integrals.push(IntegralPlan {
                    output,
                    initial,
                    reset,
                    moving,
                    anchored: false,
                    restart: None,
                    origin,
                });
            }
            Operator::MovingIntegral { window, .. } => {
                let zero = self.graph.constant(0.0);
                let window = one(self, *window, parameters)?;
                self.runtime.delays.push(DelayPlan {
                    output: added[1],
                    input: added[0].expr(&mut self.graph),
                    delay: window,
                    maximum: window,
                    history: Some(zero),
                    integral: Some(added[0]),
                    of: output,
                    origin: origin.clone(),
                });
                self.runtime.integrals.push(IntegralPlan {
                    output: added[0],
                    initial: zero,
                    reset: None,
                    moving: true,
                    anchored: false,
                    restart: None,
                    origin,
                });
            }
            Operator::Delay { input, delay, maximum, history } => {
                let input = one(self, *input, parameters)?;
                let delay = one(self, *delay, parameters)?;
                let maximum = maximum.map(|m| one(self, m, parameters)).transpose()?;
                let history = history.map(|h| one(self, h, parameters)).transpose()?;
                let maximum = maximum.unwrap_or(delay);
                let (integral, of) = (None, output);
                self.runtime.delays.push(DelayPlan {
                    output,
                    input,
                    delay,
                    maximum,
                    history,
                    integral,
                    of,
                    origin,
                });
            }
            Operator::Transition { input, delay, rise, fall } => {
                let list = self.import(&[*input, *delay, *rise, *fall], parameters)?;
                let [input, delay, rise, fall] = [list[0], list[1], list[2], list[3]];
                let proportional = false;
                let plan = RampPlan { output, input, delay, rise, fall, proportional, origin };
                self.runtime.ramps.push(plan);
            }
            Operator::Slew { input, rise, fall } => {
                let list = self.import(&[*input, *rise, *fall], parameters)?;
                let [input, rise, fall] = [list[0], list[1], list[2]];
                let (limited, level) = (added[0], added[1]);
                self.runtime.slews.push(SlewPlan {
                    output,
                    limited,
                    level,
                    input,
                    rise,
                    fall,
                    origin,
                });
            }
            Operator::Laplace { .. } | Operator::LastCrossing { .. } => {}
        }
        Ok(())
    }

    /// The active mode of each chart, given the truth of conditions.
    pub(crate) fn active_modes(&self, truth: impl Fn(ExprId) -> Option<bool>) -> Vec<usize> {
        let active = |list: &Vec<ExprId>| {
            list.iter().position(|id| truth(*id) == Some(true)).unwrap_or(list.len())
        };
        self.chart_conditions.iter().map(active).collect()
    }

    /// Adds the active modes to messages about them.
    pub(crate) fn describe_modes(
        &self,
        modes: &[usize],
        messages: Vec<Diagnostic>,
    ) -> Vec<Diagnostic> {
        let describe = |mut message: Diagnostic| {
            for (chart, mode) in self.model.charts.iter().zip(modes).take(8) {
                let name = &self.model.variables[chart.active.index()].name;
                let Some(mode) = chart.modes.get(*mode) else { continue };
                message = message.at(&mode.origin, format!("`{name}` is in mode `{}`", mode.name));
            }
            message
        };
        messages.into_iter().map(describe).collect()
    }
}

/// Whether a condition only asks for the active mode of a chart.
pub(crate) fn is_chart_condition(base: &Base, condition: ExprId) -> bool {
    base.chart_conditions.iter().any(|list| list.contains(&condition))
}

/// Alternatives by the position of the scalar equation.
pub(crate) type AlternativeMap = BTreeMap<usize, Alternatives>;
