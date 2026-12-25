//! Finds which expressions grow evenly with time, and what the sines and
//! cosines of a model therefore are.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::f64::consts::TAU;

use rustscape_ir::{BinaryOp, Diagnostic, ExprId, Graph, Op, UnaryOp, VariableId};

use super::source::{From, Source, Use};
use super::{Phasor, Place, is_unknown};

/// How far the frequency of something may be from the nominal one, relative to
/// it. It is then an amplitude that turns slowly.
const NEAR_NOMINAL: f64 = 0.05;

/// Up to which share of the nominal frequency something counts as slow.
const SLOW: f64 = 0.1;

/// How an expression changes explicitly with time: it is `rate*time` plus a
/// rest whose own rate stays below `slack`.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub(super) struct Turn {
    pub rate: f64,
    pub slack: f64,
}

/// What a sine or cosine is.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) enum Wave {
    /// Something that changes slowly.
    Slow,
    /// An oscillation with about the nominal frequency, or with its negative.
    Nominal { backwards: bool },
    /// Something else.
    Other,
}

/// What is known about angles.
#[derive(Debug)]
pub(super) struct Turning {
    /// Nominal, in radians per second.
    pub speed: f64,
    /// Of each expression of the source.
    pub turns: Vec<Turn>,
    /// Of each sine and cosine.
    pub waves: HashMap<ExprId, Wave>,
    /// How fast variables grow on top of an offset.
    pub rates: BTreeMap<VariableId, f64>,
    /// The rates of the angles of oscillations with about the nominal frequency.
    nominal_rates: Vec<f64>,
}

/// The angle whose sine is taken, without a remainder by full turns.
pub(super) fn angle(graph: &Graph, argument: ExprId) -> ExprId {
    if let Op::Binary(BinaryOp::Modulo, angle, divisor) = *graph.op(argument)
        && let Some(turns) = graph.as_constant(divisor).map(|divisor| divisor / TAU)
        && turns != 0.0
        && (turns - turns.round()).abs() < 1e-12
    {
        return angle;
    }
    argument
}

fn add(a: Turn, b: Turn, sign: f64) -> Turn {
    Turn { rate: a.rate + sign * b.rate, slack: a.slack + b.slack }
}

fn times(turn: Turn, factor: f64) -> Turn {
    if turn == Turn::default() {
        return turn;
    }
    Turn { rate: turn.rate * factor, slack: turn.slack * factor.abs() }
}

/// The turn of something that no longer grows evenly.
fn uneven(turn: Turn, slope: f64) -> Turn {
    let rate = turn.rate.abs() + turn.slack;
    Turn { rate: 0.0, slack: if rate == 0.0 { 0.0 } else { rate * slope } }
}

/// Finds the turn of every expression. Operands come first in a graph.
fn turns(graph: &Graph, speed: f64, rate: impl Fn(VariableId) -> f64) -> Vec<Turn> {
    let mut all: Vec<Turn> = Vec::with_capacity(graph.len());
    for index in 0..graph.len() {
        let id = ExprId::from_index(u32::try_from(index).unwrap_or(u32::MAX));
        let of = |id: ExprId| all[id.index()];
        let turn = match graph.op(id) {
            Op::Time => Turn { rate: 1.0, slack: 0.0 },
            Op::Variable(id) => Turn { rate: rate(*id), slack: 0.0 },
            Op::Element(a, _) | Op::Previous(a) | Op::Unary(UnaryOp::Quiet, a) => of(*a),
            Op::Unary(UnaryOp::Negate, a) => times(of(*a), -1.0),
            Op::Unary(UnaryOp::Sin | UnaryOp::Cos, a) => uneven(of(angle(graph, *a)), 1.0),
            Op::Unary(UnaryOp::Abs, a) => uneven(of(*a), 1.0),
            Op::Binary(BinaryOp::Add, a, b) => add(of(*a), of(*b), 1.0),
            Op::Binary(BinaryOp::Subtract, a, b) => add(of(*a), of(*b), -1.0),
            Op::Binary(BinaryOp::Multiply, a, b) => {
                match (graph.as_constant(*a), graph.as_constant(*b)) {
                    (Some(factor), _) => times(of(*b), factor),
                    (_, Some(factor)) => times(of(*a), factor),
                    _ => uneven(add(of(*a), of(*b), 1.0), f64::INFINITY),
                }
            }
            Op::Binary(BinaryOp::Divide, a, b) => match graph.as_constant(*b) {
                Some(divisor) => times(of(*a), 1.0 / divisor),
                None => uneven(add(of(*a), of(*b), 1.0), f64::INFINITY),
            },
            Op::Binary(BinaryOp::Minimum | BinaryOp::Maximum | BinaryOp::Modulo, a, b) => {
                let (a, b) = (uneven(of(*a), 1.0), uneven(of(*b), 1.0));
                Turn { rate: 0.0, slack: a.slack.max(b.slack) }
            }
            Op::Select(_, a, b) => choose(of(*a), of(*b), speed),
            Op::Derivative(_) => Turn::default(),
            op => {
                let known = op.operands().into_iter().map(of);
                uneven(known.fold(Turn::default(), |sum, own| add(sum, own, 1.0)), f64::INFINITY)
            }
        };
        all.push(turn);
    }
    all
}

