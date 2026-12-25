//! Explains why a model does not start as wanted.
//!
//! The simulator solves equations from which it has removed whatever only
//! passes a value on. An explanation needs those too, so this works on the
//! equations as the model has them. Where a constraint keeps some states from
//! being independent, their time derivatives count as well: two masses on one
//! shaft cannot start with different speeds.
//!
//! First come the values closest to all equations. If they cannot all hold,
//! those that pull against each other there are the cause. Otherwise the same
//! is done for the initial values of high priority, with equations that do not
//! give way. `least` has the mathematics.

mod least;

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::sync::Arc;

use rustscape_compile::{SymbolId, SymbolKind, System};
use rustscape_ir::{BinaryOp, Diagnostic, Equation, ExprId, Graph, Model, Origin, Priority};
use rustscape_units::Temperature;

use crate::constrained::{symbols_in, variable};
use crate::plan::Context;
use crate::simulator::{Outcome, Simulator};
use crate::start::{OperatingPoint, Start};
use least::{Closest, Column, Least};

/// Constraints on more than the second derivative do not come from the usual
/// parts, and each order makes the search larger.
const ORDERS: u32 = 3;

/// How little the equations give way compared with initial values, step by step.
const STIFF: [f64; 4] = [1e-2, 1e-4, 1e-6, 1e-8];

/// How far from the initial values the searches for a solution begin, in
/// typical sizes. One place is not enough if the errors have several minima.
const BEGINS: [f64; 7] = [0.0, 1.0, -1.0, 10.0, -10.0, 100.0, -100.0];

/// What part of an initial value is nothing: the equations give way a little, so
/// that a closest value of zero is not exactly zero.
const NOTHING: f64 = 1e-7;

/// How many equations or values a message shows.
const SHOWN: usize = 12;

/// What keeps a model from starting as wanted.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StartProblem {
    /// Initial values of high priority that do not fit the equations or each
    /// other. The run starts anyway, from the closest values.
    Targets,
    /// Equations, initial equations and bounds that cannot all hold.
    Equations,
    /// An equation has no value where the search begins, such as the logarithm
    /// of zero.
    Undefined,
    /// There is a solution, but the search does not reach it.
    Search,
    /// What the message says, such as a violated assertion or a wrong number of
    /// equations.
    Other,
}

/// An initial value that was not reached. Values are in SI units.
#[derive(Debug, Clone, PartialEq)]
pub struct MissedTarget {
    /// The variable.
    pub name: String,
    /// The value it should start from.
    pub wanted: f64,
    /// The value closest to all that belong together.
    pub closest: f64,
    /// Where the variable was declared.
    pub origin: Origin,
}

/// An equation that takes part in a problem.
#[derive(Debug, Clone, PartialEq)]
pub struct LinkingEquation {
    /// The component it belongs to; the name of the model for the outermost.
    pub owner: String,
    /// The equation, or `None` if it is too long to be useful.
    pub text: Option<String>,
    /// Whether it holds only at the start.
    pub initial: bool,
    /// Whether it takes part through its time derivative.
    pub differentiated: bool,
    /// Where it was written.
    pub origin: Origin,
}

/// One reason, with everything that belongs to it.
#[derive(Debug, Clone, PartialEq)]
pub struct StartCause {
    /// What kind of problem it is.
    pub problem: StartProblem,
    /// The initial values that contradict each other or the equations.
    pub targets: Vec<MissedTarget>,
    /// The equations that link them, or that cannot hold.
    pub equations: Vec<LinkingEquation>,
    /// Variables that would have to leave their bounds.
    pub limited: Vec<String>,
    /// Variables with values that help to understand it, in SI units.
    pub values: Vec<(String, f64)>,
    /// All of this as a message.
    pub message: Diagnostic,
}

impl StartCause {
    fn other(message: Diagnostic) -> Self {
        Self {
            problem: StartProblem::Other,
            targets: Vec::new(),
            equations: Vec::new(),
            limited: Vec::new(),
            values: Vec::new(),
            message,
        }
    }
}

