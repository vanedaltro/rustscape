//! Turns a compiled model into a plan for steps with a fixed cost.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::sync::Arc;

use rustscape_compile::{
    CompiledModel, EventPlan, Point, Runtime, Stage, Subject, SymbolId, SymbolKind, Whole, simplify,
};
use rustscape_ir::{
    Action, DEFAULT_SIZE_LIMIT, Diagnostic, ExprId, Graph, Layout, Model, Op, Origin, Severity,
    Shape, Trigger, UnaryOp, VariableId,
};
use rustscape_solve::{Sampling, Simulator, Start};

use crate::plan::{
    CheckEntry, EquationEntry, InputEntry, IntegralEntry, MOST_INTEGRATIONS, MatrixEntry, Role,
    StepPlan, SymbolEntry, UnknownEntry,
};
use crate::program::{Names, Program, Tables, index, translate};
use crate::react::react;
use crate::sample::arrange;
use crate::settings::{Method, Settings};

pub(crate) type Outcome<T> = Result<T, Vec<Diagnostic>>;

/// The values that a run starts from.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Initial {
    /// Values of adjustable parameters in SI units. Others keep their defaults.
    pub parameters: Vec<(String, f64)>,
    /// Values of inputs in SI units. Others keep their defaults.
    pub inputs: Vec<(String, f64)>,
    /// How the start is found.
    pub start: Start,
}

/// Prepares steps with a fixed cost.
///
/// The variable-step solver finds the values at the start. The order of
/// elimination is chosen here, for the given length of a step.
///
/// # Errors
///
/// Fails if a setting makes no sense, if the model has parts that cannot run at
/// a fixed cost, which are all listed, or if it has no consistent start.
pub fn prepare(
    model: &Arc<CompiledModel>,
    settings: &Settings,
    initial: &Initial,
) -> Outcome<StepPlan> {
    settings.check()?;
    let refused = unsupported(model);
    if !refused.is_empty() {
        return Err(refused);
    }
    let run = begin(model, initial, &rustscape_solve::Settings::default(), None)?;
    let whole = model.whole()?;
    let mut graph = whole.graph().clone();
    let mut tables = Tables::default();
    let names = Names { symbols: whole.symbol_count() };
    let one = |error| vec![error];

    let rows = whole.equations();
    let held = held(&graph, &rows);
    let (defined, definitions): (Vec<u32>, Vec<ExprId>) =
        whole.eliminated().iter().map(|(id, value)| (index(id.index()), *value)).unzip();
    let derived = Derived::new(&mut graph, &whole, model, &rows).map_err(one)?;
    let mut linearised = rows.clone();
    linearised.extend(&derived.slopes);
    let (checks, places, watched) = checks(model);
    let reactions = react(model, &whole, &mut graph, &mut tables, |k| places.get(&k).copied())?;
    let (events, firsts) = reactions.map_or((None, Vec::new()), |r| (Some(r.plan), r.first));
    // First values that are computed only once.
    let zero = graph.constant(0.0);
    let firsts: Vec<ExprId> = firsts.into_iter().map(|first| first.unwrap_or(zero)).collect();
    let firsts = translate(&graph, &firsts, &[], names, &mut tables).map_err(one)?;
    let mut program =
        |roots: &[ExprId], held: &[ExprId]| translate(&graph, roots, held, names, &mut tables);
    let mut plan = StepPlan {
        model: model.model().name.clone(),
        settings: settings.clone(),
        start: run.time(),
        symbols: symbols(model, &whole, &run),
        latches: vec![0.0; firsts.results.len()],
        parameters: parameters(model, initial),
        inputs: inputs(&whole, model.runtime()),
        held: vec![0.0; held.len()],
        conditions: program(&held, &[]).map_err(one)?,
        unknowns: derived.unknowns,
        integrals: derived.integrals,
        equations: equations(&whole, model),
        residuals: program(&rows, &held).map_err(one)?,
        linearised: program(&linearised, &held).map_err(one)?,
        entries: derived.entries,
        elimination: crate::order::Elimination::default(),
        definitions: program(&definitions, &held).map_err(one)?,
        defined,
        events,
        watch: program(&watched, &[]).map_err(one)?,
        checks,
        notes: whole.notes().to_vec(),
        tables: Vec::new(),
    };
    plan.tables = tables.list;
    if held.is_empty() {
        plan.settings.mode_iterations = 1;
    }
    let situations = first_values(&mut plan, &firsts, model.runtime());
    if settings.method == Method::Trapezoidal {
        refuse_high_index(model, &plan, &situations)?;
    }
    arrange(&mut plan, model, &situations)?;
    Ok(plan)
}

