//! Decides flows that the equations leave open, such as the split between
//! parallel ideal switches.

use std::collections::{BTreeMap, BTreeSet, HashMap};

use rustscape_ir::{
    BinaryOp, DEFAULT_SIZE_LIMIT, Diagnostic, ExprId, Graph, HostFunction, Model, Origin,
};

use crate::fold::{binary, scale};
use crate::scalar::{Scalar, SymbolId, Symbols};

/// Everything needed to find and describe open flows.
pub(crate) struct Open<'a> {
    pub model: &'a Model,
    pub equations: &'a [Scalar],
    /// Values of eliminated unknowns.
    pub eliminated: &'a [(SymbolId, ExprId)],
    /// Equations and unknowns that have too few equations between them.
    pub rows: Vec<usize>,
    pub unknowns: Vec<SymbolId>,
}

impl Open<'_> {
    /// Returns equations that choose the smallest flows, and the names of the
    /// flows they share. `None` if something other than a flow is open.
    pub fn share(
        &self,
        graph: &mut Graph,
        symbols: &Symbols,
        flows: &BTreeSet<SymbolId>,
    ) -> Option<(Vec<Scalar>, Vec<SymbolId>)> {
        // Only flows may change along a direction, so all else counts as known. That
        // includes rates of change, such as those of two shafts that parallel clutches join.
        let open: Vec<SymbolId> =
            self.unknowns.iter().copied().filter(|unknown| flows.contains(unknown)).collect();
        let mut rows = Vec::new();
        for &row in &self.rows {
            let residual = self.equations[row].residual;
            let mut entries: BTreeMap<SymbolId, f64> = BTreeMap::new();
            for unknown in symbols.unknowns(graph, residual) {
                if !open.contains(&symbols.base(unknown)) {
                    continue;
                }
                if symbols.get(unknown).order > 0 {
                    return None;
                }
                let factor = slope(graph, &self.model.hosts, residual, unknown)?;
                entries.insert(unknown, factor);
            }
            rows.push(entries);
        }
        let directions = undetermined(rows, &open);
        if directions.len() + self.rows.len() != self.unknowns.len() {
            return None;
        }
        let mut shared = BTreeSet::new();
        let mut added = Vec::new();
        for direction in directions {
            // Every flow that can change, with its change along `direction`.
            let mut moving: Vec<(SymbolId, f64, ExprId)> = Vec::new();
            for (&unknown, &change) in &direction {
                let value = unknown.expr(graph);
                moving.push((unknown, change, value));
            }
            for &(unknown, value) in self.eliminated {
                if !flows.contains(&unknown) {
                    continue;
                }
                let mut change = 0.0;
                for (&source, &amount) in &direction {
                    if symbols.unknowns(graph, value).contains(&source) {
                        change += amount * slope(graph, &self.model.hosts, value, source)?;
                    }
                }
                if change != 0.0 {
                    moving.push((unknown, change, value));
                }
            }
            // The sum of squares is smallest where its slope is zero.
            let mut sum = graph.constant(0.0);
            for (unknown, change, value) in moving {
                let size = self.model.variables[symbols.get(unknown).variable.index()]
                    .nominal
                    .unwrap_or(1.0);
                let term = scale(graph, change / (size * size), value);
                sum = binary(graph, BinaryOp::Add, sum, term);
                shared.insert(unknown);
            }
            added.push(Scalar { residual: sum, source: None });
        }
        Some((added, shared.into_iter().collect()))
    }

    /// Explains which flows are open.
    pub fn describe(&self, symbols: &Symbols, shared: &[SymbolId], allowed: bool) -> Diagnostic {
        let names: Vec<String> = shared.iter().map(|id| symbols.name(self.model, *id)).collect();
        let list = names.join(", ");
        let mut message = if allowed {
            Diagnostic::note(
                "open-flows",
                format!("parallel paths without resistance leave these flows open: {list}"),
            )
            .help("the smallest flows were chosen, which splits them evenly between equal paths")
        } else {
            Diagnostic::error(
                "open-flows",
                format!("parallel paths without resistance leave these flows undetermined: {list}"),
            )
            .help("add resistance to one path, or allow flows to be shared")
        };
        for (id, name) in shared.iter().zip(names) {
            let variable = &self.model.variables[symbols.get(*id).variable.index()];
            message = message.at(&variable.origin, format!("`{name}`"));
        }
        message
    }
}

/// The constant slope of an expression by an unknown.
fn slope(
    graph: &mut Graph,
    hosts: &[HostFunction],
    root: ExprId,
    unknown: SymbolId,
) -> Option<f64> {
    let atom = unknown.expr(graph);
    let slope = graph.differentiate(root, atom, hosts, DEFAULT_SIZE_LIMIT).ok()?.expression;
    let slope = slope.map(|s| graph.rewrite(&[s], |graph, op, _| crate::fold::simplify(graph, op)));
    slope.map_or(Some(0.0), |s| graph.as_constant(s[0]))
}

/// Directions in which the unknowns can change without violating the rows.
fn undetermined(
    rows: Vec<BTreeMap<SymbolId, f64>>,
    unknowns: &[SymbolId],
) -> Vec<BTreeMap<SymbolId, f64>> {
    let mut solved: Vec<(SymbolId, BTreeMap<SymbolId, f64>)> = Vec::new();
    for mut row in rows {
        for (pivot, other) in &solved {
            subtract(&mut row, *pivot, other);
        }
        let largest = row.iter().max_by(|a, b| a.1.abs().total_cmp(&b.1.abs()));
        let Some((&pivot, &size)) = largest else { continue };
        for value in row.values_mut() {
            *value /= size;
        }
        for (_, other) in &mut solved {
            subtract(other, pivot, &row);
        }
        solved.push((pivot, row));
    }
    let pivots: HashMap<SymbolId, &BTreeMap<SymbolId, f64>> =
        solved.iter().map(|(pivot, row)| (*pivot, row)).collect();
    unknowns
        .iter()
        .filter(|unknown| !pivots.contains_key(unknown))
        .map(|&free| {
            let dependent = solved
                .iter()
                .filter_map(|(pivot, row)| row.get(&free).map(|value| (*pivot, -value)));
            std::iter::once((free, 1.0)).chain(dependent).collect()
        })
        .collect()
}

/// Removes `pivot` from a row with the help of a row in which it is one.
fn subtract(row: &mut BTreeMap<SymbolId, f64>, pivot: SymbolId, other: &BTreeMap<SymbolId, f64>) {
    let Some(factor) = row.get(&pivot).copied() else { return };
    for (unknown, value) in other {
        let entry = row.entry(*unknown).or_insert(0.0);
        let old = entry.abs();
        *entry -= factor * value;
        if entry.abs() <= 1e-12 * old.max((factor * value).abs()) {
            row.remove(unknown);
        }
    }
}

/// Unknowns that take part in a conservation equation.
pub(crate) fn flows(
    model: &Model,
    graph: &Graph,
    symbols: &Symbols,
    equations: &[Scalar],
) -> BTreeSet<SymbolId> {
    equations
        .iter()
        .filter(|equation| {
            equation.source.is_some_and(|source| {
                matches!(model.equations[source].origin, Origin::Generated { .. })
            })
        })
        .flat_map(|equation| symbols.unknowns(graph, equation.residual))
        .collect()
}