/// What a row stands for.
#[derive(Debug, Clone)]
enum Source {
    /// An equation of the model.
    Equation(usize),
    /// An initial equation of the model.
    Initial(usize),
    /// A rule for the start of a symbol, such as the first value of an integral.
    Rule(String, SymbolId, Origin),
    /// The compiler added it.
    Internal,
}

struct Row {
    root: ExprId,
    source: Source,
    order: u32,
}

/// The equations of the start as the model has them.
struct Whole {
    graph: Graph,
    rows: Vec<Row>,
    columns: Vec<Column>,
    /// Number of symbols, with derivatives that only appear here.
    symbols: usize,
    /// Initial values of high priority, by column.
    targets: Vec<(usize, SymbolId, f64)>,
}

impl Whole {
    /// The equations, without those that were differentiated, that each symbol
    /// is in.
    fn users(&self) -> BTreeMap<usize, Vec<usize>> {
        let mut users: BTreeMap<usize, Vec<usize>> = BTreeMap::new();
        for (k, row) in self.rows.iter().enumerate().filter(|(_, row)| row.order == 0) {
            for symbol in symbols_in(&self.graph, row.root) {
                users.entry(symbol).or_default().push(k);
            }
        }
        users
    }
}

fn listed(names: &[String]) -> String {
    match names {
        [] => String::new(),
        [only] => only.clone(),
        [first @ .., last] => format!("{} and {last}", first.join(", ")),
    }
}

/// The values of a search with places for new symbols.
fn extended(values: &[f64], symbols: usize) -> Vec<f64> {
    let mut values = values.to_vec();
    values.resize(symbols, 0.0);
    values
}

/// Moves all unknowns by different parts of their typical sizes, times `far`.
fn elsewhere(values: &[f64], columns: &[Column], far: f64) -> Vec<f64> {
    let mut moved = values.to_vec();
    let mut part = 0.0_f64;
    for column in columns {
        part = (part + 0.618_033_988_749_894_9).fract();
        let value = moved[column.symbol] + far * column.size * (0.1 + 0.4 * part);
        moved[column.symbol] = value.max(column.bounds.0).min(column.bounds.1);
    }
    moved
}

impl Simulator {
    /// Starts a run like [`start`](Self::start) and explains why it does not
    /// begin as wanted. Without a cause, it does.
    ///
    /// The run has started afterwards unless a cause prevents it.
    pub fn explain_start(&mut self, start: &Start) -> Vec<StartCause> {
        let (errors, approximate) = match self.start(start) {
            Ok(()) => {
                let messages = self.warnings().iter();
                let own = messages.filter(|m| m.code.as_deref() == Some("approximate-start"));
                (Vec::new(), own.cloned().collect::<Vec<_>>())
            }
            Err(errors) => (errors, Vec::new()),
        };
        if errors.is_empty() && approximate.is_empty() {
            return Vec::new();
        }
        let searched = |message: &Diagnostic| {
            matches!(
                message.code.as_deref(),
                Some("no-start" | "no-solution" | "approximate-start")
            )
        };
        let messages = [errors, approximate].concat();
        if !messages.iter().any(searched) {
            return messages.into_iter().map(StartCause::other).collect();
        }
        if !self.state.started {
            let text = "an equation has no value, whatever the model starts from";
            let undefined = Diagnostic::error("undefined-value", text);
            if let Some(message) = self.certain_reason(&undefined) {
                let problem = StartProblem::Undefined;
                return vec![StartCause { problem, ..StartCause::other(message) }];
            }
        }
        // Two variables with the same value need no derivative in the reduced
        // equations, but they do in those of the model.
        for extra in 0..2 {
            if let Ok(causes) = self.search_causes(start, extra)
                && !causes.is_empty()
            {
                return causes;
            }
        }
        messages.into_iter().map(StartCause::other).collect()
    }

