//! Writes events, charts and resets as programs without branches.

use std::collections::HashMap;

use rustscape_compile::{Check, CompiledModel, Runtime, Stage, SymbolId, Whole};
use rustscape_ir::{BinaryOp, ExprId, Graph, Op, Shape, Trigger, UnaryOp, VariableId};

use crate::plan::{EventPlan, OverloadPlan};
use crate::prepare::Outcome;
use crate::program::{Names, Operand, Tables, index, translate};

/// A value that takes the place of the old one if a condition holds.
type Change = (ExprId, ExprId);

/// Builds the expressions of the events of a model.
struct Builder<'a> {
    graph: &'a mut Graph,
    /// Number of symbols; variables after them are latches.
    symbols: usize,
    /// Number of latches so far.
    latches: usize,
}

impl Builder<'_> {
    fn symbol(&mut self, id: SymbolId) -> ExprId {
        self.graph.variable(VariableId::from_index(index(id.index())), Shape::SCALAR)
    }

    fn latch(&mut self) -> (usize, ExprId) {
        let position = self.latches;
        self.latches += 1;
        let id = VariableId::from_index(index(self.symbols + position));
        (position, self.graph.variable(id, Shape::SCALAR))
    }

    fn number(&mut self, value: usize) -> ExprId {
        self.graph.constant(f64::from(index(value)))
    }

    fn not(&mut self, a: ExprId) -> ExprId {
        self.graph.unary(UnaryOp::Not, a)
    }

    fn both(&mut self, a: ExprId, b: ExprId) -> ExprId {
        self.graph.binary(BinaryOp::And, a, b)
    }

    fn any(&mut self, list: &[ExprId]) -> ExprId {
        let mut result = self.graph.constant(0.0);
        for id in list {
            result = self.graph.binary(BinaryOp::Or, result, *id);
        }
        result
    }

    fn equal(&mut self, a: ExprId, number: usize) -> ExprId {
        let number = self.number(number);
        self.graph.binary(BinaryOp::Equal, a, number)
    }

    /// The old value, or that of the first change whose condition holds.
    fn changed(&mut self, old: ExprId, changes: &[Change]) -> ExprId {
        let mut result = old;
        for (condition, value) in changes.iter().rev() {
            result = self.graph.select(*condition, *value, result);
        }
        result
    }

    /// Whether a trigger is caused. `rising` and `now` are the truth of all
    /// signals, and `position` that of the next one of the trigger.
    fn caused(
        &mut self,
        trigger: &Trigger,
        position: &mut usize,
        (rising, now): (&[ExprId], &[ExprId]),
    ) -> ExprId {
        let signals = (rising, now);
        match trigger {
            // `prepare` has refused models with the last ones.
            Trigger::Start
            | Trigger::Crosses(_)
            | Trigger::Timer(..)
            | Trigger::End
            | Trigger::Point => self.graph.constant(0.0),
            Trigger::BecomesTrue(_) => {
                *position += 1;
                rising[*position - 1]
            }
            Trigger::Any(items) => {
                let items: Vec<ExprId> =
                    items.iter().map(|item| self.caused(item, position, signals)).collect();
                self.any(&items)
            }
            Trigger::All(items) => {
                let mut result = self.graph.constant(f64::from(u8::from(!items.is_empty())));
                for item in items {
                    let item = self.caused(item, position, signals);
                    result = self.both(result, item);
                }
                result
            }
            Trigger::While(trigger, _) => {
                let happens = self.caused(trigger, position, signals);
                *position += 1;
                self.both(happens, now[*position - 1])
            }
            Trigger::Unless(yes, no) => {
                let yes = self.caused(yes, position, signals);
                let no = self.caused(no, position, signals);
                let no = self.not(no);
                self.both(yes, no)
            }
        }
    }
}

/// What the transitions of a chart do.
struct Moves {
    /// New values of the mode and of the transition that is under way.
    mode: Vec<Change>,
    passing: Vec<Change>,
    /// For each mode, whether it is entered.
    entered: Vec<ExprId>,
}

