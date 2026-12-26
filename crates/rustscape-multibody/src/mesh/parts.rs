//! The separate surfaces of a mesh.

use crate::math::{Vector, cross, dot, sub};

/// How many of the largest parts are searched for the one around a hole, so
/// that a file with very many parts does not take for ever.
const AROUND: usize = 1000;

/// A connected surface: six times its volume, and the box around it.
#[derive(Clone)]
struct Part {
    volume: f64,
    low: Vector,
    high: Vector,
}

impl Part {
    fn contains(&self, other: &Self) -> bool {
        (0..3).all(|k| self.low[k] <= other.low[k] && other.high[k] <= self.high[k])
    }

    fn extent(&self) -> f64 {
        (0..3).map(|k| self.high[k] - self.low[k]).sum()
    }
}

/// A corner of a part that faces the other way than the whole, though it is in
/// no other part and so no hole. Its volume would count as missing.
pub(super) fn reversed(corners: &[Vector], triangles: &[[usize; 3]], whole: f64) -> Option<Vector> {
    let mut parts = parts(corners, triangles);
    for part in &mut parts {
        part.volume *= whole.signum();
    }
    let mut around: Vec<Part> = parts.iter().filter(|own| own.volume > 0.0).cloned().collect();
    around.sort_by(|a, b| b.extent().total_cmp(&a.extent()));
    // Something flat has a volume that is only rounding.
    let is_solid = |own: &Part| -own.volume > 1e-9 * own.extent().powi(3);
    let is_hole = |own: &Part| {
        around.iter().take(AROUND).any(|other| other.contains(own)) || around.len() > AROUND
    };
    parts.iter().find(|own| is_solid(own) && !is_hole(own)).map(|own| own.low)
}

fn parts(corners: &[Vector], triangles: &[[usize; 3]]) -> Vec<Part> {
    // Each corner leads to another one of its part, and at last to the first.
    let mut to: Vec<usize> = (0..corners.len()).collect();
    let first = |to: &mut Vec<usize>, mut k: usize| {
        while to[k] != k {
            to[k] = to[to[k]];
            k = to[k];
        }
        k
    };
    for [a, b, c] in triangles {
        for other in [b, c] {
            let (one, two) = (first(&mut to, *a), first(&mut to, *other));
            to[one.max(two)] = one.min(two);
        }
    }
    let mut number = vec![usize::MAX; corners.len()];
    let mut found: Vec<Part> = Vec::new();
    // From a corner of the part, so that no digits are lost far from the origin.
    for triangle in triangles {
        let start = first(&mut to, triangle[0]);
        if number[start] == usize::MAX {
            number[start] = found.len();
            found.push(Part { volume: 0.0, low: corners[start], high: corners[start] });
        }
        let part = &mut found[number[start]];
        let [a, b, c] = triangle.map(|k| sub(&corners[k], &corners[start]));
        part.volume += dot(&a, &cross(&b, &c));
        for corner in triangle.map(|k| corners[k]) {
            for k in 0..3 {
                part.low[k] = part.low[k].min(corner[k]);
                part.high[k] = part.high[k].max(corner[k]);
            }
        }
    }
    found
}