    fn search_causes(&self, start: &Start, extra: u32) -> Outcome<Vec<StartCause>> {
        let (Some(system), Some(_)) = (&self.state.system, &self.state.mode) else {
            return Ok(Vec::new());
        };
        let whole = self.whole_start(system, start, extra)?;
        let mut graph = whole.graph.clone();
        let hosts = &self.model.model().hosts;
        let counts = (whole.symbols, self.state.parameters.len());
        let roots: Vec<ExprId> = whole.rows.iter().map(|row| row.root).collect();
        let first = extended(&self.state.values, whole.symbols);
        let least = Least::new(&mut graph, &roots, whole.columns.clone(), hosts, counts);
        let Some(mut least) = least.map_err(|error| vec![error])? else { return Ok(Vec::new()) };

        let context = Context { fixed: &[], ..self.context() };
        let even = vec![1.0; roots.len()];
        let mut found: Option<Closest> = None;
        for far in BEGINS {
            let begin = elsewhere(&first, &whole.columns, far);
            let Some(closest) = least.solve(&context, begin, &even) else { continue };
            let size = |closest: &Closest| closest.errors.iter().map(|e| e * e).sum::<f64>();
            if found.as_ref().is_none_or(|best| size(&closest) < size(best)) {
                found = Some(closest);
            }
            if found.as_ref().is_some_and(|best| best.holds(roots.len())) {
                break;
            }
        }
        let Some(closest) = found.filter(|closest| closest.holds(roots.len())) else {
            let undefined = self.undefined(&whole, &context, &first, system);
            if !undefined.is_empty() {
                return Ok(undefined);
            }
            // The message speaks about the initial values of the model.
            let closest = least.solve(&context, first, &even);
            return Ok(
                closest.map_or_else(Vec::new, |closest| self.conflicts(&whole, &closest, system))
            );
        };
        if whole.targets.is_empty() {
            return Ok(self.unreached(&whole, &first, &closest, system));
        }
        let causes = self.missed(&whole, &context, closest.values.clone(), system)?;
        Ok(if causes.is_empty() && !self.state.started {
            self.unreached(&whole, &first, &closest, system)
        } else {
            causes
        })
    }

    /// Collects everything that must hold at the start.
    fn whole_start(&self, system: &Arc<System>, start: &Start, extra: u32) -> Outcome<Whole> {
        let mode = self.state.mode.as_ref().expect("checked before");
        let runtime = self.model.runtime();
        let (mut graph, own) = self.model.equations(mode);
        let mut rows: Vec<Row> = own
            .into_iter()
            .zip(self.model.sources(mode))
            .map(|(root, equation)| {
                let source = equation.map_or(Source::Internal, Source::Equation);
                Row { root, source, order: 0 }
            })
            .collect();
        let import = |graph: &mut Graph, root: ExprId| {
            graph.rewrite_from(self.model.graph(), &[root], |_, _, _| None)[0]
        };
        if *start == Start::Targets {
            for (root, index) in &runtime.initial_equations {
                let root = import(&mut graph, *root);
                rows.push(Row { root, source: Source::Initial(*index), order: 0 });
            }
        }
        for integral in &runtime.integrals {
            let starts = match start {
                Start::Targets => true,
                Start::Steady => integral.moving || integral.anchored,
                Start::From(_) => integral.moving,
            };
            if starts {
                let initial = import(&mut graph, integral.initial);
                let own = variable(&mut graph, integral.output.index());
                let root = graph.binary(BinaryOp::Subtract, own, initial);
                let text = "starts from its initial value".to_owned();
                let source = Source::Rule(text, integral.output, integral.origin.clone());
                rows.push(Row { root, source, order: 0 });
            }
        }
        if *start == Start::Steady {
            for state in system.states() {
                let id = state.symbol;
                let root = variable(&mut graph, state.derivative.index());
                let origin = self.declared(system, id);
                let source = Source::Rule("is at rest".to_owned(), id, origin);
                rows.push(Row { root, source, order: 0 });
            }
        }
        let mut sizes = self.plan(self.current()).sizes.clone();
        let orders = system.differentiated().map(|(_, order)| order).max().unwrap_or(0) + extra;
        self.differentiate(system, orders, &mut graph, &mut rows, &mut sizes)?;
        let columns = self.unknown_columns(system, &graph, &rows, &sizes);
        let targets = self.strong_targets(system, start, &columns);
        Ok(Whole { graph, rows, columns, symbols: sizes.len(), targets })
    }

