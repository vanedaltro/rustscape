//! Which equations contain which unknowns, and what follows from that alone.
//!
//! Rows are equations and columns are unknowns. All functions work through
//! explicit lists, so large systems cannot exhaust the stack.

use std::collections::VecDeque;

/// The unknowns in each equation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Incidence {
    /// The columns of each row.
    pub rows: Vec<Vec<usize>>,
    /// Number of columns.
    pub columns: usize,
}

/// A pairing of equations with unknowns.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Matching {
    /// The column of each row.
    pub rows: Vec<Option<usize>>,
    /// The row of each column.
    pub columns: Vec<Option<usize>>,
}

impl Matching {
    /// Number of pairs.
    #[must_use]
    pub fn size(&self) -> usize {
        self.rows.iter().flatten().count()
    }
}

impl Incidence {
    /// The rows of each column.
    #[must_use]
    pub fn transpose(&self) -> Self {
        let mut rows = vec![Vec::new(); self.columns];
        for (row, columns) in self.rows.iter().enumerate() {
            for &column in columns {
                rows[column].push(row);
            }
        }
        Self { rows, columns: self.rows.len() }
    }

    /// Finds a largest possible matching with the Hopcroft-Karp algorithm.
    #[must_use]
    pub fn matching(&self) -> Matching {
        let mut pairs =
            Matching { rows: vec![None; self.rows.len()], columns: vec![None; self.columns] };
        // Most rows of a physical network can be matched directly.
        for (row, columns) in self.rows.iter().enumerate() {
            if let Some(&column) = columns.iter().find(|c| pairs.columns[**c].is_none()) {
                pairs.rows[row] = Some(column);
                pairs.columns[column] = Some(row);
            }
        }
        while let Some(levels) = self.levels(&pairs) {
            let mut next = vec![0; self.rows.len()];
            for row in 0..self.rows.len() {
                if pairs.rows[row].is_none() {
                    self.augment(row, &levels, &mut next, &mut pairs);
                }
            }
        }
        pairs
    }

    /// Distance of each row from an unmatched row, or `None` if no unmatched
    /// column can be reached.
    fn levels(&self, pairs: &Matching) -> Option<Vec<usize>> {
        let mut levels = vec![usize::MAX; self.rows.len()];
        let mut queue: VecDeque<usize> =
            (0..self.rows.len()).filter(|row| pairs.rows[*row].is_none()).collect();
        for &row in &queue {
            levels[row] = 0;
        }
        let mut found = false;
        while let Some(row) = queue.pop_front() {
            for &column in &self.rows[row] {
                match pairs.columns[column] {
                    None => found = true,
                    Some(other) if levels[other] == usize::MAX => {
                        levels[other] = levels[row] + 1;
                        queue.push_back(other);
                    }
                    Some(_) => {}
                }
            }
        }
        found.then_some(levels)
    }

    /// Extends the matching by one pair along a shortest path, if possible.
    fn augment(&self, start: usize, levels: &[usize], next: &mut [usize], pairs: &mut Matching) {
        let mut path = vec![start];
        while let Some(&row) = path.last() {
            let Some(&column) = self.rows[row].get(next[row]) else {
                path.pop();
                if let Some(&previous) = path.last() {
                    next[previous] += 1;
                }
                continue;
            };
            match pairs.columns[column] {
                None => {
                    for &row in &path {
                        let column = self.rows[row][next[row]];
                        pairs.rows[row] = Some(column);
                        pairs.columns[column] = Some(row);
                        next[row] += 1;
                    }
                    return;
                }
                Some(other) if levels[other] == levels[row].wrapping_add(1) => path.push(other),
                Some(_) => next[row] += 1,
            }
        }
    }

    /// The rows and columns reached from `start` by going from a row to each
    /// of its columns and from a column to the row it is matched with.
    ///
    /// From an unmatched row this gives the smallest set of equations around
    /// it that has too few unknowns. On the transposed structure it gives the
    /// unknowns with too few equations.
    #[must_use]
    pub fn alternating(&self, matched: &[Option<usize>], start: usize) -> (Vec<usize>, Vec<usize>) {
        let (mut rows, mut columns) = (vec![start], Vec::new());
        let mut seen_rows = vec![false; self.rows.len()];
        let mut seen_columns = vec![false; self.columns];
        seen_rows[start] = true;
        let mut position = 0;
        while let Some(&row) = rows.get(position) {
            position += 1;
            for &column in &self.rows[row] {
                if !std::mem::replace(&mut seen_columns[column], true) {
                    columns.push(column);
                    if let Some(other) = matched[column]
                        && !std::mem::replace(&mut seen_rows[other], true)
                    {
                        rows.push(other);
                    }
                }
            }
        }
        rows.sort_unstable();
        columns.sort_unstable();
        (rows, columns)
    }

    /// Groups the rows of a perfectly matched system into the smallest blocks
    /// that can be solved one after another, with Tarjan's algorithm. A block
    /// uses only its own unknowns and those of earlier blocks.
    #[must_use]
    pub fn blocks(&self, pairs: &Matching) -> Vec<Vec<usize>> {
        const NEW: usize = usize::MAX;
        let mut index = vec![NEW; self.rows.len()];
        let mut low = vec![0; self.rows.len()];
        let mut open = vec![false; self.rows.len()];
        let (mut stack, mut blocks, mut count) = (Vec::new(), Vec::new(), 0);
        for start in 0..self.rows.len() {
            if index[start] != NEW {
                continue;
            }
            // Each entry is a row and how many of its columns are done.
            let mut calls = vec![(start, 0)];
            while let Some((row, done)) = calls.last_mut() {
                let row = *row;
                if *done == 0 {
                    (index[row], low[row], open[row]) = (count, count, true);
                    count += 1;
                    stack.push(row);
                }
                if let Some(&column) = self.rows[row].get(*done) {
                    *done += 1;
                    let Some(other) = pairs.columns[column].filter(|other| *other != row) else {
                        continue;
                    };
                    if index[other] == NEW {
                        calls.push((other, 0));
                    } else if open[other] {
                        low[row] = low[row].min(index[other]);
                    }
                    continue;
                }
                calls.pop();
                if let Some((caller, _)) = calls.last() {
                    low[*caller] = low[*caller].min(low[row]);
                }
                if low[row] == index[row] {
                    let begin = stack.iter().rposition(|r| *r == row).unwrap_or(0);
                    let mut block = stack.split_off(begin);
                    for &member in &block {
                        open[member] = false;
                    }
                    block.sort_unstable();
                    blocks.push(block);
                }
            }
        }
        blocks
    }
}
