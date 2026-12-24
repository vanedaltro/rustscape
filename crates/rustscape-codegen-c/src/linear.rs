//! Code that solves the linear equations of an iteration.

use std::fmt::Write;

use rustscape_realtime::{BackwardStep, Elimination, FactorStep, Update};

use crate::layout::{positions, uses};

/// How many operations one solution takes, without the kernel.
pub(crate) fn operations(plan: &Elimination) -> usize {
    plan.factor.len() + plan.forward.len() + plan.backward.len()
}

/// The parts of the code, each a list of statements.
#[derive(Default)]
struct Parts {
    tables: String,
    factor: String,
    pivots: String,
    forward: String,
    backward: String,
}

/// Writes the functions `factor` and `substitute`.
pub(crate) fn write(to: &mut String, plan: &Elimination, straight: bool) {
    let mut parts = if straight { lines(plan) } else { loops(plan) };
    let kernel = !plan.kernel.rows.is_empty();
    if kernel {
        positions(&mut parts.tables, "kernel_rows", &plan.kernel.rows);
        positions(&mut parts.tables, "kernel_columns", &plan.kernel.columns);
        parts.pivots.push_str("    singular |= factor_kernel(m);\n");
        parts.forward.push_str("    solve_kernel(m);\n");
    }
    if !parts.tables.is_empty() {
        let _ = writeln!(to, "/* Positions for the linear equations. */\n{}", parts.tables);
    }
    if kernel {
        to.push_str(KERNEL);
    }
    let _ = write!(
        to,
        "/* Factors the matrix in m->cells in place, in an order that was chosen\n   \
         beforehand. */\n\
         static void factor(model *m)\n{{\n    int singular = 0;\n"
    );
    body(to, &[parts.factor, parts.pivots, "    m->singular = singular;\n".to_owned()]);
    to.push_str(
        "/* Solves with these factors: from m->right by equation to m->dx by unknown. */\n\
         static void substitute(model *m)\n{\n",
    );
    body(to, &[parts.forward, parts.backward]);
}

/// The rest of a function with the variables that it uses.
fn body(to: &mut String, parts: &[String]) {
    let text = parts.concat();
    for (name, declaration) in [
        ("cells", "real *const cells = m->cells;"),
        ("right", "real *const right = m->right;"),
        ("dx", "real *const dx = m->dx;"),
        ("group", "int group;"),
        ("n", "int n;"),
        ("a", "int a = 0;"),
        ("b", "int b = 0;"),
    ] {
        if uses(&text, name) {
            let _ = writeln!(to, "    {declaration}");
        }
    }
    let text = if text.contains("m->") || text.contains("(m)") || uses(&text, "right") {
        text
    } else {
        format!("    (void)m;\n{text}")
    };
    let _ = writeln!(to, "\n{text}}}\n");
}

/// One line for each operation.
fn lines(plan: &Elimination) -> Parts {
    let mut parts = Parts::default();
    for step in &plan.factor {
        let _ = match *step {
            FactorStep::Divide { cell, pivot } => {
                writeln!(parts.factor, "    cells[{cell}] = divide(cells[{cell}], cells[{pivot}]);")
            }
            FactorStep::Subtract { cell, left, right } => {
                writeln!(parts.factor, "    cells[{cell}] -= cells[{left}] * cells[{right}];")
            }
        };
    }
    for pivot in &plan.pivots {
        let _ = writeln!(parts.pivots, "    singular |= !is_usable(cells[{}]);", pivot.cell);
    }
    for Update { target, cell, source } in &plan.forward {
        let _ = writeln!(parts.forward, "    right[{target}] -= cells[{cell}] * right[{source}];");
    }
    for step in &plan.backward {
        let _ = match *step {
            BackwardStep::Subtract(Update { target, cell, source }) => {
                writeln!(parts.backward, "    right[{target}] -= cells[{cell}] * dx[{source}];")
            }
            BackwardStep::Divide(pivot) => writeln!(
                parts.backward,
                "    dx[{}] = divide(right[{}], cells[{}]);",
                pivot.column, pivot.row, pivot.cell
            ),
        };
    }
    parts
}

/// How many steps of one kind and then of the other follow each other, again
/// and again.
fn groups(kinds: impl Iterator<Item = bool>) -> Vec<u32> {
    let mut counts = vec![0, 0];
    for is_first in kinds {
        let last = counts.len() - 1;
        if !is_first {
            counts[last] += 1;
        } else if counts[last] == 0 {
            counts[last - 1] += 1;
        } else {
            counts.extend([1, 0]);
        }
    }
    counts
}