    /// Adds time derivatives of the equations up to an order.
    fn differentiate(
        &self,
        system: &System,
        orders: u32,
        graph: &mut Graph,
        rows: &mut Vec<Row>,
        sizes: &mut Vec<f64>,
    ) -> Outcome<()> {
        let hosts = &self.model.model().hosts;
        let known = system.symbol_count();
        let mut next: HashMap<usize, usize> = (0..known)
            .filter_map(|k| Some((k, system.derivative(system.symbol_at(k))?.index())))
            .collect();
        let kind = |symbol: usize| match symbol {
            _ if symbol >= known => SymbolKind::Unknown,
            _ => system.symbol(system.symbol_at(symbol)).kind,
        };
        let mut latest = 0..rows.len();
        for order in 1..=orders.min(ORDERS) {
            let end = rows.len();
            for k in latest {
                if !matches!(rows[k].source, Source::Equation(_) | Source::Internal) {
                    continue;
                }
                let (root, source) = (rows[k].root, rows[k].source.clone());
                let used = symbols_in(graph, root);
                // How inputs and delayed signals change is not known here.
                let outside =
                    |s: &usize| matches!(kind(*s), SymbolKind::Input | SymbolKind::External);
                if used.iter().any(outside) {
                    continue;
                }
                let mut terms = Vec::new();
                let slope = |graph: &mut Graph, atom| {
                    let slope = graph.differentiate(root, atom, hosts, 100_000);
                    slope.map(|slope| slope.expression).map_err(|error| vec![error])
                };
                let time = graph.time();
                terms.extend(slope(graph, time)?);
                for symbol in used.into_iter().filter(|s| kind(*s) == SymbolKind::Unknown) {
                    let atom = variable(graph, symbol);
                    let Some(slope) = slope(graph, atom)? else { continue };
                    let rate = *next.entry(symbol).or_insert_with(|| {
                        sizes.push(sizes[symbol]);
                        sizes.len() - 1
                    });
                    let rate = variable(graph, rate);
                    terms.push(graph.binary(BinaryOp::Multiply, slope, rate));
                }
                if !terms.is_empty() {
                    let root = graph.sum(&terms);
                    rows.push(Row { root, source, order });
                }
            }
            latest = end..rows.len();
        }
        Ok(())
    }

    fn unknown_columns(
        &self,
        system: &System,
        graph: &Graph,
        rows: &[Row],
        sizes: &[f64],
    ) -> Vec<Column> {
        let used: BTreeSet<usize> =
            rows.iter().flat_map(|row| symbols_in(graph, row.root)).collect();
        let whole = (f64::NEG_INFINITY, f64::INFINITY);
        let mut columns = Vec::new();
        for symbol in used {
            let mut bounds = whole;
            if symbol < system.symbol_count() {
                let info = system.symbol(system.symbol_at(symbol));
                if info.kind != SymbolKind::Unknown {
                    continue;
                }
                if info.order == 0 {
                    let variable = &self.model.model().variables[info.variable.index()];
                    bounds = variable.bounds.unwrap_or(whole);
                }
            }
            columns.push(Column { symbol, size: sizes[symbol], bounds });
        }
        columns
    }

    /// The initial values that the start insists on.
    fn strong_targets(
        &self,
        system: &System,
        start: &Start,
        columns: &[Column],
    ) -> Vec<(usize, SymbolId, f64)> {
        let places: BTreeMap<usize, usize> =
            columns.iter().enumerate().map(|(column, own)| (own.symbol, column)).collect();
        let column = |id: SymbolId| places.get(&id.index()).copied();
        let from_point = |point: &OperatingPoint| {
            let states: BTreeSet<SymbolId> = system.states().iter().map(|s| s.symbol).collect();
            let mut list = Vec::new();
            for (name, values) in point {
                for (element, value) in (0..).zip(values) {
                    let id = self.model.symbol(name, element);
                    if let Some(id) = id.filter(|id| states.contains(id)) {
                        list.extend(column(id).map(|column| (column, id, *value)));
                    }
                }
            }
            list
        };
        match start {
            // Rest matters more than all initial values.
            Start::Steady => Vec::new(),
            Start::From(point) => from_point(point),
            Start::Targets => {
                let strong = self.targets().into_iter().filter(|w| w.priority == Priority::High);
                strong.filter_map(|w| Some((column(w.symbol)?, w.symbol, w.value))).collect()
            }
        }
    }

