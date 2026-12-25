//! Convex solids with flat faces, prepared for contact.

use crate::math::{Vector, cross, dot, length, scale, sub, unit};
use crate::surface::hull;

/// Points nearer to a face than this part of the size of a solid are on it.
const FLAT: f64 = 1e-7;

/// A flat side of a solid.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Side {
    /// Outwards, of length one.
    pub normal: Vector,
    /// How far its plane is from the origin.
    pub offset: f64,
    /// Its corners, anticlockwise as seen from outside.
    pub ring: Vec<usize>,
}

/// A convex solid with flat faces.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Polytope {
    pub corners: Vec<Vector>,
    pub sides: Vec<Side>,
    /// All edges, each once, as pairs of corners.
    pub edges: Vec<[usize; 2]>,
    /// A place inside.
    pub middle: Vector,
    /// Half the lengths of the edges, if it is a block around the origin.
    pub block: Option<Vector>,
}

impl Polytope {
    /// The hull of points with at most `most` corners, and how far the points
    /// that were left out are outside of it. `None` if all are in one plane.
    pub fn new(points: &[Vector], most: usize) -> Option<(Self, f64)> {
        let (corners, lost) = extreme(points, most.max(4))?;
        let triangles = hull(&corners);
        if triangles.is_empty() {
            return None;
        }
        let size = extent(&corners);
        let mut sides: Vec<Side> = Vec::new();
        for triangle in &triangles {
            let [a, b, c] = triangle.map(|k| corners[k]);
            // Slivers belong to the sides around them.
            let Some(normal) = unit(&cross(&sub(&b, &a), &sub(&c, &a))) else { continue };
            let offset = dot(&normal, &a);
            let on = |side: &Side| {
                [a, b, c].iter().all(|p| (dot(&side.normal, p) - side.offset).abs() < FLAT * size)
                    && dot(&side.normal, &normal) > 0.0
            };
            if !sides.iter().any(on) {
                sides.push(Side { normal, offset, ring: Vec::new() });
            }
        }
        for side in &mut sides {
            side.ring = ring(&corners, side, FLAT * size);
        }
        sides.retain(|side| side.ring.len() > 2);
        let mut edges: Vec<[usize; 2]> = Vec::new();
        for side in &sides {
            for (k, from) in side.ring.iter().enumerate() {
                let to = side.ring[(k + 1) % side.ring.len()];
                if !edges.contains(&[to, *from]) && !edges.contains(&[*from, to]) {
                    edges.push([*from, to]);
                }
            }
        }
        let sum = corners.iter().fold([0.0; 3], |sum, p| crate::math::add(&sum, p));
        let middle = scale(&sum, &crate::float(corners.len()).recip());
        (sides.len() > 3).then_some((Self { corners, sides, edges, middle, block: None }, lost))
    }

    /// A block around the origin.
    pub fn block(size: &Vector) -> Option<Self> {
        let half = size.map(|x| 0.5 * x);
        let sign = |k: usize, bit: usize| if k >> bit & 1 == 1 { 1.0 } else { -1.0 };
        let corners: Vec<Vector> =
            (0..8).map(|k| std::array::from_fn(|axis| sign(k, axis) * half[axis])).collect();
        // The proportions of a plate must not decide which corners count.
        let cube: Vec<Vector> = (0..8).map(|k| [0, 1, 2].map(|axis| sign(k, axis))).collect();
        let (mut own, _) = Self::new(&cube, 8)?;
        for side in &mut own.sides {
            let corner = own.corners[side.ring[0]];
            side.offset = (0..3).map(|k| (side.normal[k] * corner[k]).abs() * half[k]).sum();
        }
        for corner in &mut own.corners {
            *corner = std::array::from_fn(|k| corner[k] * half[k]);
        }
        debug_assert!(own.corners.iter().all(|corner| corners.contains(corner)));
        own.block = Some(half);
        Some(own)
    }

    /// The directions of the edges, each once.
    pub fn directions(&self) -> Vec<Vector> {
        let mut found: Vec<Vector> = Vec::new();
        for [a, b] in &self.edges {
            let Some(own) = unit(&sub(&self.corners[*b], &self.corners[*a])) else { continue };
            if found.iter().all(|other| length(&cross(other, &own)) > 1e-9) {
                found.push(own);
            }
        }
        found
    }
}

/// The largest distance from the first point.
fn extent(points: &[Vector]) -> f64 {
    let Some(first) = points.first() else { return 0.0 };
    points.iter().map(|p| length(&sub(p, first))).fold(0.0, f64::max)
}

