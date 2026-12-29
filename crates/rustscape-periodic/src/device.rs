//! The equations as devices of the solver.
//!
//! An unknown of the solver is `(x - rest) / size`: the solver starts at zero, which is
//! the operating point that this engine has found. When the solver raises its sources
//! from nothing, they grow from their values there.

use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

use num_complex::Complex64;
use ohmic_base::{CancelToken, MatrixSlot, StateSlot, Unknown};
use ohmic_device::{
    Batch, Circuit, CircuitLayout, DeviceBatch, DeviceModel, EvalContext, Layout, Options, Stamps,
};
use rustscape_ir::{ExprId, Graph};

use crate::form::Form;
use crate::prepare::{Prepared, Values};

/// The argument of an exponential, above which a step of it is limited.
const CRITICAL: f64 = 25.0;

/// A circuit of the solver, with the unknown of the solver for each of the form.
pub(crate) struct Made {
    pub circuit: Circuit,
    pub places: Vec<Unknown>,
    pub budget: Arc<Budget>,
}

/// How often the equations may be evaluated. The solver tries ever smaller steps if it
/// finds nothing, which can take days, so this makes it give up. It is no time, so that
/// the end is the same on every system.
#[derive(Debug)]
pub(crate) struct Budget {
    used: AtomicU64,
    most: u64,
    pub cancel: CancelToken,
}

impl Budget {
    fn spend(&self) {
        if self.used.fetch_add(1, Ordering::Relaxed) >= self.most {
            self.cancel.cancel();
        }
    }
}

/// Terms with constant factors. Those of each sign are a device of their own, because
/// the solver judges the error of an equation by how much its devices contribute.
#[derive(Clone)]
struct Linear(Arc<Vec<Term>>);

struct Term {
    row: Unknown,
    column: Unknown,
    slot: MatrixSlot,
    factor: f64,
    /// What it is at the operating point.
    rest: f64,
    is_charge: bool,
}

impl DeviceModel for Linear {
    fn name(&self) -> &'static str {
        "terms"
    }

    fn is_linear(&self) -> bool {
        true
    }

    fn eval(&self, cx: &EvalContext<'_>, out: &mut Stamps<'_>) {
        for term in self.0.iter() {
            let value = term.factor * cx.at(term.column);
            if term.is_charge {
                out.add_q(term.row, value);
                out.add_c(term.slot, term.factor);
            } else {
                out.add_f(term.row, term.rest + value);
                if term.column.index() > 0 {
                    out.add_g(term.slot, term.factor);
                }
            }
        }
    }
}

/// An unknown that follows a wave.
#[derive(Clone)]
struct Source {
    name: String,
    graph: Arc<Graph>,
    wave: ExprId,
    rest: f64,
    size: f64,
    row: Unknown,
    slot: MatrixSlot,
    /// The amplitude for small signals.
    small: f64,
}

impl DeviceModel for Source {
    fn name(&self) -> &str {
        &self.name
    }

    fn is_linear(&self) -> bool {
        true
    }

    fn eval(&self, cx: &EvalContext<'_>, out: &mut Stamps<'_>) {
        // At rest, the source has the value of the operating point.
        let away = if cx.transient {
            let at = Values { time: cx.time, symbols: &[], parameters: &[] };
            (self.graph.evaluate(self.wave, &at) - self.rest) / self.size
        } else {
            0.0
        };
        out.add_f(self.row, cx.at(self.row) - cx.source_scale * away);
        out.add_g(self.slot, 1.0);
    }

    fn ac_excitation(&self, rhs: &mut [Complex64]) {
        rhs[self.row.index()] += self.small / self.size;
    }
}

/// The parts of the equations that are no sums with constant factors.
#[derive(Clone)]
struct Bent(Arc<Curves>);

struct Curves {
    form: Arc<Form>,
    budget: Arc<Budget>,
    places: Vec<Unknown>,
    rows: Vec<Curve>,
    /// The unknowns that exponentials depend on, with the value where they were
    /// evaluated last.
    steep: Vec<(usize, StateSlot)>,
    /// For each argument of an exponential its places in `steep`.
    groups: Vec<Vec<usize>>,
}

struct Curve {
    row: Unknown,
    weight: f64,
    root: usize,
    slopes: Vec<Slope>,
}

/// The matrix entry, the unknown, and the factor for each root.
type Slope = (MatrixSlot, usize, Vec<(usize, f64)>);