/// A variable-step run at its start. It can record variables at multiples of a
/// time and at events.
pub(crate) fn begin(
    model: &Arc<CompiledModel>,
    initial: &Initial,
    settings: &rustscape_solve::Settings,
    record: Option<(&[String], f64)>,
) -> Outcome<Simulator> {
    let one = |error| vec![error];
    let mut run = Simulator::new(Arc::clone(model), settings.clone())?;
    for (name, value) in &initial.parameters {
        run.set_parameter(name, *value).map_err(one)?;
    }
    for (name, value) in &initial.inputs {
        run.set_input(name, *value).map_err(one)?;
    }
    if let Some((names, interval)) = record {
        let names: Vec<&str> = names.iter().map(String::as_str).collect();
        run.record(&names, Sampling::EveryAndEvents(interval))?;
    }
    run.start(&initial.start)?;
    Ok(run)
}

/// Lists the parts of a model that cannot run at a fixed cost.
fn unsupported(model: &CompiledModel) -> Vec<Diagnostic> {
    let runtime = model.runtime();
    let mut errors = Vec::new();
    let mut refuse = |what: &str, name: Option<SymbolId>, origin: &Origin, help: &str| {
        let name = name.map_or_else(String::new, |id| format!(" `{}`", model.name(id)));
        let name = name.split('#').next().unwrap_or_default().to_owned();
        let name = if name.matches('`').count() == 1 { name + "`" } else { name };
        let text = format!("{what}{name} cannot run at a fixed cost");
        errors.push(Diagnostic::error("no-fixed-cost", text).at(origin, "used here").help(help));
    };
    for delay in &runtime.delays {
        let (what, help) = if delay.integral.is_some() {
            ("the integral over a moving window", "use a filter with a time constant")
        } else {
            ("the delayed signal", "use a chain of first-order lags, or sample it with events")
        };
        refuse(what, Some(delay.of), &delay.origin, help);
    }
    for ramp in &runtime.ramps {
        refuse("the signal with ramps", Some(ramp.output), &ramp.origin, "use a first-order lag");
    }
    for slew in &runtime.slews {
        let help = "write the limit with an integral";
        refuse("the signal with a limited rate", Some(slew.output), &slew.origin, help);
    }
    for (_, origin) in &runtime.step_bounds {
        let help = "leave the bound out and choose the step yourself";
        refuse("a bound of the step", None, origin, help);
    }
    for sampler in &runtime.samplers {
        let help = "write the filter with event variables";
        refuse("the filter of samples", Some(sampler.output), &sampler.origin, help);
    }
    for event in &runtime.events {
        if let Some((what, help)) = strange(event) {
            refuse(what, None, &event.origin, help);
        }
    }
    errors.extend(operations(model));
    errors
}