/// The state of a chart as expressions.
#[derive(Clone, Copy)]
struct ChartState {
    active: ExprId,
    /// Zero, or the number of the transition that is under way plus one.
    passing: ExprId,
}

/// The changes of a chart, given which transitions are possible.
fn moves(
    builder: &mut Builder,
    runtime: &Runtime,
    chart: usize,
    state: ChartState,
    possible: &[ExprId],
    arrive: bool,
) -> Moves {
    let plan = &runtime.charts[chart];
    let mut entered = vec![Vec::new(); plan.entry.len()];
    let mut moves = Moves { mode: Vec::new(), passing: Vec::new(), entered: Vec::new() };
    let none = builder.number(0);
    if arrive {
        for (k, transition) in plan.transitions.iter().enumerate() {
            if transition.through.is_some() {
                let arrives = builder.equal(state.passing, k + 1);
                let to = builder.number(transition.to.index());
                moves.mode.push((arrives, to));
                moves.passing.push((arrives, none));
                entered[transition.to.index()].push(arrives);
            }
        }
    }
    let mut free = builder.equal(state.passing, 0);
    for (k, (transition, possible)) in plan.transitions.iter().zip(possible).enumerate() {
        let here = builder.equal(state.active, transition.from.index());
        let taken = builder.both(here, *possible);
        let taken = builder.both(free, taken);
        // Only the first possible transition is taken.
        let not = builder.not(taken);
        free = builder.both(free, not);
        let next = transition.through.unwrap_or(transition.to);
        let under_way = builder.number(if transition.through.is_some() { k + 1 } else { 0 });
        let to = builder.number(next.index());
        moves.mode.push((taken, to));
        moves.passing.push((taken, under_way));
        entered[next.index()].push(taken);
    }
    moves.entered = entered.iter().map(|list| builder.any(list)).collect();
    moves
}

/// New values, collected from everything that causes them.
#[derive(Default)]
struct Changes {
    /// In the order in which symbols were first changed.
    order: Vec<SymbolId>,
    symbols: HashMap<SymbolId, Vec<Change>>,
    latches: Vec<(usize, ExprId)>,
}

impl Changes {
    fn add(&mut self, symbol: SymbolId, change: Change) {
        let list = self.symbols.entry(symbol).or_default();
        if list.is_empty() {
            self.order.push(symbol);
        }
        list.push(change);
    }

    fn add_moves(&mut self, runtime: &Runtime, chart: usize, moves: &Moves) {
        let plan = &runtime.charts[chart];
        for change in &moves.mode {
            self.add(plan.active, *change);
        }
        for (entered, updates) in moves.entered.iter().zip(&plan.entry) {
            for (symbol, value) in updates {
                self.add(*symbol, (*entered, *value));
            }
        }
    }

    /// Targets and their new values.
    fn finish(&self, builder: &mut Builder) -> (Vec<Operand>, Vec<ExprId>) {
        let mut targets = Vec::new();
        let mut values = Vec::new();
        for symbol in &self.order {
            let old = builder.symbol(*symbol);
            targets.push(Operand::Symbol(index(symbol.index())));
            values.push(builder.changed(old, &self.symbols[symbol]));
        }
        for (latch, value) in &self.latches {
            targets.push(Operand::Latch(index(*latch)));
            values.push(*value);
        }
        (targets, values)
    }
}

/// The events of a model, and expressions for the first values of all latches.
pub(crate) struct Reactions {
    pub plan: EventPlan,
    /// For each latch its value at the start, if that is not zero.
    pub first: Vec<Option<ExprId>>,
}

/// The conditions that events, transitions and resets wait for.
struct Signals {
    now: Vec<ExprId>,
    events: Vec<usize>,
    charts: Vec<usize>,
    /// The position of the signal and that of the integral.
    resets: Vec<(usize, usize)>,
}

