//! How a run depends on parameters and inputs.
//!
//! Next to the values, the run keeps their slopes: how much each value changes
//! for each unit of a parameter. Between events the slopes follow from the same
//! formulas and the same matrix as the values, and they take part in the choice
//! of the steps.
//!
//! The time of an event may depend on a parameter too. While an event is
//! handled, the slopes are therefore those of the values *at the event*, which
//! moves in time by `shift` for each unit of the parameter. Everything that
//! happens then is differentiated like that, and at the end the slopes at a
//! fixed time are recovered.

use std::collections::HashMap;

use rustscape_compile::{SymbolId, SymbolKind};
use rustscape_ir::{BinaryOp, Diagnostic, ExprId, Graph, Op, UnaryOp};

use super::{Outcome, Simulator, context};
use crate::constrained::{Constrained, Goal};
use crate::impulse::{Balance, Landing};
use crate::integrate::{Errors, Formula, History, Measure, Past};
use crate::plan::{Context, Diverged, Plan, same_held};
use crate::start::Wish;
use crate::tape::{Direction, Inputs, Tape};

/// Relative change of a parameter where slopes come from differences: at the
/// start and when impulses are balanced. Both are solved almost exactly.
const CHANGE: f64 = 1e-5;

/// What values depend on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Source {
    /// The adjustable parameter at this position.
    Parameter(usize),
    /// The input with this symbol, moved by the same amount all the time.
    Input(usize),
}

/// A parameter or input whose influence is followed.
#[derive(Debug, Clone)]
pub(crate) struct Variation {
    name: String,
    source: Source,
    /// Typical size, which makes slopes comparable with values.
    size: f64,
}

/// The equations of a start and what they were solved for.
pub(crate) struct StartSolution<'a> {
    pub equations: &'a mut Constrained,
    /// Number of equations before those that insist on wishes.
    pub own_rows: usize,
    /// Symbol and typical size of each unknown.
    pub columns: &'a [(usize, f64)],
    /// For each unknown, whether an equation insists on its wish.
    pub insisted: Vec<bool>,
    /// For each unknown, the variable that the model has a wish for.
    pub wished: &'a [Option<SymbolId>],
    pub goals: Vec<Goal>,
    pub bounds: &'a [(f64, f64)],
    pub found: &'a [f64],
}

/// A quantity that jumps or has a kink where it is zero.
#[derive(Debug, Clone, Copy)]
enum Edge {
    /// The difference of two values.
    Difference,
    /// The first value.
    Zero,
    /// The distance of the first value from a whole number.
    Whole,
    /// The distance of the quotient from a whole number.
    Quotient,
}

/// Everything in an expression that changes suddenly, with two operands.
fn edges(graph: &Graph, roots: &[ExprId]) -> Vec<(Edge, ExprId, ExprId)> {
    use BinaryOp::{Equal, Greater, GreaterEqual, Less, LessEqual, Modulo, NotEqual};
    let edge = |id: ExprId| match *graph.op(id) {
        Op::Binary(Less | LessEqual | Greater | GreaterEqual | Equal | NotEqual, a, b) => {
            Some((Edge::Difference, a, b))
        }
        Op::Binary(Modulo, a, b) => Some((Edge::Quotient, a, b)),
        Op::Unary(UnaryOp::Sign, a) => Some((Edge::Zero, a, a)),
        Op::Unary(UnaryOp::Floor | UnaryOp::Ceil, a) => Some((Edge::Whole, a, a)),
        _ => None,
    };
    graph.reachable(roots).into_iter().filter_map(edge).collect()
}

impl Edge {
    /// The quantity, or its slope if slopes are given.
    fn value(self, a: f64, b: f64) -> f64 {
        match self {
            Self::Difference => a - b,
            Self::Zero => a,
            Self::Whole => a - a.round(),
            Self::Quotient => a / b - (a / b).round(),
        }
    }

    fn slope(self, (a, b): (f64, f64), (da, db): (f64, f64)) -> f64 {
        match self {
            Self::Difference => da - db,
            Self::Zero | Self::Whole => da,
            Self::Quotient => (da - db * a / b) / b,
        }
    }
}

fn unit(length: usize, position: Option<usize>) -> Vec<f64> {
    (0..length).map(|k| if Some(k) == position { 1.0 } else { 0.0 }).collect()
}

