//! Finds parts that switch more often than the network alternates.

use std::collections::{BTreeMap, HashSet};

use rustscape_ir::{
    BinaryOp, Diagnostic, Event, ExprId, Graph, Model, Op, Origin, Trigger, UnaryOp, VariableId,
};

use super::source::{Row, Source, Use};

/// An expression as `rate*time + factor*variable + constant`.
#[derive(Debug, Clone, Copy, Default)]
struct Line {
    rate: f64,
    factor: f64,
    constant: f64,
}

impl Line {
    fn scaled(self, by: f64) -> Self {
        Self { rate: self.rate * by, factor: self.factor * by, constant: self.constant * by }
    }

    fn plus(self, other: Self, sign: f64) -> Self {
        Self {
            rate: self.rate + sign * other.rate,
            factor: self.factor + sign * other.factor,
            constant: self.constant + sign * other.constant,
        }
    }
}

/// Reads an expression as a line, if it is one with known coefficients.
fn line(graph: &Graph, root: ExprId, variable: VariableId) -> Option<Line> {
    read(graph, root, variable, false)
}

/// Reads the new value of a variable in an event. An event that can do for
/// several periods at once, as `n = max(n + 1, ...)`, counts as one that does
/// for the fewest, since that is what it does unless periods are tiny.
fn update(graph: &Graph, root: ExprId, variable: VariableId) -> Option<Line> {
    read(graph, root, variable, true)
}

/// The larger of two values, or the known one if `least` is enough.
fn larger(a: Option<Line>, b: Option<Line>, least: bool) -> Option<Line> {
    match (a, b) {
        (Some(a), Some(b)) => {
            let apart = a.plus(b, -1.0);
            let parallel = apart.rate == 0.0 && apart.factor == 0.0;
            parallel.then_some(if apart.constant < 0.0 { b } else { a })
        }
        (one, None) | (None, one) => one.filter(|_| least),
    }
}

fn read(graph: &Graph, root: ExprId, variable: VariableId, least: bool) -> Option<Line> {
    let mut known: BTreeMap<ExprId, Option<Line>> = BTreeMap::new();
    for id in graph.reachable(&[root]) {
        let of = |id: ExprId| known.get(&id).copied().flatten();
        let own = |id: ExprId| *graph.op(id) == Op::Variable(variable);
        let made = match *graph.op(id) {
            Op::Constant(bits) => Some(Line { constant: f64::from_bits(bits), ..Line::default() }),
            Op::Time => Some(Line { rate: 1.0, ..Line::default() }),
            Op::Variable(other) if other == variable => {
                Some(Line { factor: 1.0, ..Line::default() })
            }
            Op::Previous(a) if own(a) => Some(Line { factor: 1.0, ..Line::default() }),
            Op::Unary(UnaryOp::Quiet, a) => of(a),
            Op::Unary(UnaryOp::Negate, a) => of(a).map(|a| a.scaled(-1.0)),
            Op::Binary(BinaryOp::Add, a, b) => of(a).zip(of(b)).map(|(a, b)| a.plus(b, 1.0)),
            Op::Binary(BinaryOp::Subtract, a, b) => of(a).zip(of(b)).map(|(a, b)| a.plus(b, -1.0)),
            Op::Binary(BinaryOp::Multiply, a, b) => {
                match (graph.as_constant(a), graph.as_constant(b)) {
                    (Some(factor), _) => of(b).map(|b| b.scaled(factor)),
                    (_, Some(factor)) => of(a).map(|a| a.scaled(factor)),
                    _ => None,
                }
            }
            Op::Binary(BinaryOp::Maximum, a, b) => larger(of(a), of(b), least),
            Op::Binary(BinaryOp::Divide, a, b) => {
                of(a).zip(graph.as_constant(b)).map(|(a, b)| a.scaled(1.0 / b))
            }
            _ => None,
        };
        known.insert(id, made);
    }
    known.get(&root).copied().flatten()
}