/// What an event does or waits for that only variable steps have.
fn strange(event: &EventPlan) -> Option<(&'static str, &'static str)> {
    fn waits(trigger: &Trigger) -> Option<(&'static str, &'static str)> {
        match trigger {
            Trigger::Crosses(_) => Some((
                "an event at the moment of a crossing",
                "use a condition that becomes true, as in Scape",
            )),
            Trigger::Timer(..) => {
                Some(("an event at given times", "use a condition on the time, as in Scape"))
            }
            Trigger::End => Some(("an event at the end", "leave it out; the steps have no end")),
            Trigger::Point => Some(("work at every solution", "use an event that has a cause")),
            Trigger::Any(items) | Trigger::All(items) => items.iter().find_map(waits),
            Trigger::While(trigger, _) => waits(trigger),
            Trigger::Unless(yes, no) => waits(yes).or_else(|| waits(no)),
            Trigger::Start | Trigger::BecomesTrue(_) => None,
        }
    }
    if let Some(found) = waits(&event.trigger) {
        return Some(found);
    }
    // What happens at the start is over before the first step.
    if event.trigger == Trigger::Start {
        return None;
    }
    if !event.messages.is_empty() {
        return Some(("an event that writes a message", "leave the message out"));
    }
    if event.stop.is_some() {
        return Some(("an event that stops the run", "set a variable that the program reads"));
    }
    event.then.then_some(("an event that follows another", "put both into one event"))
}

/// Expressions of a model, what they belong to, and where that was written.
fn places(model: &Model) -> Vec<(Vec<ExprId>, String, &Origin)> {
    let owner = |name: &String| format!("`{}`", if name.is_empty() { &model.name } else { name });
    let variable = |id: &VariableId| format!("`{}`", model.variables[id.index()].name);
    let mut list = Vec::new();
    for equation in &model.equations {
        list.push((vec![equation.residual], owner(&equation.owner), &equation.origin));
    }
    for event in &model.events {
        let mut roots: Vec<ExprId> = event.trigger.operands().into_iter().copied().collect();
        roots.extend(event.updates.iter().map(|(_, value)| *value));
        // An event has no name of its own, but the variables that it sets do.
        let names: Vec<String> = event.updates.iter().map(|(id, _)| variable(id)).collect();
        list.push((roots, format!("the event that sets {}", names.join(", ")), &event.origin));
    }
    for chart in &model.charts {
        let place = format!("the mode chart {}", variable(&chart.active));
        for mode in &chart.modes {
            list.extend(
                mode.equations.iter().map(|e| (vec![e.residual], place.clone(), &e.origin)),
            );
            let entry = mode.entry.iter().map(|(_, value)| *value).collect();
            list.push((entry, place.clone(), &mode.origin));
        }
        list.extend(
            chart.transitions.iter().map(|t| (vec![t.condition], place.clone(), &t.origin)),
        );
    }
    for assertion in &model.assertions {
        let place = format!("an assertion of {}", owner(&assertion.owner));
        list.push((vec![assertion.condition], place, &assertion.origin));
    }
    list
}

/// Operations without a fixed cost: tables of scattered points, because a
/// search among them takes longer in some places, and functions of the host.
fn operations(model: &CompiledModel) -> Vec<Diagnostic> {
    let describe = |graph: &Graph, id: ExprId| match graph.op(id) {
        Op::Lookup(table, ..) if graph.table(*table).layout() == Layout::Scattered => {
            Some(("a table of scattered points".to_owned(), "use a table with values on a grid"))
        }
        Op::Lookup(table, ..) if matches!(graph.table(*table).layout(), Layout::Isolines(_)) => {
            let what = "a table whose lines have breakpoints of their own";
            Some((what.to_owned(), "use a table with values on a grid"))
        }
        Op::Draw(..) => Some(("a random number".to_owned(), "supply it as an input")),
        Op::Call(host, _) | Op::CallDifference(host, ..) => {
            let host = &model.model().hosts[host.index()];
            let help = "write the function in the model, or replace it by a table";
            Some((format!("the host function `{}`", host.name), help))
        }
        _ => None,
    };
    let refuse = |what: &str, place: &str, help: &str| {
        let text = format!("{what} in {place} cannot run at a fixed cost");
        Diagnostic::error("no-fixed-cost", text).help(help.to_owned())
    };
    let mut errors = Vec::new();
    let source = &model.model().graph;
    for (roots, place, origin) in places(model.model()) {
        let found = source.reachable(&roots).into_iter();
        let found: BTreeSet<_> = found.filter_map(|id| describe(source, id)).collect();
        let found = found.into_iter();
        errors
            .extend(found.map(|(what, help)| refuse(&what, &place, help).at(origin, "used here")));
    }
    if errors.is_empty() {
        let graph = model.graph();
        let found = (0..graph.len()).map(|k| ExprId::from_index(index(k)));
        let found: BTreeSet<_> = found.filter_map(|id| describe(graph, id)).collect();
        let place = format!("another part of `{}`", model.model().name);
        errors.extend(found.into_iter().map(|(what, help)| refuse(&what, &place, help)));
    }
    errors
}

