//! What users and models say about the energy of components.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use rustscape_compile::{CompiledModel, EnergyPlan};
use rustscape_ir::{
    Diagnostic, EnergyKind, ExprId, Graph, Op, Origin, ParameterId, Shape, VariableId,
};
use rustscape_solve::Sample;
use rustscape_solve::tape::{Inputs, Tape};

use super::offset::Waves;
use crate::names::unknown;

pub(crate) type Function = Arc<dyn Fn(&[f64]) -> f64 + Send + Sync>;

/// A function of some variables that a user declared.
#[derive(Clone)]
pub(crate) struct Rule {
    symbols: Vec<usize>,
    function: Function,
}

impl Rule {
    /// Looks up the variables by name.
    pub(crate) fn new(
        names: &BTreeMap<String, usize>,
        variables: &[&str],
        function: Function,
    ) -> Result<Self, Diagnostic> {
        let find = |name: &&str| {
            let known = names.keys().map(String::as_str);
            names.get(*name).copied().ok_or_else(|| unknown("there is no variable", name, known))
        };
        let symbols = variables.iter().map(find).collect::<Result<_, _>>()?;
        Ok(Self { symbols, function })
    }

    pub(crate) fn evaluate(&self, sample: &Sample) -> f64 {
        let values: Vec<f64> = self.symbols.iter().map(|k| sample.values[*k]).collect();
        (self.function)(&values)
    }
}

/// The samples of a step, and how to find rates of change from them.
///
/// The solver interpolates with polynomials of degree five at most, and the six
/// samples of a step determine such a polynomial.
#[derive(Default)]
pub(super) struct Weights {
    /// The samples that count.
    places: Vec<usize>,
    /// What each of them adds to the rate at each sample.
    table: Vec<f64>,
    count: usize,
}

impl Weights {
    /// A step can be so short that rounding gives samples the same time. Only the
    /// first of them counts, or the last at the end of the step.
    pub fn set(&mut self, samples: &[Sample]) {
        let end = samples.len().saturating_sub(1);
        self.count = samples.len();
        self.places.clear();
        self.table.clear();
        self.places.extend((0..samples.len()).filter(|k| {
            let time = samples[*k].time;
            *k == end || time < samples[end].time && samples[..*k].iter().all(|own| own.time < time)
        }));
        let places = &self.places;
        // The derivative of the polynomial through all samples, by Lagrange.
        let weight = |here: f64, own: usize| {
            let others = |skipped: usize| {
                let rest = places.iter().filter(move |k| **k != own && **k != skipped);
                rest.map(|k| samples[*k].time)
            };
            let base: f64 = others(own).map(|time| samples[own].time - time).product();
            let slopes = places.iter().filter(|k| **k != own);
            let slopes = slopes.map(|k| others(*k).map(|time| here - time).product::<f64>());
            slopes.sum::<f64>() / base
        };
        for sample in samples {
            self.table.extend(places.iter().map(|own| weight(sample.time, *own)));
        }
    }

    /// The rate of change of a value at one sample.
    pub fn rate(&self, position: usize, value: impl Fn(usize) -> f64) -> f64 {
        debug_assert!(position < self.count, "there is such a sample");
        // Differences keep a constant from leaving anything but zero.
        let present = value(position);
        let own = &self.table[position * self.places.len()..];
        let parts = self.places.iter().zip(own).filter(|(k, _)| **k != position);
        parts.map(|(k, weight)| weight * (value(*k) - present)).sum()
    }
}

/// Working memory for expressions.
#[derive(Default)]
pub(super) struct Memory {
    symbols: Vec<f64>,
    parameters: Vec<f64>,
    work: Vec<f64>,
}

/// An expression with symbols and parameters of its own numbers, because most
/// parts of a large model use only few.
pub(super) struct Local {
    pub graph: Graph,
    pub roots: Vec<ExprId>,
    /// The numbers in the model.
    pub symbols: Vec<usize>,
    pub parameters: Vec<usize>,
}

pub(super) fn atom(graph: &mut Graph, symbol: usize) -> ExprId {
    let index = u32::try_from(symbol).expect("fewer than 2^32 symbols");
    graph.variable(VariableId::from_index(index), Shape::SCALAR)
}

/// The parameter with the number that `id` has among some of the model.
fn parameter(graph: &mut Graph, among: &[usize], id: ParameterId) -> ExprId {
    let place = among.binary_search(&id.index()).unwrap_or_default();
    let place = u32::try_from(place).expect("fewer than 2^32 parameters");
    graph.parameter(ParameterId::from_index(place))
}

