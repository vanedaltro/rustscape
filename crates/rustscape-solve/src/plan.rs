//! One system of a model, translated for repeated solving.

use std::cell::Cell;
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::sync::{Arc, OnceLock};

use rustscape_compile::native::{Acceleration, Accelerator};
use rustscape_compile::{CompiledModel, Host, Runtime, SymbolId, SymbolKind, System};
use rustscape_ir::{Diagnostic, ExprId, Graph, HostFunction, Model, Op, UnaryOp};

use crate::constrained::{Constrained, symbols_in};
use crate::count::jumps_in;
use crate::crew::Crew;
use crate::diagnose::largest;
use crate::integrate::Past;
use crate::limit::{self, LIMITED, Limits};
use crate::linear::{LinearSolver, Pattern, solver};
use crate::signals::operands;
use crate::tape::{Direction, Inputs, Part, Slopes, Tape};
use crate::times::{Activity, during};

thread_local! {
    /// Scratch space of the tapes. Asking for it each time would make threads
    /// wait for each other in the allocator of some systems.
    static WORK: Cell<Vec<f64>> = const { Cell::new(Vec::new()) };
}

/// Everything expressions depend on except the symbols.
#[derive(Clone, Copy)]
pub(crate) struct Context<'a> {
    pub time: f64,
    pub parameters: &'a [f64],
    /// Truth of the conditions of a plan, held while a step is computed.
    pub fixed: &'a [f64],
    pub host: Option<Host<'a>>,
}

impl Context<'_> {
    pub fn run(&self, tape: &Tape, values: &[f64]) -> Vec<f64> {
        let run = |inputs: &Inputs, work: &mut _, results: &mut _| tape.run(inputs, work, results);
        during(Activity::Equations, || self.compute(values, run))
    }

    pub fn run_part(&self, part: &Part, values: &[f64]) -> Vec<f64> {
        let run =
            |inputs: &Inputs, work: &mut _, results: &mut _| part.run_alone(inputs, work, results);
        during(Activity::Equations, || self.compute(values, run))
    }

    pub fn derive(&self, slopes: &Slopes, values: &[f64]) -> Vec<f64> {
        self.compute(values, |inputs, work, results| slopes.run(inputs, work, results))
    }

    fn compute(
        &self,
        values: &[f64],
        run: impl FnOnce(&Inputs, &mut Vec<f64>, &mut Vec<f64>),
    ) -> Vec<f64> {
        let inputs = Inputs {
            time: self.time,
            symbols: values,
            parameters: self.parameters,
            fixed: self.fixed,
            host: self.host,
        };
        // A function of the host that runs a model finds the place empty.
        let (mut work, mut results) = (WORK.take(), Vec::new());
        run(&inputs, &mut work, &mut results);
        WORK.set(work);
        results
    }
}

/// An integrated symbol and its derivative.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Rate {
    pub symbol: usize,
    pub derivative: usize,
}

/// A contribution to an entry of the matrix: a slope times a power of the step
/// coefficient.
#[derive(Debug, Clone, Copy)]
struct Share {
    entry: usize,
    slope: usize,
    power: i32,
}

/// The immutable part.
pub(crate) struct Plan {
    pub system: Arc<System>,
    pub unknowns: Vec<SymbolId>,
    /// States; one whose derivative is a state too comes after it.
    pub states: Vec<Rate>,
    /// Every symbol whose derivative is known.
    pub rates: Vec<Rate>,
    /// Symbols whose error is controlled, and whether each is a state.
    pub controlled: Vec<(usize, bool)>,
    /// Typical size of each symbol, that of the variable for a derivative.
    pub sizes: Vec<f64>,
    /// Which derivative each symbol is.
    pub orders: Vec<i32>,
    /// Conditions and other values held during a step, as expressions of
    /// [`Plan::graph`].
    pub conditions: Vec<ExprId>,
    /// The graph of the system with the operands of operators and limits, if
    /// there are any.
    extended: Option<Graph>,
    /// What limits are computed from, in [`Plan::graph`].
    pub limit_roots: Vec<ExprId>,
    /// Computes the conditions.
    pub watch: Tape,
    pub residual: Tape,
    limits: Option<Limits>,
    slopes: Slopes,
    parts: Vec<Share>,
    pattern: Pattern,
    eliminated: Tape,
    eliminated_symbols: Vec<usize>,
    /// Input, delay and maximum of each delay, with conditions held.
    pub delays: Part,
    /// What is known and matters to them.
    pub known_to_delays: Vec<usize>,
    /// For each delay, how signals from outside act on its input.
    pub influences: Vec<Influence>,
    /// What can jump in each equation of the model, once somebody asks.
    jumps: OnceLock<Vec<(usize, ExprId)>>,
}