/// Holds the argument of an exponential back, with the well-known rule for the voltage
/// of a junction in units of its thermal voltage.
fn limit(new: f64, old: f64) -> f64 {
    if new <= CRITICAL || (new - old).abs() <= 2.0 {
        return new;
    }
    if old <= 0.0 {
        return libm::log(new);
    }
    old + (2.0 + libm::log((new - old).abs() - 1.0)).copysign(new - old)
}

impl Curves {
    /// Moves the unknowns of exponentials back towards where they were, and returns
    /// how far, for each of `steep`.
    fn hold(&self, cx: &EvalContext<'_>, out: &mut Stamps<'_>, unknowns: &mut [f64]) -> Vec<f64> {
        if self.steep.is_empty() {
            return Vec::new();
        }
        let wanted: Vec<f64> = self.steep.iter().map(|(k, _)| unknowns[*k]).collect();
        let before: Vec<f64> = (self.steep.iter())
            .map(
                |(k, slot)| {
                    if cx.first_iteration { self.form.rest[*k] } else { cx.state[slot.index()] }
                },
            )
            .collect();
        let arguments: Vec<ExprId> = self.form.steep.iter().map(|(id, _)| *id).collect();
        let at = |unknowns: &[f64]| {
            let symbols = self.form.expand(unknowns);
            let values = Values { time: 0.0, symbols: &symbols, parameters: &[] };
            self.form.graph.evaluate_all(&arguments, &values)
        };
        let new = at(unknowns);
        for ((k, _), value) in self.steep.iter().zip(&before) {
            unknowns[*k] = *value;
        }
        let old = at(unknowns);
        let mut share = vec![1.0_f64; self.steep.len()];
        for ((new, old), group) in new.iter().zip(&old).zip(&self.groups) {
            let to = limit(*new, *old);
            if to.to_bits() != new.to_bits() && new.is_finite() && old.is_finite() {
                let part = ((to - old) / (new - old)).clamp(0.0, 1.0);
                for place in group {
                    share[*place] = share[*place].min(part);
                }
            }
        }
        let mut away = Vec::with_capacity(share.len());
        for (at, (k, slot)) in self.steep.iter().enumerate() {
            let value = if share[at] < 1.0 {
                before[at] + share[at] * (wanted[at] - before[at])
            } else {
                wanted[at]
            };
            unknowns[*k] = value;
            out.save(*slot, value);
            out.limited |= value.to_bits() != wanted[at].to_bits();
            away.push(wanted[at] - value);
        }
        away
    }
}

impl DeviceModel for Bent {
    fn name(&self) -> &'static str {
        "equations"
    }

    fn is_unlimited(&self) -> bool {
        self.0.steep.is_empty()
    }

    fn eval(&self, cx: &EvalContext<'_>, out: &mut Stamps<'_>) {
        let own = &*self.0;
        own.budget.spend();
        let form = &*own.form;
        let mut unknowns: Vec<f64> = (own.places.iter().zip(&form.sizes).zip(&form.rest))
            .map(|((place, size), rest)| rest + size * cx.at(*place))
            .collect();
        let away = own.hold(cx, out, &mut unknowns);
        // Where an unknown was held back, its slope goes on from there.
        let mut offsets = vec![0.0; if away.is_empty() { 0 } else { unknowns.len() }];
        for ((k, _), away) in own.steep.iter().zip(&away) {
            offsets[*k] = *away;
        }
        let values = form.evaluate(&unknowns);
        for curve in &own.rows {
            let mut value = values[curve.root];
            for (slot, k, factors) in &curve.slopes {
                let slope: f64 = factors.iter().map(|(root, factor)| factor * values[*root]).sum();
                if let Some(offset) = offsets.get(*k).filter(|offset| **offset != 0.0) {
                    value += slope * offset;
                }
                out.add_g(*slot, curve.weight * slope * form.sizes[*k]);
            }
            out.add_f(curve.row, curve.weight * value);
        }
    }
}