impl Simulator {
    /// Follows how every variable depends on some adjustable parameters and
    /// inputs, in SI units. An input is moved by a constant amount from the
    /// start on. Must be chosen before the run starts; an empty list turns it
    /// off.
    ///
    /// # Errors
    ///
    /// Fails if the run has started, a name is neither an adjustable parameter
    /// nor an input, or the model has delays, ramps or rate limits, whose
    /// memory of the past is not differentiated.
    pub fn follow_sensitivities(&mut self, names: &[&str]) -> Outcome<()> {
        if self.state.started {
            return Err(vec![Diagnostic::error(
                "invalid-request",
                "choose sensitivities before the run starts",
            )]);
        }
        if !names.is_empty() && (self.has_delays() || self.has_shapes()) {
            return Err(vec![self.remembers()]);
        }
        let mut errors = Vec::new();
        let mut variations = Vec::new();
        for name in names {
            match self.variation(name) {
                Ok(variation) => variations.push(variation),
                Err(message) => errors.push(message),
            }
        }
        if !errors.is_empty() {
            return Err(errors);
        }
        self.variations = variations;
        Ok(())
    }

    /// Whether any sensitivity is followed.
    pub(crate) fn follows(&self) -> bool {
        !self.variations.is_empty()
    }

    /// The names of the parameters and inputs that are followed.
    pub(super) fn followed(&self) -> Vec<String> {
        self.variations.iter().map(|variation| variation.name.clone()).collect()
    }

    fn remembers(&self) -> Diagnostic {
        let runtime = self.model.runtime();
        let origins = runtime
            .delays
            .iter()
            .map(|plan| &plan.origin)
            .chain(runtime.ramps.iter().map(|plan| &plan.origin))
            .chain(runtime.slews.iter().map(|plan| &plan.origin));
        let message = Diagnostic::error(
            "not-supported",
            "sensitivities cannot be followed through signals that look back",
        );
        origins.take(3).fold(message, |message, origin| message.at(origin, "defined here"))
    }

    fn variation(&self, name: &str) -> Result<Variation, Diagnostic> {
        let mut parameters = self.model.adjustable().iter();
        if let Some(position) = parameters.position(|(other, _)| other == name) {
            let size = self.parameter_size(name, self.state.parameters[position]);
            let source = Source::Parameter(position);
            return Ok(Variation { name: name.to_owned(), source, size });
        }
        if let Some(symbol) = self.model.runtime().inputs.get(name) {
            let given = self.state.inputs.iter().find(|given| given.is(symbol.index()));
            let value = given.map_or(0.0, |given| self.given_at(given, self.state.time)).abs();
            let size = if value == 0.0 { self.model.scaling(*symbol).0 } else { value };
            let source = Source::Input(symbol.index());
            return Ok(Variation { name: name.to_owned(), source, size });
        }
        Err(Diagnostic::error(
            "unknown-name",
            format!("`{name}` is neither an adjustable parameter nor an input"),
        )
        .help("list parameters in the compiler options to make them adjustable"))
    }

    /// How much a variable changes at the current time for each unit of a
    /// parameter or input that is followed, all in SI units.
    #[must_use]
    pub fn sensitivity(&self, variable: &str, of: &str) -> Option<f64> {
        let k = self.variations.iter().position(|variation| variation.name == of)?;
        let symbol = self.symbol_named(variable)?;
        self.state.slopes.get(k)?.get(symbol.index()).copied()
    }

    // --- Basic operations

    /// Slopes of parameters for a variation.
    fn parameter_slopes(&self, k: usize) -> Vec<f64> {
        let position = match self.variations[k].source {
            Source::Parameter(position) => Some(position),
            Source::Input(_) => None,
        };
        unit(self.state.parameters.len(), position)
    }

    /// Puts the slopes of inputs into a list. `shift` tells how the time moves.
    fn fill_input_slopes(&self, source: Option<Source>, shift: f64, slopes: &mut [f64]) {
        let system = self.state.system.as_ref();
        for given in &self.state.inputs {
            let own = source == Some(Source::Input(given.symbol()));
            let moved =
                if shift == 0.0 { 0.0 } else { self.given_slope(given, self.state.time) * shift };
            slopes[given.symbol()] = moved + f64::from(own);
            let id = self.model.symbol_at(given.symbol());
            if let Some(rate) = system.and_then(|system| system.derivative(id)) {
                slopes[rate.index()] = 0.0;
            }
        }
    }

