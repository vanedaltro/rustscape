//! Derivatives without expressions for them.
//!
//! An expression for each derivative is best where few variables meet. The force
//! between two solids is a long formula with 18 of them, and its derivatives are
//! ten times as long as itself. For such equations it is faster to compute them
//! once with their local derivatives, and then to follow small changes of several
//! variables at a time through those operations that matter for these values.

use std::cell::Cell;
use std::collections::HashMap;

use rustscape_compile::simplify;
use rustscape_ir::{
    BinaryOp, DEFAULT_SIZE_LIMIT, Diagnostic, ExprId, Graph, HostFunction, MAX_AXES, Number, Op,
    UnaryOp,
};

use super::{Inputs, Instruction, Tape};
use crate::constrained::{terms_with_symbols, variable};
use crate::dual::Dual;

/// How many changes are followed together.
const WIDTH: usize = 8;

/// The fewest derivatives of single operations for which expressions are too long.
const LONG: usize = 20_000;

/// The most variables on which one operation of such equations depends.
const MOST: usize = 64;

/// Derivatives of equations by symbols.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Slopes {
    /// An expression for each.
    Listed(Tape),
    Swept(Sweep),
}

/// How to find derivatives from the operations of the equations.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Sweep {
    equations: Tape,
    /// Whether a register changes with any of the symbols.
    moves: Vec<bool>,
    /// The registers of the symbols that move in each pass, with their places.
    seeds: Vec<Vec<(u32, u8)>>,
    /// The pass, register and place of each result.
    results: Vec<(u32, u32, u8)>,
}

/// The change of a register from those of two others.
#[derive(Debug, Clone, Copy)]
struct Link {
    to: u32,
    from: [u32; 2],
    by: [f64; 2],
}

/// Space that is used again.
#[derive(Default)]
struct Work {
    values: Vec<f64>,
    needed: Vec<bool>,
    links: Vec<Link>,
    /// Where the change of a register is in `changes`.
    places: Vec<u32>,
    changes: Vec<[f64; WIDTH]>,
}

thread_local! {
    static WORK: Cell<Work> = Cell::new(Work::default());
}

/// For each expression, the variables that change it, if there are few. `None`
/// also if there are operations whose slopes need the host.
fn movers(graph: &Graph, order: &[ExprId]) -> Option<HashMap<ExprId, Vec<u32>>> {
    let mut found: HashMap<ExprId, Vec<u32>> = HashMap::with_capacity(order.len());
    for id in order {
        let steady = |op: &BinaryOp| {
            use BinaryOp::{
                Add, Atan2, Divide, Maximum, Minimum, Modulo, Multiply, Power, Subtract,
            };
            !matches!(
                op,
                Add | Atan2 | Divide | Maximum | Minimum | Modulo | Multiply | Power | Subtract
            )
        };
        let from: Vec<ExprId> = match graph.op(*id) {
            Op::Variable(own) => {
                found.insert(*id, vec![super::number(own.index())]);
                continue;
            }
            Op::Call(..) | Op::CallDifference(..) => return None,
            Op::Select(_, yes, no) => vec![*yes, *no],
            Op::Unary(UnaryOp::Not | UnaryOp::Sign | UnaryOp::Floor | UnaryOp::Ceil, _)
            | Op::Inside(..)
            | Op::Draw(..) => Vec::new(),
            Op::Binary(op, ..) if steady(op) => Vec::new(),
            op => op.operands(),
        };
        let mut all: Vec<u32> = Vec::new();
        for operand in from {
            let own = &found[&operand];
            if all.is_empty() {
                all.clone_from(own);
            } else if all != *own {
                all.extend(own);
                all.sort_unstable();
                all.dedup();
            }
        }
        if all.len() > MOST {
            return None;
        }
        found.insert(*id, all);
    }
    Some(found)
}