impl Local {
    /// Copies expressions. More symbols than those in them can be asked for.
    pub fn new(source: &Graph, roots: &[ExprId], more: BTreeSet<usize>) -> Self {
        let (mut symbols, mut parameters) = (more, BTreeSet::new());
        for id in source.reachable(roots) {
            match source.op(id) {
                Op::Variable(id) => _ = symbols.insert(id.index()),
                Op::Parameter(id) => _ = parameters.insert(id.index()),
                _ => {}
            }
        }
        let symbols: Vec<usize> = symbols.into_iter().collect();
        let parameters: Vec<usize> = parameters.into_iter().collect();
        let mut graph = Graph::default();
        let roots = graph.rewrite_from(source, roots, |graph, op, _| match op {
            Op::Variable(id) => {
                Some(atom(graph, symbols.binary_search(&id.index()).unwrap_or_default()))
            }
            Op::Parameter(id) => Some(parameter(graph, &parameters, *id)),
            _ => None,
        });
        Self { graph, roots, symbols, parameters }
    }
}

/// What a user or the model says about a component.
#[derive(Clone)]
pub(super) enum Claim {
    Rule(Rule),
    /// The sum of some results of a [`Board`].
    Terms(Vec<Term>),
}

/// Where a [`Board`] has the value of a statement, and what oscillates of it if
/// anything does.
#[derive(Debug, Clone, Copy)]
pub(super) struct Term {
    value: usize,
    waves: Option<[usize; 4]>,
    /// Whether it needs a rate of change, and whether it is always zero.
    has_rates: bool,
    is_zero: bool,
}

impl Claim {
    /// The value at one sample, for which the board has these results.
    pub fn evaluate(&self, sample: &Sample, results: &[f64]) -> f64 {
        match self {
            Self::Rule(rule) => rule.evaluate(sample),
            Self::Terms(terms) => terms.iter().map(|term| results[term.value]).sum(),
        }
    }

    /// Whether it is certainly finite as a power, also when something jumps. Then
    /// it loses nothing at that moment.
    pub fn is_steady(&self) -> bool {
        matches!(self, Self::Terms(terms) if terms.iter().all(|term| !term.has_rates))
    }

    /// Whether it is always zero.
    pub fn is_zero(&self) -> bool {
        matches!(self, Self::Terms(terms) if terms.iter().all(|term| term.is_zero))
    }

    /// What oscillates of a store at the samples of a step, if anything does.
    pub fn waves(&self, results: &[Vec<f64>]) -> Option<Vec<Waves>> {
        let Self::Terms(terms) = self else { return None };
        let places: Vec<[usize; 4]> = terms.iter().filter_map(|term| term.waves).collect();
        if places.is_empty() {
            return None;
        }
        let at = |found: &Vec<f64>| {
            let sum = |k: usize| places.iter().map(|own| found[own[k]]).sum();
            [[sum(0), sum(1)], [sum(2), sum(3)]]
        };
        Some(results.iter().map(at).collect())
    }
}

/// Expressions of a model that accounts evaluate together, which takes much less
/// time than one after the other.
pub(super) struct Board {
    tape: Tape,
    /// The symbols of the model that it needs, and whether it needs their rates.
    symbols: Vec<(usize, bool)>,
    parameters: Vec<usize>,
    alternates: bool,
}

impl Board {
    /// Copies the expressions of some statements, each with the symbols of which
    /// it needs the rates. These count from behind the symbols of the model.
    fn new(model: &CompiledModel, plans: &[&EnergyPlan]) -> (Self, Vec<Term>) {
        let source = model.graph();
        let sort = |plan: &EnergyPlan, id: VariableId| {
            let place = id.index().checked_sub(model.symbol_count());
            place.map_or((id.index(), false), |rate| (plan.rates[rate].index(), true))
        };
        let roots = |plan: &EnergyPlan| -> Vec<ExprId> {
            std::iter::once(plan.value).chain(plan.waves.iter().copied()).collect()
        };
        let (mut symbols, mut parameters) = (BTreeSet::new(), BTreeSet::new());
        for plan in plans {
            for id in source.reachable(&roots(plan)) {
                match source.op(id) {
                    Op::Variable(id) => _ = symbols.insert(sort(plan, *id)),
                    Op::Parameter(id) => _ = parameters.insert(id.index()),
                    _ => {}
                }
            }
        }
        let symbols: Vec<(usize, bool)> = symbols.into_iter().collect();
        let parameters: Vec<usize> = parameters.into_iter().collect();
        let (mut graph, mut list, mut terms) = (Graph::default(), Vec::new(), Vec::new());
        for plan in plans {
            let own = graph.rewrite_from(source, &roots(plan), |graph, op, _| match op {
                Op::Variable(id) => {
                    let place = symbols.binary_search(&sort(plan, *id)).unwrap_or_default();
                    Some(atom(graph, place))
                }
                Op::Parameter(id) => Some(parameter(graph, &parameters, *id)),
                _ => None,
            });
            let first = list.len();
            let waves = (own.len() == 5).then(|| [1, 2, 3, 4].map(|k| first + k));
            let has_rates = !plan.rates.is_empty();
            let is_zero = source.as_constant(plan.value) == Some(0.0);
            terms.push(Term { value: first, waves, has_rates, is_zero });
            list.extend(own);
        }
        let tape = Tape::new(&graph, &list, symbols.len(), parameters.len(), &[]);
        let alternates = terms.iter().any(|term| term.waves.is_some());
        (Self { tape, symbols, parameters, alternates }, terms)
    }

