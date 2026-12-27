//! Finding values to start from.

use std::collections::{BTreeMap, BTreeSet, HashMap};

use rustscape_compile::{IntegralPlan, Runtime, SymbolId, SymbolKind, System};
use rustscape_ir::{BinaryOp, Diagnostic, ExprId, Graph, Origin, Priority, START_AID};

use crate::constrained::{Constrained, Goal, Stuck, symbols_in, variable};
use crate::limit::Limits;
use crate::outcome::Outcomes;
use crate::plan::{Context, Plan};
use crate::simulator::{Simulator, StartSolution};
use crate::trim::{Trimmed, states_behind};

/// Saved values of variables, by name. Arrays have one value for each element
/// in row order; all are in SI units.
pub type OperatingPoint = BTreeMap<String, Vec<f64>>;

/// Values that a run starts from, by symbol.
pub(crate) type Saved = HashMap<SymbolId, f64>;

/// How a run starts.
#[derive(Debug, Clone, PartialEq, Default)]
pub enum Start {
    /// From the initial values and equations of the model.
    #[default]
    Targets,
    /// From rest: all time derivatives of states are zero.
    Steady,
    /// From saved values, which replace the initial equations of the model.
    /// Variables that are not listed start from their own initial values.
    From(OperatingPoint),
}

/// Weights of wishes, from strong to barely there. Each is negligible next to
/// the one before.
const STRONG: f64 = 1.0;
const WEAK: f64 = 1e-4;
const HINT: f64 = 1e-9;

/// Wishes that are missed by less than this part of the largest miss are not in
/// conflict with others. They were given up only because the hints of variables
/// that hardly matter to anything, such as the voltage of an open switch, add up
/// to more than a tiny miss. There can be a second conflict with far smaller
/// misses, so smaller parts are tried after the first one.
const DISPUTED: [f64; 7] = [1e-2, 1e-3, 1e-4, 1e-5, 1e-6, 1e-7, 1e-8];

/// Below this, the factors that help to find a start become zero.
const LEAST_AID: f64 = 1e-10;

/// What takes the place of missing starting values.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Rules {
    /// The initial equations and integrals of the model.
    Model,
    /// All derivatives of states are zero.
    Steady,
    /// Only the wishes, which come from saved values.
    Saved,
}

/// A wish of the user for a variable.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Wish {
    pub symbol: SymbolId,
    pub value: f64,
    pub priority: Priority,
    /// Whether the value comes from the model and not from the user.
    pub from_model: bool,
}

/// The equations that hold at the start.
pub(crate) struct Problem {
    pub graph: Graph,
    pub rows: Vec<ExprId>,
    pub labels: Vec<(String, Origin)>,
    /// Conditions held while the equations are solved.
    pub conditions: Vec<ExprId>,
    /// Symbol, typical size, bounds and wish of each unknown.
    pub columns: Vec<(usize, f64)>,
    pub bounds: Vec<(f64, f64)>,
    pub wishes: Vec<Option<(f64, Priority)>>,
    /// The variables behind those wishes that come from the model.
    pub sources: Vec<Option<SymbolId>>,
    /// First values of unknowns that are not variables of the model.
    pub first: Vec<(usize, f64)>,
    /// What limits are computed from.
    pub limits: Vec<ExprId>,
    /// What belongs to a request for an operating point.
    pub trimmed: Trimmed,
}

impl Problem {
    /// For each unknown, whether there is a strong wish, if these count.
    fn strong(&self, count: bool) -> Vec<bool> {
        let strong = |wish: &Option<(f64, _)>| matches!(wish, Some((_, Priority::High)));
        self.wishes.iter().map(|wish| count && strong(wish)).collect()
    }

    /// The equations, with some wishes among them.
    fn with_wishes(&self, insisted: &[bool]) -> (Graph, Vec<ExprId>) {
        let (mut graph, mut rows) = (self.graph.clone(), self.rows.clone());
        for ((wish, (symbol, _)), insist) in self.wishes.iter().zip(&self.columns).zip(insisted) {
            if let (true, Some((value, _))) = (insist, wish) {
                let (symbol, value) = (variable(&mut graph, *symbol), graph.constant(*value));
                rows.push(graph.binary(BinaryOp::Subtract, symbol, value));
            }
        }
        (graph, rows)
    }