/// Whether following changes is likely to be faster than an expression for each
/// derivative, of which there are as many as `work`.
///
/// Each pass costs some four thirds of an evaluation of the operations that matter,
/// and finding these costs one more. What a choice leaves out does not matter: with
/// one choice in ten operations, as in contacts, half of them were left. Smooth
/// equations, such as those of beams, have none to leave out, and expressions were
/// almost twice as fast for them.
fn pays_off(graph: &Graph, order: &[ExprId], work: usize, passes: usize) -> bool {
    let is_choice = |id: &&ExprId| {
        matches!(
            graph.op(**id),
            Op::Select(..) | Op::Binary(BinaryOp::Maximum | BinaryOp::Minimum, ..)
        )
    };
    let choices = order.iter().filter(is_choice).count();
    let left = order.len().saturating_sub(5 * choices).max(order.len() / 4);
    (3 + 4 * passes) * left < 2 * work
}

impl Sweep {
    /// Finds the pairs of an equation and one of its symbols, among those that
    /// count, if this way is likely to be the faster one.
    fn new(
        graph: &Graph,
        rows: &[ExprId],
        counts: impl Fn(usize) -> bool,
        (symbols, parameters): (usize, usize),
        held: &[ExprId],
    ) -> Option<(Self, Vec<(usize, usize)>)> {
        let order = graph.reachable(rows);
        if order.len() * MOST < LONG {
            return None;
        }
        let lists = movers(graph, &order)?;
        let work: usize = lists.values().map(Vec::len).sum();
        if work < LONG {
            return None;
        }
        let mut pairs = Vec::new();
        // Symbols of one equation move at different places.
        let mut meets: Vec<Vec<usize>> = vec![Vec::new(); symbols];
        for (row, root) in rows.iter().enumerate() {
            let own = lists[root].iter().map(|symbol| *symbol as usize);
            let own: Vec<usize> = own.filter(|symbol| counts(*symbol)).collect();
            pairs.extend(own.iter().map(|symbol| (row, *symbol)));
            for symbol in &own {
                meets[*symbol].extend(&own);
            }
        }
        let mut lanes: Vec<Option<usize>> = vec![None; symbols];
        for symbol in 0..symbols {
            if !meets[symbol].is_empty() {
                let mut taken: Vec<usize> =
                    meets[symbol].iter().filter_map(|other| lanes[*other]).collect();
                taken.sort_unstable();
                taken.dedup();
                let free = taken.iter().enumerate().position(|(k, lane)| k != *lane);
                lanes[symbol] = Some(free.unwrap_or(taken.len()));
            }
        }
        let passes = lanes.iter().flatten().max()? / WIDTH + 1;
        if !pays_off(graph, &order, work, passes) {
            return None;
        }
        let equations = Tape::new(graph, rows, symbols, parameters, held);
        let split = |lane: usize| Some((lane / WIDTH, u8::try_from(lane % WIDTH).ok()?));
        let mut seeds = vec![Vec::new(); passes];
        let mut moves = vec![false; equations.registers()];
        for (symbol, lane) in lanes.iter().enumerate() {
            if let Some((pass, place)) = lane.and_then(split) {
                seeds[pass].push((super::number(1 + symbol), place));
                moves[1 + symbol] = true;
            }
        }
        let first = equations.given();
        for (k, instruction) in equations.instructions.iter().enumerate() {
            let on = |register: &u32| moves[*register as usize];
            moves[first + k] = match instruction {
                Instruction::Unary(_, a) => on(a),
                Instruction::Binary(_, a, b) | Instruction::Select(_, a, b) => on(a) || on(b),
                Instruction::Lookup(_, _, list) => list.iter().any(on),
                _ => false,
            };
        }
        let result = |(row, symbol): &(usize, usize)| {
            let (pass, place) = split(lanes[*symbol]?)?;
            Some((super::number(pass), equations.outputs[*row], place))
        };
        let results = pairs.iter().map(result).collect::<Option<Vec<_>>>()?;
        Some((Self { equations, moves, seeds, results }, pairs))
    }