/// The time between events that set their own next time.
fn period(graph: &Graph, trigger: &Trigger, updates: &[(VariableId, ExprId)]) -> Option<f64> {
    match trigger {
        Trigger::Timer(_, period) => graph.as_constant((*period)?).filter(|period| *period > 0.0),
        Trigger::BecomesTrue(condition) => {
            let Op::Binary(op, a, b) = *graph.op(*condition) else { return None };
            if !matches!(
                op,
                BinaryOp::Less | BinaryOp::LessEqual | BinaryOp::Greater | BinaryOp::GreaterEqual
            ) {
                return None;
            }
            updates.iter().find_map(|(id, value)| {
                let limit = line(graph, a, *id)?.plus(line(graph, b, *id)?, -1.0);
                let next = update(graph, *value, *id)?;
                // Between two events, time makes up for what the update changed.
                let (moved, slope) = if next.rate == 0.0 {
                    (next.constant, limit.rate)
                } else {
                    // The variable becomes the time of the event.
                    return (limit.factor != 0.0).then(|| (limit.constant / limit.rate).abs());
                };
                let same = (next.factor - 1.0).abs() < 1e-12 && limit.factor != 0.0;
                (same && slope != 0.0).then(|| (limit.factor * moved / slope).abs())
            })
        }
        Trigger::Any(list) | Trigger::All(list) => {
            list.iter().filter_map(|own| period(graph, own, updates)).min_by(f64::total_cmp)
        }
        Trigger::While(own, _) | Trigger::Unless(own, _) => period(graph, own, updates),
        _ => None,
    }
}

/// An event with expressions without known parameters.
fn filled(source: &Source, event: &Event) -> (Trigger, Vec<(VariableId, ExprId)>) {
    let Ok(trigger) =
        event.trigger.try_map(&mut |id| Ok::<_, std::convert::Infallible>(source.elements(*id)[0]));
    let updates = event.updates.iter().filter_map(|(id, value)| {
        let value = source.elements(*value);
        (value.len() == 1).then(|| (*id, value[0]))
    });
    let updates = updates.collect();
    (trigger, updates)
}

/// Variables that count or toggle by themselves, more often than once in each
/// period of the network.
fn carriers(source: &Source, nominal: f64) -> HashSet<VariableId> {
    let mut found = HashSet::new();
    for event in &source.model.events {
        let (trigger, updates) = filled(source, event);
        let graph = &source.graph;
        let Some(period) = period(graph, &trigger, &updates) else { continue };
        if period >= nominal * (1.0 - 1e-9) {
            continue;
        }
        for (id, value) in updates {
            let used = graph.reachable(&[value]).into_iter();
            // One that keeps a sample of a signal is not a carrier.
            if used.filter_map(|id| variable(graph, id)).all(|other| other == id) {
                found.insert(id);
            }
        }
    }
    found
}

fn variable(graph: &Graph, id: ExprId) -> Option<VariableId> {
    match graph.op(id) {
        Op::Variable(id) => Some(*id),
        _ => None,
    }
}

/// The variables that networks consist of: flows, and what they balance at.
fn network(model: &Model) -> HashSet<VariableId> {
    let mut found = HashSet::new();
    let mut points: HashSet<&str> = HashSet::new();
    for equation in &model.equations {
        if matches!(equation.origin, Origin::Generated { .. }) {
            points.insert(&equation.owner);
            let all = model.graph.reachable(&[equation.residual]);
            found.extend(all.into_iter().filter_map(|id| variable(&model.graph, id)));
        }
    }
    for flow in &model.reference_flows {
        points.insert(&flow.point);
        found.extend(flow.terms.iter().map(|(id, _)| *id));
    }
    for (index, own) in (0..).zip(&model.variables) {
        if own.name.rsplit_once('.').is_some_and(|(point, _)| points.contains(point)) {
            found.insert(VariableId::from_index(index));
        }
    }
    found
}

