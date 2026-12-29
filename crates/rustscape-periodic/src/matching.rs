//! An unknown for each equation, with a large slope where possible.

/// Which unknown each equation is paired with.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Pairs {
    pub of_rows: Vec<Option<usize>>,
    /// The unknowns without an equation.
    pub open: Vec<usize>,
}

impl Pairs {
    /// Pairs as many as possible. `wanted` has the unknowns in each equation with the
    /// size of their slopes. The largest slopes come first, and a pair is changed only
    /// if another equation would get none.
    pub fn find(wanted: &[Vec<(usize, f64)>], unknowns: usize) -> Self {
        // The share of the largest slope in the equation, so that all are comparable.
        let mut list: Vec<(f64, usize, usize)> = Vec::new();
        for (row, own) in wanted.iter().enumerate() {
            let largest = own.iter().map(|(_, size)| *size).fold(0.0, f64::max);
            for (unknown, size) in own {
                list.push((if largest > 0.0 { size / largest } else { 0.0 }, row, *unknown));
            }
        }
        list.sort_by(|a, b| b.0.total_cmp(&a.0).then(a.1.cmp(&b.1)).then(a.2.cmp(&b.2)));
        let mut of_rows = vec![None; wanted.len()];
        let mut owner: Vec<Option<usize>> = vec![None; unknowns];
        for (_, row, unknown) in list {
            if of_rows[row].is_none() && owner[unknown].is_none() {
                of_rows[row] = Some(unknown);
                owner[unknown] = Some(row);
            }
        }
        for row in 0..wanted.len() {
            if of_rows[row].is_none() {
                extend(wanted, row, &mut of_rows, &mut owner);
            }
        }
        let open = (0..unknowns).filter(|unknown| owner[*unknown].is_none()).collect();
        Self { of_rows, open }
    }
}

/// Finds a pair for one more equation by a breadth-first search for a free unknown.
fn extend(
    wanted: &[Vec<(usize, f64)>],
    start: usize,
    of_rows: &mut [Option<usize>],
    owner: &mut [Option<usize>],
) {
    let mut from: Vec<Option<usize>> = vec![None; owner.len()];
    let mut rows = vec![start];
    let mut at = 0;
    while let Some(&row) = rows.get(at) {
        at += 1;
        for &(unknown, _) in &wanted[row] {
            if from[unknown].is_some() {
                continue;
            }
            from[unknown] = Some(row);
            if let Some(next) = owner[unknown] {
                rows.push(next);
                continue;
            }
            // Pass the pairs on along the way back.
            let mut unknown = unknown;
            while let Some(row) = from[unknown] {
                let before = of_rows[row].replace(unknown);
                owner[unknown] = Some(row);
                match before {
                    Some(before) if row != start => unknown = before,
                    _ => return,
                }
            }
            return;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::Pairs;

    #[test]
    fn a_large_slope_is_taken_and_given_up_if_it_must_be() {
        let wanted = [vec![(0, 1.0), (1, 5.0)], vec![(1, 2.0), (0, 1e-9)]];
        let pairs = Pairs::find(&wanted, 2);
        assert_eq!(pairs.of_rows, [Some(1), Some(0)]);
        let wanted = [vec![(0, 9.0), (1, 5.0)], vec![(0, 2.0)], vec![(1, 1.0), (2, 0.0)]];
        let pairs = Pairs::find(&wanted, 4);
        assert_eq!(pairs.of_rows, [Some(1), Some(0), Some(2)]);
        assert_eq!(pairs.open, [3]);
    }

    #[test]
    fn an_equation_too_many_stays_alone() {
        let wanted = [vec![(0, 1.0)], vec![(0, 2.0)]];
        assert_eq!(Pairs::find(&wanted, 1).of_rows, [Some(0), None]);
    }
}