    /// Lists what each needed register takes over from others, the last first.
    fn trace(&self, work: &mut Work) {
        let Work { values, needed, links, .. } = work;
        let equations = &self.equations;
        let first = equations.given();
        needed.clear();
        needed.resize(values.len(), false);
        links.clear();
        equations.outputs.iter().for_each(|k| needed[*k as usize] = self.moves[*k as usize]);
        for (k, instruction) in equations.instructions.iter().enumerate().rev() {
            if !needed[first + k] {
                continue;
            }
            let to = super::number(first + k);
            let moves = |register: u32| self.moves[register as usize];
            let value = |register: u32| values[register as usize];
            let dual = |register: u32, slope: bool| Dual {
                value: value(register),
                slope: if slope { 1.0 } else { 0.0 },
            };
            let mut link = |from: [u32; 2], by: [f64; 2]| {
                for (from, by) in from.into_iter().zip(by) {
                    // The register of time stands for nothing.
                    needed[from as usize] |= by != 0.0 && from != 0;
                }
                links.push(Link { to, from, by });
            };
            match instruction {
                Instruction::Unary(op, a) => {
                    link([*a, 0], [dual(*a, true).unary(*op).slope, 0.0]);
                }
                Instruction::Binary(op, a, b) => {
                    let by = |one: bool| {
                        let own = if one { *a } else { *b };
                        if !moves(own) {
                            return 0.0;
                        }
                        match op {
                            BinaryOp::Add => 1.0,
                            BinaryOp::Subtract => f64::from(i8::from(one) * 2 - 1),
                            BinaryOp::Multiply => value(if one { *b } else { *a }),
                            _ => dual(*a, one).binary(*op, dual(*b, !one)).slope,
                        }
                    };
                    let by = [by(true), by(false)];
                    link([if moves(*a) { *a } else { 0 }, if moves(*b) { *b } else { 0 }], by);
                }
                Instruction::Select(c, a, b) => {
                    let chosen = if value(*c) == 0.0 { *b } else { *a };
                    let by = if moves(chosen) { 1.0 } else { 0.0 };
                    link([if moves(chosen) { chosen } else { 0 }, 0], [by, 0.0]);
                }
                Instruction::Lookup(table, partial, list) => {
                    let table = &equations.tables[*table as usize];
                    let count = table.axes().len();
                    let slope = |axis: usize| {
                        let mut point = list.map(|register| dual(register, false));
                        point[axis].slope = 1.0;
                        table.evaluate_with(*partial, &point[..count]).slope
                    };
                    let mut list = (0..count).filter(|axis| moves(list[*axis]));
                    let mut parts = [(0, 0.0); MAX_AXES];
                    for (part, axis) in parts.iter_mut().zip(&mut list) {
                        *part = (axis, slope(axis));
                    }
                    let Instruction::Lookup(_, _, list) = instruction else { continue };
                    let from = |(axis, by): (usize, f64)| if by == 0.0 { 0 } else { list[axis] };
                    // The first is done last and begins with nothing.
                    for part in parts[1..].iter().rev().filter(|part| part.1 != 0.0) {
                        link([from(*part), to], [part.1, 1.0]);
                    }
                    link([from(parts[0]), 0], [parts[0].1, 0.0]);
                }
                _ => {}
            }
        }
    }