/// Marks every expression that depends on something that starts again and again
/// within the nominal period.
fn restarting(graph: &Graph, carriers: &HashSet<VariableId>, nominal: f64) -> Vec<bool> {
    let nobody = VariableId::from_index(u32::MAX);
    // How often a remainder or a whole number starts again.
    let often = |argument: ExprId, length: f64| {
        let speed = line(graph, argument, nobody).map_or(0.0, |line| line.rate.abs());
        speed > 0.0 && length.abs() / speed < nominal * (1.0 - 1e-9)
    };
    let mut marks: Vec<bool> = Vec::with_capacity(graph.len());
    for id in (0..graph.len()).filter_map(|k| u32::try_from(k).ok()).map(ExprId::from_index) {
        let op = graph.op(id);
        let own = match *op {
            Op::Variable(id) => carriers.contains(&id),
            Op::Binary(BinaryOp::Modulo, a, b) => {
                graph.as_constant(b).is_some_and(|length| often(a, length))
            }
            Op::Unary(UnaryOp::Floor | UnaryOp::Ceil, a) => often(a, 1.0),
            _ => false,
        };
        marks.push(own || op.operands().into_iter().any(|operand| marks[operand.index()]));
    }
    marks
}

struct Search<'a> {
    source: &'a Source,
    restarting: Vec<bool>,
    carriers: HashSet<VariableId>,
    network: HashSet<VariableId>,
    pulses: HashSet<VariableId>,
}

impl Search<'_> {
    /// Whether pulses pass through a row, and whether it belongs to a network.
    fn look(&self, row: &Row) -> (bool, bool) {
        let graph = &self.source.graph;
        let (mut pulsed, mut in_network) = (false, false);
        for id in graph.reachable(&row.residuals) {
            match *graph.op(id) {
                Op::Select(condition, ..) => pulsed |= self.restarting[condition.index()],
                Op::Binary(
                    BinaryOp::Less
                    | BinaryOp::LessEqual
                    | BinaryOp::Greater
                    | BinaryOp::GreaterEqual,
                    ..,
                ) => pulsed |= self.restarting[id.index()],
                Op::Variable(id) => {
                    pulsed |= self.pulses.contains(&id) || self.carriers.contains(&id);
                    in_network |= self.network.contains(&id);
                }
                _ => {}
            }
        }
        (pulsed, in_network)
    }

    /// The variables that a row gives a value.
    fn results(&self, row: &Row) -> Vec<VariableId> {
        let sides = row.residuals.iter().filter_map(|id| match *self.source.graph.op(*id) {
            Op::Binary(BinaryOp::Subtract, a, b) => Some([a, b]),
            _ => None,
        });
        let own = sides.flatten().filter_map(|side| self.source.unknown(side));
        own.filter(|(.., way)| *way == Use::Value).map(|(id, ..)| id).collect()
    }
}

/// An error for each component that switches a network faster than it
/// alternates. `nominal` is the period in seconds.
pub(super) fn converters(source: &Source, nominal: f64) -> Vec<Diagnostic> {
    let carriers = carriers(source, nominal);
    let restarting = restarting(&source.graph, &carriers, nominal);
    let network = network(&source.model);
    let mut search = Search { source, restarting, carriers, network, pulses: HashSet::new() };
    // Pulses pass from signal to signal until they reach a network.
    let mut waiting: BTreeMap<VariableId, Vec<usize>> = BTreeMap::new();
    for (index, row) in source.rows.iter().enumerate() {
        for id in source.graph.reachable(&row.residuals) {
            if let Some(id) = variable(&source.graph, id) {
                waiting.entry(id).or_default().push(index);
            }
        }
    }
    let mut found: BTreeMap<String, &Row> = BTreeMap::new();
    let mut pending: Vec<usize> = (0..source.rows.len()).rev().collect();
    while let Some(index) = pending.pop() {
        let row = &source.rows[index];
        let (pulsed, in_network) = search.look(row);
        if !pulsed {
            continue;
        }
        if in_network {
            found.entry(row.place.name(&source.model)).or_insert(row);
            continue;
        }
        for id in search.results(row) {
            if search.pulses.insert(id) {
                pending.extend(waiting.get(&id).into_iter().flatten());
            }
        }
    }
    let found = found.into_iter().take(20);
    found.map(|(name, row)| error(&name, &row.place.origin)).collect()
}

/// The error about a part that switches.
pub(super) fn error(name: &str, origin: &Origin) -> Diagnostic {
    let text = format!("`{name}` switches the network, so it has no steady amplitudes");
    Diagnostic::error("phasor-switching", text).at(origin, "switches here").help(
        "use an averaged model of the converter, such as a source whose amplitude is the degree \
         of modulation times half the direct voltage, or simulate without phasors",
    )
}
