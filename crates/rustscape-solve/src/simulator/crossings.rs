//! Numbers whose signs tell another solver when something happens.
//!
//! The equations have conditions such as `v > 2`, which keep their truth until
//! an event. Whoever integrates the states finds the moment at which one must
//! change by the sign of `v - 2`.

use std::collections::HashSet;
use std::f64::consts::PI;

use rustscape_compile::{CompiledModel, SymbolKind};
use rustscape_ir::{BinaryOp, DEFAULT_SIZE_LIMIT, ExprId, Graph, HostFunction, Op, UnaryOp};

use super::Simulator;
use crate::constrained::symbols_in;
use crate::signals::{Signals, operands};
use crate::tape::Tape;

/// How far a value must pass a limit, relative to its size, before it counts.
/// The condition has certainly changed then, and does not change back at once.
const MARGIN: f64 = 1e-13;

/// Larger values are cut, because indicators must be finite.
const LARGEST: f64 = 1e300;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Kind {
    /// A value passes another.
    Level,
    /// A value passes a whole number.
    Whole,
}

#[derive(Debug, Clone, Copy)]
struct Crossing {
    kind: Kind,
    /// The sign of the distance that belongs to a value exactly at the limit.
    side: f64,
    /// Whether it depends on nothing but time between events.
    timed: bool,
}

/// What is known about one crossing at one time.
#[derive(Debug, Clone, Copy)]
struct Reading {
    value: f64,
    limit: f64,
    /// Changes when the limit is passed.
    test: f64,
    /// How fast the value moves away from the limit, if that is constant.
    slope: f64,
}

/// Which side a value exactly at its limit belongs to, so that only leaving it
/// in the direction that changes the condition counts as passing.
fn side(op: &Op) -> f64 {
    match op {
        Op::Binary(BinaryOp::Greater | BinaryOp::LessEqual, ..) | Op::Unary(UnaryOp::Ceil, _) => {
            -1.0
        }
        _ => 1.0,
    }
}

/// All crossings of a model, the same in each of its modes.
pub(super) struct Crossings {
    list: Vec<Crossing>,
    tape: Tape,
    /// What is added to each indicator until the next event.
    pub offsets: Vec<f64>,
}

/// Finds everything in expressions that jumps, except what is marked quiet.
fn jumps(graph: &Graph, roots: &[ExprId], conditions: &[ExprId]) -> Vec<ExprId> {
    let mut found = Vec::new();
    let mut seen = HashSet::new();
    // Expressions, and whether they are used as conditions.
    let mut pending: Vec<(ExprId, bool)> = roots.iter().map(|id| (*id, false)).collect();
    pending.extend(conditions.iter().map(|id| match graph.op(*id) {
        Op::Unary(UnaryOp::Quiet, inner) => (*inner, true),
        _ => (*id, true),
    }));
    pending.reverse();
    while let Some((id, condition)) = pending.pop() {
        let op = graph.op(id);
        if matches!(op, Op::Unary(UnaryOp::Quiet, _)) || !seen.insert((id, condition)) {
            continue;
        }
        let logical =
            matches!(op, Op::Binary(BinaryOp::And | BinaryOp::Or, ..) | Op::Unary(UnaryOp::Not, _));
        let own = match op {
            Op::Unary(UnaryOp::Sign | UnaryOp::Floor | UnaryOp::Ceil, _) => true,
            Op::Binary(op, ..) if is_relation(*op) || *op == BinaryOp::Modulo => true,
            _ => condition && !logical,
        };
        if own && !found.contains(&id) {
            found.push(id);
        }
        match op {
            Op::Select(test, yes, no) => {
                pending.extend([(*no, false), (*yes, false), (*test, true)]);
            }
            op => pending.extend(op.operands().into_iter().rev().map(|id| (id, logical))),
        }
    }
    found
}

