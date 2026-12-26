//! The linear solvers and the instruction list against independent answers.
#![allow(clippy::unwrap_used, clippy::many_single_char_names, clippy::cast_precision_loss)]

use proptest::prelude::*;
use rustscape_compile::Point;
use rustscape_ir::{
    BinaryOp, ComponentBuilder, Expr, ExprId, Graph, HostId, Library, ParameterId, Shape, UnaryOp,
    VariableId,
};
use rustscape_solve::linear::{Dense, LinearSolver, Pattern, Singular, Sparse, solver};
use rustscape_solve::tape::{Inputs, Tape};

/// Entries `(row, column, value)`.
type Entries = Vec<(usize, usize, f64)>;

fn build(size: usize, entries: &Entries) -> (Pattern, Vec<f64>) {
    let mut columns = vec![Vec::new(); size];
    let mut values = vec![Vec::new(); size];
    for &(row, column, value) in entries {
        columns[column].push(row);
        values[column].push(value);
    }
    (Pattern::new(&columns), values.concat())
}

/// Largest error of any equation relative to the size of its terms.
fn backward_error(entries: &Entries, x: &[f64], b: &[f64]) -> f64 {
    let mut error = b.to_vec();
    let mut size: Vec<f64> = b.iter().map(|b| b.abs()).collect();
    for &(row, column, value) in entries {
        error[row] -= value * x[column];
        size[row] += (value * x[column]).abs();
    }
    error.iter().zip(&size).filter(|(_, s)| **s > 0.0).fold(0.0, |m, (e, s)| m.max(e.abs() / s))
}

/// Largest error of any equation relative to its largest coefficient times the
/// largest unknown. Elimination keeps this small for every matrix; the error
/// relative to the terms can only be small if the matrix is not close to
/// singular.
fn overall_error(entries: &Entries, x: &[f64], b: &[f64]) -> f64 {
    let largest = x.iter().fold(0.0_f64, |m, x| m.max(x.abs()));
    let mut error = b.to_vec();
    let mut size: Vec<f64> = b.iter().map(|b| b.abs()).collect();
    for &(row, column, value) in entries {
        error[row] -= value * x[column];
        size[row] = size[row].max(value.abs() * largest);
    }
    error.iter().zip(&size).fold(0.0, |m, (e, s)| m.max(e.abs() / s))
}

fn matrix() -> impl Strategy<Value = (usize, Entries)> {
    (1usize..40).prop_flat_map(|n| {
        // A nonzero in each row and column, in random order, then random ones
        // of very different size.
        let order = Just((0..n).collect::<Vec<_>>()).prop_shuffle();
        let value = (-1.0..1.0_f64, -6..6_i32)
            .prop_filter("not tiny", |(m, _)| m.abs() > 0.01)
            .prop_map(|(m, e)| m * 10.0_f64.powi(e));
        let diagonal = prop::collection::vec(value.clone(), n);
        let other = prop::collection::vec((0..n, 0..n, value), 0..3 * n);
        (Just(n), order, diagonal, other).prop_map(|(n, order, diagonal, mut entries)| {
            let first = order.into_iter().enumerate().zip(diagonal);
            entries.extend(first.map(|((row, column), value)| (row, column, value)));
            (n, entries)
        })
    })
}

