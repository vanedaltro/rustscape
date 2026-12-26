//! What parts take up when flows and across variables jump together.
//!
//! The model does not say on which path both go from the values before a jump to
//! those after it, so accounts multiply the change of one with the mean of the
//! other. For a part whose line is straight, this is the area under it. Iron that
//! saturates takes up less than that.
//!
//! A part that says what it stores, and that it loses nothing at once, needs no
//! path: it takes up the change of its store. What this differs from the product
//! with the mean, other parts of the same network have to give or to take. The
//! product is exact for all whose across variable or flow did not change, and wrong
//! by at most half the product of both changes for the others, as long as both only
//! rise or only fall. So the difference is divided in proportion to that product.
//! If one source alone jumped, which is the usual case, this is exact.

use std::collections::BTreeMap;

/// What one part took up when something jumped.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub(super) struct Leap {
    /// The energy, with the mean of both sides.
    pub energy: f64,
    /// What of it was counted as lost, or below zero as supplied.
    pub rest: f64,
    /// How much more it is than what the part says about it.
    pub excess: f64,
    /// The changes of flows and across variables multiplied.
    pub size: f64,
    /// Whether what the part says is all that it can take up.
    pub closed: bool,
}

/// How much of a product may be rounding errors.
const ROUNDING: f64 = 1e-9;

/// Finds how much more or less each part took up. `networks` has a number for the
/// network of each part. The changes of a network add up to zero.
pub(super) fn corrections(leaps: &[Leap], networks: &[usize], changes: &mut Vec<f64>) {
    changes.clear();
    changes.resize(leaps.len(), 0.0);
    // What closed parts take up in addition, and the size of what others did.
    let mut sums: BTreeMap<usize, (f64, f64)> = BTreeMap::new();
    let known = |own: &Leap| {
        let possible = own.excess.abs() <= (0.5 + ROUNDING) * own.size.abs();
        own.closed && possible
    };
    for (own, network) in leaps.iter().zip(networks) {
        let sum = sums.entry(*network).or_default();
        if known(own) {
            sum.0 -= own.excess;
        } else if !own.closed {
            sum.1 += own.size.abs();
        }
    }
    for ((own, network), change) in leaps.iter().zip(networks).zip(changes) {
        let (more, size) = sums[network];
        if size > 0.0 && more.is_finite() && size.is_finite() {
            if known(own) {
                *change = -own.excess;
            } else if !own.closed {
                *change = -more * (own.size.abs() / size);
            }
        }
    }
}

/// Numbers the networks. `points` lists the parts, by position, at each
/// connection point; a reference separates networks and is not among them.
pub(super) fn networks(parts: usize, points: impl Iterator<Item = Vec<usize>>) -> Vec<usize> {
    let mut parent: Vec<usize> = (0..parts).collect();
    let root = |parent: &[usize], mut own: usize| {
        while parent[own] != own {
            own = parent[own];
        }
        own
    };
    for point in points {
        for pair in point.windows(2) {
            let (a, b) = (root(&parent, pair[0]), root(&parent, pair[1]));
            parent[a.max(b)] = a.min(b);
        }
    }
    (0..parts).map(|own| root(&parent, own)).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn leap(energy: f64, excess: f64, size: f64, closed: bool) -> Leap {
        Leap { energy, rest: excess, excess, size, closed }
    }

    fn change(leaps: &[Leap], networks: &[usize]) -> Vec<f64> {
        let mut changes = Vec::new();
        corrections(leaps, networks, &mut changes);
        changes
    }

    #[test]
    fn who_changed_most_makes_up_the_difference() {
        // Iron that took 3 J of 5 J, a source that did not change, and two that did.
        let iron = leap(5.0, 2.0, 10.0, true);
        let sources = [(-1.0, 0.0), (-3.0, 6.0), (-1.0, -2.0)];
        let sources = sources.map(|(energy, size)| leap(energy, energy, size, false));
        let leaps = [iron, sources[0], sources[1], sources[2]];
        assert_eq!(change(&leaps, &[0; 4]), [-2.0, 0.0, 1.5, 0.5]);
        // Another network has nothing to do with it.
        assert_eq!(change(&leaps, &[0, 0, 0, 3]), [-2.0, 0.0, 2.0, 0.0]);
        // Nobody can make up for it.
        assert_eq!(change(&leaps[..2], &[0; 2]), [0.0; 2]);
    }

    #[test]
    fn no_path_explains_more_than_half_the_product() {
        let source = leap(-5.0, -5.0, 10.0, false);
        for (excess, wanted) in [(5.0, 5.0), (5.1, 0.0), (-5.1, 0.0), (f64::NAN, 0.0)] {
            let changes = change(&[leap(5.0, excess, 10.0, true), source], &[0; 2]);
            assert_eq!(changes, [0.0 - wanted, wanted], "{excess}");
        }
    }

    #[test]
    fn networks_are_numbered_by_their_first_part() {
        let points = [vec![1, 3], vec![4, 5], vec![3, 2], vec![2]];
        assert_eq!(networks(6, points.into_iter()), [0, 1, 1, 1, 4, 4]);
    }
}