    /// Whether it needs rates of change.
    pub fn has_rates(&self) -> bool {
        self.alternates || self.symbols.iter().any(|(_, rate)| *rate)
    }

    /// The values of all expressions at the samples of a step that `chosen` names
    /// by position. The others keep what they had.
    pub fn evaluate(
        &self,
        (samples, weights): (&[Sample], &Weights),
        chosen: impl Fn(usize) -> bool,
        memory: &mut Memory,
        results: &mut Vec<Vec<f64>>,
    ) {
        results.resize_with(samples.len().max(results.len()), Vec::new);
        let Memory { symbols, parameters, work } = memory;
        for (position, (sample, results)) in samples.iter().zip(results).enumerate() {
            if !chosen(position) && !self.alternates {
                continue;
            }
            symbols.clear();
            symbols.extend(self.symbols.iter().map(|(symbol, rate)| {
                let value = |k: usize| samples[k].values[*symbol];
                if *rate { weights.rate(position, value) } else { value(position) }
            }));
            parameters.clear();
            parameters.extend(self.parameters.iter().map(|k| sample.parameters[*k]));
            let (time, host) = (sample.time, sample.host);
            let inputs = Inputs { time, symbols, parameters, fixed: &[], host };
            self.tape.run(&inputs, work, results);
        }
    }
}

/// What all components of a model say themselves.
pub(super) struct Boards {
    /// The energy that they store.
    pub stored: Board,
    /// The power that they lose.
    pub lost: Board,
}

/// What each component of a model says itself: the energy it stores, the power
/// it loses, and where this is written.
pub(super) struct Statements<'m> {
    owners: BTreeMap<&'m str, ([Vec<Term>; 2], &'m Origin)>,
}

impl<'m> Statements<'m> {
    pub fn new(model: &'m CompiledModel) -> (Self, Boards) {
        let mut owners: BTreeMap<&str, ([Vec<Term>; 2], &Origin)> = BTreeMap::new();
        for plan in &model.runtime().energies {
            owners.entry(plan.owner.as_str()).or_insert_with(|| (Default::default(), &plan.origin));
        }
        let [stored, lost] = [EnergyKind::Stored, EnergyKind::Lost].map(|kind| {
            let plans = model.runtime().energies.iter().filter(|plan| plan.kind == kind);
            let plans: Vec<&EnergyPlan> = plans.collect();
            let (board, terms) = Board::new(model, &plans);
            for (plan, term) in plans.iter().zip(terms) {
                if let Some((own, _)) = owners.get_mut(plan.owner.as_str()) {
                    own[usize::from(kind == EnergyKind::Lost)].push(term);
                }
            }
            board
        });
        (Self { owners }, Boards { stored, lost })
    }

    /// The store and the loss of a component, if it states both.
    pub fn take(&mut self, path: &str) -> Option<([Claim; 2], Origin)> {
        let (own, origin) = self.owners.remove(path)?;
        let both = own.iter().all(|terms| !terms.is_empty());
        both.then(|| (own.map(Claim::Terms), origin.clone()))
    }

    /// The components that nobody asked for, and where they say something.
    pub fn rest(self) -> Vec<(String, Origin)> {
        let rest = self.owners.into_iter();
        rest.map(|(path, (_, origin))| (path.to_owned(), origin.clone())).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::{Sample, Weights};

    /// The rate of `3 t` at each of six samples in a step of some rounding units.
    fn rates(units: u32) -> Vec<f64> {
        let start = 1000.0_f64;
        let unit = start.next_up() - start;
        let places = [0.0, 0.07, 0.33, 0.67, 0.93, 1.0];
        let times = places.map(|place| start + place * f64::from(units) * unit);
        let values = times.map(|time| [3.0 * (time - start)]);
        let samples = times.iter().zip(&values);
        let samples: Vec<Sample> = samples
            .map(|(time, values)| Sample {
                time: *time,
                weight: 0.0,
                values,
                parameters: &[],
                host: None,
            })
            .collect();
        let mut weights = Weights::default();
        weights.set(&samples);
        (0..samples.len()).map(|position| weights.rate(position, |k| values[k][0])).collect()
    }

    #[test]
    fn a_rate_is_a_number_in_the_shortest_steps() {
        for units in [1, 2, 3, 4, 7, 16, 1 << 30] {
            for rate in rates(units) {
                assert!((rate - 3.0).abs() < 1e-9, "{rate} in {units} units");
            }
        }
    }
}
