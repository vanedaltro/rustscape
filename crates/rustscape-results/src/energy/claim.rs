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

/// Working memory for expressions, which every part uses again.
#[derive(Default)]
pub(super) struct Memory {
    pub symbols: Vec<f64>,
    pub parameters: Vec<f64>,
    pub work: Vec<f64>,
    pub results: Vec<f64>,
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
            Op::Parameter(id) => {
                let place = parameters.binary_search(&id.index()).unwrap_or_default();
                let place = u32::try_from(place).expect("fewer than 2^32 parameters");
                Some(graph.parameter(ParameterId::from_index(place)))
            }
            _ => None,
        });
        Self { graph, roots, symbols, parameters }
    }
}

/// What a user or the model says about a component.
#[derive(Clone)]
pub(super) enum Claim {
    Rule(Rule),
    Term(Arc<Term>),
    Sum(Vec<Self>),
}

impl Claim {
    /// Whether it needs rates of change.
    pub fn has_rates(&self) -> bool {
        match self {
            Self::Rule(_) => false,
            Self::Term(term) => term.alternates || term.symbols.iter().any(|(_, rate)| *rate),
            Self::Sum(terms) => terms.iter().any(Self::has_rates),
        }
    }

    /// The value at one sample of a step.
    pub fn evaluate(
        &self,
        (samples, weights): (&[Sample], &Weights),
        position: usize,
        memory: &mut Memory,
    ) -> f64 {
        match self {
            Self::Rule(rule) => rule.evaluate(&samples[position]),
            Self::Sum(terms) => {
                terms.iter().map(|term| term.evaluate((samples, weights), position, memory)).sum()
            }
            Self::Term(term) => {
                term.evaluate((samples, weights), position, memory);
                memory.results[0]
            }
        }
    }

    /// What oscillates of a store at each sample of a step, if anything does.
    pub fn waves(&self, step: (&[Sample], &Weights), memory: &mut Memory) -> Option<Vec<Waves>> {
        match self {
            Self::Sum(terms) => {
                let add = |mut sum: Vec<Waves>, more: Vec<Waves>| {
                    let pairs = sum.iter_mut().flatten().flatten();
                    pairs.zip(more.iter().flatten().flatten()).for_each(|(a, b)| *a += b);
                    sum
                };
                terms.iter().filter_map(|term| term.waves(step, memory)).reduce(add)
            }
            Self::Term(term) if term.alternates => {
                let at = |position| {
                    term.evaluate(step, position, memory);
                    let found = &memory.results;
                    [[found[1], found[2]], [found[3], found[4]]]
                };
                Some((0..step.0.len()).map(at).collect())
            }
            Self::Rule(_) | Self::Term(_) => None,
        }
    }
}

/// An expression of the model.
pub(super) struct Term {
    /// Its value, and what oscillates of it if it `alternates`.
    tape: Tape,
    alternates: bool,
    /// The symbols of the model that it needs, and whether it needs their rates.
    symbols: Vec<(usize, bool)>,
    parameters: Vec<usize>,
}

impl Term {
    fn new(model: &CompiledModel, plan: &EnergyPlan) -> Self {
        let wanted: Vec<ExprId> = std::iter::once(plan.value).chain(plan.waves.clone()).collect();
        let own = Local::new(model.graph(), &wanted, BTreeSet::new());
        let (count, given) = (own.symbols.len(), own.parameters.len());
        // Behind the symbols of the model are the rates.
        let source = |symbol: &usize| match symbol.checked_sub(model.symbol_count()) {
            Some(rate) => (plan.rates[rate].index(), true),
            None => (*symbol, false),
        };
        Self {
            tape: Tape::new(&own.graph, &own.roots, count, given, &[]),
            alternates: !plan.waves.is_empty(),
            symbols: own.symbols.iter().map(source).collect(),
            parameters: own.parameters,
        }
    }

    /// Leaves the results in the memory.
    fn evaluate(
        &self,
        (samples, weights): (&[Sample], &Weights),
        position: usize,
        memory: &mut Memory,
    ) {
        let sample = &samples[position];
        let Memory { symbols, parameters, work, results } = memory;
        symbols.clear();
        symbols.extend(self.symbols.iter().map(|(symbol, rate)| {
            let value = |k: usize| samples[k].values[*symbol];
            if *rate { weights.rate(position, value) } else { value(position) }
        }));
        parameters.clear();
        parameters.extend(self.parameters.iter().map(|k| sample.parameters[*k]));
        let inputs =
            Inputs { time: sample.time, symbols, parameters, fixed: &[], host: sample.host };
        self.tape.run(&inputs, work, results);
    }
}

/// What each component of a model says itself: the energy it stores, the power
/// it loses, and where this is written.
pub(super) struct Statements<'m> {
    model: &'m CompiledModel,
    owners: BTreeMap<&'m str, Vec<&'m EnergyPlan>>,
}

impl<'m> Statements<'m> {
    pub fn new(model: &'m CompiledModel) -> Self {
        let mut owners: BTreeMap<&str, Vec<&EnergyPlan>> = BTreeMap::new();
        for plan in &model.runtime().energies {
            owners.entry(plan.owner.as_str()).or_default().push(plan);
        }
        Self { model, owners }
    }

    /// The store and the loss of a component, if it states both.
    pub fn take(&mut self, path: &str) -> Option<([Claim; 2], Origin)> {
        let plans = self.owners.remove(path)?;
        let [stored, lost] = [EnergyKind::Stored, EnergyKind::Lost].map(|kind| {
            let own = plans.iter().filter(|plan| plan.kind == kind);
            let term = |plan: &&EnergyPlan| Claim::Term(Arc::new(Term::new(self.model, plan)));
            own.map(term).collect::<Vec<Claim>>()
        });
        let both = !stored.is_empty() && !lost.is_empty();
        both.then(|| ([Claim::Sum(stored), Claim::Sum(lost)], plans[0].origin.clone()))
    }

    /// The components that nobody asked for, and where they say something.
    pub fn rest(self) -> Vec<(String, Origin)> {
        let rest = self.owners.into_iter();
        rest.map(|(path, own)| (path.to_owned(), own[0].origin.clone())).collect()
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