fn is_quiet(graph: &Graph, id: ExprId) -> bool {
    matches!(graph.op(id), Op::Unary(UnaryOp::Quiet, _))
}

/// What keeps its value while the equations are solved: conditions, signs and
/// whole numbers, unless they are marked quiet.
fn held(graph: &Graph, roots: &[ExprId]) -> Vec<ExprId> {
    let mut seen = HashSet::new();
    let mut found = Vec::new();
    let mut known = HashSet::new();
    let mut pending: Vec<ExprId> = roots.iter().rev().copied().collect();
    while let Some(id) = pending.pop() {
        if !seen.insert(id) || is_quiet(graph, id) {
            continue;
        }
        let own = match graph.op(id) {
            Op::Select(condition, ..) if !is_quiet(graph, *condition) => Some(*condition),
            Op::Unary(UnaryOp::Sign | UnaryOp::Floor | UnaryOp::Ceil, _) => Some(id),
            _ => None,
        };
        found.extend(own.filter(|id| known.insert(*id)));
        pending.extend(graph.op(id).operands());
    }
    found
}

/// A symbol followed by its derivatives.
fn chain(whole: &Whole, id: SymbolId) -> Vec<SymbolId> {
    std::iter::successors(Some(id), |id| whole.derivative(*id)).collect()
}

/// The slopes of the equations and where they belong.
struct Derived {
    unknowns: Vec<UnknownEntry>,
    integrals: Vec<IntegralEntry>,
    slopes: Vec<ExprId>,
    entries: Vec<MatrixEntry>,
}

impl Derived {
    fn new(
        graph: &mut Graph,
        whole: &Whole,
        model: &CompiledModel,
        rows: &[ExprId],
    ) -> Result<Self, Diagnostic> {
        // For each symbol its column, and how many integrations lead to it.
        let mut place: HashMap<usize, (usize, usize)> = HashMap::new();
        let (mut unknowns, mut integrals) = (Vec::new(), Vec::new());
        for (column, id) in whole.unknowns().iter().enumerate() {
            let mut chain = chain(whole, *id);
            chain.reverse();
            place.extend(chain.iter().enumerate().map(|(k, id)| (id.index(), (column, k))));
            let numbers: Vec<u32> = chain.iter().map(|id| index(id.index())).collect();
            let pair = |pair: &[u32]| IntegralEntry { value: pair[1], rate: pair[0] };
            integrals.extend(numbers.windows(2).map(pair));
            let (symbol, integrated) = (numbers[0], numbers.get(1).copied());
            unknowns.push(UnknownEntry { symbol, integrated, scale: 1.0 });
            if chain.len() > MOST_INTEGRATIONS as usize {
                let text = format!("`{}` is differentiated too often", whole.name(*id));
                return Err(Diagnostic::error("no-fixed-cost", text));
            }
        }
        let (mut slopes, mut entries) = (Vec::new(), Vec::new());
        for (row, residual) in rows.iter().enumerate() {
            let symbols: BTreeSet<usize> = graph
                .reachable(&[*residual])
                .into_iter()
                .filter_map(|id| match graph.op(id) {
                    Op::Variable(id) => Some(id.index()),
                    _ => None,
                })
                .collect();
            for symbol in symbols {
                let Some((column, integrations)) = place.get(&symbol).copied() else { continue };
                let atom = graph.variable(VariableId::from_index(index(symbol)), Shape::SCALAR);
                let hosts = &model.model().hosts;
                let slope = graph.differentiate(*residual, atom, hosts, DEFAULT_SIZE_LIMIT)?;
                let Some(slope) = slope.expression else { continue };
                let slope = graph.rewrite(&[slope], |graph, op, _| simplify(graph, op))[0];
                if graph.as_constant(slope) == Some(0.0) {
                    continue;
                }
                entries.push(MatrixEntry {
                    row: index(row),
                    column: index(column),
                    cell: 0,
                    slope: index(slopes.len()),
                    factor: 1.0,
                    integrations: index(integrations),
                });
                slopes.push(slope);
            }
        }
        Ok(Self { unknowns, integrals, slopes, entries })
    }
}