proptest! {
    #![proptest_config(ProptestConfig { failure_persistence: None, ..ProptestConfig::with_cases(2000) })]

    #[test]
    fn solutions_satisfy_random_systems((n, entries) in matrix(), scale in 0.5..2.0_f64) {
        let (pattern, values) = build(n, &entries);
        let b: Vec<f64> = (0..n).map(|i| 1.0 + (i % 5) as f64).collect();
        let solvers: [(&str, Box<dyn LinearSolver>); 2] = [
            ("dense", Box::new(Dense::new(pattern.clone()))),
            ("sparse", Box::new(Sparse::new(pattern).unwrap())),
        ];
        for (name, mut solver) in solvers {
            // The second round reuses pivots, with some entries changed.
            for round in 0..2 {
                let change = |k: usize| if round == 1 && k.is_multiple_of(3) { scale } else { 1.0 };
                let changed: Vec<f64> =
                    values.iter().enumerate().map(|(k, v)| v * change(k)).collect();
                if solver.factor(&changed).is_err() {
                    // Random entries can cancel exactly, for example duplicates.
                    continue;
                }
                let mut x = b.clone();
                solver.solve(&mut x);
                let mut next = vec![0; n];
                let mut offset = vec![0; n + 1];
                for &(_, column, _) in &entries {
                    offset[column + 1] += 1;
                }
                for k in 0..n {
                    offset[k + 1] += offset[k];
                }
                let entries: Entries = entries
                    .iter()
                    .map(|&(row, column, _)| {
                        let k = offset[column] + next[column];
                        next[column] += 1;
                        (row, column, changed[k])
                    })
                    .collect();
                let error = overall_error(&entries, &x, &b);
                prop_assert!(error < 1e-11, "error {error} of {name} in round {round}");
            }
        }
    }
}

#[test]
fn nearly_singular_systems_are_solved_as_well_as_possible() {
    // Hilbert matrices lose more than a digit with each row; the equations
    // must still hold.
    for n in 2..=12_usize {
        let entries: Entries =
            (0..n).flat_map(|r| (0..n).map(move |c| (r, c, 1.0 / (r + c + 1) as f64))).collect();
        let (pattern, values) = build(n, &entries);
        for mut solver in [
            Box::new(Dense::new(pattern.clone())) as Box<dyn LinearSolver>,
            Box::new(Sparse::new(pattern).unwrap()),
        ] {
            solver.factor(&values).unwrap();
            let b = vec![1.0; n];
            let mut x = b.clone();
            solver.solve(&mut x);
            let error = backward_error(&entries, &x, &b);
            assert!(error < 1e-13, "{n}: {error}");
        }
    }
}

#[test]
fn singular_systems_are_refused() {
    let zero_column: Entries = vec![(0, 0, 1.0), (1, 0, 1.0), (2, 2, 1.0)];
    let (pattern, values) = build(3, &zero_column);
    assert_eq!(Sparse::new(pattern.clone()).unwrap_err(), Singular { column: 1 });
    assert_eq!(Dense::new(pattern).factor(&values), Err(Singular { column: 1 }));

    // Equal rows, and an entry that is not a number.
    let equal: Entries = vec![(0, 0, 1.0), (0, 1, 2.0), (1, 0, 1.0), (1, 1, 2.0)];
    let (pattern, mut values) = build(2, &equal);
    let mut sparse = Sparse::new(pattern.clone()).unwrap();
    assert!(sparse.factor(&values).is_err());
    assert!(Dense::new(pattern).factor(&values).is_err());
    values[0] = f64::NAN;
    assert!(sparse.factor(&values).is_err());
    // It recovers once the matrix is regular again.
    values[0] = 5.0;
    sparse.factor(&values).unwrap();
    let mut x = vec![7.0, 3.0];
    sparse.solve(&mut x);
    assert!((x[0] - 1.0).abs() < 1e-15 && (x[1] - 1.0).abs() < 1e-15, "{x:?}");
}

#[test]
fn reused_pivots_are_dropped_when_they_become_small() {
    let entries: Entries = (0..20)
        .flat_map(|k| [(k, k, 4.0), (k, (k + 1) % 20, 1.0), ((k + 1) % 20, k, -1.0)])
        .collect();
    let (pattern, values) = build(20, &entries);
    let mut sparse = Sparse::new(pattern).unwrap();
    sparse.factor(&values).unwrap();
    // Without a diagonal the old pivots are zero.
    let without: Vec<f64> = values.iter().map(|v| if *v == 4.0 { 1e-14 } else { *v }).collect();
    let changed: Entries =
        entries.iter().map(|&(r, c, v)| (r, c, if v == 4.0 { 1e-14 } else { v })).collect();
    sparse.factor(&without).unwrap();
    let b: Vec<f64> = (0..20).map(|k| if k % 2 == 0 { 1.0 } else { -1.0 }).collect();
    let mut x = b.clone();
    sparse.solve(&mut x);
    let error = backward_error(&changed, &x, &b);
    assert!(error < 1e-10, "{error}");
}

