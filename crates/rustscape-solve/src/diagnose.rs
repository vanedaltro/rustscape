//! Messages about problems during a run. `docs/language/diagnostics.md` lists
//! their codes.

use rustscape_compile::{SymbolId, System};
use rustscape_ir::{Diagnostic, Model};

/// How many culprits a message names.
const NAMED: usize = 3;

/// Positions of the largest values, largest first. Values that are not numbers
/// come first of all.
pub(crate) fn largest(sizes: impl IntoIterator<Item = f64>) -> Vec<usize> {
    let mut list: Vec<(usize, f64)> = sizes
        .into_iter()
        .map(|size| if size.is_nan() { f64::INFINITY } else { size.abs() })
        .enumerate()
        .filter(|(_, size)| *size > 0.0)
        .collect();
    let order = |a: &(usize, f64), b: &(usize, f64)| b.1.total_cmp(&a.1).then(a.0.cmp(&b.0));
    // Large models have many thousands, of which hardly any matter.
    if list.len() > NAMED {
        list.select_nth_unstable_by(NAMED, order);
        list.truncate(NAMED);
    }
    list.sort_by(order);
    list.into_iter().take(NAMED).map(|(position, _)| position).collect()
}

/// Names variables in a message and points at their declarations.
pub(crate) fn blame_symbols(
    mut message: Diagnostic,
    model: &Model,
    system: &System,
    symbols: &[SymbolId],
) -> Diagnostic {
    for &id in symbols {
        let variable = &model.variables[system.symbol(id).variable.index()];
        message = message
            .at(&variable.origin, format!("{} changes the most", model.in_words(&system.name(id))));
    }
    message
}

/// Points at the model equations behind equations of a system.
pub(crate) fn blame_equations(
    mut message: Diagnostic,
    model: &Model,
    system: &System,
    equations: &[usize],
) -> Diagnostic {
    for &position in equations {
        let Some(equation) = system.source(position) else { continue };
        let owner = model.in_words(&equation.owner);
        let text = model.equation_text(equation).filter(|text| !text.contains('#'));
        let text = text.map_or_else(String::new, |t| format!(": {t}"));
        message = message.at(&equation.origin, format!("{owner} is not satisfied{text}"));
    }
    message
}