    /// Finds initial values that contradict each other, from a point where all
    /// equations hold.
    fn missed(
        &self,
        whole: &Whole,
        context: &Context,
        mut values: Vec<f64>,
        system: &System,
    ) -> Outcome<Vec<StartCause>> {
        let mut graph = whole.graph.clone();
        let mut roots: Vec<ExprId> = whole.rows.iter().map(|row| row.root).collect();
        let own = roots.len();
        for &(_, id, value) in &whole.targets {
            let (symbol, value) = (variable(&mut graph, id.index()), graph.constant(value));
            roots.push(graph.binary(BinaryOp::Subtract, symbol, value));
        }
        let hosts = &self.model.model().hosts;
        let counts = (whole.symbols, self.state.parameters.len());
        let least = Least::new(&mut graph, &roots, whole.columns.clone(), hosts, counts);
        let Some(mut least) = least.map_err(|error| vec![error])? else { return Ok(Vec::new()) };
        let mut closest = None;
        for stiff in STIFF {
            let mut slack = vec![stiff; own];
            slack.resize(roots.len(), 1.0);
            let Some(point) = least.solve(context, values.clone(), &slack) else {
                return Ok(Vec::new());
            };
            values.clone_from(&point.values);
            closest = Some(point);
        }
        let Some(closest) = closest else { return Ok(Vec::new()) };
        let is_missed = |k: usize| {
            let (column, id, wanted) = whole.targets[k];
            let miss = (closest.values[id.index()] - wanted).abs();
            miss > 1e-6 * (wanted.abs() + whole.columns[column].size)
        };
        let balance = closest.balance();
        let mut covered = BTreeSet::new();
        let mut causes = Vec::new();
        let mut users = None;
        for k in (0..whole.targets.len()).filter(|k| is_missed(*k)) {
            if covered.contains(&(own + k)) {
                continue;
            }
            let (rows, held) = balance.around(own + k);
            covered.extend(rows.iter().copied());
            let targets = rows.iter().filter_map(|row| row.checked_sub(own)).map(|k| {
                let (_, id, wanted) = whole.targets[k];
                let mut closest = closest.values[id.index()];
                if held.is_empty() && closest.abs() < NOTHING * wanted.abs() {
                    closest = 0.0;
                }
                let origin = self.declared(system, id);
                MissedTarget { name: system.name(id), wanted, closest, origin }
            });
            let targets = targets.collect();
            let mut linked: Vec<usize> = rows.iter().copied().filter(|row| *row < own).collect();
            if linked.is_empty() && held.is_empty() {
                let users = users.get_or_insert_with(|| whole.users());
                linked = self.edges(whole, context, &closest.values, whole.targets[k], users);
            }
            let equations = self.linking(whole, linked.iter(), system);
            causes.push(self.target_cause(targets, equations, limits(whole, &held, system)));
        }
        Ok(causes)
    }

    /// The equations that keep a variable from its initial value although
    /// nothing pulls at it: they have no value beyond the closest point, such as
    /// a square root, or are others there.
    fn edges(
        &self,
        whole: &Whole,
        context: &Context,
        closest: &[f64],
        (_, id, wanted): (usize, SymbolId, f64),
        users: &BTreeMap<usize, Vec<usize>>,
    ) -> Vec<usize> {
        let using = users.get(&id.index()).cloned().unwrap_or_default();
        let roots: Vec<ExprId> = using.iter().map(|k| whole.rows[*k].root).collect();
        let parameters = self.state.parameters.len();
        let tape = crate::tape::Tape::new(&whole.graph, &roots, whole.symbols, parameters, &[]);
        let mut there = closest.to_vec();
        there[id.index()] = wanted;
        let results = context.run(&tape, &there);
        let has_value: Vec<bool> = (0..roots.len()).map(|k| results[k].is_finite()).collect();
        let all = has_value.iter().all(|has| *has);
        using.into_iter().zip(has_value).filter(|(_, has)| all || !has).map(|(k, _)| k).collect()
    }

