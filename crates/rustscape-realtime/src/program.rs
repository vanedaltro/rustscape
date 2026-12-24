//! Expressions as lists of operations, in the form that a [`StepPlan`] holds.
//!
//! [`StepPlan`]: crate::StepPlan

use std::collections::HashMap;

use rustscape_ir::{BinaryOp, Diagnostic, ExprId, Graph, Op, Partial, Table, TableId, UnaryOp};

/// Where a number comes from or goes to.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Operand {
    /// Simulation time in seconds.
    Time,
    /// The value of a symbol: a variable or a derivative.
    Symbol(u32),
    /// A number that events remember.
    Latch(u32),
    /// The value of an adjustable parameter.
    Parameter(u32),
    /// A condition or whole number that keeps its value while equations are
    /// solved.
    Held(u32),
    /// A number.
    Constant(f64),
    /// The result of an earlier operation of the same program.
    Work(u32),
}

/// One operation. True is one and false is zero.
#[derive(Debug, Clone, PartialEq)]
pub enum Operation {
    /// An operation on one value; see [`rustscape_ir::Number::unary`].
    Unary(UnaryOp, Operand),
    /// An operation on two values; see [`rustscape_ir::Number::binary`].
    Binary(BinaryOp, Operand, Operand),
    /// The second if the first is not zero, otherwise the third. Both have been
    /// computed.
    Select(Operand, Operand, Operand),
    /// The value or a derivative of a table.
    Lookup {
        /// Position in [`StepPlan::tables`](crate::StepPlan::tables).
        table: u32,
        /// Which derivative.
        partial: Partial,
        /// One operand for each coordinate.
        point: Vec<Operand>,
    },
    /// Whether a point lies within the data of a table.
    Inside {
        /// Position in [`StepPlan::tables`](crate::StepPlan::tables).
        table: u32,
        /// One operand for each coordinate.
        point: Vec<Operand>,
    },
}

/// Operations without branches or loops.
///
/// Operation number `k` writes `Work(k)` and reads only results before it.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Program {
    /// What to compute, in order.
    pub operations: Vec<Operation>,
    /// Where the results are after that.
    pub results: Vec<Operand>,
}

/// Which numbers the variables of a graph stand for.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Names {
    /// Variables from here on are latches.
    pub symbols: usize,
}

/// Collects the tables of all programs.
#[derive(Debug, Default)]
pub(crate) struct Tables {
    pub list: Vec<Table>,
    known: HashMap<TableId, u32>,
}

impl Tables {
    fn position(&mut self, graph: &Graph, id: TableId) -> u32 {
        *self.known.entry(id).or_insert_with(|| {
            self.list.push(graph.table(id).clone());
            index(self.list.len() - 1)
        })
    }
}

/// A position in one of the lists of a plan.
pub(crate) fn index(position: usize) -> u32 {
    u32::try_from(position).expect("fewer than 2^32 entries")
}

/// Translates scalar expressions. Those in `held` are not computed; their
/// values are given.
pub(crate) fn translate(
    graph: &Graph,
    roots: &[ExprId],
    held: &[ExprId],
    names: Names,
    tables: &mut Tables,
) -> Result<Program, Diagnostic> {
    let mut places: HashMap<ExprId, Operand> =
        held.iter().enumerate().map(|(k, id)| (*id, Operand::Held(index(k)))).collect();
    let mut needed = Vec::new();
    let mut seen: std::collections::HashSet<ExprId> = places.keys().copied().collect();
    let mut pending = roots.to_vec();
    while let Some(id) = pending.pop() {
        if seen.insert(id) {
            needed.push(id);
            pending.extend(graph.op(id).operands());
        }
    }
    // Operands always have smaller numbers than what uses them.
    needed.sort_unstable();
    let mut operations = Vec::new();
    for id in needed {
        let all = |list: &[ExprId]| list.iter().map(|id| places[id]).collect::<Vec<_>>();
        let operation = match graph.op(id) {
            Op::Constant(bits) => {
                places.insert(id, Operand::Constant(f64::from_bits(*bits)));
                continue;
            }
            Op::Time => {
                places.insert(id, Operand::Time);
                continue;
            }
            Op::Variable(variable) => {
                let k = variable.index();
                let place = match k.checked_sub(names.symbols) {
                    None => Operand::Symbol(index(k)),
                    Some(latch) => Operand::Latch(index(latch)),
                };
                places.insert(id, place);
                continue;
            }
            Op::Parameter(parameter) => {
                places.insert(id, Operand::Parameter(index(parameter.index())));
                continue;
            }
            // It only marks conditions, and has no effect on the value.
            Op::Unary(UnaryOp::Quiet, a) => {
                places.insert(id, places[a]);
                continue;
            }
            Op::Unary(op, a) => Operation::Unary(*op, places[a]),
            Op::Binary(op, a, b) => Operation::Binary(*op, places[a], places[b]),
            Op::Select(condition, yes, no) => {
                Operation::Select(places[condition], places[yes], places[no])
            }
            Op::Lookup(table, partial, point) => Operation::Lookup {
                table: tables.position(graph, *table),
                partial: *partial,
                point: all(point),
            },
            Op::Inside(table, point) => {
                Operation::Inside { table: tables.position(graph, *table), point: all(point) }
            }
            op => {
                return Err(Diagnostic::error(
                    "no-fixed-cost",
                    format!("the operation {op:?} cannot run at a fixed cost"),
                ));
            }
        };
        places.insert(id, Operand::Work(index(operations.len())));
        operations.push(operation);
    }
    Ok(Program { operations, results: roots.iter().map(|root| places[root]).collect() })
}