    /// Computes the slopes of everything that the equations determine from
    /// those of states, discrete variables, inputs and parameters.
    pub(crate) fn settle_slopes(&mut self, index: usize) -> Outcome<()> {
        if self.variations.is_empty() {
            return Ok(());
        }
        let mut all = std::mem::take(&mut self.state.slopes);
        for (k, slopes) in all.iter_mut().enumerate() {
            let source = Some(self.variations[k].source);
            self.fill_input_slopes(source, self.state.shift[k], slopes);
        }
        let parameters: Vec<Vec<f64>> = (0..all.len()).map(|k| self.parameter_slopes(k)).collect();
        let shift = self.state.shift.clone();
        let result = self.solve_slopes(index, &mut all, &shift, &parameters);
        self.state.slopes = all;
        result
    }

    /// Solves for slopes at the current values with those of states given.
    fn solve_slopes(
        &mut self,
        index: usize,
        all: &mut [Vec<f64>],
        shift: &[f64],
        parameters: &[Vec<f64>],
    ) -> Outcome<()> {
        let context = context(&self.state, self.host.as_ref(), self.state.time);
        let hosts = &self.model.model().hosts;
        let (plan, factors) = &mut self.plans[index];
        let values = &self.state.values;
        let mut solved = plan.factor(&context, values, 0.0, factors);
        for ((slopes, shift), parameters) in all.iter_mut().zip(shift).zip(parameters) {
            let offsets: Vec<f64> = plan.states.iter().map(|s| slopes[s.symbol]).collect();
            solved = solved.and_then(|()| {
                let outside = (*shift, &parameters[..]);
                plan.solve_slopes(
                    &context,
                    values,
                    slopes,
                    outside,
                    (0.0, &offsets),
                    hosts,
                    factors,
                )
            });
        }
        solved.map_err(|diverged| {
            let text = format!("sensitivities cannot be computed at {} s", self.state.time);
            vec![self.blame(Diagnostic::error("no-sensitivity", text), &diverged)]
        })
    }

    /// Slopes of expressions of the whole model for each variation.
    pub(crate) fn base_slopes(&self, roots: &[ExprId]) -> Vec<Vec<f64>> {
        if self.variations.is_empty() || roots.is_empty() {
            return vec![Vec::new(); self.variations.len()];
        }
        let (symbols, parameters) = (self.model.symbol_count(), self.state.parameters.len());
        let tape = Tape::new(self.model.graph(), roots, symbols, parameters, &[]);
        let own = Context { fixed: &[], ..self.context() };
        let slopes = |k: usize| {
            let direction = Direction {
                time: self.state.shift[k],
                symbols: &self.state.slopes[k][..symbols],
                parameters: &self.parameter_slopes(k),
            };
            let hosts = &self.model.model().hosts;
            own.slopes(&tape, &self.state.values[..symbols], &direction, hosts)
        };
        (0..self.variations.len()).map(slopes).collect()
    }

    /// Takes over the slopes of assigned variables.
    pub(crate) fn assign_slopes(&mut self, targets: &[SymbolId], slopes: &[Vec<f64>]) {
        for (own, new) in self.state.slopes.iter_mut().zip(slopes) {
            for (id, slope) in targets.iter().zip(new) {
                own[id.index()] = *slope;
            }
        }
    }

    // --- Start

    /// Whether slopes are calculated together with the values.
    pub(crate) fn has_slopes(&self) -> bool {
        !self.state.slopes.is_empty()
    }

    /// Slopes of the initial values that the model wishes for.
    pub(super) fn begin_slopes(&mut self, targets: &[Wish]) {
        let count = self.model.symbol_count();
        self.state.shift = vec![0.0; self.variations.len()];
        self.state.slopes = vec![vec![0.0; count]; self.variations.len()];
        self.state.slope_history = vec![History::default(); self.variations.len()];
        let slopes = self.target_slopes();
        let own: Vec<SymbolId> = targets.iter().map(|wish| wish.symbol).collect();
        self.assign_slopes(&own, &slopes);
        let all = 0..self.variations.len();
        for k in all {
            let mut slopes = std::mem::take(&mut self.state.slopes[k]);
            self.fill_input_slopes(Some(self.variations[k].source), 0.0, &mut slopes);
            self.state.slopes[k] = slopes;
        }
    }