/// Loops over tables of positions.
fn loops(plan: &Elimination) -> Parts {
    let mut parts = Parts::default();
    let (mut divides, mut subtracts) = (Vec::new(), Vec::new());
    for step in &plan.factor {
        match *step {
            FactorStep::Divide { cell, pivot } => divides.extend([cell, pivot]),
            FactorStep::Subtract { cell, left, right } => subtracts.extend([cell, left, right]),
        }
    }
    let kinds = plan.factor.iter().map(|step| matches!(step, FactorStep::Divide { .. }));
    let divide = "cells[LIST[a]] = divide(cells[LIST[a]], cells[LIST[a + 1]]);";
    let subtract = "cells[LIST[b]] -= cells[LIST[b + 1]] * cells[LIST[b + 2]];";
    let lists = [
        ("factor_divides", divides, "a += 2", divide),
        ("factor_subtracts", subtracts, "b += 3", subtract),
    ];
    nest(&mut parts.tables, &mut parts.factor, "factor_groups", &groups(kinds), lists);

    if !plan.pivots.is_empty() {
        let cells: Vec<u32> = plan.pivots.iter().map(|pivot| pivot.cell).collect();
        positions(&mut parts.tables, "pivots", &cells);
        let _ = writeln!(
            parts.pivots,
            "    for (n = 0; n < {}; n++) {{\n        singular |= !is_usable(cells[pivots[n]]);\n    \
             }}",
            cells.len()
        );
    }

    let update = |u: &Update| [u.target, u.cell, u.source];
    let forward: Vec<u32> = plan.forward.iter().flat_map(update).collect();
    if !forward.is_empty() {
        positions(&mut parts.tables, "forward", &forward);
        let _ = writeln!(
            parts.forward,
            "    for (n = 0; n < {}; n += 3) {{\n        right[forward[n]] -= cells[forward[n + 1]] \
             * right[forward[n + 2]];\n    }}",
            forward.len()
        );
    }

    let (mut divides, mut subtracts) = (Vec::new(), Vec::new());
    for step in &plan.backward {
        match step {
            BackwardStep::Subtract(u) => subtracts.extend(update(u)),
            BackwardStep::Divide(pivot) => divides.extend([pivot.column, pivot.row, pivot.cell]),
        }
    }
    let kinds = plan.backward.iter().map(|step| matches!(step, BackwardStep::Subtract(_)));
    let subtract = "right[LIST[a]] -= cells[LIST[a + 1]] * dx[LIST[a + 2]];";
    let divide = "dx[LIST[b]] = divide(right[LIST[b + 1]], cells[LIST[b + 2]]);";
    let lists = [
        ("backward_subtracts", subtracts, "a += 3", subtract),
        ("backward_divides", divides, "b += 3", divide),
    ];
    nest(&mut parts.tables, &mut parts.backward, "backward_groups", &groups(kinds), lists);
    parts
}

/// A loop over groups with a loop for each of the two kinds of steps in it.
fn nest(
    tables: &mut String,
    to: &mut String,
    name: &str,
    counts: &[u32],
    lists: [(&str, Vec<u32>, &str, &str); 2],
) {
    if lists.iter().all(|(_, numbers, ..)| numbers.is_empty()) {
        return;
    }
    positions(tables, name, counts);
    let _ = writeln!(to, "    for (group = 0; group < {}; group += 2) {{", counts.len());
    for (offset, (list, numbers, advance, statement)) in lists.into_iter().enumerate() {
        if numbers.is_empty() {
            continue;
        }
        positions(tables, list, &numbers);
        let place = if offset == 0 { "group" } else { "group + 1" };
        let statement = statement.replace("LIST", list);
        let _ = writeln!(
            to,
            "        for (n = 0; n < (int){name}[{place}]; n++, {advance}) {{\n            \
             {statement}\n        }}"
        );
    }
    to.push_str("    }\n");
}

/// The part of the matrix without an order that suits all situations: a full
/// matrix, factored with Householder reflections.
const KERNEL: &str = "\
/* Applies the reflection of a column to another one, from this row on. */
static void reflect(const model *m, int column, const real *vector, real *to)
{
    const real first = m->reflections[column][0];
    const real scale = m->reflections[column][1];
    real sum = @ZERO;
    int row;

    for (row = column + 1; row < KERNEL; row++) {
        sum += vector[row] * to[row];
    }
    sum = scale * (first * to[column] + sum);
    to[column] -= sum * first;
    for (row = column + 1; row < KERNEL; row++) {
        to[row] -= sum * vector[row];
    }
}

/* Factors the few equations for which no order of elimination suits all
   conditions: a full matrix, column by column, with reflections. */
static int factor_kernel(model *m)
{
    real *const matrix = &m->cells[KERNEL_START];
    int singular = 0;
    int column, k;

    for (column = 0; column < KERNEL; column++) {
        real *const own = &matrix[column * KERNEL];
        const real diagonal = own[column];
        real above = @ZERO;
        real below = @ZERO;
        real end;
        int small;

        for (k = 0; k < column; k++) {
            above += own[k] * own[k];
        }
        for (k = column; k < KERNEL; k++) {
            below += own[k] * own[k];
        }
        end = @SQRT(below);
        end = diagonal > @ZERO ? -end : end;
        small = below <= @SINGULAR_SQUARE * (above + below) || !is_finite(below);
        singular |= small;
        m->reflections[column][0] = diagonal - end;
        m->reflections[column][1] = divide(@ONE, below - diagonal * end);
        own[column] = small ? @ZERO : end;
        for (k = column + 1; k < KERNEL; k++) {
            reflect(m, column, own, &matrix[k * KERNEL]);
        }
    }
    return singular;
}

static void solve_kernel(model *m)
{
    const real *const matrix = &m->cells[KERNEL_START];
    real part[KERNEL];
    int column, k;

    for (k = 0; k < KERNEL; k++) {
        part[k] = m->right[kernel_rows[k]];
    }
    for (column = 0; column < KERNEL; column++) {
        reflect(m, column, &matrix[column * KERNEL], part);
    }
    for (column = KERNEL - 1; column >= 0; column--) {
        const real *const upper = &matrix[column * KERNEL];
        part[column] = divide(part[column], upper[column]);
        for (k = 0; k < column; k++) {
            part[k] -= upper[k] * part[column];
        }
    }
    for (k = 0; k < KERNEL; k++) {
        m->dx[kernel_columns[k]] = part[k];
    }
}

";

#[cfg(test)]
mod tests {
    use super::groups;

    #[test]
    fn steps_of_two_kinds_are_grouped() {
        let count = |text: &str| groups(text.chars().map(|c| c == 'a'));
        assert_eq!(count(""), [0, 0]);
        assert_eq!(count("abb"), [1, 2]);
        assert_eq!(count("bbaab"), [0, 2, 2, 1]);
        assert_eq!(count("aab"), [2, 1]);
    }
}