/// Factors for one plan, which change with the step size.
pub(crate) struct Factors {
    solver: Box<dyn LinearSolver>,
    /// Step coefficient for which they were computed.
    pub coefficient: Option<f64>,
    uses: usize,
    /// Iterations and factorisations made so far.
    pub work: (u64, u64),
    /// How often each unknown changed most in an iteration, if somebody asked.
    pub blame: Option<Vec<u64>>,
    /// Moves states onto the constraints, where states are not independent.
    pub projection: Option<Constrained>,
}

impl Factors {
    /// Lets a crew compute large lists of constraints. The factorisation stays on
    /// one thread: it takes a few hundredths of a run, and the order that keeps the
    /// factors small leaves a long feeder no branches to share out.
    pub fn share(&mut self, crew: &Arc<Crew>) {
        if let Some(projection) = &mut self.projection {
            projection.share(crew);
        }
    }

    /// Replaces a right-hand side by the solution.
    fn solve(&mut self, right: &mut [f64]) {
        during(Activity::Solution, || self.solver.solve(right));
    }
}

/// Newton's method did not converge.
#[derive(Debug, Clone, Default)]
pub(crate) struct Diverged {
    /// The unknowns that changed most in the last iteration.
    pub unknowns: Vec<SymbolId>,
    /// The equations with the largest errors.
    pub equations: Vec<usize>,
}

/// Everything in expressions that keeps its value until it jumps, unless it is
/// marked quiet: the conditions of conditionals, signs and whole numbers.
pub(crate) fn conditions(graph: &Graph, roots: &[ExprId]) -> Vec<ExprId> {
    let mut seen = HashSet::new();
    let mut listed = HashSet::new();
    let mut found = Vec::new();
    let mut pending: Vec<ExprId> = roots.iter().rev().copied().collect();
    while let Some(id) = pending.pop() {
        if !seen.insert(id) || is_quiet(graph, id) {
            continue;
        }
        if let Op::Select(condition, ..) = graph.op(id)
            && !is_quiet(graph, *condition)
            && listed.insert(*condition)
        {
            found.push(*condition);
        }
        if matches!(graph.op(id), Op::Unary(UnaryOp::Sign | UnaryOp::Floor | UnaryOp::Ceil, _))
            && listed.insert(id)
        {
            found.push(id);
        }
        pending.extend(graph.op(id).operands());
    }
    found
}

/// Whatever may jump unseen: what lies within quiet parts of the equations, and all
/// other conditions if there are such parts, because an unknown that jumps can be
/// needed only there.
pub(crate) fn quiet_conditions(model: &CompiledModel) -> Option<Tape> {
    let graph = model.graph();
    let all = graph.reachable(&model.residuals());
    let quiet: Vec<ExprId> = all.iter().copied().filter(|id| is_quiet(graph, *id)).collect();
    if quiet.is_empty() {
        return None;
    }
    let mut found: BTreeSet<ExprId> = conditions(graph, &model.residuals()).into_iter().collect();
    for id in all {
        if let Op::Select(condition, ..) = graph.op(id)
            && is_quiet(graph, *condition)
        {
            found.insert(*condition);
        }
    }
    for id in graph.reachable(&quiet) {
        match graph.op(id) {
            Op::Select(condition, ..) => {
                found.insert(*condition);
            }
            Op::Unary(UnaryOp::Sign | UnaryOp::Floor | UnaryOp::Ceil, _) => {
                found.insert(id);
            }
            _ => {}
        }
    }
    let roots: Vec<ExprId> = found.into_iter().collect();
    let (symbols, parameters) = (model.symbol_count(), model.adjustable().len());
    (!roots.is_empty()).then(|| Tape::new(graph, &roots, symbols, parameters, &[]))
}

/// Whether held values are still the same. One that is not a number stays so.
pub(crate) fn same_held(a: &[f64], b: &[f64]) -> bool {
    a.len() == b.len() && a.iter().zip(b).all(|(a, b)| a == b || (a.is_nan() && b.is_nan()))
}

pub(crate) fn is_quiet(graph: &Graph, id: ExprId) -> bool {
    matches!(graph.op(id), Op::Unary(UnaryOp::Quiet, _))
}

/// Derivatives of the equations by the unknowns.
struct Derivatives {
    /// For each unknown and each equation that contains it, the positions of
    /// slopes with the powers of the step coefficient.
    lists: Vec<BTreeMap<usize, Vec<(usize, i32)>>>,
    slopes: Slopes,
    /// For each symbol, how many derivatives lead from it to an unknown.
    powers: Vec<i32>,
}