    /// The strong wishes that have no part in a conflict between them, judged by
    /// how little an approximate solution misses them: sets that get smaller, and
    /// none if this does not tell them from the others.
    fn undisputed(&self, values: &[f64]) -> Vec<Vec<bool>> {
        let own = self.wishes.iter().zip(&self.columns);
        let misses = own.map(|(wish, (symbol, size))| match wish {
            Some((value, Priority::High)) => Some((values[*symbol] - value).abs() / size),
            _ => None,
        });
        let misses: Vec<Option<f64>> = misses.collect();
        let most = misses.iter().flatten().fold(0.0_f64, |most, miss| most.max(*miss));
        let met = |part: &f64| -> Vec<bool> {
            misses.iter().map(|miss| miss.is_some_and(|miss| miss <= part * most)).collect()
        };
        let mut sets: Vec<Vec<bool>> = DISPUTED.iter().map(met).collect();
        sets.dedup();
        sets.retain(|met| met.contains(&true));
        sets
    }

    /// What to aim for: the wishes, and `values` where there is none.
    fn goals(&self, values: &[f64], strong: f64) -> Vec<Goal> {
        let own = self.wishes.iter().zip(&self.columns);
        own.map(|(wish, (symbol, _))| match wish {
            Some((value, Priority::High)) => Goal { value: *value, weight: strong },
            Some((value, Priority::Low)) => Goal { value: *value, weight: WEAK },
            Some((_, Priority::None)) | None => Goal { value: values[*symbol], weight: HINT },
        })
        .collect()
    }

    /// Values to begin from: the current ones, with wishes for the unknowns
    /// that were added and wishes that are only a first guess, within bounds.
    fn first_values(&self, current: &[f64]) -> Vec<f64> {
        let extra = self.columns.iter().map(|(symbol, _)| symbol + 1).max().unwrap_or(0);
        let mut values = current.to_vec();
        values.resize(current.len().max(extra), 0.0);
        self.first.iter().for_each(|&(symbol, value)| values[symbol] = value);
        for ((&(symbol, _), wish), (lower, upper)) in
            self.columns.iter().zip(&self.wishes).zip(&self.bounds)
        {
            if let Some((wish, priority)) = wish
                && (symbol >= current.len() || *priority == Priority::None)
            {
                values[symbol] = *wish;
            }
            values[symbol] = values[symbol].max(*lower).min(*upper);
        }
        values
    }
}

/// Checks that every symbol in the equations is solved for or has a value
/// already.
fn check_known(
    graph: &Graph,
    (system, model): (&System, &rustscape_ir::Model),
    rows: &[ExprId],
    labels: &[(String, Origin)],
    solved: impl Fn(SymbolId) -> bool,
) -> Result<(), Vec<Diagnostic>> {
    for (row, (owner, origin)) in rows.iter().zip(labels) {
        for symbol in symbols_in(graph, *row) {
            let id = system.symbol_at(symbol);
            if system.symbol(id).kind == SymbolKind::Unknown && !solved(id) {
                return Err(vec![
                    Diagnostic::error(
                        "unknown-at-start",
                        format!("{} is not known at the start", model.in_words(&system.name(id))),
                    )
                    .at(origin, format!("{} uses it here", owner_in_words(model, owner)))
                    .help("only derivatives that the model itself determines can be used"),
                ]);
            }
        }
    }
    Ok(())
}

/// Signals that begin with their own input: those delayed without a history, and
/// those made of ramps.
fn copies(runtime: &Runtime) -> Vec<(SymbolId, ExprId, &Origin)> {
    let delays = runtime.delays.iter().filter(|delay| delay.history.is_none());
    let delays = delays.map(|delay| (delay.output, delay.input, &delay.origin));
    delays.chain(runtime.ramps.iter().map(|ramp| (ramp.output, ramp.input, &ramp.origin))).collect()
}

/// The integrals that start from their own initial value.
fn started_integrals(runtime: &Runtime, rules: Rules) -> Vec<&IntegralPlan> {
    let starts = |integral: &&IntegralPlan| match rules {
        Rules::Model => true,
        // Nothing happened before the start as far as a moving window sees it.
        Rules::Steady => integral.moving || integral.anchored,
        Rules::Saved => integral.moving,
    };
    runtime.integrals.iter().filter(starts).collect()
}