    /// Finds equations that contradict each other at the closest point.
    fn conflicts(&self, whole: &Whole, closest: &Closest, system: &System) -> Vec<StartCause> {
        let mut order: Vec<usize> = (0..whole.rows.len()).collect();
        let size = |row: usize| closest.errors[row].abs();
        order.sort_by(|a, b| size(*b).total_cmp(&size(*a)).then(a.cmp(b)));
        let Some(largest) = order.first().map(|row| size(*row)) else { return Vec::new() };
        let balance = closest.balance();
        let mut covered = BTreeSet::new();
        let mut causes = Vec::new();
        for row in order {
            if covered.contains(&row) || size(row) < 1e-5 * largest || size(row) < 1e-8 {
                continue;
            }
            let (rows, held) = balance.around(row);
            covered.extend(rows.iter().copied());
            let equations = self.linking(whole, rows.iter(), system);
            let limited = limits(whole, &held, system);
            let values = values_in(whole, &rows, &closest.values, system);
            causes.push(self.equation_cause(equations, limited, values, closest.is_linear(&rows)));
        }
        causes
    }

    /// Finds equations that have no value at the first guess.
    fn undefined(
        &self,
        whole: &Whole,
        context: &Context,
        values: &[f64],
        system: &System,
    ) -> Vec<StartCause> {
        let roots: Vec<ExprId> = whole.rows.iter().map(|row| row.root).collect();
        let parameters = self.state.parameters.len();
        let tape = crate::tape::Tape::new(&whole.graph, &roots, whole.symbols, parameters, &[]);
        let results = context.run(&tape, values);
        let bad =
            (0..roots.len()).filter(|k| whole.rows[*k].order == 0 && !results[*k].is_finite());
        bad.map(|row| {
            let equations = self.linking(whole, [row].iter(), system);
            let values = values_in(whole, &[row], values, system);
            let owner = equations.first().map_or("the model", |equation| &equation.owner);
            let text = format!("an equation of `{owner}` has no value where the search begins");
            let message = Diagnostic::error("undefined-value", text).help(
                "give the variables initial values for which it is defined, or bounds that keep \
                 them there",
            );
            let message = with_values(with_equations(message, &equations), &values);
            StartCause {
                problem: StartProblem::Undefined,
                targets: Vec::new(),
                equations,
                limited: Vec::new(),
                values,
                message,
            }
        })
        .collect()
    }

    /// Describes a solution that the search of the simulator did not reach.
    fn unreached(
        &self,
        whole: &Whole,
        first: &[f64],
        closest: &Closest,
        system: &System,
    ) -> Vec<StartCause> {
        let own = |column: &&Column| {
            column.symbol < system.symbol_count()
                && system.symbol(system.symbol_at(column.symbol)).order == 0
                && !system.name(system.symbol_at(column.symbol)).contains('#')
        };
        let far = |column: &Column| {
            ((closest.values[column.symbol] - first[column.symbol]) / column.size).abs()
        };
        let mut columns: Vec<&Column> = whole.columns.iter().filter(own).collect();
        columns.sort_by(|a, b| far(b).total_cmp(&far(a)).then(a.symbol.cmp(&b.symbol)));
        let values: Vec<(String, f64)> = columns
            .into_iter()
            .filter(|column| far(column) > 1e-3)
            .take(SHOWN / 2)
            .map(|c| (system.name(system.symbol_at(c.symbol)), closest.values[c.symbol]))
            .collect();
        let text = "the equations have a solution, but the search does not reach it from the \
                    initial values";
        let message = Diagnostic::error("hard-start", text)
            .help("give these variables initial values near those of the solution");
        vec![StartCause {
            problem: StartProblem::Search,
            targets: Vec::new(),
            equations: Vec::new(),
            limited: Vec::new(),
            message: self.with_solution(message, &values),
            values,
        }]
    }

    // --- Words

    fn declared(&self, system: &System, id: SymbolId) -> Origin {
        self.model.model().variables[system.symbol(id).variable.index()].origin.clone()
    }