impl Derivatives {
    fn new(
        graph: &mut Graph,
        system: &System,
        model: &Model,
        parameters: usize,
        held: &[ExprId],
    ) -> Result<Self, Diagnostic> {
        let symbols = system.symbol_count();
        let mut column = vec![usize::MAX; symbols];
        for (position, id) in system.unknowns().iter().enumerate() {
            column[id.index()] = position;
        }
        // For each state, the unknown at the end of its chain of derivatives.
        let mut derivative = vec![usize::MAX; symbols];
        for state in system.states() {
            derivative[state.symbol.index()] = state.derivative.index();
        }
        let resolve = |mut symbol: usize| {
            let mut power = 0;
            while derivative[symbol] != usize::MAX {
                symbol = derivative[symbol];
                power += 1;
            }
            (column[symbol], power)
        };

        let mut lists: Vec<BTreeMap<usize, Vec<(usize, i32)>>> =
            vec![BTreeMap::new(); system.unknowns().len()];
        let counts = |symbol: usize| resolve(symbol).0 != usize::MAX;
        let (rows, hosts) = (system.equations(), &model.hosts);
        let (slopes, pairs) = Slopes::new(graph, rows, hosts, counts, (symbols, parameters), held)?;
        for (position, (row, symbol)) in pairs.into_iter().enumerate() {
            let (column, power) = resolve(symbol);
            lists[column].entry(row).or_default().push((position, power));
        }
        let powers = (0..symbols).map(|symbol| resolve(symbol).1).collect();
        Ok(Self { lists, slopes, powers })
    }
}

/// How the input of a delay depends on signals from outside the equations, such
/// as other delayed ones.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Influence {
    Nothing,
    /// Only through variables that are integrated, so that it is smoother than
    /// these signals.
    Integrated,
    /// It can jump together with them.
    Direct,
}

/// Finds the influence of signals from outside on what is delayed.
fn influences(system: &System, runtime: &Runtime) -> Vec<Influence> {
    let roots: Vec<ExprId> = runtime.delays.iter().map(|delay| delay.input).collect();
    if roots.is_empty() {
        return Vec::new();
    }
    let count = system.symbol_count();
    let mut unknown = vec![false; count];
    system.unknowns().iter().for_each(|id| unknown[id.index()] = true);
    let mut rows: Vec<Vec<usize>> =
        system.equations().iter().map(|row| symbols_in(system.graph(), *row)).collect();
    for (id, definition) in system.eliminated() {
        unknown[id.index()] = true;
        let mut row = symbols_in(system.graph(), *definition);
        row.push(id.index());
        rows.push(row);
    }
    let mut users = vec![Vec::new(); count];
    for (row, symbols) in rows.iter().enumerate() {
        for k in symbols {
            users[*k].push(row);
        }
    }
    let mut integral = vec![None; count];
    for state in system.states() {
        integral[state.derivative.index()] = Some(state.symbol.index());
    }
    // Everything reached from outside, with or without passing integrals.
    let spread = |integrate: bool| {
        let outside = |k: usize| system.symbol(system.symbol_at(k)).kind == SymbolKind::External;
        let mut reached: Vec<bool> = (0..count).map(outside).collect();
        let mut pending: Vec<usize> = (0..count).filter(|k| reached[*k]).collect();
        let mut visited = vec![false; rows.len()];
        while let Some(symbol) = pending.pop() {
            let mut reach = |k: usize| {
                if !std::mem::replace(&mut reached[k], true) {
                    pending.push(k);
                }
            };
            if integrate {
                integral[symbol].into_iter().for_each(&mut reach);
            }
            for &row in &users[symbol] {
                if !std::mem::replace(&mut visited[row], true) {
                    rows[row].iter().filter(|k| unknown[**k]).for_each(|k| reach(*k));
                }
            }
        }
        reached
    };
    let (direct, any) = (spread(false), spread(true));
    let (graph, roots) = system.express(&roots);
    let influence = |root: &ExprId| {
        let symbols = symbols_in(&graph, *root);
        if symbols.iter().any(|k| direct[*k]) {
            Influence::Direct
        } else if symbols.iter().any(|k| any[*k]) {
            Influence::Integrated
        } else {
            Influence::Nothing
        }
    };
    roots.iter().map(influence).collect()
}

/// What keeps its value during a step. An event must find what it reads as it was
/// just before, so replaced unknowns that events `read` may not jump by
/// themselves either. Nor may those with a derivative: the equations may only
/// contain that, which does not tell of a jump, and states have to follow it.
fn held(
    graph: &Graph,
    system: &System,
    operands: &[ExprId],
    read: &BTreeSet<usize>,
) -> Vec<ExprId> {
    let matters = |id| read.contains(&SymbolId::index(id)) || system.derivative(id).is_some();
    let seen = system.eliminated().iter().filter(|(id, _)| matters(*id));
    let equations = system.equations().iter().chain(system.constraints());
    let all = equations.chain(operands).chain(seen.map(|(_, definition)| definition));
    conditions(graph, &all.copied().collect::<Vec<_>>())
}