/// The states that integrals determine. The solver may integrate another
/// variable that equals an integral.
fn anchored(system: &System, integrals: &[&IntegralPlan]) -> BTreeSet<SymbolId> {
    let states = |integral: &&IntegralPlan| match states_behind(system, integral.output)[..] {
        [state] => [integral.output, state],
        _ => [integral.output; 2],
    };
    integrals.iter().flat_map(states).collect()
}

/// The owners of rows that belong to no equation of the model.
const SHARED: &str = "#shared";
const CONSTRAINT: &str = "#constraint";

/// How a message calls the owner of a row.
fn owner_in_words(model: &rustscape_ir::Model, owner: &str) -> String {
    match owner {
        SHARED => "the balance of flows at a node".to_owned(),
        CONSTRAINT => "a constraint between states".to_owned(),
        _ => model.in_words(owner),
    }
}

fn place(model: &rustscape_ir::Model, owner: &str) -> String {
    if owner.is_empty() { model.name.clone() } else { owner.to_owned() }
}

/// The equations of a system and what they belong to.
fn own_rows(system: &System, model: &rustscape_ir::Model) -> (Vec<ExprId>, Vec<(String, Origin)>) {
    let sources = (0..system.equations().len()).map(|position| {
        system.source(position).map_or_else(
            || (SHARED.to_owned(), model_origin(model)),
            |source| (place(model, &source.owner), source.origin.clone()),
        )
    });
    let constraints =
        system.constraints().iter().map(|_| (CONSTRAINT.to_owned(), model_origin(model)));
    let rows = system.equations().iter().chain(system.constraints()).copied().collect();
    (rows, sources.chain(constraints).collect())
}

/// Where the variable of a symbol was declared.
fn declared(system: &System, model: &rustscape_ir::Model, id: SymbolId) -> Origin {
    model.variables[system.symbol(id).variable.index()].origin.clone()
}

fn whole() -> (f64, f64) {
    (f64::NEG_INFINITY, f64::INFINITY)
}

/// Solves the equations with the strong wishes as stiff ones, beginning from
/// some values. They stay stiff if that succeeds.
fn stiffly(
    strict: &mut Constrained,
    context: &Context,
    problem: &Problem,
    values: &[f64],
    begin: &[f64],
) -> Option<Vec<f64>> {
    let mut trial = begin.to_vec();
    let (goals, shift) = (problem.goals(values, HINT), vec![0.0; strict.rows()]);
    strict.stiffen(true);
    let found = strict.solve(context, &mut trial, &goals, &problem.bounds, &shift).is_ok();
    if !found {
        strict.stiffen(false);
    }
    found.then_some(trial)
}

/// The hints pull a solution a little towards the first guess. Once more from
/// the solution itself they no longer matter. Returns the goals used at last.
fn without_hints(
    equations: &mut Constrained,
    context: &Context,
    problem: &Problem,
    (weight, shift): (f64, &[f64]),
    found: &mut Vec<f64>,
) -> Vec<Goal> {
    let mut last = Vec::new();
    for _ in 0..2 {
        let again = problem.goals(found, weight);
        let mut trial = found.clone();
        if equations.solve(context, &mut trial, &again, &problem.bounds, shift).is_ok() {
            *found = trial;
        }
        last = again;
    }
    last
}