impl Signals {
    fn new(runtime: &Runtime) -> Self {
        let mut signals =
            Self { now: Vec::new(), events: Vec::new(), charts: Vec::new(), resets: Vec::new() };
        for event in &runtime.events {
            signals.events.push(signals.now.len());
            signals.now.extend(event.trigger.operands().into_iter().copied());
        }
        for chart in &runtime.charts {
            signals.charts.push(signals.now.len());
            signals.now.extend(chart.transitions.iter().map(|t| t.condition));
        }
        for (k, integral) in runtime.integrals.iter().enumerate() {
            if let Some(reset) = integral.reset {
                signals.resets.push((signals.now.len(), k));
                signals.now.push(reset);
            }
        }
        signals
    }
}

/// Which stage of the model happens under which condition.
type Fires = Vec<(Stage, ExprId)>;

/// Translates the events of a model. `None` if there are none. `position` gives
/// the place of a check in the plan.
pub(crate) fn react(
    model: &CompiledModel,
    whole: &Whole,
    graph: &mut Graph,
    tables: &mut Tables,
    position: impl Fn(usize) -> Option<u32>,
) -> Outcome<Option<Reactions>> {
    let runtime = model.runtime();
    let signals = Signals::new(runtime);
    if signals.now.is_empty() {
        return Ok(None);
    }
    let names = Names { symbols: whole.symbol_count() };
    let mut builder = Builder { graph, symbols: names.symbols, latches: 0 };
    let mut changes = Changes::default();
    let mut first = Vec::new();
    let mut rising = Vec::new();
    for now in &signals.now {
        let (latch, before) = builder.latch();
        let not = builder.not(before);
        rising.push(builder.both(*now, not));
        changes.latches.push((latch, *now));
        first.push(Some(*now));
    }
    let mut fires: Fires = Vec::new();
    add_events(&mut builder, runtime, &signals, &rising, &mut changes, &mut fires);

    let mut charts = Vec::new();
    for (k, chart) in runtime.charts.iter().enumerate() {
        let active = builder.symbol(chart.active);
        let (latch, passing) = builder.latch();
        first.push(None);
        let state = ChartState { active, passing };
        let possible = &signals.now[signals.charts[k]..][..chart.transitions.len()];
        let moves = moves(&mut builder, runtime, k, state, possible, true);
        changes.latches.push((latch, builder.changed(passing, &moves.passing)));
        changes.add_moves(runtime, k, &moves);
        fires.extend(
            moves.entered.iter().enumerate().map(|(mode, due)| (Stage::Entry(k, mode), *due)),
        );
        charts.push((latch, state));
    }
    let renewed = add_resets(&mut builder, runtime, &signals, &rising, &mut changes, &mut fires);

    let due: Vec<ExprId> = fires.iter().map(|(_, due)| *due).collect();
    let due = builder.any(&due);
    let (targets, values) = changes.finish(&mut builder);
    let mut roots = vec![due];
    roots.extend(values);
    let mut violations = Vec::new();
    for (k, check) in runtime.checks.iter().enumerate() {
        if let (Some(place), Some(violated)) =
            (position(k), violation(&mut builder, check, &fires, &renewed))
        {
            violations.push(place);
            roots.push(violated);
        }
    }
    let one = |error| vec![error];
    let react = translate(builder.graph, &roots, &[], names, tables).map_err(one)?;
    let overload = overload(&mut builder, runtime, &signals, &charts, &mut first, tables)?;
    Ok(Some(Reactions { plan: EventPlan { react, targets, violations, overload }, first }))
}

fn add_events(
    builder: &mut Builder,
    runtime: &Runtime,
    signals: &Signals,
    rising: &[ExprId],
    changes: &mut Changes,
    fires: &mut Fires,
) {
    let mut done = builder.graph.constant(0.0);
    for (k, event) in runtime.events.iter().enumerate() {
        let mut position = signals.events[k];
        let happens = builder.caused(&event.trigger, &mut position, (rising, &signals.now));
        if !event.otherwise {
            done = builder.graph.constant(0.0);
        }
        let open = builder.not(done);
        let happens = builder.both(happens, open);
        done = builder.any(&[done, happens]);
        fires.push((Stage::Event(k), happens));
        for (symbol, value) in &event.updates {
            changes.add(*symbol, (happens, *value));
        }
    }
}