    /// For each variation, the slope of each initial value of the model.
    fn target_slopes(&self) -> Vec<Vec<f64>> {
        let targets = &self.model.runtime().targets;
        let roots: Vec<ExprId> = targets.iter().map(|target| target.value).collect();
        self.base_slopes(&roots)
    }

    /// Finds how the start depends on each variation, by solving its equations
    /// again with slightly different parameters. The solution may be a
    /// compromise between wishes, which has no simple derivative.
    pub(crate) fn start_slopes(&mut self, solution: StartSolution) -> Outcome<()> {
        if self.variations.is_empty() {
            return Ok(());
        }
        let targets = self.target_slopes();
        let mut position = HashMap::new();
        for (k, target) in self.model.runtime().targets.iter().enumerate() {
            position.insert(target.symbol, k);
        }
        let StartSolution { equations, own_rows, columns, insisted, wished, bounds, .. } = solution;
        let (goals, found) = (solution.goals, solution.found);
        for (k, targets) in targets.iter().enumerate() {
            let step = CHANGE * self.variations[k].size;
            let mut ends = Vec::new();
            for step in [step, -step] {
                let mut parameters = self.state.parameters.clone();
                let mut trial = found.to_vec();
                match self.variations[k].source {
                    Source::Parameter(position) => parameters[position] += step,
                    Source::Input(symbol) => trial[symbol] += step,
                }
                let model = &self.model;
                let slopes = self.state.slopes[k].iter().take(model.symbol_count()).enumerate();
                for (symbol, slope) in slopes {
                    if model.symbol_info(model.symbol_at(symbol)).kind == SymbolKind::Discrete {
                        trial[symbol] += step * slope;
                    }
                }
                let mut goals = goals.clone();
                let mut shift = vec![0.0; own_rows];
                for ((goal, wished), insisted) in goals.iter_mut().zip(wished).zip(&insisted) {
                    let target = wished.as_ref().and_then(|symbol| position.get(symbol));
                    let change = target.map_or(0.0, |at| step * targets[*at]);
                    goal.value += change;
                    if *insisted {
                        shift.push(change);
                    }
                }
                let own = Context { parameters: &parameters, ..self.context() };
                if equations.solve(&own, &mut trial, &goals, bounds, &shift).is_err() {
                    let name = &self.variations[k].name;
                    let text = format!("the start does not change smoothly with `{name}`");
                    return Err(vec![Diagnostic::error("no-sensitivity", text)]);
                }
                ends.push(trial);
            }
            let slopes = &mut self.state.slopes[k];
            for &(symbol, _) in columns {
                // Others exist only to hold a wish.
                if let Some(slope) = slopes.get_mut(symbol) {
                    *slope = (ends[0][symbol] - ends[1][symbol]) / (2.0 * step);
                }
            }
        }
        Ok(())
    }

    // --- Steps

    /// Computes the slopes at the end of a step whose values are known, and
    /// adds their errors to those of the values.
    pub(super) fn step_slopes(
        &mut self,
        end: f64,
        values: &[f64],
        formula: &Formula,
        trapezoidal: bool,
        mut errors: Errors,
    ) -> Result<Errors, Diverged> {
        self.trial_slopes.clear();
        if self.variations.is_empty() {
            return Ok(errors);
        }
        let index = self.current();
        let order = self.state.order;
        let coefficient = formula.coefficient;
        // What is no state follows from the states. Its slope jumps where a value
        // has a kink, as at the limit of a controller, however short a step is.
        let states: Vec<(usize, bool)> =
            self.plan(index).states.iter().map(|state| (state.symbol, true)).collect();
        for k in 0..self.variations.len() {
            let mut slopes = self.state.slopes[k].clone();
            self.fill_input_slopes(Some(self.variations[k].source), 0.0, &mut slopes);
            let parameters = self.parameter_slopes(k);
            let context = context(&self.state, self.host.as_ref(), end);
            let history = &self.state.slope_history[k];
            let hosts = &self.model.model().hosts;
            let (plan, factors) = &mut self.plans[index];
            if k == 0 {
                // The matrix of the last iteration may be an old one.
                plan.factor(&context, values, coefficient, factors)?;
            }
            let offsets: Vec<f64> = plan
                .states
                .iter()
                .map(|state| formula.offset(history, state.symbol, state.derivative))
                .collect();
            let (outside, offsets) = ((0.0, &parameters[..]), (coefficient, &offsets[..]));
            plan.solve_slopes(&context, values, &mut slopes, outside, offsets, hosts, factors)?;

            let (relative, size) = (self.settings.relative_tolerance, self.variations[k].size);
            let absolute = self.settings.absolute_tolerance / size;
            let tolerance =
                |symbol: usize, slope: f64| relative * slope.abs() + absolute * plan.sizes[symbol];
            let measure = Measure {
                history,
                time: end,
                values: &slopes,
                refined: None,
                symbols: &states,
                tolerance: &tolerance,
                short: 0.0,
            };
            let own = if trapezoidal { measure.trapezoidal() } else { measure.backward(order) };
            // The slope of a state can have a kink too, for which no step may be short
            // enough. In less time than events are known to, it does no harm.
            if end - self.state.time > self.settings.event_tolerance {
                errors = errors.or(&own);
            }
            self.trial_slopes.push(slopes);
        }
        Ok(errors)
    }