impl Simulator {
    /// Finds values that satisfy the equations of a plan and the conditions of
    /// the start, beginning from the current ones.
    pub(crate) fn solve_start(
        &mut self,
        plan: usize,
        wishes: &[Wish],
        rules: Rules,
    ) -> Result<(), Vec<Diagnostic>> {
        let steady = rules == Rules::Steady;
        let mut problem = self.start_problem(plan, wishes, rules)?;
        let count = self.values().len();
        // Trimming and slopes speak about all unknowns.
        let outcomes = (!self.is_trimming() && !self.has_slopes())
            .then(|| Outcomes::take(&mut problem, &self.model().model().hosts, count));
        let values = problem.first_values(self.values());
        // First insist on the strong wishes, then only ask for them.
        let strong = problem.strong(!steady);
        let (mut graph, rows) = problem.with_wishes(&strong);
        let mut strict = self.start_equations(plan, &problem, (&mut graph, &rows), values.len())?;
        let own = (&mut problem.graph.clone(), &problem.rows[..]);
        let mut loose = self.start_equations(plan, &problem, own, values.len())?;
        let shift = vec![0.0; rows.len()];
        let context = self.context();
        let mut stuck = Stuck(Vec::new());
        let (mut solution, mut last_trial) = (None, Vec::new());
        let elsewhere = perturbed(&values, &problem);
        let aids = self.start_aids();
        // Homotopy and pseudo time are slower, so they come last.
        'search: for method in 0..4 {
            // Stiff equations can come closer so slowly that nothing is found.
            if method == 1
                && strict.is_mechanical()
                && let Some(trial) = stiffly(&mut strict, &context, &problem, &values, &values)
            {
                solution = Some((trial, true));
                break 'search;
            }
            if method == 1 && aids.is_empty() {
                continue;
            }
            for (insist, equations) in [(true, &mut strict), (false, &mut loose)] {
                let goals = problem.goals(&values, if insist { HINT } else { STRONG });
                for begin in [&values, &elsewhere] {
                    let mut trial = begin.clone();
                    let bounds = &problem.bounds;
                    let shift = &shift[..if insist { rows.len() } else { problem.rows.len() }];
                    let result = match method {
                        0 => equations.solve(&context, &mut trial, &goals, bounds, shift),
                        1 => {
                            let goals = |trial: &[f64]| faint(problem.goals(trial, HINT));
                            let given = (bounds.as_slice(), shift);
                            aided(equations, &context, &mut trial, &aids, goals, given)
                        }
                        2 => equations.follow(&context, &mut trial, &goals, bounds),
                        _ => equations.flow(&context, &mut trial, &goals, bounds),
                    };
                    match result {
                        Ok(()) => {
                            solution = Some((trial, insist));
                            break 'search;
                        }
                        Err(reason) if !insist => (stuck, last_trial) = (reason, trial),
                        Err(_) => {}
                    }
                }
            }
        }
        let Some((mut found, mut insisted)) = solution else {
            let failure = start_failure(self.model().model(), &problem, &stuck);
            let failure = self.with_certain_reason(failure);
            return Err(vec![self.explain_trim(&problem, &last_trial, failure)]);
        };
        // A difficult model can fail with the wishes only because the way to
        // them was hard. Try once more from close by, and then as stiff
        // equations, whose accelerations would come closer only little by
        // little.
        if !insisted && !steady {
            let mut trial = found.clone();
            let goals = problem.goals(&values, HINT);
            let closer = strict.solve(&context, &mut trial, &goals, &problem.bounds, &shift);
            let closer = closer.ok().map(|()| trial);
            let closer =
                closer.or_else(|| stiffly(&mut strict, &context, &problem, &values, &found));
            insisted = closer.is_some();
            found = closer.unwrap_or(found);
        }
        let mut insistent = problem.strong(insisted && !steady);
        let equations = if insisted { &mut strict } else { &mut loose };
        if !insisted
            && !steady
            && let Some(better) = self.insist_on_undisputed(plan, &problem, &found)?
        {
            (*equations, found, insistent) = better;
        }
        let given = (if insisted { HINT } else { STRONG }, &shift[..equations.rows()]);
        let last = without_hints(equations, &context, &problem, given, &mut found);
        if !steady {
            self.report_unmet(&problem, &found);
        }
        self.start_slopes(StartSolution {
            equations,
            own_rows: problem.rows.len(),
            columns: &problem.columns,
            insisted: insistent,
            wished: &problem.sources,
            goals: last,
            bounds: &problem.bounds,
            found: &found,
        })?;
        if let Some(outcomes) = outcomes {
            outcomes.calculate(&problem, &self.context(), &mut found);
        }
        self.take_free(&problem.trimmed, &found);
        found.truncate(count);
        self.values_mut().copy_from_slice(&found);
        Ok(())
    }

    /// Solves the equations with those strong wishes among them that are not in
    /// conflict with others, beginning from values that nearly meet these.
    /// Returns the equations, the solution and the wishes, if there is one.
    #[allow(clippy::type_complexity)]
    fn insist_on_undisputed(
        &self,
        plan: usize,
        problem: &Problem,
        values: &[f64],
    ) -> Result<Option<(Constrained, Vec<f64>, Vec<bool>)>, Vec<Diagnostic>> {
        let goals = problem.goals(values, STRONG);
        let context = self.context();
        for met in problem.undisputed(values) {
            let (mut graph, rows) = problem.with_wishes(&met);
            let mut equations =
                self.start_equations(plan, problem, (&mut graph, &rows), values.len())?;
            let (mut trial, shift) = (values.to_vec(), vec![0.0; rows.len()]);
            if equations.solve(&context, &mut trial, &goals, &problem.bounds, &shift).is_ok() {
                return Ok(Some((equations, trial, met)));
            }
        }
        Ok(None)
    }

    /// Prepares equations of a start for solving.
    fn start_equations(
        &self,
        plan: usize,
        problem: &Problem,
        (graph, rows): (&mut Graph, &[ExprId]),
        symbols: usize,
    ) -> Result<Constrained, Vec<Diagnostic>> {
        let model = self.model();
        let counts = (symbols, self.parameters().len());
        let (columns, conditions) = (problem.columns.clone(), &problem.conditions);
        let hosts = &model.model().hosts;
        let equations = Constrained::new(graph, rows, columns, hosts, counts, conditions);
        let mut equations = equations.map_err(|error| vec![error])?;
        equations.kinks = true;
        let limits = &problem.limits;
        equations.limits = Limits::new(&problem.graph, model.runtime(), limits, counts, conditions);
        // A system has more of them than its model: the second derivatives.
        let own = |symbol: usize| symbol < model.symbol_count();
        equations.all_rates = rates_among(&self.plan(plan).orders, &problem.columns);
        let rates = equations.all_rates.iter().copied();
        equations.rates = rates.filter(|column| own(problem.columns[*column].0)).collect();
        Ok(equations)
    }

    /// The factors of the model that only help to find a start.
    fn start_aids(&self) -> Vec<usize> {
        let name = |k: &usize| self.model().name(self.model().symbol_at(*k));
        let own =
            |name: &str| name.rsplit('.').next().is_some_and(|own| own.starts_with(START_AID));
        (0..self.model().symbol_count()).filter(|k| own(&name(k))).collect()
    }

    fn start_problem(
        &self,
        plan: usize,
        wishes: &[Wish],
        rules: Rules,
    ) -> Result<Problem, Vec<Diagnostic>> {
        let plan: &Plan = self.plan(plan);
        let system = &plan.system;
        let (model, runtime) = (self.model().model(), self.model().runtime());
        // Rest and saved values both take the place of the model's own start.
        let count = if rules == Rules::Model { runtime.initial_equations.len() } else { 0 };
        let equations = &runtime.initial_equations[..count];
        let integrals = started_integrals(runtime, rules);
        let same = copies(runtime);
        let mut roots: Vec<ExprId> = equations.iter().map(|(residual, _)| *residual).collect();
        roots.extend(integrals.iter().map(|integral| integral.initial));
        roots.extend(same.iter().map(|(_, input, _)| *input));
        // The conditions of the plan are expressions of its own graph.
        let mut graph = plan.graph().clone();
        let roots = system.express_in(&mut graph, &roots);
        let eliminated: BTreeMap<SymbolId, ExprId> = system.eliminated().iter().copied().collect();

        let (mut rows, mut labels) = own_rows(system, model);
        for (root, (_, index)) in roots.iter().zip(equations) {
            let equation = &model.initial_equations[*index];
            rows.push(*root);
            labels.push((place(model, &equation.owner), equation.origin.clone()));
        }
        let initials = roots.iter().skip(equations.len());
        for (initial, integral) in initials.zip(&integrals) {
            let own = eliminated.get(&integral.output).copied();
            let output = own.unwrap_or_else(|| variable(&mut graph, integral.output.index()));
            rows.push(graph.binary(BinaryOp::Subtract, output, *initial));
            labels.push((system.name(integral.output), integral.origin.clone()));
        }
        let inputs = roots.iter().skip(equations.len() + integrals.len());
        for (input, (output, _, origin)) in inputs.zip(&same) {
            let own = variable(&mut graph, output.index());
            rows.push(graph.binary(BinaryOp::Subtract, own, *input));
            labels.push((system.name(*output), (*origin).clone()));
        }
        let anchored = anchored(system, &integrals);
        let mut trimmed = Trimmed::default();
        let states = system.states().iter().filter(|_| rules == Rules::Steady);
        for state in states.filter(|state| !anchored.contains(&state.symbol)) {
            let id = state.symbol;
            if !self.may_move(system, id) {
                trimmed.resting.push((rows.len(), id));
                rows.push(variable(&mut graph, state.derivative.index()));
                labels.push((system.name(id), declared(system, model, id)));
            }
        }

        let mut columns = Vec::new();
        let mut bounds = Vec::new();
        let mut position = BTreeMap::new();
        let states = system.states().iter().map(|state| state.symbol);
        for id in states.chain(system.unknowns().iter().copied()).chain(same.iter().map(|s| s.0)) {
            let symbol = system.symbol(id);
            let limits = model.variables[symbol.variable.index()].bounds;
            position.insert(id, columns.len());
            columns.push((id.index(), plan.sizes[id.index()]));
            bounds.push(if symbol.order == 0 { limits.unwrap_or(whole()) } else { whole() });
        }
        check_known(&graph, (system, model), &rows, &labels, |id| position.contains_key(&id))?;
        let mut wanted: Vec<Option<(f64, Priority)>> = vec![None; columns.len()];
        let mut sources = vec![None; columns.len()];
        // Wishes and bounds for replaced unknowns need an unknown of their own.
        let mut extra = system.symbol_count();
        let mut own_column = |graph: &mut Graph, id: SymbolId, definition: ExprId| {
            let symbol = variable(graph, extra);
            rows.push(graph.binary(BinaryOp::Subtract, symbol, definition));
            labels.push((system.name(id), declared(system, model, id)));
            let limits = model.variables[system.symbol(id).variable.index()].bounds;
            position.insert(id, columns.len());
            columns.push((extra, plan.sizes[id.index()]));
            bounds.push(limits.unwrap_or(whole()));
            wanted.push(None);
            sources.push(None);
            extra += 1;
        };
        let asked: BTreeSet<SymbolId> = wishes.iter().map(|wish| wish.symbol).collect();
        for (&id, &definition) in &eliminated {
            let symbol = system.symbol(id);
            let limited = model.variables[symbol.variable.index()].bounds.is_some();
            if symbol.order == 0 && (limited || asked.contains(&id)) {
                own_column(&mut graph, id, definition);
            }
        }
        for wish in wishes {
            if let Some(&column) = position.get(&wish.symbol) {
                wanted[column] = Some((wish.value, wish.priority));
                sources[column] = wish.from_model.then_some(wish.symbol);
            }
        }
        let mut problem = Problem {
            graph,
            rows,
            labels,
            conditions: plan.conditions.clone(),
            columns,
            bounds,
            wishes: wanted,
            sources,
            first: Vec::new(),
            limits: plan.limit_roots.clone(),
            trimmed,
        };
        self.add_trim(plan, &mut problem)?;
        Ok(problem)
    }

    /// Warns about strong wishes that were not met.
    fn report_unmet(&mut self, problem: &Problem, values: &[f64]) {
        let (mut unmet, mut too_small) = (Vec::new(), true);
        for (wish, &(symbol, size)) in problem.wishes.iter().zip(&problem.columns) {
            let Some((value, Priority::High)) = wish else { continue };
            let miss = (values[symbol] - value).abs();
            let clear = miss > 1e-6 * (value.abs() + size);
            // A value far below the typical size can be lost altogether.
            if clear || *value != 0.0 && miss > 0.01 * value.abs() {
                unmet.push((symbol, *value));
                too_small &= !clear;
            }
        }
        if unmet.is_empty() {
            return;
        }
        let mut message = Diagnostic::warning(
            "approximate-start",
            "not all initial values can be met together; they were approximated",
        );
        let names: Vec<(SymbolId, f64, f64)> = problem
            .wishes
            .iter()
            .zip(&problem.columns)
            .filter_map(|(wish, (symbol, _))| {
                let (value, _) = (*wish)?;
                unmet.iter().any(|(other, _)| other == symbol).then_some(())?;
                Some((self.wish_symbol(problem, *symbol)?, value, values[*symbol]))
            })
            .collect();
        for (id, wanted, reached) in names {
            let variable = self.model().symbol_info(id).variable.index();
            let text = format!("`{}` is {reached} instead of {wanted}", self.model().name(id));
            message = message.at(&self.model().model().variables[variable].origin, text);
        }
        if too_small {
            message = message.help("the value is far below the typical size; give a nominal value");
        }
        self.warn(message);
    }

    /// The variable behind a column of the problem.
    fn wish_symbol(&self, problem: &Problem, symbol: usize) -> Option<SymbolId> {
        if symbol < self.values().len() {
            return (symbol < self.model().symbol_count()).then(|| self.model().symbol_at(symbol));
        }
        let position = problem.columns.iter().position(|(other, _)| *other == symbol)?;
        let own = problem.columns.iter().take_while(|(s, _)| *s < self.values().len()).count();
        // Columns of their own were added in the order of their equations.
        let first = problem.rows.len() - (problem.columns.len() - own);
        let (name, _) = problem.labels.get(first + position - own)?;
        self.symbol_named(name)
    }
}

