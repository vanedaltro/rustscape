//! Explains why a system cannot be solved, in terms of the model.

use std::collections::BTreeSet;

use rustscape_ir::{Diagnostic, Graph, Model};

use crate::scalar::{Scalar, SymbolId, SymbolKind, Symbols};
use crate::structure::Incidence;

/// More items than this are summarised.
const MANY: usize = 12;

pub(crate) struct Problem<'a> {
    pub model: &'a Model,
    pub graph: &'a Graph,
    pub symbols: &'a Symbols,
    pub equations: &'a [Scalar],
}

/// Which base unknowns each equation contains, at any derivative order.
pub(crate) fn incidence(
    graph: &Graph,
    symbols: &Symbols,
    equations: &[Scalar],
    bases: &[SymbolId],
) -> Incidence {
    let position = crate::tear::positions(bases);
    let rows = equations
        .iter()
        .map(|equation| {
            let unknowns = symbols.unknowns(graph, equation.residual);
            let mut row: Vec<usize> =
                unknowns.iter().filter_map(|u| position.get(&symbols.base(*u)).copied()).collect();
            row.sort_unstable();
            row.dedup();
            row
        })
        .collect();
    Incidence { rows, columns: bases.len() }
}

fn listed(names: &[String]) -> String {
    if names.len() <= MANY {
        return names.join(", ");
    }
    format!("{} and {} more", names[..MANY].join(", "), names.len() - MANY)
}

impl Problem<'_> {
    fn owner(&self, source: usize) -> String {
        self.model.in_words(&self.model.equations[source].owner)
    }

    fn name(&self, id: SymbolId) -> String {
        self.model.in_words(&self.symbols.name(self.model, id))
    }

    /// Adds a label for each model equation in a list.
    pub fn label(&self, mut message: Diagnostic, rows: &[usize]) -> Diagnostic {
        let sources: BTreeSet<usize> =
            rows.iter().filter_map(|row| self.equations[*row].source).collect();
        for &source in sources.iter().take(MANY) {
            let equation = &self.model.equations[source];
            let text = self.model.equation_text(equation).filter(|text| !text.contains('#'));
            let text = text.map_or_else(String::new, |text| format!(": {text}"));
            message = message.at(&equation.origin, format!("{}{text}", self.owner(source)));
        }
        message
    }

    fn owners(&self, rows: &[usize]) -> String {
        let mut names: Vec<String> = Vec::new();
        for source in rows.iter().filter_map(|row| self.equations[*row].source) {
            let name = self.owner(source);
            if !names.contains(&name) {
                names.push(name);
            }
        }
        listed(&names)
    }

    /// Reports equations without enough unknowns, or if there are none,
    /// unknowns without enough equations.
    pub fn structure(&self) -> Vec<Diagnostic> {
        let bases: Vec<SymbolId> = (0..self.symbols.list.len())
            .map(SymbolId::new)
            .filter(|id| {
                let symbol = self.symbols.get(*id);
                symbol.kind == SymbolKind::Unknown && symbol.order == 0
            })
            .collect();
        let incidence = incidence(self.graph, self.symbols, self.equations, &bases);
        let pairs = incidence.matching();
        let mut messages = Vec::new();
        let mut covered = BTreeSet::new();
        for row in (0..self.equations.len()).filter(|row| pairs.rows[*row].is_none()) {
            let (rows, columns) = incidence.alternating(&pairs.columns, row);
            if rows.iter().all(|row| covered.contains(row)) {
                continue;
            }
            covered.extend(rows.iter().copied());
            let names: Vec<String> =
                columns.iter().map(|c| self.name(bases[*c]).trim_matches('`').to_owned()).collect();
            let message = if names.is_empty() {
                format!("an equation of {} contains no unknown", self.owners(&rows))
            } else {
                format!(
                    "{} have {} equations for only {} unknowns: {}",
                    self.owners(&rows),
                    rows.len(),
                    names.len(),
                    listed(&names)
                )
            };
            let message = Diagnostic::error("too-many-equations", message)
                .help("remove one of these equations or components, or add one that gives way");
            messages.push(self.label(message, &rows));
        }
        if !messages.is_empty() {
            return messages;
        }
        let transposed = incidence.transpose();
        let mut covered = BTreeSet::new();
        for column in (0..bases.len()).filter(|c| pairs.columns[*c].is_none()) {
            let (columns, rows) = transposed.alternating(&pairs.rows, column);
            if columns.iter().all(|column| covered.contains(column)) {
                continue;
            }
            covered.extend(columns.iter().copied());
            let names: Vec<String> = columns.iter().map(|c| self.name(bases[*c])).collect();
            let message = if rows.is_empty() {
                format!("no equation determines {}", listed(&names))
            } else {
                format!(
                    "{} unknowns have only {} equations: {}",
                    names.len(),
                    rows.len(),
                    listed(&names)
                )
            };
            let mut message = Diagnostic::error("too-few-equations", message)
                .help("add an equation or component that determines one of them");
            for (column, name) in columns.iter().zip(&names).take(MANY) {
                let symbol = self.symbols.get(bases[*column]);
                let origin = &self.model.variables[symbol.variable.index()].origin;
                message = message.at(origin, name.clone());
            }
            messages.push(self.label(message, &rows));
        }
        messages
    }

    /// Reports an equation that contradicts or repeats others although the
    /// structure looks sound.
    pub fn dependent(&self, rows: &[usize], contradiction: bool) -> Diagnostic {
        let owners = self.owners(rows);
        let message = if contradiction {
            let text = format!("an equation of {owners} contradicts the others");
            Diagnostic::error("contradiction", text)
        } else {
            let text = format!("an equation of {owners} only repeats others");
            Diagnostic::error("redundant-equation", text)
        };
        self.label(message, rows)
    }

    /// Reports unknowns that are not all determined although equations contain
    /// them, because they are multiplied by zero there. `rows` are the equations
    /// that say too much about the others.
    pub fn undetermined(&self, rows: &[usize], open: &[SymbolId]) -> Diagnostic {
        let names: Vec<String> = open.iter().map(|id| self.name(*id)).collect();
        let what = if names.is_empty() {
            "these equations cannot be solved here".to_owned()
        } else {
            format!("the equations do not determine all of {} here", listed(&names))
        };
        let repeats = if rows.is_empty() {
            String::new()
        } else {
            format!(", and equations of {} only repeat each other", self.owners(rows))
        };
        let mut message = Diagnostic::error("redundant-equation", format!("{what}{repeats}")).help(
            "a factor of zero can take a variable out of an equation, as in a valve that is shut; \
             add something that stores or leaks a little there",
        );
        for (id, name) in open.iter().zip(names).take(MANY) {
            let variable = &self.model.variables[self.symbols.get(*id).variable.index()];
            message = message.at(&variable.origin, name);
        }
        self.label(message, rows)
    }
}