    fn run(&self, inputs: &Inputs) -> Vec<f64> {
        let mut work = WORK.take();
        self.equations.fill(inputs, &mut work.values);
        self.trace(&mut work);
        let Work { needed, links, places, changes, .. } = &mut work;
        // Only registers that matter get a place. The first place is always zero.
        places.clear();
        places.resize(needed.len(), 0);
        let mut count = 1;
        let mut place = |register: u32, places: &mut Vec<u32>| {
            places[register as usize] = count;
            count += 1;
        };
        for (register, _) in self.seeds.iter().flatten() {
            place(*register, places);
        }
        links.reverse();
        for link in links.iter_mut() {
            link.from = link.from.map(|register| places[register as usize]);
            if places[link.to as usize] == 0 {
                place(link.to, places);
            } else {
                // A register takes over from more than two others.
                link.from[1] = places[link.to as usize];
            }
            link.to = places[link.to as usize];
        }
        changes.clear();
        changes.resize(count as usize, [0.0; WIDTH]);
        let finite = links.iter().all(|link| link.by.iter().all(|by| by.is_finite()));
        let mut found = vec![0.0; self.results.len()];
        for (pass, seeds) in self.seeds.iter().enumerate() {
            for (register, _) in self.seeds.iter().flatten() {
                changes[places[*register as usize] as usize] = [0.0; WIDTH];
            }
            for (register, lane) in seeds {
                changes[places[*register as usize] as usize][usize::from(*lane)] = 1.0;
            }
            if finite {
                follow(links, changes, |change, by| change * by);
            } else {
                // Nothing times infinity is nothing.
                follow(links, changes, |change, by| if change == 0.0 { 0.0 } else { change * by });
            }
            for (found, (own, register, lane)) in found.iter_mut().zip(&self.results) {
                if *own as usize == pass {
                    *found = changes[places[*register as usize] as usize][usize::from(*lane)];
                }
            }
        }
        WORK.set(work);
        found
    }
}

#[inline]
fn follow(links: &[Link], changes: &mut [[f64; WIDTH]], times: impl Fn(f64, f64) -> f64) {
    for Link { to, from: [a, b], by: [p, q] } in links {
        let (a, b) = (changes[*a as usize], changes[*b as usize]);
        let to = &mut changes[*to as usize];
        for k in 0..WIDTH {
            to[k] = times(a[k], *p) + times(b[k], *q);
        }
    }
}

impl Slopes {
    /// Prepares the derivatives of equations by all symbols that count, and says
    /// to which equation and symbol each belongs.
    ///
    /// # Errors
    ///
    /// Fails if they are too complex.
    pub fn new(
        graph: &mut Graph,
        rows: &[ExprId],
        hosts: &[HostFunction],
        counts: impl Fn(usize) -> bool,
        sizes: (usize, usize),
        held: &[ExprId],
    ) -> Result<(Self, Vec<(usize, usize)>), Diagnostic> {
        if let Some((sweep, pairs)) = Sweep::new(graph, rows, &counts, sizes, held) {
            return Ok((Self::Swept(sweep), pairs));
        }
        let (mut slopes, mut pairs) = (Vec::new(), Vec::new());
        // Equations share parts, such as the forces of one contact.
        let mut derived: HashMap<usize, HashMap<ExprId, Option<ExprId>>> = HashMap::new();
        let mut simplified = HashMap::new();
        for (row, &root) in rows.iter().enumerate() {
            for (symbol, term) in terms_with_symbols(graph, root) {
                if !counts(symbol) {
                    continue;
                }
                let atom = variable(graph, symbol);
                let known = derived.entry(symbol).or_default();
                let slope =
                    graph.differentiate_again(term, atom, hosts, DEFAULT_SIZE_LIMIT, known)?;
                let Some(slope) = slope.expression else { continue };
                slopes.push(graph.rewrite_again(slope, &mut simplified, simplify));
                pairs.push((row, symbol));
            }
        }
        Ok((Self::Listed(Tape::new(graph, &slopes, sizes.0, sizes.1, held)), pairs))
    }

    pub fn run(&self, inputs: &Inputs, work: &mut Vec<f64>, results: &mut Vec<f64>) {
        match self {
            Self::Listed(tape) => tape.run(inputs, work, results),
            Self::Swept(sweep) => *results = sweep.run(inputs),
        }
    }
}

#[cfg(test)]
mod tests {
    use rustscape_ir::{Extrapolation, Interpolation, Library, Partial};

    use super::*;
    use crate::constrained::symbols_in;