    /// A value in the declared unit of its variable.
    pub(crate) fn shown(&self, name: &str, value: f64) -> String {
        let id = self.symbol_named(name).map(|id| self.model.symbol_info(id));
        let Some(symbol) = id.filter(|symbol| symbol.order == 0) else {
            return format!("{}", rounded(value));
        };
        let unit = &self.model.model().variables[symbol.variable.index()].unit;
        let value = rounded(unit.from_si(value, Temperature::Absolute));
        match unit.to_string().as_str() {
            "1" => format!("{value}"),
            unit => format!("{value} {unit}"),
        }
    }

    fn linking<'r>(
        &self,
        whole: &Whole,
        rows: impl Iterator<Item = &'r usize>,
        system: &System,
    ) -> Vec<LinkingEquation> {
        let model = self.model.model();
        let written = |equation: &Equation, initial, differentiated| LinkingEquation {
            owner: owner(model, &equation.owner),
            text: model.equation_text(equation).filter(|text| !text.contains('#')),
            initial,
            differentiated,
            origin: equation.origin.clone(),
        };
        let mut found: Vec<LinkingEquation> = Vec::new();
        for row in rows {
            let row = &whole.rows[*row];
            let equation = match &row.source {
                Source::Internal => continue,
                Source::Equation(k) => written(&model.equations[*k], false, row.order > 0),
                Source::Initial(k) => written(&model.initial_equations[*k], true, false),
                Source::Rule(text, id, origin) => LinkingEquation {
                    owner: owner(model, &system.name(*id)),
                    text: Some(text.clone()),
                    initial: true,
                    differentiated: false,
                    origin: origin.clone(),
                },
            };
            let same = |own: &LinkingEquation| {
                (&own.owner, &own.text, &own.origin)
                    == (&equation.owner, &equation.text, &equation.origin)
            };
            match found.iter_mut().find(|own| same(own)) {
                Some(known) => known.differentiated |= equation.differentiated,
                None => found.push(equation),
            }
        }
        found
    }

    fn target_cause(
        &self,
        targets: Vec<MissedTarget>,
        equations: Vec<LinkingEquation>,
        limited: Vec<String>,
    ) -> StartCause {
        let names: Vec<String> = targets.iter().map(|own| format!("`{}`", own.name)).collect();
        let (text, help) = if let [only] = targets.as_slice() {
            let reason = if equations.is_empty() { "its bounds" } else { "the equations" };
            let text = format!(
                "`{}` cannot start from {}, because {reason} ask for {}",
                only.name,
                self.shown(&only.name, only.wanted),
                self.shown(&only.name, only.closest)
            );
            (text, "remove this initial value, or give it a low priority as a first guess")
        } else {
            let text = format!("the initial values of {} cannot all hold", listed(&names));
            (text, "remove one of these initial values, or give it a low priority")
        };
        let mut message = Diagnostic::warning("conflicting-targets", text).help(help);
        for target in targets.iter().take(SHOWN) {
            let (wanted, closest) = (target.wanted, target.closest);
            let text = format!(
                "`{}` should be {}; the closest is {}",
                target.name,
                self.shown(&target.name, wanted),
                self.shown(&target.name, closest)
            );
            message = message.at(&target.origin, text);
        }
        let message = self.with_limits(with_equations(message, &equations), &limited);
        StartCause {
            problem: StartProblem::Targets,
            targets,
            equations,
            limited,
            values: Vec::new(),
            message,
        }
    }

    fn equation_cause(
        &self,
        equations: Vec<LinkingEquation>,
        limited: Vec<String>,
        values: Vec<(String, f64)>,
        certain: bool,
    ) -> StartCause {
        let mut owners: Vec<String> = Vec::new();
        for equation in &equations {
            let owner = format!("`{}`", equation.owner);
            if !owners.contains(&owner) {
                owners.push(owner);
            }
        }
        if owners.len() > SHOWN {
            let more = owners.len() - SHOWN;
            owners.truncate(SHOWN);
            owners.push(format!("{more} more"));
        }
        let owners = listed(&owners);
        let text = match (equations.len(), limited.is_empty()) {
            (1, true) => format!("no values were found that satisfy an equation of {owners}"),
            (_, true) if certain => format!("equations of {owners} contradict each other"),
            (_, true) => format!("no values were found that satisfy these equations of {owners}"),
            (_, false) if certain => {
                format!("equations of {owners} cannot hold within the bounds")
            }
            _ => format!("no values within the bounds were found for equations of {owners}"),
        };
        let help = if !limited.is_empty() {
            "widen the bounds, or change a parameter"
        } else if equations.iter().any(|equation| equation.initial) {
            "remove or change one of the initial equations"
        } else {
            "change a parameter, or start from other initial values"
        };
        let message = Diagnostic::error("conflicting-equations", text).help(help);
        let message = self.with_limits(with_equations(message, &equations), &limited);
        StartCause {
            problem: StartProblem::Equations,
            targets: Vec::new(),
            equations,
            limited,
            values,
            message,
        }
    }

    fn with_limits(&self, mut message: Diagnostic, limited: &[String]) -> Diagnostic {
        for name in limited {
            let Some(id) = self.symbol_named(name) else { continue };
            let symbol = self.model.symbol_info(id);
            let variable = &self.model.model().variables[symbol.variable.index()];
            let Some((lower, upper)) = variable.bounds else { continue };
            let side = |value: f64| value.is_finite().then(|| self.shown(name, value));
            let text = match (side(lower), side(upper)) {
                (Some(lower), Some(upper)) => format!("must be from {lower} to {upper}"),
                (Some(lower), None) => format!("must be at least {lower}"),
                (None, Some(upper)) => format!("must be at most {upper}"),
                (None, None) => continue,
            };
            message = message.at(&variable.origin, format!("`{name}` {text}"));
        }
        message
    }

    fn with_solution(&self, mut message: Diagnostic, values: &[(String, f64)]) -> Diagnostic {
        for (name, value) in values {
            let Some(id) = self.symbol_named(name) else { continue };
            let variable = self.model.symbol_info(id).variable.index();
            let origin = &self.model.model().variables[variable].origin;
            let text = format!("`{name}` is {} there", self.shown(name, *value));
            message = message.at(origin, text);
        }
        message
    }
}