fn is_relation(op: BinaryOp) -> bool {
    matches!(
        op,
        BinaryOp::Less
            | BinaryOp::LessEqual
            | BinaryOp::Greater
            | BinaryOp::GreaterEqual
            | BinaryOp::Equal
            | BinaryOp::NotEqual
    )
}

/// The value and limit of something that jumps, and an expression that changes
/// with it.
fn parts(graph: &mut Graph, id: ExprId) -> (Kind, ExprId, ExprId, ExprId) {
    let zero = graph.constant(0.0);
    match *graph.op(id) {
        Op::Unary(UnaryOp::Sign, a) => (Kind::Level, a, zero, id),
        Op::Unary(UnaryOp::Floor | UnaryOp::Ceil, a) => (Kind::Whole, a, zero, id),
        Op::Binary(BinaryOp::Modulo, a, b) => {
            // The number of times that the divisor fits.
            let whole = graph.binary(BinaryOp::Subtract, a, id);
            let count = graph.binary(BinaryOp::Divide, whole, b);
            let half = graph.constant(0.5);
            let count = graph.binary(BinaryOp::Add, count, half);
            let count = graph.unary(UnaryOp::Floor, count);
            (Kind::Whole, graph.binary(BinaryOp::Divide, a, b), zero, count)
        }
        Op::Binary(op, a, b) if is_relation(op) => (Kind::Level, a, b, id),
        _ => (Kind::Level, id, zero, graph.binary(BinaryOp::NotEqual, id, zero)),
    }
}

/// For everything that jumps in expressions and `conditions`, except what is
/// `known`, an expression that changes with it.
pub(super) fn changes(
    graph: &mut Graph,
    roots: &[ExprId],
    conditions: &[ExprId],
    known: &HashSet<ExprId>,
) -> Vec<ExprId> {
    let found = jumps(graph, roots, conditions);
    let mut found: Vec<ExprId> = found.into_iter().filter(|id| !known.contains(id)).collect();
    for id in &mut found {
        *id = parts(graph, *id).3;
    }
    found
}

impl Crossings {
    pub fn new(model: &CompiledModel, signals: &Signals) -> Self {
        let hosts = &model.model().hosts;
        let mut graph = model.graph().clone();
        let mut roots = model.residuals();
        roots.extend(operands(model.runtime()));
        let found = jumps(&graph, &roots, &signals.roots[signals.structural..]);
        let mut list = Vec::new();
        let mut outputs = Vec::new();
        for id in found {
            let mut uses_time = false;
            for part in graph.reachable(&[id]) {
                uses_time |= matches!(graph.op(part), Op::Time);
            }
            let changes =
                |k: &usize| model.symbol_info(model.symbol_at(*k)).kind != SymbolKind::Discrete;
            let depends = symbols_in(&graph, id).iter().any(changes);
            if !uses_time && !depends {
                // It can only jump at an event.
                continue;
            }
            let side = side(graph.op(id));
            let (kind, value, limit, test) = parts(&mut graph, id);
            let slope =
                if depends { None } else { constant_slope(&mut graph, value, limit, hosts) };
            let unknown = graph.constant(f64::NAN);
            outputs.extend([value, limit, test, slope.unwrap_or(unknown)]);
            list.push(Crossing { kind, side, timed: slope.is_some() });
        }
        let (symbols, parameters) = (model.symbol_count(), model.adjustable().len());
        let tape = Tape::new(&graph, &outputs, symbols, parameters, &[]);
        let offsets = vec![0.0; list.len()];
        Self { list, tape, offsets }
    }

    pub fn len(&self) -> usize {
        self.list.len()
    }

    fn read(&self, run: &Simulator, time: f64, values: &[f64]) -> Vec<Reading> {
        let results = run.run_base(&self.tape, time, values);
        let reading = |[value, limit, test, slope]: &[f64; 4]| Reading {
            value: *value,
            limit: *limit,
            test: *test,
            slope: *slope,
        };
        results.as_chunks().0.iter().map(reading).collect()
    }