/// How many iterations may refine a solution. They start close to the goal. With
/// ten of them, solutions far from it count as refined as well: a network with 14
/// buses then takes twice as many steps, and voltages are off by 400 times the
/// tolerance.
const REFINEMENTS: usize = 4;

/// The largest last step of an iteration, relative to the weights. That of a good
/// iteration is far smaller.
const TRUSTED: f64 = 1e3;

/// No quantity in SI units is this large, so an iteration that gets there is lost.
const RUNAWAY: f64 = 1e100;

/// The last change of a refined solution, relative to the tolerance. The next
/// one would be several times smaller.
const CLOSE: f64 = 0.05;

impl Plan {
    pub fn new(
        system: &Arc<System>,
        model: &Model,
        parameters: usize,
        runtime: &Runtime,
        read: &BTreeSet<usize>,
    ) -> Result<(Self, Factors), Diagnostic> {
        let delays: Vec<ExprId> =
            runtime.delays.iter().flat_map(|d| [d.input, d.delay, d.maximum]).collect();
        // Operands of operators may depend on conditions of replaced unknowns.
        let operands = operands(runtime);
        let limits = limit::roots(runtime);
        let (mut graph, expressed) = if operands.is_empty() && limits.is_empty() {
            (system.graph().clone(), Vec::new())
        } else {
            system.express(&[&operands[..], &delays[..], &limits[..]].concat())
        };
        let (operands, delays) = expressed.split_at(operands.len());
        let (delays, limits) = delays.split_at(delays.len() - limits.len());
        let extended = (!expressed.is_empty()).then(|| graph.clone());
        let symbols = system.symbol_count();
        let held = held(&graph, system, operands, read);
        let unknowns = system.unknowns().to_vec();

        let Derivatives { lists, slopes, powers } =
            Derivatives::new(&mut graph, system, model, parameters, &held)?;
        let mut parts = Vec::new();
        for (entry, list) in lists.iter().flat_map(BTreeMap::values).enumerate() {
            parts.extend(list.iter().map(|&(slope, power)| Share { entry, slope, power }));
        }
        let shape: Vec<Vec<usize>> = lists.iter().map(|l| l.keys().copied().collect()).collect();
        let pattern = Pattern::new(&shape);
        let solver = solver(pattern.clone()).map_err(|singular| {
            let name = system.name(unknowns[singular.column]);
            Diagnostic::error("too-few-equations", format!("no equation determines `{name}`"))
        })?;

        let mut states: Vec<(i32, Rate)> = system
            .states()
            .iter()
            .map(|state| {
                let rate =
                    Rate { symbol: state.symbol.index(), derivative: state.derivative.index() };
                (powers[rate.symbol], rate)
            })
            .collect();
        states.sort_by_key(|(power, _)| *power);
        let states: Vec<Rate> = states.into_iter().map(|(_, rate)| rate).collect();

        let info = |index: usize| system.symbol(system.symbol_at(index));
        let sizes: Vec<f64> = (0..symbols)
            .map(|s| model.variables[info(s).variable.index()].nominal.unwrap_or(1.0))
            .collect();
        let orders = (0..symbols).map(|s| i32::try_from(info(s).order).unwrap_or(0)).collect();
        let (eliminated_symbols, definitions): (Vec<usize>, Vec<ExprId>) =
            system.eliminated().iter().map(|(id, value)| (id.index(), *value)).unzip();
        let mut known = vec![false; symbols];
        let chosen = unknowns.iter().map(|id| id.index());
        for symbol in chosen.chain(states.iter().map(|s| s.symbol)) {
            known[symbol] = true;
        }
        let rates = (0..symbols)
            .filter(|s| known[*s])
            .filter_map(|symbol| {
                let derivative = system.derivative(system.symbol_at(symbol))?.index();
                known[derivative].then_some(Rate { symbol, derivative })
            })
            .collect();
        let mut controlled: Vec<_> = states.iter().map(|s| (s.symbol, true)).collect();
        for id in &unknowns {
            let symbol = system.symbol(*id);
            if symbol.order == 0 && symbol.kind == SymbolKind::Unknown {
                controlled.push((id.index(), false));
            }
        }
        let projection = if system.constraints().is_empty() {
            None
        } else {
            let columns = states.iter().map(|s| (s.symbol, sizes[s.symbol])).collect();
            let counts = (symbols, parameters);
            let rows = system.constraints();
            Some(Constrained::new(&mut graph, rows, columns, &model.hosts, counts, &held)?)
        };
        let delays = Tape::new(&graph, delays, symbols, parameters, &held).narrow();
        let plan = Self {
            system: Arc::clone(system),
            states,
            rates,
            controlled,
            sizes,
            orders,
            watch: Tape::new(&graph, &held, symbols, parameters, &[]),
            residual: Tape::new(&graph, system.equations(), symbols, parameters, &held),
            slopes,
            parts,
            pattern,
            limits: Limits::new(&graph, runtime, limits, (symbols, parameters), &held),
            known_to_delays: (0..symbols).filter(|k| known[*k] && delays.reads(*k)).collect(),
            delays,
            eliminated: Tape::new(&graph, &definitions, symbols, parameters, &held),
            eliminated_symbols,
            unknowns,
            influences: influences(system, runtime),
            conditions: held,
            extended,
            limit_roots: limits.to_vec(),
            jumps: OnceLock::new(),
        };
        Ok((
            plan,
            Factors { solver, coefficient: None, uses: 0, work: (0, 0), blame: None, projection },
        ))
    }