    const COUNT: usize = 30;

    /// Equations like those of a contact: a few long formulas that share parts
    /// and depend on many symbols.
    fn long_equations(graph: &mut Graph) -> Vec<ExprId> {
        use BinaryOp::{Add, Atan2, Divide, Greater, Maximum, Minimum, Multiply, Subtract};
        let atoms: Vec<ExprId> = (0..COUNT).map(|k| variable(graph, k)).collect();
        let points = |last: u32| (0..=last).map(f64::from).collect::<Vec<_>>();
        let values: Vec<f64> = (0..35).map(|k| f64::from(k * k % 11)).collect();
        let axes = [(&points(6)[..], "1"), (&points(4)[..], "1")];
        let (method, outside) = (Interpolation::Linear, Extrapolation::Linear);
        let table = Library::new().gridded_table(&axes, (&values, "1"), method, outside);
        let table = graph.add_table(&table.unwrap());
        let mut pool = atoms[..20].to_vec();
        for k in 0..2600 {
            // Any fixed choice of partners.
            let (a, b) = (pool[k % pool.len()], pool[(k * 7 + 3) % pool.len()]);
            let sum = graph.binary(Add, a, b);
            let one = graph.constant(1.0);
            let new = match k % 13 {
                0 => graph.binary(Multiply, a, b),
                1 => graph.unary(UnaryOp::Sin, sum),
                2 => graph.binary(Subtract, a, b),
                3 => graph.binary(Maximum, a, b),
                4 => graph.binary(Minimum, a, b),
                5 => {
                    let square = graph.binary(Multiply, b, b);
                    let square = graph.binary(Add, square, one);
                    let root = graph.unary(UnaryOp::Sqrt, square);
                    graph.binary(Divide, a, root)
                }
                6 => {
                    let test = graph.binary(Greater, a, b);
                    let test = graph.unary(UnaryOp::Quiet, test);
                    graph.select(test, sum, b)
                }
                7 => {
                    let two = graph.constant(2.0);
                    graph.binary(BinaryOp::Power, sum, two)
                }
                8 => {
                    let away = graph.unary(UnaryOp::Exp, b);
                    graph.binary(Atan2, a, away)
                }
                9 => graph.lookup(table, Partial::default(), vec![a, b]),
                10 => graph.unary(UnaryOp::Tanh, a),
                11 => graph.unary(UnaryOp::Negate, sum),
                _ => graph.unary(UnaryOp::Abs, a),
            };
            // Keeps the numbers small.
            let new = graph.unary(UnaryOp::Tanh, new);
            pool.push(new);
            if pool.len() > 60 {
                pool.remove(k % 40);
            }
        }
        let mut rows: Vec<ExprId> =
            pool[50..60].iter().zip(&atoms[20..]).map(|(a, b)| graph.binary(Add, *a, *b)).collect();
        // Short ones, one of which needs a symbol only in a condition.
        let test = graph.binary(Greater, atoms[3], atoms[21]);
        rows.push(graph.select(test, atoms[22], atoms[4]));
        rows
    }

