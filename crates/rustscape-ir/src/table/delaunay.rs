//! Delaunay triangulation of points in two and three dimensions.
//!
//! Points are added one at a time; the cells whose circumscribed sphere
//! contains the new point are replaced by cells around it (A. Bowyer, "Computing
//! Dirichlet tessellations", and D. F. Watson, "Computing the n-dimensional
//! Delaunay tessellation", both Comput. J. 24(2), 1981). Outside the hull there
//! are cells with a vertex at infinity, so every facet has two sides.
//!
//! Coordinates are whole numbers of at most [`BITS`] bits. All decisions are
//! made by exact integer arithmetic, so points on a common line, plane, circle
//! or sphere need no special treatment: no cell without volume is ever made.
//!
//! Distances are measured with a metric that differs from the usual one by about
//! one part in a thousand. In a turned grid, round-off alone would otherwise
//! decide how each square is split, differently on its two sides, and leave a
//! flat cell between them across which the interpolated value jumps. With this
//! metric no common arrangement of points is ambiguous.

use std::collections::HashMap;

/// Largest number of bits of a coordinate for which nothing can overflow.
pub(super) const BITS: u32 = 40;

/// A point; the last coordinate is zero in two dimensions.
pub(super) type Place = [i64; 3];

const INFINITE: u32 = u32::MAX;
const NONE: u32 = u32::MAX;

/// A triangle or tetrahedron. In two dimensions the last entries are unused.
#[derive(Debug, Clone, Copy)]
struct Cell {
    vertices: [u32; 4],
    /// The cell on the other side of the facet opposite each vertex.
    neighbours: [u32; 4],
}

struct Mesh<'a> {
    points: &'a [Place],
    dimensions: usize,
    cells: Vec<Cell>,
    alive: Vec<bool>,
    /// Cells that can be used again.
    free: Vec<u32>,
    /// A finite cell from which searches start.
    recent: u32,
}

fn minus(a: Place, b: Place) -> [i128; 3] {
    [0, 1, 2].map(|k| i128::from(a[k]) - i128::from(b[k]))
}

fn cross(a: [i128; 3], b: [i128; 3]) -> [i128; 3] {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}

fn determinant(rows: &[[i128; 3]]) -> i128 {
    match *rows {
        [a, b] => a[0] * b[1] - a[1] * b[0],
        [a, b, c] => {
            let normal = cross(b, c);
            a[0] * normal[0] + a[1] * normal[1] + a[2] * normal[2]
        }
        _ => 0,
    }
}

/// The square of a length, times `2^20`, in the metric of this module. The small
/// numbers are arbitrary.
fn square([x, y, z]: [i128; 3]) -> i128 {
    let usual = x * x + y * y + z * z;
    (usual << 20) + 619 * y * y + 1013 * z * z + 389 * x * y - 271 * x * z + 733 * y * z
}

/// The sign of `sum of a * b`, for up to four terms with `|a| < 2^124` and
/// `0 <= b < 2^102`. The products need more than 128 bits.
fn sign_of_sum(terms: impl Iterator<Item = (i128, i128)>) -> i32 {
    const LOW_A: i128 = (1 << 62) - 1;
    const LOW_B: i128 = (1 << 41) - 1;
    // Sums of partial products that count 2^103, 2^62, 2^41 and 1.
    let (mut high, mut second, mut third, mut low) = (0_i128, 0_i128, 0_i128, 0_i128);
    for (a, b) in terms {
        let (a1, a0, b1, b0) = (a >> 62, a & LOW_A, b >> 41, b & LOW_B);
        high += a1 * b1;
        second += a1 * b0;
        third += a0 * b1;
        low += a0 * b0;
    }
    // Carry upwards until all but the highest are positive digits.
    low += (third & ((1 << 21) - 1)) << 41;
    second += (third >> 21) + (low >> 62);
    low &= LOW_A;
    high += second >> 41;
    second &= LOW_B;
    match high.signum() {
        0 => i32::from(second != 0 || low != 0),
        sign if sign > 0 => 1,
        _ => -1,
    }
}