/// Positions of the columns that are derivatives.
fn rates_among(orders: &[i32], columns: &[(usize, f64)]) -> Vec<usize> {
    let rate = |symbol: usize| orders.get(symbol).is_some_and(|order| *order > 0);
    (0..columns.len()).filter(|column| rate(columns[*column].0)).collect()
}

fn model_origin(model: &rustscape_ir::Model) -> Origin {
    let first = model.equations.first().map(|equation| equation.origin.clone());
    first.unwrap_or_else(|| Origin::Generated { reason: model.name.clone(), from: Vec::new() })
}

/// Hints that leave even unknowns alone that hardly matter.
fn faint(mut goals: Vec<Goal>) -> Vec<Goal> {
    goals.iter_mut().filter(|goal| goal.weight <= HINT).for_each(|goal| goal.weight *= 1e-4);
    goals
}

/// Solves equations with the help of factors that they have for this purpose.
/// From one, the factors shrink to zero, and each solution is where the search
/// for the next one begins.
fn aided(
    equations: &mut Constrained,
    context: &Context,
    values: &mut Vec<f64>,
    aids: &[usize],
    goals: impl Fn(&[f64]) -> Vec<Goal>,
    given: (&[(f64, f64)], &[f64]),
) -> Result<(), Stuck> {
    equations.sharpen(true);
    let result = shrink(equations, context, values, aids, goals, given);
    equations.sharpen(false);
    result
}