#[test]
fn large_networks_stay_sparse() {
    // A 100 by 100 grid of conductances. Without a good order it would fill to
    // about two million entries.
    let n = 100;
    let mut entries: Entries = Vec::new();
    for k in 0..n * n {
        entries.push((k, k, 4.01));
        for other in [(k % n + 1 < n).then_some(k + 1), (k + n < n * n).then_some(k + n)] {
            let Some(other) = other else { continue };
            entries.extend([(k, other, -1.0), (other, k, -1.0)]);
        }
    }
    let (pattern, values) = build(n * n, &entries);
    let mut sparse = Sparse::new(pattern).unwrap();
    sparse.factor(&values).unwrap();
    assert!(sparse.fill() < 600_000, "{}", sparse.fill());
    let b = vec![1.0; n * n];
    let mut x = b.clone();
    sparse.solve(&mut x);
    assert!(backward_error(&entries, &x, &b) < 1e-14);
    assert!(solver(Pattern::new(&[vec![0]])).is_ok());
}

/// The equations of a long chain with multipliers, as at a start. Next to the
/// tiny numbers on the diagonal there are always better pivots, but these must
/// not fill the factors with the square of the length.
#[test]
fn chains_with_tiny_pivots_stay_sparse() {
    let fill = |cells: usize| {
        let (unknowns, rows) = (21 * cells, 20 * cells);
        let size = unknowns + rows;
        let mut entries: Entries = (0..unknowns).map(|k| (k, k, 1e-6)).collect();
        entries.extend((unknowns..size).map(|k| (k, k, -1e-6)));
        let mut seed = 1_u32;
        let mut below = |limit: usize| {
            seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            usize::try_from(seed >> 8).unwrap() % limit
        };
        for row in 0..rows {
            // One unknown of its own, and three of its cell or the next one.
            let first = 21 * (row / 20);
            let mut own = vec![first + row % 20];
            own.extend((0..3).map(|_| first + below(42)));
            own.sort_unstable();
            own.dedup();
            for column in own.into_iter().filter(|column| *column < unknowns) {
                let value = if below(2) == 0 { 1.0 } else { -1.0 };
                entries.push((unknowns + row, column, value));
                entries.push((column, unknowns + row, value));
            }
        }
        let (pattern, values) = build(size, &entries);
        let mut sparse = Sparse::new(pattern).unwrap();
        // The second time with the pivots of the first.
        for _ in 0..2 {
            sparse.factor(&values).unwrap();
            let b = vec![1.0; size];
            let mut x = b.clone();
            sparse.solve(&mut x);
            let error = backward_error(&entries, &x, &b);
            assert!(error < 1e-10, "{error}");
        }
        sparse.fill()
    };
    let (short, long) = (fill(10), fill(40));
    assert!(long < 6 * short, "{short} entries became {long}");
}

/// Builds a random expression from instructions for a small stack.
fn grow(graph: &mut Graph, steps: &[(u8, usize, usize, usize)]) -> Vec<ExprId> {
    const UNARY: [UnaryOp; 8] = [
        UnaryOp::Negate,
        UnaryOp::Not,
        UnaryOp::Abs,
        UnaryOp::Sign,
        UnaryOp::Exp,
        UnaryOp::Sin,
        UnaryOp::Sqrt,
        UnaryOp::Floor,
    ];
    const BINARY: [BinaryOp; 12] = [
        BinaryOp::Add,
        BinaryOp::Subtract,
        BinaryOp::Multiply,
        BinaryOp::Divide,
        BinaryOp::Power,
        BinaryOp::Minimum,
        BinaryOp::Maximum,
        BinaryOp::Modulo,
        BinaryOp::Less,
        BinaryOp::GreaterEqual,
        BinaryOp::And,
        BinaryOp::Or,
    ];
    let mut pool = vec![graph.time(), graph.constant(0.5), graph.constant(-2.0)];
    pool.extend((0..3).map(|k| graph.variable(VariableId::from_index(k), Shape::SCALAR)));
    pool.extend((0..2).map(|k| graph.parameter(ParameterId::from_index(k))));
    for &(kind, a, b, c) in steps {
        let pick = |k: usize| pool[k % pool.len()];
        let (a, b, c) = (pick(a), pick(b), pick(c));
        pool.push(match kind {
            0..8 => graph.unary(UNARY[usize::from(kind)], a),
            8..20 => graph.binary(BINARY[usize::from(kind) - 8], a, b),
            _ => graph.select(a, b, c),
        });
    }
    pool
}