impl Mesh<'_> {
    fn corners(&self) -> usize {
        self.dimensions + 1
    }

    /// The sign of the volume of a cell with one vertex replaced by `point`.
    fn orientation(&self, vertices: &[u32; 4], replaced: usize, point: u32) -> i32 {
        let place =
            |k: usize| self.points[if k == replaced { point } else { vertices[k] } as usize];
        let first = place(0);
        let mut rows = [[0; 3]; 3];
        for (k, row) in rows.iter_mut().take(self.dimensions).enumerate() {
            *row = minus(place(k + 1), first);
        }
        match determinant(&rows[..self.dimensions]).signum() {
            0 => 0,
            sign if sign > 0 => 1,
            _ => -1,
        }
    }

    /// Whether a point is strictly inside the sphere around a finite cell.
    fn in_sphere(&self, vertices: &[u32; 4], point: u32) -> bool {
        let center = self.points[point as usize];
        let mut rows = [[0; 3]; 4];
        for (row, vertex) in rows.iter_mut().zip(vertices).take(self.corners()) {
            *row = minus(self.points[*vertex as usize], center);
        }
        let rows = &rows[..self.corners()];
        sign_of_sum(rows.iter().enumerate().map(|(k, row)| {
            let mut others = [[0; 3]; 3];
            let rest = rows.iter().enumerate().filter(|(other, _)| *other != k);
            others.iter_mut().zip(rest).for_each(|(target, (_, row))| *target = *row);
            let minor = determinant(&others[..self.dimensions]);
            (if k % 2 == 0 { minor } else { -minor }, square(*row))
        })) > 0
    }

    fn infinite(&self, cell: u32) -> Option<usize> {
        let vertices = &self.cells[cell as usize].vertices[..self.corners()];
        vertices.iter().position(|vertex| *vertex == INFINITE)
    }

    /// Whether a cell must go when a point is added.
    fn conflicts(&self, cell: u32, point: u32) -> bool {
        let Cell { vertices, neighbours } = &self.cells[cell as usize];
        let Some(at) = self.infinite(cell) else { return self.in_sphere(vertices, point) };
        match self.orientation(vertices, at, point) {
            // In the plane of the facet, the sphere of the finite cell behind it
            // is the circle around the facet.
            0 => self.in_sphere(&self.cells[neighbours[at] as usize].vertices, point),
            sign => sign > 0,
        }
    }

    /// A cell in conflict with a new point: the one that contains it, or one
    /// outside a facet that faces it.
    fn locate(&self, point: u32) -> u32 {
        let mut cell = self.recent;
        // Such a walk always ends in a Delaunay triangulation.
        while self.infinite(cell).is_none() {
            let Cell { vertices, neighbours } = &self.cells[cell as usize];
            let beyond = (0..self.corners()).find(|k| self.orientation(vertices, *k, point) < 0);
            let Some(facet) = beyond else { break };
            cell = neighbours[facet];
        }
        cell
    }

    fn add_cell(&mut self, cell: Cell) -> u32 {
        if let Some(index) = self.free.pop() {
            self.cells[index as usize] = cell;
            self.alive[index as usize] = true;
            return index;
        }
        self.cells.push(cell);
        self.alive.push(true);
        u32::try_from(self.cells.len() - 1).expect("fewer than 2^32 cells")
    }

    /// Makes cells with shared ridges neighbours. `fixed` is the corner of each
    /// cell whose facet needs none.
    fn join(&mut self, cells: &[(u32, usize)]) {
        let mut open: HashMap<[u32; 3], (u32, usize)> = HashMap::new();
        for &(cell, fixed) in cells {
            for corner in (0..self.corners()).filter(|corner| *corner != fixed) {
                let mut facet = [NONE; 3];
                let vertices = self.cells[cell as usize].vertices;
                let rest = vertices.iter().take(self.corners()).enumerate();
                let rest = rest.filter(|(other, _)| *other != corner);
                facet.iter_mut().zip(rest).for_each(|(target, (_, vertex))| *target = *vertex);
                facet.sort_unstable();
                match open.remove(&facet) {
                    Some((other, at)) => {
                        self.cells[cell as usize].neighbours[corner] = other;
                        self.cells[other as usize].neighbours[at] = cell;
                    }
                    None => {
                        open.insert(facet, (cell, corner));
                    }
                }
            }
        }
    }

    /// The first cell and the infinite ones around it.
    fn begin(&mut self, mut vertices: [u32; 4]) {
        let last = vertices[self.dimensions];
        if self.orientation(&vertices, self.dimensions, last) < 0 {
            vertices.swap(0, 1);
        }
        let blank = [NONE; 4];
        self.recent = self.add_cell(Cell { vertices, neighbours: blank });
        let mut cells = vec![(self.recent, usize::MAX)];
        for corner in 0..self.corners() {
            let mut outside = vertices;
            outside[corner] = INFINITE;
            // Seen from the other side the facet turns the other way.
            let others: Vec<usize> = (0..self.corners()).filter(|k| *k != corner).collect();
            outside.swap(others[0], others[1]);
            cells.push((self.add_cell(Cell { vertices: outside, neighbours: blank }), usize::MAX));
        }
        self.join(&cells);
    }

    fn insert(&mut self, point: u32) {
        let mut cavity = vec![self.locate(point)];
        let mut checked: HashMap<u32, bool> = HashMap::from([(cavity[0], true)]);
        let mut walls: Vec<(u32, usize)> = Vec::new();
        let mut position = 0;
        while let Some(&cell) = cavity.get(position) {
            position += 1;
            for corner in 0..self.corners() {
                let other = self.cells[cell as usize].neighbours[corner];
                let conflict = checked.get(&other).copied().unwrap_or_else(|| {
                    let conflict = self.conflicts(other, point);
                    checked.insert(other, conflict);
                    if conflict {
                        cavity.push(other);
                    }
                    conflict
                });
                if !conflict {
                    walls.push((cell, corner));
                }
            }
        }
        let mut added = Vec::with_capacity(walls.len());
        for (cell, corner) in walls {
            let old = self.cells[cell as usize];
            let mut new = Cell { neighbours: [NONE; 4], ..old };
            new.vertices[corner] = point;
            let outside = old.neighbours[corner];
            new.neighbours[corner] = outside;
            let new = self.add_cell(new);
            let back = self.cells[outside as usize].neighbours;
            // Still points at the old cell, which is reused only afterwards.
            if let Some(back) = back.iter().take(self.corners()).position(|c| *c == cell) {
                self.cells[outside as usize].neighbours[back] = new;
            }
            added.push((new, corner));
        }
        self.join(&added);
        if let Some((finite, _)) = added.iter().find(|(cell, _)| self.infinite(*cell).is_none()) {
            self.recent = *finite;
        }
        for cell in cavity {
            self.alive[cell as usize] = false;
            self.free.push(cell);
        }
    }
}