    /// The indicators for the present values of a run.
    pub fn indicators(&self, run: &Simulator) -> Vec<f64> {
        let readings = self.read(run, run.state.time, &run.state.values);
        let own = self.list.iter().zip(&self.offsets).zip(readings);
        own.map(|((crossing, offset), reading)| {
            let value = crossing.distance(&reading) + offset;
            if value.is_nan() { offset.signum() } else { value.clamp(-LARGEST, LARGEST) }
        })
        .collect()
    }

    /// Notes on which side of each limit the values are now.
    pub fn settle(&mut self, run: &Simulator) {
        let readings = self.read(run, run.state.time, &run.state.values);
        for ((crossing, offset), reading) in self.list.iter().zip(&mut self.offsets).zip(readings) {
            let size = match crossing.kind {
                Kind::Level => reading.value.abs().max(reading.limit.abs()),
                Kind::Whole => reading.value.abs().max(1.0),
            };
            let margin = (MARGIN * size).clamp(f64::MIN_POSITIVE, 1.0);
            let distance = crossing.distance(&reading);
            let odd = crossing.kind == Kind::Whole && reading.value.rem_euclid(2.0) != 0.0;
            let sign = match distance {
                0.0 if odd => -crossing.side,
                0.0 => crossing.side,
                _ => distance.signum(),
            };
            *offset = if sign.is_nan() { margin } else { sign * margin };
        }
    }

    /// The next time at which a condition changes that depends only on time, and
    /// a time right after it at which it has changed.
    pub fn next_time(&self, run: &Simulator) -> (f64, f64) {
        let now = run.state.time;
        let values = &run.state.values;
        let readings = self.read(run, now, values);
        let mut next = (f64::INFINITY, f64::INFINITY);
        for (k, (crossing, reading)) in self.list.iter().zip(&readings).enumerate() {
            if !crossing.timed || reading.slope == 0.0 {
                continue;
            }
            let distance = match crossing.kind {
                Kind::Level => reading.limit - reading.value,
                Kind::Whole if reading.slope > 0.0 => reading.value.floor() + 1.0 - reading.value,
                Kind::Whole => reading.value.ceil() - 1.0 - reading.value,
            };
            let limit = now + distance / reading.slope;
            if !(limit.is_finite() && limit >= now) {
                continue;
            }
            let mut time = limit;
            // Rounding can put the time just before the change.
            for step in 0..10 {
                let there = self.read(run, time, values)[k].test;
                if time > now && there.to_bits() != reading.test.to_bits() {
                    next = (next.0.min(limit), if limit < next.0 { time } else { next.1 });
                    break;
                }
                let unit = time.next_up() - time;
                time += unit * f64::from(1 << step);
            }
        }
        next
    }
}

impl Crossing {
    /// A number that passes zero at the limit.
    fn distance(self, reading: &Reading) -> f64 {
        match self.kind {
            Kind::Level => reading.value - reading.limit,
            Kind::Whole => {
                let part = reading.value.rem_euclid(2.0);
                // Exact at whole numbers, where the sine would not be.
                if part.fract() == 0.0 { 0.0 } else { (PI * part).sin() }
            }
        }
    }
}

/// How fast a value moves away from a limit, if this does not change with time.
fn constant_slope(
    graph: &mut Graph,
    value: ExprId,
    limit: ExprId,
    hosts: &[HostFunction],
) -> Option<ExprId> {
    let time = graph.time();
    let distance = graph.binary(BinaryOp::Subtract, value, limit);
    let slope = graph.differentiate(distance, time, hosts, DEFAULT_SIZE_LIMIT).ok()?.expression?;
    let slope = graph.rewrite(&[slope], |graph, op, _| rustscape_compile::simplify(graph, op))[0];
    let constant = !graph.reachable(&[slope]).iter().any(|id| matches!(graph.op(*id), Op::Time));
    constant.then_some(slope)
}