fn shrink(
    equations: &mut Constrained,
    context: &Context,
    values: &mut Vec<f64>,
    aids: &[usize],
    goals: impl Fn(&[f64]) -> Vec<Goal>,
    (bounds, shift): (&[(f64, f64)], &[f64]),
) -> Result<(), Stuck> {
    let mut solve = |from: &[f64], factor: f64| {
        let mut trial = from.to_vec();
        for aid in aids {
            trial[*aid] = factor;
        }
        let goals = goals(&trial);
        equations.solve(context, &mut trial, &goals, bounds, shift).map(|()| trial)
    };
    let (mut found, mut factor, mut ratio) = (solve(values, 1.0)?, 1.0, 0.1_f64);
    loop {
        let next = if factor * ratio < LEAST_AID { 0.0 } else { factor * ratio };
        match solve(&found, next) {
            Ok(trial) => (found, factor, ratio) = (trial, next, (ratio * ratio).max(1e-3)),
            Err(stuck) if ratio > 0.9 => return Err(stuck),
            Err(_) => ratio = ratio.sqrt(),
        }
        if factor == 0.0 {
            *values = found;
            return Ok(());
        }
    }
}

/// Other values to begin from, for equations that are singular at the first
/// ones. They are of typical size and have no special relation to each other.
fn perturbed(values: &[f64], problem: &Problem) -> Vec<f64> {
    let mut moved = values.to_vec();
    let mut fraction = 0.0_f64;
    for (&(symbol, size), (lower, upper)) in problem.columns.iter().zip(&problem.bounds) {
        fraction = (fraction + 0.618_033_988_749_894_9).fract();
        let change = size * (0.1 + 0.4 * fraction);
        let up = (moved[symbol] + change).max(*lower).min(*upper);
        let down = (moved[symbol] - change).max(*lower).min(*upper);
        let up_is_further = (up - moved[symbol]).abs() >= (moved[symbol] - down).abs();
        moved[symbol] = if up_is_further { up } else { down };
    }
    moved
}

fn start_failure(model: &rustscape_ir::Model, problem: &Problem, stuck: &Stuck) -> Diagnostic {
    let mut message =
        Diagnostic::error("no-start", "no consistent values were found to start from")
            .help("give initial values close to the expected ones, or bounds that exclude others");
    for (owner, origin) in stuck.0.iter().filter_map(|row| problem.labels.get(*row)) {
        let text = format!("{} is not satisfied", owner_in_words(model, owner));
        if !message.labels.iter().any(|label| label.0 == *origin && label.1 == text) {
            message = message.at(origin, text);
        }
    }
    message
}