/// Makes the circuit. `small` gives waves an amplitude for small signals, and `most` is
/// how often the equations may be evaluated.
pub(crate) fn circuit(
    form: &Arc<Form>,
    prepared: &Prepared,
    tolerance: f64,
    small: &[f64],
    most: u64,
) -> Made {
    let cancel = CancelToken::default();
    let budget = Arc::new(Budget { used: AtomicU64::new(0), most, cancel });
    let mut layout = CircuitLayout::new();
    let places: Vec<Unknown> = form.names.iter().map(|name| layout.node(name)).collect();
    let mut batches: Vec<Box<dyn DeviceBatch>> = Vec::new();
    for positive in [true, false] {
        layout.begin_device();
        let terms = linear_terms(form, &places, &mut layout, positive);
        if !terms.is_empty() {
            batches.push(Box::new(Batch(vec![Linear(Arc::new(terms))])));
        }
    }
    let graph = Arc::new(prepared.graph.clone());
    for (number, (wave, k)) in prepared.waves.iter().zip(&form.waves).enumerate() {
        layout.begin_device();
        let row = places[*k];
        let source = Source {
            name: wave.name.clone(),
            graph: Arc::clone(&graph),
            wave: wave.expression,
            rest: form.rest[*k],
            size: form.sizes[*k],
            row,
            slot: layout.entry(row, row),
            small: small.get(number).copied().unwrap_or(0.0),
        };
        batches.push(Box::new(Batch(vec![source])));
    }
    layout.begin_device();
    let curves = curves(form, &budget, &places, &mut layout);
    if !curves.rows.is_empty() {
        batches.push(Box::new(Batch(vec![Bent(Arc::new(curves))])));
    }
    // The solver takes a thousandth of its tolerances for a period.
    let options = Options {
        reltol: tolerance * 1e3,
        abstol: tolerance,
        vntol: tolerance,
        itl1: 200,
        ..Options::default()
    };
    let circuit = Circuit {
        title: "model".to_owned(),
        topology: layout.finish(),
        batches,
        options,
        nodesets: Vec::new(),
        initial_conditions: Vec::new(),
        events: None,
        detached: None,
    };
    Made { circuit, places, budget }
}

fn linear_terms(
    form: &Form,
    places: &[Unknown],
    layout: &mut CircuitLayout,
    positive: bool,
) -> Vec<Term> {
    let mut terms = Vec::new();
    for row in &form.rows {
        let place = places[row.unknown];
        let list = row.linear.iter().map(|term| (term, false));
        for ((k, factor), is_charge) in list.chain(row.charges.iter().map(|term| (term, true))) {
            let factor = row.weight * factor;
            if (factor > 0.0) == positive {
                terms.push(Term {
                    row: place,
                    column: places[*k],
                    slot: layout.entry(place, places[*k]),
                    factor: factor * form.sizes[*k],
                    rest: factor * form.rest[*k],
                    is_charge,
                });
            }
        }
        let constant = row.weight * row.constant;
        if constant != 0.0 && (constant > 0.0) == positive {
            // A term of the ground, which is zero.
            terms.push(Term {
                row: place,
                column: Unknown::GROUND,
                slot: layout.entry(place, Unknown::GROUND),
                factor: 0.0,
                rest: constant,
                is_charge: false,
            });
        }
    }
    terms
}

fn curves(
    form: &Arc<Form>,
    budget: &Arc<Budget>,
    places: &[Unknown],
    layout: &mut CircuitLayout,
) -> Curves {
    let mut steep: Vec<usize> = form.steep.iter().flat_map(|(_, on)| on.clone()).collect();
    steep.sort_unstable();
    steep.dedup();
    let place = |k: &usize| steep.binary_search(k).ok();
    let groups = form.steep.iter().map(|(_, on)| on.iter().filter_map(place).collect()).collect();
    let mut rows = Vec::new();
    for row in &form.rows {
        let Some(root) = row.bent else { continue };
        let mut slopes: std::collections::BTreeMap<usize, Vec<(usize, f64)>> =
            std::collections::BTreeMap::new();
        for (slope, meaning) in &row.slopes {
            for (k, factor) in meaning {
                slopes.entry(*k).or_default().push((*slope, *factor));
            }
        }
        let own = places[row.unknown];
        let slopes = slopes.into_iter();
        let slopes =
            slopes.map(|(k, factors)| (layout.entry(own, places[k]), k, factors)).collect();
        rows.push(Curve { row: own, weight: row.weight, root, slopes });
    }
    let steep = steep.iter().map(|k| (*k, layout.state())).collect();
    Curves {
        form: Arc::clone(form),
        budget: Arc::clone(budget),
        places: places.to_vec(),
        rows,
        steep,
        groups,
    }
}