/// Two ways to grow, of which a condition chooses one. What is nearer to the
/// nominal speed counts, and the other differs from it.
fn choose(a: Turn, b: Turn, speed: f64) -> Turn {
    let distance = |turn: Turn| (turn.rate.abs() - speed).abs();
    let (main, other) = if distance(b) < distance(a) { (b, a) } else { (a, b) };
    let slack = main.slack.max(other.slack + (main.rate - other.rate).abs());
    Turn { rate: main.rate, slack }
}

fn classify(turn: Turn, speed: f64) -> Wave {
    if turn.rate.abs() + turn.slack <= SLOW * speed {
        Wave::Slow
    } else if (turn.rate.abs() - speed).abs() + turn.slack <= NEAR_NOMINAL * speed {
        Wave::Nominal { backwards: turn.rate < 0.0 }
    } else {
        Wave::Other
    }
}

/// The arguments of all sines and cosines.
pub(super) fn angles(graph: &Graph) -> Vec<(ExprId, ExprId)> {
    let all = (0..graph.len()).filter_map(|index| u32::try_from(index).ok());
    all.map(ExprId::from_index)
        .filter_map(|id| match *graph.op(id) {
            Op::Unary(UnaryOp::Sin | UnaryOp::Cos, a) => Some((id, angle(graph, a))),
            _ => None,
        })
        .collect()
}

/// Equations that say how a single variable grows: by a value or by its rate.
pub(super) fn definitions(source: &Source) -> Vec<(VariableId, Use, ExprId)> {
    let mut list = Vec::new();
    for row in &source.rows {
        let literal = match row.from {
            From::Equation(_) => true,
            From::Chart(_) => false,
            From::Operator(_) => matches!(
                source.graph.op(row.residuals[0]),
                Op::Binary(_, left, _) if matches!(source.graph.op(*left), Op::Derivative(_))
            ),
        };
        let Op::Binary(BinaryOp::Subtract, a, b) = *source.graph.op(row.residuals[0]) else {
            continue;
        };
        for (alone, other) in [(a, b), (b, a)] {
            if literal
                && let Some((id, 0, way)) = source.unknown(alone)
                && source.model.variables[id.index()].shape.is_scalar()
            {
                list.push((id, way, other));
            }
        }
    }
    list
}

/// Finds the rates of the angles that a user named.
fn named(
    source: &Source,
    phasor: &Phasor,
    speed: f64,
    angles: &[(ExprId, ExprId)],
) -> Result<BTreeMap<VariableId, f64>, Vec<Diagnostic>> {
    let mut rates = BTreeMap::new();
    let mut errors = Vec::new();
    for name in &phasor.rotating {
        let Some(id) = source.model.variable(name) else {
            let text = format!("there is no variable `{name}` that could be rotating");
            errors.push(Diagnostic::error("unknown-name", text));
            continue;
        };
        let variable = &source.model.variables[id.index()];
        let single = variable.shape.is_scalar() && is_unknown(&source.model, id);
        // If only this variable grew, by one each second, the angle would grow
        // by the factor that it has there.
        let factors = turns(&source.graph, speed, |other| f64::from(other == id));
        let still = turns(&source.graph, speed, |_| 0.0);
        let factor = angles.iter().find_map(|(_, angle)| {
            let (with, without) = (factors[angle.index()], still[angle.index()]);
            let factor = with.rate - without.rate;
            (factor != 0.0 && with.slack.is_finite()).then_some(factor)
        });
        match factor.filter(|_| single) {
            Some(factor) => {
                rates.insert(id, speed / factor.abs());
            }
            None => errors.push(
                Diagnostic::error(
                    "phasor-angle",
                    format!("`{name}` is not the angle of a sine or cosine"),
                )
                .at(&variable.origin, "declared here")
                .help("name the variable that stands in the argument of `sin` or `cos`"),
            ),
        }
    }
    if errors.is_empty() { Ok(rates) } else { Err(errors) }
}