    fn inputs(symbols: &[f64]) -> Inputs<'_> {
        Inputs { time: 0.5, symbols, parameters: &[], fixed: &[], host: None }
    }

    #[test]
    fn long_equations_have_the_slopes_of_their_expressions() {
        let mut graph = Graph::default();
        let rows = long_equations(&mut graph);
        let counts = |symbol: usize| symbol != 7;
        let sweep = Sweep::new(&graph, &rows, counts, (COUNT, 0), &[]);
        let (sweep, pairs) = sweep.expect("these are long equations");
        let symbols = |k: usize| graph.reachable(&rows[k..=k]).len();
        assert!(symbols(0) > 1000, "{}", symbols(0));
        let mut wanted = Vec::new();
        for (row, root) in rows.iter().enumerate() {
            for symbol in symbols_in(&graph, *root).into_iter().filter(|k| counts(*k)) {
                let atom = variable(&mut graph, symbol);
                let slope = graph.differentiate(*root, atom, &[], DEFAULT_SIZE_LIMIT).unwrap();
                wanted.extend(slope.expression.map(|slope| ((row, symbol), slope)));
            }
        }
        // A symbol in a condition has no slope and does not count as one.
        assert_eq!(pairs, wanted.iter().map(|(pair, _)| *pair).collect::<Vec<_>>());
        assert!(!pairs.contains(&(10, 3)) && pairs.contains(&(10, 22)));
        let list: Vec<ExprId> = wanted.iter().map(|(_, slope)| *slope).collect();
        let listed = Tape::new(&graph, &list, COUNT, 0, &[]);
        for turn in 0..20 {
            let at: Vec<f64> = (0..COUNT)
                .map(|k| (f64::from(turn) + 1.7 * f64::from(super::super::number(k))).sin())
                .collect();
            let mut expected = Vec::new();
            listed.run(&inputs(&at), &mut Vec::new(), &mut expected);
            let found = sweep.run(&inputs(&at));
            assert!(expected.iter().filter(|x| x.abs() > 1e-6).count() > 20);
            for (a, b) in found.iter().zip(&expected) {
                assert!((a - b).abs() <= 1e-10 * (1.0 + b.abs()), "{a} is not {b}");
            }
        }
    }

    /// Nothing times infinity is nothing, as where a root begins.
    #[test]
    fn what_stands_still_has_no_slope() {
        let mut graph = Graph::default();
        let mut rows = long_equations(&mut graph);
        let [a, b] = [0, 1].map(|k| variable(&mut graph, k));
        let zero = graph.constant(0.0);
        let size = graph.binary(BinaryOp::Multiply, a, zero);
        let root = graph.unary(UnaryOp::Sqrt, size);
        rows.push(graph.binary(BinaryOp::Add, root, b));
        let (sweep, pairs) = Sweep::new(&graph, &rows, |_| true, (COUNT, 0), &[]).unwrap();
        let found = sweep.run(&inputs(&[0.3; COUNT]));
        let last = pairs.iter().zip(&found).filter(|(pair, _)| pair.0 == rows.len() - 1);
        assert_eq!(last.map(|(_, slope)| *slope).collect::<Vec<_>>(), [0.0, 1.0]);
    }

    /// Nothing can be left out in them, so that following changes took almost twice
    /// as long for the equations of beams.
    #[test]
    fn smooth_equations_keep_their_expressions() {
        let mut graph = Graph::default();
        let mut sum = graph.constant(0.0);
        // Many long parts with 5 symbols each, which meet at the end.
        for part in 0..COUNT / 5 {
            let atoms: Vec<ExprId> = (0..5).map(|k| variable(&mut graph, 5 * part + k)).collect();
            let mut long = atoms[0];
            for k in 0..500 {
                let product = graph.binary(BinaryOp::Multiply, long, atoms[k % 5]);
                long = graph.unary(UnaryOp::Sin, product);
            }
            sum = graph.binary(BinaryOp::Add, sum, long);
        }
        let (slopes, pairs) =
            Slopes::new(&mut graph, &[sum], &[], |_| true, (COUNT, 0), &[]).unwrap();
        assert!(matches!(slopes, Slopes::Listed(_)));
        assert_eq!(pairs.len(), COUNT);
    }

    #[test]
    fn short_equations_keep_their_expressions() {
        let mut graph = Graph::default();
        let [a, b] = [0, 1].map(|k| variable(&mut graph, k));
        let row = graph.binary(BinaryOp::Multiply, a, b);
        let (slopes, pairs) = Slopes::new(&mut graph, &[row], &[], |_| true, (2, 0), &[]).unwrap();
        assert!(matches!(slopes, Slopes::Listed(_)));
        assert_eq!(pairs, [(0, 0), (0, 1)]);
    }
}