/// The checks of a plan, the place of each check of the model in it, and the
/// conditions that are watched all the time, which come first.
fn checks(model: &CompiledModel) -> (Vec<CheckEntry>, BTreeMap<usize, u32>, Vec<ExprId>) {
    let list = &model.runtime().checks;
    let always = list.iter().enumerate().filter(|(_, check)| check.stage == Stage::Always);
    let others = list.iter().enumerate();
    let others = others.filter(|(_, c)| !matches!(c.stage, Stage::Always | Stage::Start));
    let (mut entries, mut places) = (Vec::new(), BTreeMap::new());
    for (k, check) in always.clone().chain(others) {
        places.insert(k, index(entries.len()));
        entries.push(describe(model, &check.subject));
    }
    (entries, places, always.map(|(_, check)| check.condition).collect())
}

fn describe(model: &CompiledModel, subject: &Subject) -> CheckEntry {
    let model = model.model();
    let owner = |name: &str| if name.is_empty() { model.name.clone() } else { name.to_owned() };
    match subject {
        Subject::Assertion(position) => {
            let assertion = &model.assertions[*position];
            let severity = match assertion.action {
                Action::Error => Severity::Error,
                _ => Severity::Warning,
            };
            let mut message = format!("assertion violated in `{}`", owner(&assertion.owner));
            if !assertion.message.is_empty() {
                message = format!("{message}: {}", assertion.message);
            }
            CheckEntry { message, severity, origin: assertion.origin.clone() }
        }
        Subject::Query { index, .. } => {
            let query = &model.queries[*index];
            let message = format!("`{}` uses a table outside its data", owner(&query.owner));
            CheckEntry { message, severity: Severity::Error, origin: query.origin.clone() }
        }
    }
}

fn symbols(model: &CompiledModel, whole: &Whole, run: &Simulator) -> Vec<SymbolEntry> {
    let mut roles = vec![Role::Unused; whole.symbol_count()];
    for (id, _) in whole.eliminated() {
        roles[id.index()] = Role::Defined;
    }
    for id in whole.unknowns() {
        let chain = chain(whole, *id);
        for pair in chain.windows(2) {
            roles[pair[0].index()] = Role::Integrated;
            roles[pair[1].index()] = Role::Rate;
        }
        if chain.len() == 1 {
            roles[id.index()] = Role::Algebraic;
        }
    }
    let entry = |(k, role): (usize, Role)| {
        let id = whole.symbol_at(k);
        let symbol = whole.symbol(id);
        let variable = &model.model().variables[symbol.variable.index()];
        let role = match symbol.kind {
            SymbolKind::Discrete => Role::Discrete,
            SymbolKind::Input => Role::Input,
            SymbolKind::Unknown | SymbolKind::External => role,
        };
        let name = whole.name(id);
        SymbolEntry {
            role,
            // Derivatives that only the plan has are found in the first step.
            first: run.value(&name).filter(|value| value.is_finite()).unwrap_or(0.0),
            nominal: variable.nominal.unwrap_or(1.0),
            origin: variable.origin.clone(),
            name,
        }
    };
    roles.into_iter().enumerate().map(entry).collect()
}

fn parameters(model: &CompiledModel, initial: &Initial) -> Vec<(String, f64)> {
    let value = |(name, default): &(String, f64)| {
        // The last value given for a name counts, as in the variable-step run.
        let given = initial.parameters.iter().rev().find(|(other, _)| other == name);
        (name.clone(), given.map_or(*default, |(_, value)| *value))
    };
    model.adjustable().iter().map(value).collect()
}