    /// Takes over the slopes of an accepted step.
    pub(super) fn accept_slopes(&mut self, end: f64) {
        for (k, slopes) in std::mem::take(&mut self.trial_slopes).into_iter().enumerate() {
            self.state.slope_history[k].push(end, slopes.clone(), None);
            self.state.slopes[k] = slopes;
        }
    }

    /// Begins the past of the slopes again.
    pub(super) fn restart_slopes(&mut self) {
        for (history, slopes) in self.state.slope_history.iter_mut().zip(&self.state.slopes) {
            history.restart(self.state.time, slopes);
        }
    }

    /// Makes up a point before the start, like that of the values.
    pub(super) fn first_slopes(&mut self, length: f64) {
        let plan = std::sync::Arc::clone(&self.plans[self.current()].0);
        for history in &mut self.state.slope_history {
            let mut before = history.points[0].values.to_vec();
            for rate in &plan.rates {
                before[rate.symbol] -= length * history.points[0].values[rate.derivative];
            }
            let time = self.state.time - length;
            history.points.truncate(1);
            history.points.push_back(Past::new(time, before));
            history.made_up = true;
        }
    }

    /// Takes the slopes at a time within the last step, where the values are
    /// the current ones.
    pub(super) fn interpolate_slopes(&mut self, time: f64) {
        if !self.variations.is_empty() {
            self.state.slopes = self.slopes_at(time, &self.state.values);
        }
    }

    /// The slopes at a time within the last step with the `values` there.
    pub(super) fn slopes_at(&self, time: f64, values: &[f64]) -> Vec<Vec<f64>> {
        if self.variations.is_empty() {
            return Vec::new();
        }
        let weights = self.interpolation_weights(time);
        let plan = std::sync::Arc::clone(&self.plans[self.current()].0);
        let mut all = Vec::new();
        for (k, history) in self.state.slope_history.iter().enumerate() {
            let mut slopes = history.points[0].values.to_vec();
            if time.to_bits() != history.points[0].time.to_bits() {
                for symbol in plan.known() {
                    slopes[symbol] = history.combine(&weights, symbol);
                }
                self.fill_input_slopes(Some(self.variations[k].source), 0.0, &mut slopes);
                let own = context(&self.state, self.host.as_ref(), time);
                let outside = (0.0, &self.parameter_slopes(k)[..]);
                let hosts = &self.model.model().hosts;
                plan.complete_slopes(&own, values, &mut slopes, outside, hosts);
            }
            all.push(slopes);
        }
        all
    }

    // --- Events