/// Integrals start again from the new values of discrete variables. Returns
/// these new values.
fn add_resets(
    builder: &mut Builder,
    runtime: &Runtime,
    signals: &Signals,
    rising: &[ExprId],
    changes: &mut Changes,
    fires: &mut Fires,
) -> HashMap<usize, ExprId> {
    let mut renewed = HashMap::new();
    for symbol in changes.order.clone() {
        let old = builder.symbol(symbol);
        renewed.insert(symbol.index(), builder.changed(old, &changes.symbols[&symbol]));
    }
    for (position, k) in &signals.resets {
        let integral = &runtime.integrals[*k];
        let value = integral.restart.unwrap_or(integral.initial);
        let value = renew(builder.graph, value, &renewed);
        changes.add(integral.output, (rising[*position], value));
        fires.push((Stage::Reset(*k), rising[*position]));
    }
    renewed
}

/// Replaces variables by their new values.
fn renew(graph: &mut Graph, root: ExprId, new: &HashMap<usize, ExprId>) -> ExprId {
    graph.rewrite(&[root], |_, op, _| match op {
        Op::Variable(id) => new.get(&id.index()).copied(),
        _ => None,
    })[0]
}

/// Whether a check that belongs to an event is violated by it.
fn violation(
    builder: &mut Builder,
    check: &Check,
    fires: &Fires,
    renewed: &HashMap<usize, ExprId>,
) -> Option<ExprId> {
    if matches!(check.stage, Stage::Always | Stage::Start) {
        return None;
    }
    let (_, due) = fires.iter().find(|(stage, _)| *stage == check.stage)?;
    let condition = match check.stage {
        Stage::Reset(_) => renew(builder.graph, check.condition, renewed),
        _ => check.condition,
    };
    let not = builder.not(condition);
    Some(builder.both(*due, not))
}

fn overload(
    builder: &mut Builder,
    runtime: &Runtime,
    signals: &Signals,
    charts: &[(usize, ChartState)],
    first: &mut Vec<Option<ExprId>>,
    tables: &mut Tables,
) -> Outcome<Option<OverloadPlan>> {
    if runtime.charts.iter().all(|chart| chart.transitions.is_empty()) {
        return Ok(None);
    }
    let (mut during, mut decide, mut latches) = (Vec::new(), Vec::new(), Vec::new());
    let mut changes = Changes::default();
    for (k, chart) in runtime.charts.iter().enumerate() {
        let (passing_latch, state) = charts[k];
        let mut free = builder.equal(state.passing, 0);
        let mut chosen = Vec::new();
        for (n, transition) in chart.transitions.iter().enumerate() {
            let now = signals.now[signals.charts[k] + n];
            let (latch, possible) = builder.latch();
            first.push(None);
            latches.push(index(latch));
            during.push(now);
            chosen.push(possible);
            let here = builder.equal(state.active, transition.from.index());
            let taken = builder.both(here, possible);
            let taken = builder.both(free, taken);
            let not = builder.not(taken);
            free = builder.both(free, not);
            // What is possible after the jump anyway is an ordinary transition.
            let after = builder.not(now);
            decide.push(builder.both(taken, after));
        }
        let moves = moves(builder, runtime, k, state, &chosen, false);
        changes.latches.push((passing_latch, builder.changed(state.passing, &moves.passing)));
        changes.add_moves(runtime, k, &moves);
    }
    let any = builder.any(&decide);
    decide.insert(0, any);
    let (targets, follow) = changes.finish(builder);
    let names = Names { symbols: builder.symbols };
    let mut program = |roots: &[ExprId]| {
        translate(builder.graph, roots, &[], names, tables).map_err(|error| vec![error])
    };
    Ok(Some(OverloadPlan {
        during: program(&during)?,
        decide: program(&decide)?,
        latches,
        follow: program(&follow)?,
        targets,
    }))
}