fn inputs(whole: &Whole, runtime: &Runtime) -> Vec<InputEntry> {
    let entry = |(name, symbol): (&String, &SymbolId)| InputEntry {
        name: name.clone(),
        symbol: index(symbol.index()),
        rate: whole.derivative(*symbol).map(|rate| index(rate.index())),
    };
    runtime.inputs.iter().map(entry).collect()
}

fn equations(whole: &Whole, model: &CompiledModel) -> Vec<EquationEntry> {
    let entry = |k: usize| {
        let source = whole.source(k);
        EquationEntry {
            owner: source.map_or_else(String::new, |source| source.owner.clone()),
            text: source.and_then(|source| model.model().equation_text(source)),
            origin: source.map(|source| source.origin.clone()),
            scale: 1.0,
        }
    };
    (0..whole.equations().len()).map(entry).collect()
}

/// Fills in the first values of what is held and of the latches. Returns lists
/// of symbols: the start, and the same with each other mode of each chart.
fn first_values(plan: &mut StepPlan, latches: &Program, runtime: &Runtime) -> Vec<Vec<f64>> {
    let mut with_latches = plan.clone();
    with_latches.watch = latches.clone();
    let (mut machine, codes) = crate::machine::Machine::new(&with_latches);
    machine.define(&codes.definitions, &plan.defined);
    machine.refresh(&codes.conditions, true);
    plan.held.copy_from_slice(machine.held());
    machine.run(&codes.watch);
    for (k, latch) in plan.latches.iter_mut().enumerate() {
        *latch = f64::from(u8::from(machine.result(&codes.watch, k) != 0.0));
    }
    modes(plan, runtime)
}

/// Values of the symbols at the start, and the same with each other mode of each
/// chart.
pub(crate) fn modes(plan: &StepPlan, runtime: &Runtime) -> Vec<Vec<f64>> {
    let start: Vec<f64> = plan.symbols.iter().map(|symbol| symbol.first).collect();
    let mut situations = vec![start.clone()];
    for chart in &runtime.charts {
        for mode in 0..chart.entry.len() {
            let mut other = start.clone();
            other[chart.active.index()] = f64::from(index(mode));
            situations.extend(Some(other).filter(|other| *other != start));
        }
    }
    situations
}

/// The trapezoidal rule fails if a constraint limits positions, because it does
/// not damp errors in the second derivatives, which the constraint determines.
fn refuse_high_index(
    model: &CompiledModel,
    plan: &StepPlan,
    situations: &[Vec<f64>],
) -> Outcome<()> {
    let parameters: Vec<f64> = plan.parameters.iter().map(|(_, value)| *value).collect();
    let count = model.conditions().len();
    // The mode as it is, and with each condition the other way round.
    for (symbols, flipped) in
        situations.iter().flat_map(|s| (0..=count).map(move |flipped| (s, flipped)))
    {
        let point = Point {
            time: plan.start,
            symbols: &symbols[..model.symbol_count()],
            parameters: &parameters,
            host: None,
        };
        let mode = model.mode(|graph, id| {
            let truth = graph.evaluate(id, &point) != 0.0;
            let place = model.conditions().iter().position(|condition| *condition == id);
            truth != (place == Some(flipped))
        });
        // A mode that cannot be solved cannot be reached either.
        let Ok(system) = model.system(&mode) else { continue };
        if let Some((equation, _)) = system.differentiated().find(|(_, times)| *times >= 2) {
            let owner = equation.map_or("", |equation| equation.owner.as_str());
            let owner = if owner.is_empty() { &model.model().name } else { owner };
            let text = format!(
                "the trapezoidal rule cannot be used, because an equation of `{owner}` limits \
                 positions"
            );
            let mut error =
                Diagnostic::error("constrained-motion", text).help("use backward Euler");
            if let Some(equation) = equation {
                error = error.at(&equation.origin, "this equation");
            }
            return Err(vec![error]);
        }
    }
    Ok(())
}