    /// Runs the equations, their derivatives and all other expressions as native
    /// code where possible.
    pub fn accelerate(&mut self, accelerator: &dyn Accelerator, account: &mut Acceleration) {
        self.delays.accelerate(accelerator, account);
        let tapes = [&mut self.watch, &mut self.residual, &mut self.eliminated];
        let slopes = match &mut self.slopes {
            Slopes::Listed(tape) => Some(tape),
            Slopes::Swept(_) => None,
        };
        for tape in tapes.into_iter().chain(slopes) {
            tape.accelerate(accelerator, account);
        }
    }

    /// Lets a crew compute large lists of expressions.
    pub fn share(&mut self, crew: &Arc<Crew>) {
        let tapes = [&mut self.watch, &mut self.residual, &mut self.eliminated];
        let slopes = match &mut self.slopes {
            Slopes::Listed(tape) => Some(tape),
            Slopes::Swept(_) => None,
        };
        tapes.into_iter().chain(slopes).for_each(|tape| tape.share(crew));
    }

    /// Every symbol that is solved for or integrated.
    pub fn known(&self) -> impl Iterator<Item = usize> + '_ {
        self.unknowns.iter().map(|id| id.index()).chain(self.states.iter().map(|s| s.symbol))
    }

    /// Computes the unknowns that were replaced by expressions. Conditions that
    /// are not held are evaluated anew.
    pub fn complete(&self, context: &Context, values: &mut [f64]) {
        let results = context.run(&self.eliminated, values);
        for (symbol, value) in self.eliminated_symbols.iter().zip(results) {
            values[*symbol] = value;
        }
    }

    /// The entries of the matrix.
    fn matrix(&self, context: &Context, values: &[f64], coefficient: f64) -> Vec<f64> {
        let slopes = context.derive(&self.slopes, values);
        let mut matrix = vec![0.0; self.pattern.entries()];
        for part in &self.parts {
            let weight = if part.power == 0 { 1.0 } else { coefficient.powi(part.power) };
            // A state that does not move contributes nothing, whatever its slope.
            if weight != 0.0 {
                matrix[part.entry] += slopes[part.slope] * weight;
            }
        }
        matrix
    }

    pub fn factor(
        &self,
        context: &Context,
        values: &[f64],
        coefficient: f64,
        factors: &mut Factors,
    ) -> Result<(), Diverged> {
        let matrix = during(Activity::Slopes, || self.matrix(context, values, coefficient));
        factors.coefficient = None;
        factors.work.1 += 1;
        let factored = during(Activity::Factorisation, || factors.solver.factor(&matrix));
        factored.map_err(|singular| Diverged {
            unknowns: vec![self.unknowns[singular.column]],
            equations: Vec::new(),
        })?;
        factors.coefficient = Some(coefficient);
        factors.uses = 0;
        Ok(())
    }

    /// Solves for the slopes of the unknowns at a solution. Those of states are
    /// their offset plus the coefficient times that of their derivative; those
    /// of time, parameters and all other symbols are given. The matrix must
    /// have been factored for the solution and the coefficient.
    #[allow(clippy::too_many_arguments)]
    pub fn solve_slopes(
        &self,
        context: &Context,
        values: &[f64],
        slopes: &mut [f64],
        outside: (f64, &[f64]),
        (coefficient, offsets): (f64, &[f64]),
        hosts: &[HostFunction],
        factors: &mut Factors,
    ) -> Result<(), Diverged> {
        self.unknowns.iter().for_each(|id| slopes[id.index()] = 0.0);
        self.follow(slopes, coefficient, offsets);
        let (time, parameters) = outside;
        let direction = Direction { time, symbols: slopes, parameters };
        let mut change = context.slopes(&self.residual, values, &direction, hosts);
        factors.solve(&mut change);
        if !change.iter().all(|slope| slope.is_finite()) {
            let unknowns = largest(change).into_iter().map(|k| self.unknowns[k]).collect();
            return Err(Diverged { unknowns, equations: Vec::new() });
        }
        for (id, change) in self.unknowns.iter().zip(&change) {
            slopes[id.index()] = -change;
        }
        self.follow(slopes, coefficient, offsets);
        self.complete_slopes(context, values, slopes, outside, hosts);
        Ok(())
    }

    /// Computes the slopes of the unknowns that were replaced by expressions.
    pub fn complete_slopes(
        &self,
        context: &Context,
        values: &[f64],
        slopes: &mut [f64],
        (time, parameters): (f64, &[f64]),
        hosts: &[HostFunction],
    ) {
        let direction = Direction { time, symbols: slopes, parameters };
        let results = context.slopes(&self.eliminated, values, &direction, hosts);
        for (symbol, slope) in self.eliminated_symbols.iter().zip(results) {
            slopes[*symbol] = slope;
        }
    }

    /// Computes the states from their derivatives.
    fn follow(&self, values: &mut [f64], coefficient: f64, offsets: &[f64]) {
        for (state, offset) in self.states.iter().zip(offsets) {
            values[state.symbol] = offset + coefficient * values[state.derivative];
        }
    }

    /// Goes from a solution to that with another coefficient and other offsets.
    /// The factors belong to the `former` coefficient. Returns `None` if there
    /// is nothing but states, or it is not possible.
    pub fn refine(
        &self,
        context: &Context,
        (values, before): (&[f64], &Past),
        (former, coefficient, offsets): (f64, f64, &[f64]),
        weights: impl Fn(usize, f64) -> f64,
        factors: &mut Factors,
    ) -> Option<Vec<f64>> {
        if self.states.is_empty() || self.controlled.iter().all(|(_, state)| *state) {
            return None;
        }
        let mut moved = values.to_vec();
        for id in &self.unknowns {
            // Its known error is often that of the step before.
            moved[id.index()] += before.refined[id.index()] - before.values[id.index()];
        }
        self.follow(&mut moved, coefficient, offsets);
        // Between what suits stiff parts and what suits the others.
        let damping = 2.0 / (1.0 + coefficient / former);
        for _ in 0..REFINEMENTS {
            let mut change = context.run(&self.residual, &moved);
            factors.solve(&mut change);
            if !change.iter().all(|change| change.is_finite()) {
                return None;
            }
            let mut most = 0.0_f64;
            for (id, change) in self.unknowns.iter().zip(&change) {
                let value = &mut moved[id.index()];
                *value -= damping * change;
                most = most.max(change.abs() / weights(id.index(), *value));
            }
            self.follow(&mut moved, coefficient, offsets);
            if most <= CLOSE {
                return Some(moved);
            }
        }
        None
    }

    /// Whatever can jump within a step, since the solver neither holds it nor looks for
    /// the moment: what is marked quiet, and what only decides about variables that
    /// nothing else needs. In the graph of [`Plan::graph`].
    pub fn passed_conditions(&self) -> Vec<ExprId> {
        let graph = self.graph();
        let definitions = self.system.eliminated().iter().map(|(_, definition)| *definition);
        let roots: Vec<ExprId> =
            self.system.equations().iter().copied().chain(definitions).collect();
        let mut found = jumps_in(graph, &roots);
        found.retain(|own| !self.conditions.contains(own));
        found
    }

    /// Which of the [residuals](CompiledModel::residuals) contain something that can
    /// jump, given in the graph of [`Plan::graph`].
    pub fn rows_with(&self, model: &CompiledModel, jump: ExprId) -> Vec<usize> {
        let list = self.jumps.get_or_init(|| {
            let own = model.graph();
            let rows = model.residuals().into_iter().enumerate();
            let list: Vec<(usize, ExprId)> = rows
                .flat_map(|(row, root)| jumps_in(own, &[root]).into_iter().map(move |id| (row, id)))
                .collect();
            let roots: Vec<ExprId> = list.iter().map(|own| own.1).collect();
            // A copy keeps the numbers of what it has already.
            let mut graph = self.graph().clone();
            let found = self.system.express_in(&mut graph, &roots);
            list.iter().map(|own| own.0).zip(found).collect()
        });
        let mut rows: Vec<usize> =
            list.iter().filter(|own| own.1 == jump).map(|own| own.0).collect();
        rows.dedup();
        rows
    }

    /// The graph in which the conditions are expressed. Another copy of the
    /// graph of the system can use the same numbers for other expressions.
    pub fn graph(&self) -> &Graph {
        self.extended.as_ref().unwrap_or_else(|| self.system.graph())
    }

    /// The part of an iteration that limits of the model allow, unless it is
    /// the whole.
    fn allowed(
        &self,
        context: &Context,
        values: &[f64],
        change: &[f64],
        (coefficient, offsets): (f64, &[f64]),
    ) -> Option<f64> {
        let limits = self.limits.as_ref()?;
        if !change.iter().all(|change| change.is_finite()) {
            return None;
        }
        let mut proposed = values.to_vec();
        for (id, change) in self.unknowns.iter().zip(change) {
            proposed[id.index()] -= change;
        }
        self.follow(&mut proposed, coefficient, offsets);
        let part = limits.part(context, values, &proposed);
        (part < 1.0).then_some(part)
    }

    /// Whether a step is no larger than the one that the last digits of the
    /// values cause, apart from `tolerance` of the weights. No iteration comes
    /// closer then. A current near zero through a small resistance between large
    /// voltages is an example.
    fn is_rounding(
        &self,
        context: &Context,
        (values, change): (&[f64], &[f64]),
        weights: &impl Fn(usize, f64) -> f64,
        tolerance: f64,
        factors: &mut Factors,
    ) -> bool {
        let exact = context.run(&self.residual, values);
        let mut reach = |part| self.reach(context, (values, &exact), part, factors);
        let (Some(near), Some(far)) = (reach(4.0 * f64::EPSILON), reach(4096.0 * f64::EPSILON))
        else {
            return false;
        };
        let mut steps = self.unknowns.iter().zip(change).zip(near.iter().zip(&far));
        steps.all(|((id, change), (near, far))| {
            // Rounding grows with the change of the values. What does not is a
            // jump, such as that of a condition whose limit is just reached.
            let rounding = if *near <= far / 16.0 { *near } else { 0.0 };
            change.abs() <= tolerance * weights(id.index(), values[id.index()]) + rounding
        })
    }

    /// The largest steps that small changes of all values cause, relative to
    /// their size, or `None` if the equations cannot be evaluated there.
    fn reach(
        &self,
        context: &Context,
        (values, exact): (&[f64], &[f64]),
        part: f64,
        factors: &mut Factors,
    ) -> Option<Vec<f64>> {
        let mut reach = vec![0.0_f64; exact.len()];
        for pattern in 0..4_usize {
            // Signs without a relation between neighbours.
            let up = |k: usize| (k.wrapping_mul(0x9e37_79b9) >> (8 + pattern)) & 1 == 0;
            let moved = values.iter().enumerate();
            let moved = moved.map(|(k, value)| value * (1.0 + if up(k) { part } else { -part }));
            let moved: Vec<f64> = moved.collect();
            let mut error = context.run(&self.residual, &moved);
            error.iter_mut().zip(exact).for_each(|(error, exact)| *error -= exact);
            if !error.iter().all(|error| error.is_finite()) {
                return None;
            }
            factors.solve(&mut error);
            for (reach, error) in reach.iter_mut().zip(&error) {
                *reach = reach.max(error.abs());
            }
        }
        Some(reach)
    }

    /// What is left of the errors of equations without those that rounding
    /// explains. The error of an unknown can still be large then, if it matters
    /// little to the equations, as the slope of the voltage at a small
    /// capacitance.
    fn beyond_rounding(
        &self,
        context: &Context,
        values: &[f64],
        coefficient: f64,
        errors: &[f64],
    ) -> Vec<f64> {
        let slopes = context.derive(&self.slopes, values);
        let mut terms = vec![0.0_f64; errors.len()];
        // What is left of an equation without its variables, such as a constant.
        let mut rest: Vec<f64> = errors.iter().map(|error| -error).collect();
        let states: HashMap<usize, usize> =
            self.states.iter().map(|state| (state.derivative, state.symbol)).collect();
        for part in &self.parts {
            // A state is not solved for, but its value is rounded too.
            let (row, column) = self.pattern.place(part.entry);
            let own = self.unknowns[column].index();
            let (mut symbol, mut order) = (Some(own), part.power);
            while let (Some(own), true) = (symbol, order > 0) {
                symbol = states.get(&own).copied();
                order -= 1;
            }
            let term = symbol.map_or(0.0, |own| slopes[part.slope] * values[own]);
            terms[row] += term.abs();
            rest[row] += term;
            if part.power != 0 && coefficient != 0.0 {
                let weight = coefficient.powi(part.power);
                terms[row] += (slopes[part.slope] * weight * values[own]).abs();
            }
        }
        terms.iter_mut().zip(rest).for_each(|(term, rest)| *term += rest.abs());
        // Inside an equation, there can be larger numbers than its terms.
        let allowed = |term: f64| 64.0 * f64::EPSILON * term;
        let left =
            |(error, term): (&f64, f64)| if error.abs() <= allowed(term) { 0.0 } else { *error };
        errors.iter().zip(terms).map(left).collect()
    }

    /// Solves for the unknowns by Newton's method. Each state is its offset
    /// plus the coefficient times its derivative. `weights` gives the size of
    /// change that is still acceptable for each unknown.
    pub fn solve(
        &self,
        context: &Context,
        values: &mut [f64],
        (coefficient, offsets): (f64, &[f64]),
        weights: impl Fn(usize, f64) -> f64,
        (limit, tolerance): (usize, f64),
        factors: &mut Factors,
    ) -> Result<(), Diverged> {
        let mut fresh = false;
        let mut stalled = false;
        if factors.coefficient != Some(coefficient) || factors.uses > 20 {
            self.factor(context, values, coefficient, factors)?;
            fresh = true;
        }
        factors.uses += 1;
        self.follow(values, coefficient, offsets);
        let mut before = f64::INFINITY;
        let mut change = Vec::new();
        let (mut iteration, mut limited) = (0, 0);
        while iteration < limit {
            factors.work.0 += 1;
            change = context.run(&self.residual, values);
            if !change.iter().all(|error| error.is_finite()) {
                break;
            }
            if change.iter().all(|error| *error == 0.0) {
                return Ok(());
            }
            if stalled {
                // An equation between tiny values can miss them by more than
                // their rounding, which still means nothing to the unknowns.
                let mut left = self.beyond_rounding(context, values, coefficient, &change);
                factors.solve(&mut left);
                let mut left = self.unknowns.iter().zip(&left);
                if left.all(|(id, change)| {
                    change.abs() <= tolerance * weights(id.index(), values[id.index()])
                }) {
                    return Ok(());
                }
            }
            factors.solve(&mut change);
            if let Some(part) = self.allowed(context, values, &change, (coefficient, offsets)) {
                limited += 1;
                if limited > LIMITED {
                    break;
                }
                for (id, change) in self.unknowns.iter().zip(&change) {
                    values[id.index()] -= part * change;
                }
                self.follow(values, coefficient, offsets);
                self.factor(context, values, coefficient, factors)?;
                (before, iteration, fresh) = (f64::INFINITY, 0, true);
                continue;
            }
            let (mut size, mut worst) = (0.0_f64, 0);
            for (k, (id, change)) in self.unknowns.iter().zip(&change).enumerate() {
                let value = &mut values[id.index()];
                *value -= change;
                let own = change.abs() / weights(id.index(), *value);
                if own > size {
                    (size, worst) = (own, k);
                }
            }
            if let Some(count) = factors.blame.as_mut().and_then(|blame| blame.get_mut(worst)) {
                *count += u64::from(size > 0.0);
            }
            self.follow(values, coefficient, offsets);
            // Beside numbers that ran away, all others would pass as rounding.
            let away = |id: &SymbolId| values[id.index()].abs() > RUNAWAY;
            if !size.is_finite() || self.unknowns.iter().any(away) {
                break;
            }
            let rate = size / before;
            // After the first step nothing is known about the rate, except
            // that a fresh matrix is exact for linear equations.
            let expected = if iteration == 0 {
                if fresh { size * size.min(1.0) } else { size }
            } else {
                size * (rate / (1.0 - rate.min(0.99))).min(1.0)
            };
            // A rate says nothing about the rest if the step before had run away.
            if (expected <= tolerance && size <= TRUSTED) || size <= 1e-3 * tolerance {
                return Ok(());
            }
            let stuck = iteration >= 2 && fresh && rate > 0.5;
            if stuck && self.is_rounding(context, (values, &change), &weights, tolerance, factors) {
                return Ok(());
            }
            before = size;
            stalled = rate > 0.2;
            if (iteration == 0 && !fresh) || rate > 0.2 {
                self.factor(context, values, coefficient, factors)?;
                fresh = true;
            }
            iteration += 1;
        }
        let errors = context.run(&self.residual, values);
        let relative = self.unknowns.iter().zip(&change);
        let relative = relative.map(|(id, c)| c / weights(id.index(), values[id.index()]));
        Err(Diverged {
            unknowns: largest(relative).into_iter().map(|k| self.unknowns[k]).collect(),
            equations: largest(errors),
        })
    }
}