/// Orders the points so that the result does not depend on the order in which
/// they are given, and neighbours in the list are rarely neighbours in space,
/// which keeps the number of temporary cells small.
fn insertion_order(points: &[Place]) -> Vec<u32> {
    let mut order: Vec<u32> = (0..).take(points.len()).collect();
    order.sort_unstable_by_key(|index| points[*index as usize]);
    let mut state = 0x9e37_79b9_7f4a_7c15_u64;
    for last in (1..order.len()).rev() {
        // SplitMix64, a published generator of fixed pseudo-random numbers.
        state = state.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut word = state;
        word = (word ^ (word >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        word = (word ^ (word >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        word ^= word >> 31;
        let other = word % (last as u64 + 1);
        order.swap(last, usize::try_from(other).unwrap_or(0));
    }
    order
}

/// Moves points that span the space to the front. Returns whether there are
/// any.
fn spanning(points: &[Place], order: &mut [u32], dimensions: usize) -> bool {
    let place = |index: u32| points[index as usize];
    for size in 1..=dimensions {
        let origin = place(order[0]);
        let edges: Vec<[i128; 3]> =
            order[1..size].iter().map(|index| minus(place(*index), origin)).collect();
        let independent = |index: &u32| {
            let edge = minus(place(*index), origin);
            match edges.as_slice() {
                [] => edge != [0; 3],
                [a] => cross(*a, edge) != [0; 3],
                [a, b] => determinant(&[*a, *b, edge]) != 0,
                _ => false,
            }
        };
        let Some(found) = order[size..].iter().position(independent) else { return false };
        order.swap(size, size + found);
    }
    true
}

/// Joins distinct points to triangles or tetrahedra with positive orientation.
/// `None` if they all lie on one line or plane.
pub(super) fn triangulate(points: &[Place], dimensions: usize) -> Option<Vec<[u32; 4]>> {
    let mut order = insertion_order(points);
    if order.len() <= dimensions || !spanning(points, &mut order, dimensions) {
        return None;
    }
    let (first, rest) = order.split_at(dimensions + 1);
    let mut vertices = [NONE; 4];
    vertices[..=dimensions].copy_from_slice(first);
    let (cells, alive, free) = (Vec::new(), Vec::new(), Vec::new());
    let mut mesh = Mesh { points, dimensions, cells, alive, free, recent: 0 };
    mesh.begin(vertices);
    for &point in rest {
        mesh.insert(point);
    }
    let finite = (0..).take(mesh.cells.len()).filter(|cell| mesh.alive[*cell as usize]);
    let finite = finite.filter(|cell| mesh.infinite(*cell).is_none());
    let mut cells: Vec<[u32; 4]> = finite.map(|cell| mesh.cells[cell as usize].vertices).collect();
    cells.sort_unstable();
    Some(cells)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Fixed pseudo-random numbers below a limit.
    fn random(count: usize, limit: i64) -> Vec<i64> {
        let mut state = 12345_u64;
        (0..count)
            .map(|_| {
                state = state.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1);
                i64::try_from(state >> 24).unwrap() % limit
            })
            .collect()
    }

    fn cloud(count: usize, limit: i64, dimensions: usize) -> Vec<Place> {
        let numbers = random(3 * count, limit);
        let mut points: Vec<Place> = numbers
            .chunks(3)
            .map(|p| [p[0], p[1], if dimensions == 3 { p[2] } else { 0 }])
            .collect();
        points.sort_unstable();
        points.dedup();
        points
    }

    fn grid(side: i64, step: i64, dimensions: usize) -> Vec<Place> {
        let depth = if dimensions == 3 { side } else { 1 };
        (0..side * side * depth)
            .map(|k| [k % side * step, k / side % side * step, k / side / side * step])
            .collect()
    }

    /// Twice or six times the volume of a cell.
    fn volume(points: &[Place], cell: &[u32; 4], dimensions: usize) -> i128 {
        let place = |k: usize| points[cell[k] as usize];
        let rows: Vec<[i128; 3]> = (1..=dimensions).map(|k| minus(place(k), place(0))).collect();
        determinant(&rows)
    }

    /// Checks the definition: no point lies in the sphere around any cell, all
    /// cells have volume, and every facet inside has two sides.
    fn check(points: &[Place], dimensions: usize) -> i128 {
        let cells = triangulate(points, dimensions).unwrap();
        let mesh = Mesh {
            points,
            dimensions,
            cells: Vec::new(),
            alive: Vec::new(),
            free: Vec::new(),
            recent: 0,
        };
        let mut used = vec![false; points.len()];
        let mut facets: HashMap<Vec<u32>, usize> = HashMap::new();
        for cell in &cells {
            assert!(volume(points, cell, dimensions) > 0);
            let own = &cell[..=dimensions];
            for vertex in own {
                used[*vertex as usize] = true;
            }
            for skipped in own {
                let mut facet: Vec<u32> = own.iter().copied().filter(|v| v != skipped).collect();
                facet.sort_unstable();
                *facets.entry(facet).or_default() += 1;
            }
            for point in (0..).take(points.len()).filter(|point| !own.contains(point)) {
                assert!(!mesh.in_sphere(cell, point));
            }
        }
        assert!(used.iter().all(|used| *used), "a point was left out");
        assert!(facets.values().all(|count| *count <= 2));
        cells.iter().map(|cell| volume(points, cell, dimensions)).sum()
    }

    #[test]
    fn products_beyond_128_bits_have_the_right_sign() {
        let (a, b) = ((1_i128 << 123) + 12345, (3_i128 << 100) + 77);
        let sign = |terms: &[(i128, i128)]| sign_of_sum(terms.iter().copied());
        assert_eq!(sign(&[(a, b), (-a, b)]), 0);
        assert_eq!(sign(&[(a, b), (-a, b - 1)]), 1);
        assert_eq!(sign(&[(a - 1, b), (-a, b)]), -1);
        assert_eq!(sign(&[(-1, 1)]), -1);
        assert_eq!(sign(&[(-1, 1), (1, 1), (0, b)]), 0);
        assert_eq!(sign(&[(a, 1), (a, b), (-a, b + 1), (1, 1)]), 1);
        assert_eq!(sign(&[(a, 1), (a, b), (-a, b + 1), (-1, 1)]), -1);
    }

    #[test]
    fn random_points_satisfy_the_definition() {
        let full = (1 << BITS) + 1;
        check(&cloud(300, full, 2), 2);
        check(&cloud(150, full, 3), 3);
    }

    #[test]
    fn points_on_common_lines_and_spheres_are_no_problem() {
        // Few distinct coordinates give many collinear and cocircular points.
        check(&cloud(200, 12, 2), 2);
        check(&cloud(200, 6, 3), 3);
        // Grids fill their square and cube.
        assert_eq!(check(&grid(9, 5, 2), 2), 2 * 40 * 40);
        assert_eq!(check(&grid(5, 1 << 38, 3), 3), 6 * (1_i128 << 120));
        // Whole-number points on a sphere of radius 9 around (9, 9, 9).
        let on_sphere = |p: &Place| p.iter().map(|x| (x - 9) * (x - 9)).sum::<i64>() == 81;
        let points: Vec<Place> = grid(19, 1, 3).into_iter().filter(on_sphere).collect();
        assert!(points.len() > 50);
        check(&points, 3);
    }

    #[test]
    fn flat_data_is_recognised() {
        let line: Vec<Place> = (0..20).map(|k| [3 * k, 7 * k, 0]).collect();
        assert!(triangulate(&line, 2).is_none());
        let plane: Vec<Place> = (0..30).map(|k| [k, k * k, 2 * k + 3 * k * k]).collect();
        assert!(triangulate(&plane, 3).is_none());
        assert!(triangulate(&[[0, 0, 0], [1, 0, 0]], 2).is_none());
    }

    #[test]
    fn the_order_of_the_points_does_not_matter() {
        let points = grid(6, 10, 2);
        let mut reversed = points.clone();
        reversed.reverse();
        let shape = |points: &[Place]| {
            let mut cells: Vec<Vec<Place>> = triangulate(points, 2)
                .unwrap()
                .iter()
                .map(|cell| {
                    let mut own: Vec<Place> =
                        cell[..3].iter().map(|vertex| points[*vertex as usize]).collect();
                    own.sort_unstable();
                    own
                })
                .collect();
            cells.sort_unstable();
            cells
        };
        assert_eq!(shape(&points), shape(&reversed));
    }
}
