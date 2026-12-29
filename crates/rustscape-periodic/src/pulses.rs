//! Discrete variables that only say when the present period of a source began.
//!
//! A source of pulses remembers the start of its period: at `time >= begin + T` an
//! event sets `begin = begin + T`. In the end `begin` is a staircase below the time,
//! which has a formula.

use rustscape_compile::{CompiledModel, SymbolId};
use rustscape_ir::{BinaryOp, Environment, ExprId, Graph, HostId, Op, Trigger, UnaryOp};

/// How exactly probes have to follow the pattern, in periods.
const EXACT: f64 = 1e-9;

/// The start of the present period of a source.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Pulse {
    /// The time between two starts, which may be infinite.
    pub period: f64,
    /// One of the starts.
    pub first: f64,
}

impl Pulse {
    /// The start of the period at a time, after the first start.
    pub fn begin(&self, time: f64) -> f64 {
        if self.period.is_infinite() {
            return self.first;
        }
        self.first + ((time - self.first) / self.period).floor() * self.period
    }

    /// The same as an expression.
    pub fn expression(&self, graph: &mut Graph) -> ExprId {
        let first = graph.constant(self.first);
        if self.period.is_infinite() {
            return first;
        }
        let (time, period) = (graph.time(), graph.constant(self.period));
        let since = graph.binary(BinaryOp::Subtract, time, first);
        let turns = graph.binary(BinaryOp::Divide, since, period);
        let whole = graph.unary(UnaryOp::Floor, turns);
        let passed = graph.binary(BinaryOp::Multiply, whole, period);
        graph.binary(BinaryOp::Add, first, passed)
    }
}

/// A moment, with a value of its own for one symbol.
struct Probe<'a> {
    time: f64,
    symbol: usize,
    value: f64,
    symbols: &'a [f64],
    parameters: &'a [f64],
}

impl Environment<f64> for Probe<'_> {
    fn atom(&self, _: &Graph, atom: &Op, _: u32) -> f64 {
        match atom {
            Op::Time => self.time,
            Op::Variable(id) if id.index() == self.symbol => self.value,
            Op::Variable(id) => self.symbols.get(id.index()).copied().unwrap_or(f64::NAN),
            Op::Parameter(id) => self.parameters.get(id.index()).copied().unwrap_or(f64::NAN),
            _ => f64::NAN,
        }
    }

    fn call(&self, _: HostId, _: &[f64]) -> f64 {
        f64::NAN
    }
}

/// Whether a trigger can fire only at the start or the end of a run.
pub(crate) fn only_at_ends(trigger: &Trigger) -> bool {
    match trigger {
        Trigger::Start | Trigger::End => true,
        Trigger::Any(list) => list.iter().all(only_at_ends),
        Trigger::All(list) => list.iter().any(only_at_ends),
        Trigger::While(inner, _) | Trigger::Unless(inner, _) => only_at_ends(inner),
        _ => false,
    }
}

/// Recognises the pattern of a source of pulses. `is_fixed` tells which other
/// symbols keep their values.
pub(crate) fn pulse(
    model: &CompiledModel,
    symbol: SymbolId,
    symbols: &[f64],
    parameters: &[f64],
    is_fixed: impl Fn(usize) -> bool,
) -> Option<Pulse> {
    let own = symbol.index();
    let mut changes = model.runtime().events.iter().flat_map(|event| {
        let updates = event.updates.iter().filter(|(target, _)| target.index() == own);
        updates.map(move |(_, value)| (event, *value))
    });
    let (Some((event, update)), None) = (changes.next(), changes.next()) else { return None };
    let Trigger::BecomesTrue(condition) = event.trigger else { return None };
    let graph = model.graph();
    let is_known = |root| {
        graph.reachable(&[root]).into_iter().all(|id| match graph.op(id) {
            Op::Variable(id) => id.index() == own || is_fixed(id.index()),
            Op::Call(..) | Op::CallDifference(..) | Op::Draw(..) | Op::Derivative(_) => false,
            _ => true,
        })
    };
    if !is_known(condition) || !is_known(update) {
        return None;
    }
    let mut bare = condition;
    while let Op::Unary(UnaryOp::Quiet, inner) = *graph.op(bare) {
        bare = inner;
    }
    // `time >= begin + T`, in any of its forms.
    let (late, early) = match *graph.op(bare) {
        Op::Binary(BinaryOp::GreaterEqual | BinaryOp::Greater, a, b) => (a, b),
        Op::Binary(BinaryOp::LessEqual | BinaryOp::Less, a, b) => (b, a),
        _ => return None,
    };
    let at = |root, time, value| {
        graph.evaluate(root, &Probe { time, symbol: own, value, symbols, parameters })
    };
    let ahead = |time, value| at(late, time, value) - at(early, time, value);
    let period = -ahead(0.0, 0.0);
    let first = symbols[own];
    if period == f64::INFINITY {
        return Some(Pulse { period, first });
    }
    if !(period > 0.0 && period.is_finite()) {
        return None;
    }
    let fits = |found: f64, wanted: f64| (found - wanted).abs() <= EXACT * period;
    let follows = [first, first + period, first + 7.0 * period].into_iter().all(|begin| {
        let fires = [0.0, 0.3, 1.0, 2.7]
            .into_iter()
            .all(|turns| fits(ahead(begin + turns * period, begin), (turns - 1.0) * period));
        // At the end of a period, and if an event came late.
        let advances = [(1.0, 1.0), (1.4, 1.0), (2.5, 2.0), (6.3, 6.0)].into_iter();
        fires
            && advances.into_iter().all(|(turns, whole)| {
                fits(at(update, begin + turns * period, begin), begin + whole * period)
            })
    });
    follows.then_some(Pulse { period, first })
}
