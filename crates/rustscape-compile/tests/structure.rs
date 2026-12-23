//! Compares the structural algorithms with exhaustive search.
#![allow(clippy::unwrap_used)]

use proptest::prelude::*;
use rustscape_compile::structure::{Incidence, Matching};

fn incidence(rows: usize, columns: usize) -> impl Strategy<Value = Incidence> {
    prop::collection::vec(prop::collection::btree_set(0..columns, 0..=columns.min(4)), rows)
        .prop_map(move |rows| Incidence {
            rows: rows.into_iter().map(|row| row.into_iter().collect()).collect(),
            columns,
        })
}

/// The largest matching, by trying every choice for every row.
fn largest(system: &Incidence, row: usize, used: u32) -> usize {
    if row == system.rows.len() {
        return 0;
    }
    let skip = largest(system, row + 1, used);
    let free = system.rows[row].iter().filter(|column| used & (1 << **column) == 0);
    free.map(|column| 1 + largest(system, row + 1, used | (1 << column))).fold(skip, usize::max)
}

fn check(system: &Incidence, pairs: &Matching) {
    for (row, column) in pairs.rows.iter().enumerate() {
        if let Some(column) = column {
            assert!(system.rows[row].contains(column));
            assert_eq!(pairs.columns[*column], Some(row));
        }
    }
    assert_eq!(pairs.size(), pairs.columns.iter().flatten().count());
}

proptest! {
    #[test]
    fn matching_is_as_large_as_possible(system in (0_usize..8, 1_usize..8).prop_flat_map(|(r, c)| incidence(r, c))) {
        let pairs = system.matching();
        check(&system, &pairs);
        prop_assert_eq!(pairs.size(), largest(&system, 0, 0));
    }

    #[test]
    fn deficient_sets_really_are_deficient(system in incidence(8, 7)) {
        let pairs = system.matching();
        for row in (0..8).filter(|row| pairs.rows[*row].is_none()) {
            let (rows, columns) = system.alternating(&pairs.columns, row);
            prop_assert_eq!(rows.len(), columns.len() + 1);
            // Smallest: without any one of its equations the rest can be matched.
            for leave_out in &rows {
                let rest: Vec<_> = rows.iter().filter(|r| *r != leave_out).map(|r| system.rows[*r].clone()).collect();
                let rest = Incidence { rows: rest, columns: 7 };
                prop_assert_eq!(rest.matching().size(), rest.rows.len());
            }
        }
    }

    #[test]
    fn blocks_are_lower_triangular_and_smallest(mut system in incidence(12, 12)) {
        // A shuffled diagonal guarantees that a full matching exists.
        for (row, columns) in system.rows.iter_mut().enumerate() {
            let own = (row * 5 + 3) % 12;
            if !columns.contains(&own) {
                columns.push(own);
            }
        }
        let pairs = system.matching();
        prop_assert_eq!(pairs.size(), 12);
        let blocks = system.blocks(&pairs);
        let mut position = [usize::MAX; 12];
        for (index, block) in blocks.iter().enumerate() {
            for row in block {
                prop_assert_eq!(position[*row], usize::MAX);
                position[*row] = index;
            }
        }
        let owner = |column: usize| position[pairs.columns[column].unwrap()];
        for (row, columns) in system.rows.iter().enumerate() {
            for column in columns {
                prop_assert!(owner(*column) <= position[row]);
            }
        }
        // Every row of a block reaches every other, so it cannot be split.
        for block in &blocks {
            for &start in block {
                let (mut seen, mut pending) = (vec![start], vec![start]);
                while let Some(row) = pending.pop() {
                    for column in &system.rows[row] {
                        let next = pairs.columns[*column].unwrap();
                        if block.contains(&next) && !seen.contains(&next) {
                            seen.push(next);
                            pending.push(next);
                        }
                    }
                }
                prop_assert_eq!(seen.len(), block.len());
            }
        }
    }
}

#[test]
fn long_chains_do_not_exhaust_the_stack() {
    let size = 200_000;
    let rows = (0..size).map(|i| if i == 0 { vec![0] } else { vec![i - 1, i] }).collect();
    let chain = Incidence { rows, columns: size };
    assert_eq!(chain.blocks(&chain.matching()).len(), size);
    // The first choice of each row is wrong, so one path passes through all.
    let rows = (0..size).map(|i| if i + 1 == size { vec![0] } else { vec![i, i + 1] }).collect();
    let shifted = Incidence { rows, columns: size };
    let pairs = shifted.matching();
    assert_eq!(pairs.size(), size);
    assert_eq!(shifted.blocks(&pairs).len(), size);
    let rows = (0..size).map(|i| vec![i, (i + 1) % size]).collect();
    let ring = Incidence { rows, columns: size };
    assert_eq!(ring.blocks(&ring.matching()).len(), 1);
}