/// The corners of a side in their order around it, without those in the middle
/// of an edge.
fn ring(corners: &[Vector], side: &Side, near: f64) -> Vec<usize> {
    let on: Vec<usize> = (0..corners.len())
        .filter(|k| (dot(&side.normal, &corners[*k]) - side.offset).abs() < near)
        .collect();
    let mut found: Vec<usize> = Vec::new();
    let Some(first) = on.iter().copied().reduce(|a, b| if corners[b] < corners[a] { b } else { a })
    else {
        return found;
    };
    // Walks around: the next corner has all others on its left.
    let mut own = first;
    loop {
        found.push(own);
        let mut next = None;
        for k in on.iter().copied().filter(|k| *k != own) {
            let Some(best) = next else {
                next = Some(k);
                continue;
            };
            let (old, new) = (sub(&corners[best], &corners[own]), sub(&corners[k], &corners[own]));
            let left = dot(&side.normal, &cross(&old, &new));
            let even = near * length(&old).max(length(&new));
            if left < -even || (left <= even && length(&new) > length(&old)) {
                next = Some(k);
            }
        }
        match next {
            Some(k) if k != first && found.len() <= on.len() => own = k,
            _ => return found,
        }
    }
}

/// Corners of the hull of points, those first that are farthest outside of the
/// others, and how far the rest is outside of their hull.
pub(crate) fn extreme(points: &[Vector], most: usize) -> Option<(Vec<Vector>, f64)> {
    let size = extent(points);
    if !(size > 0.0 && size.is_finite()) {
        return None;
    }
    let farthest = |measure: &dyn Fn(&Vector) -> f64| {
        points.iter().copied().reduce(|a, b| if measure(&b) > measure(&a) { b } else { a })
    };
    let first = points[0];
    let a = farthest(&|p| length(&sub(p, &first)))?;
    let b = farthest(&|p| length(&sub(p, &a)))?;
    let along = unit(&sub(&b, &a))?;
    let c = farthest(&|p| length(&cross(&along, &sub(p, &a))))?;
    let up = unit(&cross(&along, &sub(&c, &a)))?;
    let d = farthest(&|p| dot(&up, &sub(p, &a)).abs())?;
    if dot(&up, &sub(&d, &a)).abs() <= FLAT * size {
        return None;
    }
    let mut own = vec![a, b, c, d];
    let mut rest = points.to_vec();
    loop {
        let planes: Vec<(Vector, f64)> = hull(&own)
            .iter()
            .filter_map(|triangle| {
                let [a, b, c] = triangle.map(|k| own[k]);
                let normal = unit(&cross(&sub(&b, &a), &sub(&c, &a)))?;
                Some((normal, dot(&normal, &a)))
            })
            .collect();
        let outside = |p: &Vector| {
            planes.iter().map(|(n, d)| dot(n, p) - d).fold(f64::NEG_INFINITY, f64::max)
        };
        let (mut best, mut height) = (None, FLAT * size);
        rest.retain(|p| {
            let own = outside(p);
            if own > height {
                (best, height) = (Some(*p), own);
            }
            own > FLAT * size
        });
        match best {
            Some(corner) if own.len() < most => own.push(corner),
            Some(_) => return Some((own, height)),
            None => return Some((own, 0.0)),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn blocks_have_six_sides() {
        let own = Polytope::block(&[2.0, 4.0, 1e-3]).unwrap();
        assert_eq!((own.corners.len(), own.sides.len(), own.edges.len()), (8, 6, 12));
        assert_eq!(own.directions().len(), 3);
        for side in &own.sides {
            assert_eq!(side.ring.len(), 4);
            let half = own.block.unwrap();
            let expected: f64 = (0..3).map(|k| side.normal[k].abs() * half[k]).sum();
            assert!((side.offset - expected).abs() < 1e-15);
            // Anticlockwise.
            let [a, b, c] = [0, 1, 2].map(|k| own.corners[side.ring[k]]);
            assert!(dot(&side.normal, &cross(&sub(&b, &a), &sub(&c, &b))) > 0.0);
        }
    }

    /// Euler's formula, and what is lost if a ball gets few corners.
    #[test]
    fn hulls_of_many_points_are_simplified() {
        let points: Vec<Vector> = (0..2000)
            .map(|k| {
                let z = 1.0 - (f64::from(k) + 0.5) / 1000.0;
                let (sin, cos) = (f64::from(k) * 2.399_963).sin_cos();
                let r = (1.0 - z * z).sqrt();
                [r * cos, r * sin, z]
            })
            .collect();
        let (own, lost) = Polytope::new(&points, 32).unwrap();
        assert_eq!(own.corners.len(), 32);
        assert_eq!(own.corners.len() + own.sides.len(), own.edges.len() + 2);
        // 32 points cover a ball with caps whose height is about 2/32.
        assert!((0.05..0.25).contains(&lost), "{lost}");
        for side in &own.sides {
            assert!(own.corners.iter().all(|p| dot(&side.normal, p) < side.offset + 1e-9));
        }
        assert!(Polytope::new(&points[..3], 32).is_none());
        assert!(Polytope::new(&[[1.0; 3]; 9], 32).is_none());
    }
}