    /// Turns to the slopes at an event that was just found at the current
    /// time.
    pub(super) fn begin_event(&mut self) -> Outcome<()> {
        if self.variations.is_empty() {
            return Ok(());
        }
        let time = self.state.time;
        self.interpolate_slopes(time);
        let (own, held) = self.changed_conditions();
        // Values within a step satisfy the equations only within tolerance. The
        // event itself must see them as they were found.
        let found = self.state.values.clone();
        let index = self.current();
        self.settle(index)?;
        let mut rates = vec![vec![0.0; found.len()]];
        self.fill_input_slopes(None, 1.0, &mut rates[0]);
        for state in &self.plans[index].0.states {
            rates[0][state.symbol] = self.state.values[state.derivative];
        }
        let still = vec![vec![0.0; self.state.parameters.len()]];
        self.solve_slopes(index, &mut rates, &[1.0], &still)?;
        let rates = rates.remove(0);
        let shifts = self.event_shifts(&own, &held, &rates);
        if self.disagree(&shifts) {
            self.warn(Diagnostic::warning(
                "uncertain-sensitivity",
                format!(
                    "several conditions change together at {time} s, but depend differently on \
                     parameters; sensitivities follow only one of them from there on"
                ),
            ));
        }
        let closest = shifts.into_iter().min_by(|(a, _), (b, _)| a.total_cmp(b));
        if let Some((_, shift)) = closest {
            for (slopes, shift) in self.state.slopes.iter_mut().zip(&shift) {
                slopes.iter_mut().zip(&rates).for_each(|(slope, rate)| *slope += rate * shift);
            }
            self.state.shift = shift;
        } else if !(own.is_empty() && held.is_empty()) {
            self.warn(Diagnostic::warning(
                "uncertain-sensitivity",
                format!(
                    "it is not clear how the time of the event at {time} s depends on \
                     parameters; sensitivities take it as fixed"
                ),
            ));
        }
        self.state.values = found;
        Ok(())
    }

    /// Conditions that differ from those of the last step: some of the whole
    /// model, and some of the current plan. Quiet ones are left out, because
    /// nobody looked for the time at which they changed.
    fn changed_conditions(&self) -> (Vec<ExprId>, Vec<ExprId>) {
        let (time, values) = (self.state.time, &self.state.values);
        let mode = self.state.mode.as_ref().expect("the run has started").truth();
        let now = self.read_signals(time, values);
        let truth = &self.state.truth;
        let own = (0..now.len()).filter(|k| {
            !self.signals.quiet[*k] && self.signals.matters(*k, &now, truth, mode, values)
        });
        let own = own.map(|k| self.signals.roots[k]).collect();
        let plan = self.plan(self.current());
        let live = Context { fixed: &[], ..self.context() };
        let held = live.run(&plan.watch, values);
        let changed = held.iter().zip(&self.state.held).zip(&plan.conditions);
        let changed = changed
            .filter(|((now, before), _)| !same_held(&[**now], &[**before]))
            .map(|(_, id)| *id);
        (own, changed.collect())
    }

    /// Whether conditions that change together would change at different times
    /// if a parameter were a little different.
    fn disagree(&self, shifts: &[(f64, Vec<f64>)]) -> bool {
        let Some(((_, first), others)) = shifts.split_first() else { return false };
        let rounding = 10.0 * self.settings.relative_tolerance * self.state.time.abs();
        let differs = |((a, b), variation): ((&f64, &f64), &Variation)| {
            (a - b).abs() > 1e-3 * a.abs().max(b.abs()) + rounding / variation.size
        };
        others.iter().any(|(_, other)| first.iter().zip(other).zip(&self.variations).any(differs))
    }