/// The names of columns.
fn limits(whole: &Whole, columns: &[usize], system: &System) -> Vec<String> {
    let own = columns.iter().map(|column| whole.columns[*column].symbol);
    own.map(|symbol| system.name(system.symbol_at(symbol))).collect()
}

/// The variables in some rows with their values.
fn values_in(whole: &Whole, rows: &[usize], values: &[f64], system: &System) -> Vec<(String, f64)> {
    let symbols: BTreeSet<usize> =
        rows.iter().flat_map(|row| symbols_in(&whole.graph, whole.rows[*row].root)).collect();
    let known = symbols.into_iter().filter(|symbol| *symbol < system.symbol_count());
    known
        .map(|symbol| (system.name(system.symbol_at(symbol)), values[symbol]))
        .filter(|(name, _)| !name.contains('#'))
        .collect()
}

fn owner(model: &Model, name: &str) -> String {
    if name.is_empty() || name.contains('#') { model.component_of(name) } else { name.to_owned() }
}

/// Six digits are enough for a message.
fn rounded(value: f64) -> f64 {
    format!("{value:.5e}").parse().unwrap_or(value)
}

fn with_equations(mut message: Diagnostic, equations: &[LinkingEquation]) -> Diagnostic {
    for equation in equations.iter().take(SHOWN) {
        let mut text = format!("`{}`", equation.owner);
        if let Some(own) = &equation.text {
            text = format!("{text}: {own}");
        }
        if equation.differentiated {
            text += ", and how it changes with time";
        }
        message = message.at(&equation.origin, text);
    }
    if equations.len() > SHOWN {
        let origin = equations[SHOWN].origin.clone();
        message = message.at(&origin, format!("and {} more equations", equations.len() - SHOWN));
    }
    message
}

fn with_values(mut message: Diagnostic, values: &[(String, f64)]) -> Diagnostic {
    let Some((origin, _)) = message.labels.first().cloned() else { return message };
    let list = values.iter().take(SHOWN).map(|(name, v)| format!("`{name}` is {}", rounded(*v)));
    let list: Vec<String> = list.collect();
    if !list.is_empty() {
        message = message.at(&origin, format!("there, {} in SI units", listed(&list)));
    }
    message
}