/// Analyses all angles of a model.
pub(super) fn analyse(source: &Source, phasor: &Phasor) -> Result<Turning, Vec<Diagnostic>> {
    let speed = TAU * phasor.frequency;
    let graph = &source.graph;
    let angles = angles(graph);
    let mut rates = named(source, phasor, speed, &angles)?;
    let asked: HashSet<VariableId> = rates.keys().copied().collect();

    // Variables that hold an angle in an equation of their own, such as
    // `angle == 2*pi*f*time`.
    let definitions = definitions(source);
    let arguments: Vec<ExprId> = angles.iter().map(|(_, angle)| *angle).collect();
    let mut matter: HashSet<VariableId> = variables(graph, &arguments);
    let mut all = turns(graph, speed, |id| rates.get(&id).copied().unwrap_or(0.0));
    for _ in 0..=definitions.len() {
        let mut changed = false;
        for (id, way, value) in &definitions {
            if !matter.contains(id) {
                continue;
            }
            matter.extend(variables(graph, &[*value]));
            let rate = match way {
                Use::Rate => graph.as_constant(*value).unwrap_or(0.0),
                _ => all[value.index()].rate,
            };
            let slow = classify(Turn { rate, slack: 0.0 }, speed) == Wave::Slow;
            if !slow && rate.is_finite() && !rates.contains_key(id) {
                rates.insert(*id, rate);
                changed = true;
            }
        }
        if !changed {
            break;
        }
        all = turns(graph, speed, |id| rates.get(&id).copied().unwrap_or(0.0));
    }
    let waves: HashMap<ExprId, Wave> =
        angles.iter().map(|(id, angle)| (*id, classify(all[angle.index()], speed))).collect();
    let nominal = angles.iter().filter(|(id, _)| matches!(waves[id], Wave::Nominal { .. }));
    let nominal_rates = nominal.map(|(_, angle)| all[angle.index()].rate).collect();
    let turning = Turning { speed, turns: all, waves, rates, nominal_rates };
    turning.check_frequencies(source, phasor.frequency, !asked.is_empty())?;
    Ok(turning)
}

pub(super) fn variables(graph: &Graph, roots: &[ExprId]) -> HashSet<VariableId> {
    let all = graph.reachable(roots).into_iter();
    all.filter_map(|id| match graph.op(id) {
        Op::Variable(id) => Some(*id),
        _ => None,
    })
    .collect()
}

/// A frequency for messages.
pub(super) fn hertz(frequency: f64) -> String {
    let digits = format!("{frequency:.5e}").parse::<f64>().unwrap_or(frequency);
    if (1e-3..1e7).contains(&digits.abs()) || digits == 0.0 {
        format!("{digits} Hz")
    } else {
        format!("{digits:e} Hz")
    }
}

impl Turning {
    /// Whether a source has a constant frequency beside the nominal one.
    pub fn drifts(&self) -> bool {
        self.nominal_rates.iter().any(|rate| (rate.abs() / self.speed - 1.0).abs() > 1e-6)
    }

    /// Variables in the argument of a sine or cosine that multiplies something
    /// that alternates or is added to it, although they seem to turn slowly.
    pub fn doubtful(
        &self,
        source: &Source,
        alternates: impl Fn(VariableId) -> bool,
    ) -> BTreeSet<VariableId> {
        let graph = &source.graph;
        let mut found = BTreeSet::new();
        for row in &source.rows {
            let used = graph.reachable(&row.residuals);
            let meets =
                used.iter().any(|id| matches!(graph.op(*id), Op::Variable(id) if alternates(*id)));
            for id in used.into_iter().filter(|id| meets && self.waves.get(id) == Some(&Wave::Slow))
            {
                let angles = variables(graph, &graph.op(id).operands());
                let own = angles
                    .into_iter()
                    .filter(|id| is_unknown(&source.model, *id) && !self.rates.contains_key(id));
                found.extend(own);
            }
        }
        found
    }

    /// Everything must be slow or have the nominal frequency.
    fn check_frequencies(
        &self,
        source: &Source,
        nominal: f64,
        rotating: bool,
    ) -> Result<(), Vec<Diagnostic>> {
        // A source can consist of several sines with one frequency.
        let mut found: Vec<(String, String, &Place)> = Vec::new();
        let (mut any, mut other) = (false, false);
        for row in &source.rows {
            for id in source.graph.reachable(&row.residuals) {
                let Some(wave) = self.waves.get(&id).filter(|wave| **wave != Wave::Slow) else {
                    continue;
                };
                any = true;
                other |= *wave == Wave::Other;
                let Op::Unary(_, argument) = *source.graph.op(id) else { continue };
                let turn = self.turns[angle(&source.graph, argument).index()];
                let frequency = if turn.slack == 0.0 {
                    hertz(turn.rate.abs() / TAU)
                } else {
                    "a frequency that changes".to_owned()
                };
                let name = row.place.name(&source.model);
                if !found.iter().any(|(own, text, _)| (own, text) == (&name, &frequency)) {
                    found.push((name, frequency, &row.place));
                }
            }
        }
        if other {
            let list: Vec<String> = found
                .iter()
                .take(20)
                .map(|(name, text, _)| format!("`{name}` has {text}"))
                .collect();
            let text = format!(
                "amplitudes need one frequency, here {}, but {}",
                hertz(nominal),
                list.join(", ")
            );
            let error = Diagnostic::error("phasor-frequency", text).help(
                "choose the frequency that all sources have; for several frequencies, simulate \
                 without phasors",
            );
            let labels = found.iter().take(20);
            return Err(vec![labels.fold(error, |error, (_, frequency, place)| {
                error.at(&place.origin, format!("oscillates with {frequency}"))
            })]);
        }
        if !any && !rotating {
            let text = format!("nothing in this model alternates with {}", hertz(nominal));
            return Err(vec![Diagnostic::error("phasor-frequency", text).help(
                "simulate it without phasors, or name the angles that turn with the network",
            )]);
        }
        Ok(())
    }
}