    /// For each condition that changed, how far away its edge is and how the
    /// time at which it is met moves with each variation. Of everything that
    /// changes suddenly in a condition, what is closest to its edge caused the
    /// change.
    fn event_shifts(&self, own: &[ExprId], held: &[ExprId], rates: &[f64]) -> Vec<(f64, Vec<f64>)> {
        let plan: &Plan = self.plan(self.current());
        let own = own.iter().map(|id| (self.model.graph(), *id, self.model.symbol_count()));
        let held = held.iter().map(|id| (plan.graph(), *id, self.state.values.len()));
        let none = vec![0.0; self.state.parameters.len()];
        let hosts = &self.model.model().hosts;
        let mut all = Vec::new();
        for (graph, root, count) in own.chain(held) {
            let mut best: Option<(f64, Vec<f64>)> = None;
            let edges = edges(graph, &[root]);
            let operands: Vec<ExprId> = edges.iter().flat_map(|(_, a, b)| [*a, *b]).collect();
            let tape = Tape::new(graph, &operands, count, none.len(), &[]);
            let live = Context { fixed: &[], ..self.context() };
            let values = live.run(&tape, &self.state.values[..count]);
            let along = |time: f64, symbols: &[f64], parameters: &[f64]| {
                let direction = Direction { time, symbols: &symbols[..count], parameters };
                live.slopes(&tape, &self.state.values[..count], &direction, hosts)
            };
            let speeds = along(1.0, rates, &none);
            let slopes: Vec<Vec<f64>> = (0..self.variations.len())
                .map(|k| along(0.0, &self.state.slopes[k], &self.parameter_slopes(k)))
                .collect();
            for (position, (edge, ..)) in edges.iter().enumerate() {
                let pair = |list: &[f64]| (list[2 * position], list[2 * position + 1]);
                let at = pair(&values);
                let speed = edge.slope(at, pair(&speeds));
                let distance = (edge.value(at.0, at.1) / speed).abs();
                if speed == 0.0 || !distance.is_finite() {
                    continue;
                }
                if best.as_ref().is_none_or(|(least, _)| distance < *least) {
                    let shift = slopes.iter().map(|slopes| -edge.slope(at, pair(slopes)) / speed);
                    best = Some((distance, shift.collect()));
                }
            }
            all.extend(best.filter(|(_, shift)| shift.iter().all(|shift| shift.is_finite())));
        }
        all
    }

    /// Returns to the slopes at a fixed time after an event.
    pub(crate) fn end_event(&mut self) -> Outcome<()> {
        if self.state.shift.iter().all(|shift| *shift == 0.0) {
            return Ok(());
        }
        let index = self.current();
        let plan = std::sync::Arc::clone(&self.plans[index].0);
        for (slopes, shift) in self.state.slopes.iter_mut().zip(&mut self.state.shift) {
            for state in &plan.states {
                slopes[state.symbol] -= self.state.values[state.derivative] * *shift;
            }
            *shift = 0.0;
        }
        self.settle_slopes(index)
    }

    /// Slopes of what a balance of impulses gives, by solving it again a
    /// little before and after. `before` are the values and slopes from which
    /// the jump begins.
    pub(crate) fn landing_slopes(
        &self,
        balance: &mut Balance,
        (before, slopes): (&[f64], &[Vec<f64>]),
        found: &[Landing],
    ) -> Option<Vec<Vec<f64>>> {
        let count = self.model.symbol_count();
        let late = 2.0 * self.settings.event_tolerance;
        let mut all = Vec::new();
        for (k, slopes) in slopes.iter().enumerate() {
            let parameters = self.parameter_slopes(k);
            // Move everything by a small part of its size.
            let mut fastest = self.variations[k].size.recip();
            for symbol in 0..count {
                let size = self.model.scaling(self.model.symbol_at(symbol)).0;
                fastest = fastest.max(slopes[symbol].abs() / (before[symbol].abs() + size));
            }
            let step = CHANGE / fastest;
            let mut ends = Vec::new();
            for step in [step, -step] {
                let moved = |(value, slope): (&f64, &f64)| value + step * slope;
                let values: Vec<f64> = before[..count].iter().zip(slopes).map(moved).collect();
                let parameters: Vec<f64> =
                    self.state.parameters.iter().zip(&parameters).map(moved).collect();
                let time = self.state.time + step * self.state.shift[k];
                let own = Context {
                    time,
                    parameters: &parameters,
                    fixed: &[],
                    host: self.context().host,
                };
                ends.push(balance.solve(&own, &values, late)?);
            }
            let slope = |new: &Landing| {
                let [above, below] = [0, 1].map(|end: usize| {
                    ends[end].iter().find(|other| other.symbol == new.symbol).map(|l| l.value)
                });
                Some((above? - below?) / (2.0 * step))
            };
            all.push(found.iter().map(slope).collect::<Option<Vec<f64>>>()?);
        }
        Some(all)
    }
}

impl Context<'_> {
    /// Slopes of the expressions of a tape in a direction.
    pub fn slopes(
        &self,
        tape: &Tape,
        values: &[f64],
        direction: &Direction,
        hosts: &[rustscape_ir::HostFunction],
    ) -> Vec<f64> {
        let inputs = Inputs {
            time: self.time,
            symbols: values,
            parameters: self.parameters,
            fixed: self.fixed,
            host: self.host,
        };
        tape.slopes(&inputs, direction, hosts)
    }
}