fn same(a: f64, b: f64) -> bool {
    a.to_bits() == b.to_bits() || (a.is_nan() && b.is_nan())
}

proptest! {
    #[test]
    fn tapes_agree_with_direct_evaluation(
        steps in prop::collection::vec((0u8..22, 0usize..99, 0usize..99, 0usize..99), 1..60),
        symbols in prop::collection::vec(-3.0..3.0_f64, 3),
        parameters in prop::collection::vec(-3.0..3.0_f64, 2),
        time in 0.0..10.0_f64,
    ) {
        let mut graph = Graph::default();
        let mut roots = grow(&mut graph, &steps);
        // Derivatives are expressions too.
        let atom = graph.variable(VariableId::from_index(0), Shape::SCALAR);
        for root in roots.clone() {
            if let Ok(slope) = graph.differentiate(root, atom, &[], 2_000) {
                roots.extend(slope.expression);
            }
        }
        let point = Point { time, symbols: &symbols, parameters: &parameters, host: None };
        let expected = graph.evaluate_all(&roots, &point);
        let tape = Tape::new(&graph, &roots, 3, 2, &[]);
        let inputs =
            Inputs { time, symbols: &symbols, parameters: &parameters, fixed: &[], host: None };
        let (mut work, mut results) = (Vec::new(), Vec::new());
        for _ in 0..2 {
            tape.run(&inputs, &mut work, &mut results);
            for (a, b) in results.iter().zip(&expected) {
                prop_assert!(same(*a, *b), "{a} instead of {b}");
            }
        }
    }
}

#[test]
fn fixed_conditions_and_host_functions() {
    let mut graph = Graph::default();
    let x = graph.variable(VariableId::from_index(0), Shape::SCALAR);
    let zero = graph.constant(0.0);
    let condition = graph.binary(BinaryOp::Greater, x, zero);
    let negative = graph.unary(UnaryOp::Negate, x);
    let size = graph.select(condition, x, negative);
    let tape = Tape::new(&graph, &[size, condition], 1, 0, &[condition]);
    let (mut work, mut results) = (Vec::new(), Vec::new());
    // The condition is false for this value but held true.
    let mut inputs =
        Inputs { time: 0.0, symbols: &[-3.0], parameters: &[], fixed: &[1.0], host: None };
    tape.run(&inputs, &mut work, &mut results);
    assert_eq!(results, [-3.0, 1.0]);

    let mut library = Library::new();
    let square = library.add_host_function("square", &["1"], "1", &[None]).unwrap();
    let mut c = ComponentBuilder::new(&library, "Test");
    let x = c.variable("x", "1").unwrap();
    c.equation(Expr::call(square, vec![x]), 9.0).unwrap();
    let component = c.finish().unwrap();
    let id = library.add(component);
    let model = library.flatten(id).unwrap();
    let mut graph = model.graph.clone();
    let x = graph.variable(VariableId::from_index(0), Shape::SCALAR);
    let residual = model.equations[0].residual;
    let slope = graph.differentiate(residual, x, &model.hosts, 100).unwrap().expression.unwrap();
    let tape = Tape::new(&graph, &[residual, slope], 1, 0, &[]);
    let square = |_: HostId, a: &[f64]| a[0] * a[0];
    inputs.fixed = &[];
    inputs.host = Some(&square);
    tape.run(&inputs, &mut work, &mut results);
    assert_eq!(results[0], 0.0);
    assert!((results[1] + 6.0).abs() < 1e-8, "{results:?}");
}
