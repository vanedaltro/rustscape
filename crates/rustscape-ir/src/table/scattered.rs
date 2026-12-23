//! Linear interpolation between points anywhere in a plane or in space.
//!
//! Every coordinate is scaled so that the data extends from zero to one.
//!
//! Outside the data the closest point of its hull decides. It lies in a corner,
//! edge or face; the value there is continued along the slopes at its corners,
//! weighted like the values. This is continuous everywhere, and exact for data
//! that lies on a plane.

use std::collections::BTreeMap;

use crate::evaluate::Number;
use crate::graph::BinaryOp::{Add, Multiply, Subtract};

use super::delaunay::{BITS, Place, triangulate};
use super::{Partial, Problem, RANGE_SLACK, dot, problem};

/// A cell flatter than this, relative to its longest edge, is left out: its
/// slopes would be round-off. It comes from points that are almost, but not
/// exactly, on a common line, plane or sphere. The gap is closed by the
/// neighbours.
const FLAT: f64 = 1e-10;

/// How far outside a cell, relative to its size, a point still belongs to it.
const EDGE: f64 = 1e-9;

type Vector = [f64; 3];

fn minus(a: Vector, b: Vector) -> Vector {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

fn product(a: Vector, b: Vector) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn cross(a: Vector, b: Vector) -> Vector {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}

fn scaled(a: Vector, factor: f64) -> Vector {
    a.map(|x| x * factor)
}

/// Shares of up to four corners in a point, which are linear in the point.
#[derive(Debug, Clone, Copy)]
struct Patch {
    corners: [u32; 4],
    /// Number of corners.
    count: usize,
    /// How the share of each corner changes.
    rates: [Vector; 4],
}

impl Patch {
    /// The share of a corner. The first corner has all of it at itself.
    fn share(&self, corner: usize, offset: Vector) -> f64 {
        f64::from(u8::from(corner == 0)) + product(self.rates[corner], offset)
    }

    /// The smallest share of any corner; negative outside.
    fn least(&self, offset: Vector) -> f64 {
        (0..self.count).map(|k| self.share(k, offset)).fold(f64::INFINITY, f64::min)
    }

    /// Fills in the rate of the first corner: the shares sum to one.
    fn balance(mut self) -> Self {
        self.rates[0] = self.rates[1..self.count].iter().fold([0.0; 3], |sum, r| minus(sum, *r));
        self
    }
}

/// Boxes around boxes around items, for finding items at a place.
#[derive(Debug)]
struct Tree {
    nodes: Vec<Branch>,
    items: Vec<u32>,
}

#[derive(Debug, Clone, Copy)]
struct Branch {
    low: Vector,
    high: Vector,
    /// First item, or the second child if there are no items. The first child
    /// comes right after its parent.
    start: u32,
    count: u32,
}

impl Branch {
    /// How much farther the box is than the unit box; see [`excess`].
    fn distance(&self, point: Vector) -> f64 {
        excess(point, [0, 1, 2].map(|k| point[k].max(self.low[k]).min(self.high[k])))
    }
}

/// The squared distance from `point` to `other`, which lies in the unit box,
/// minus that from `point` to the unit box. Unlike the distances themselves,
/// this still tells places in the box apart when `point` is far away.
fn excess(point: Vector, other: Vector) -> f64 {
    (0..3)
        .map(|k| {
            let near = point[k].clamp(0.0, 1.0);
            let step = near - other[k];
            step * (step + 2.0 * (point[k] - near))
        })
        .sum()
}

/// The squared distance from a point to the unit box.
fn beyond(point: Vector) -> f64 {
    point.iter().map(|x| (x - x.clamp(0.0, 1.0)).powi(2)).sum()
}

/// More than enough for a tree over 2^32 items.
const DEPTH: usize = 40;

impl Tree {
    fn new(boxes: &[(Vector, Vector)]) -> Self {
        let mut tree = Self { nodes: Vec::new(), items: (0..).take(boxes.len()).collect() };
        // Position and number of items, and the parent waiting for its second
        // child.
        let mut pending = vec![(0, boxes.len(), None)];
        while let Some((start, count, parent)) = pending.pop() {
            let own = &mut tree.items[start..start + count];
            let (mut low, mut high) = ([f64::INFINITY; 3], [f64::NEG_INFINITY; 3]);
            for item in &*own {
                let (from, to) = boxes[*item as usize];
                low = [0, 1, 2].map(|k| low[k].min(from[k]));
                high = [0, 1, 2].map(|k| high[k].max(to[k]));
            }
            let index = tree.nodes.len();
            if let Some(parent) = parent {
                let parent: &mut Branch = &mut tree.nodes[parent];
                parent.start = compact(index);
            }
            if count <= 4 {
                tree.nodes.push(Branch { low, high, start: compact(start), count: compact(count) });
                continue;
            }
            let width = |k: &usize| high[*k] - low[*k];
            let widest = (0..3).max_by(|a, b| width(a).total_cmp(&width(b))).unwrap_or(0);
            let middle = |item: u32| {
                let (from, to) = boxes[item as usize];
                from[widest] + to[widest]
            };
            own.sort_unstable_by(|a, b| middle(*a).total_cmp(&middle(*b)).then(a.cmp(b)));
            tree.nodes.push(Branch { low, high, start: 0, count: 0 });
            let half = count / 2;
            pending.push((start + half, count - half, Some(index)));
            pending.push((start, half, None));
        }
        tree
    }

    /// Visits the items in boxes that are at most `limit` away by the measure of
    /// [`excess`], closer ones first where that is easy to tell. `visit` returns
    /// the new limit, or `None` to end the search.
    fn search(&self, point: Vector, mut limit: f64, mut visit: impl FnMut(u32) -> Option<f64>) {
        let mut pending = [0_u32; DEPTH];
        let mut open = 1;
        while open > 0 {
            open -= 1;
            let index = pending[open];
            let Some(node) = self.nodes.get(index as usize) else { return };
            let inside = node.distance(point) <= limit;
            if !inside {
                continue;
            }
            if node.count == 0 {
                let far = |child: u32| self.nodes[child as usize].distance(point);
                let (first, second) = (index + 1, node.start);
                let swap = far(second) < far(first);
                pending[open] = if swap { first } else { second };
                pending[open + 1] = if swap { second } else { first };
                open += 2;
                continue;
            }
            let start = node.start as usize;
            for item in &self.items[start..start + node.count as usize] {
                let Some(new) = visit(*item) else { return };
                limit = new;
            }
        }
    }
}

fn compact(index: usize) -> u32 {
    u32::try_from(index).expect("fewer than 2^32 items")
}

/// A triangulation ready for interpolation.
#[derive(Debug)]
pub(super) struct Mesh {
    dimensions: usize,
    low: Vector,
    /// One over the extent of each coordinate.
    scale: Vector,
    /// Scaled places of the points.
    points: Vec<Vector>,
    values: Vec<f64>,
    /// Slopes at the points for extrapolation.
    slopes: Vec<Vector>,
    /// Whether the value at the edge is kept outside.
    hold: bool,
    cells: Vec<Patch>,
    cell_tree: Tree,
    /// Corners of the facets of the hull.
    facets: Vec<[u32; 3]>,
    facet_tree: Tree,
}

impl Mesh {
    pub fn new(axes: &[&[f64]], values: &[f64], hold: bool) -> Result<Self, Problem> {
        let dimensions = axes.len();
        let count = values.len();
        if let Some(axis) = axes.iter().position(|axis| axis.len() != count) {
            return Err(problem(format!(
                "coordinate {} has {} numbers for {count} values",
                axis + 1,
                axes[axis].len()
            )));
        }
        if count <= dimensions {
            return Err(problem(format!(
                "a table over {dimensions} coordinates needs at least {} points, not {count}",
                dimensions + 1
            )));
        }
        let flat = || Problem {
            message: format!(
                "all points of this table lie on one {}, apart from round-off",
                if dimensions == 2 { "line" } else { "plane" }
            ),
            help: Some("use a table with fewer coordinates, or add points beside it"),
        };
        let (mut low, mut scale) = ([0.0; 3], [0.0; 3]);
        for (k, axis) in axes.iter().enumerate() {
            let (first, last) = super::extent(axis);
            (low[k], scale[k]) = (first, (last - first).recip());
            if !scale[k].is_finite() {
                return Err(flat());
            }
        }
        let mut points = vec![[0.0; 3]; count];
        for (k, axis) in axes.iter().enumerate() {
            for (point, x) in points.iter_mut().zip(*axis) {
                point[k] = (x - low[k]) * scale[k];
            }
        }
        let places = places(&points)?;
        let mut mesh = Self {
            dimensions,
            low,
            scale,
            points,
            values: values.to_vec(),
            slopes: vec![[0.0; 3]; count],
            hold,
            cells: Vec::new(),
            cell_tree: Tree { nodes: Vec::new(), items: Vec::new() },
            facets: Vec::new(),
            facet_tree: Tree { nodes: Vec::new(), items: Vec::new() },
        };
        let cells = triangulate(&places, dimensions).ok_or_else(flat)?;
        mesh.cells = cells.into_iter().filter_map(|cell| mesh.cell(cell)).collect();
        if mesh.cells.is_empty() {
            return Err(flat());
        }
        mesh.find_hull();
        mesh.find_slopes();
        if !mesh.slopes.iter().flatten().all(|slope| slope.is_finite()) {
            return Err(problem("this table is too steep: neighbouring points are too close"));
        }
        mesh.cell_tree = Tree::new(&mesh.boxes(mesh.cells.iter().map(|c| &c.corners[..c.count])));
        mesh.facet_tree =
            Tree::new(&mesh.boxes(mesh.facets.iter().map(|corners| &corners[..dimensions])));
        // Too many flat cells may have been left out.
        let mut used = vec![false; count];
        for cell in &mesh.cells {
            cell.corners[..cell.count].iter().for_each(|corner| used[*corner as usize] = true);
        }
        if (0..count).any(|point| !used[point] && !mesh.covers(mesh.points[point])) {
            return Err(flat());
        }
        Ok(mesh)
    }

    fn boxes<'a>(&self, items: impl Iterator<Item = &'a [u32]>) -> Vec<(Vector, Vector)> {
        items
            .map(|corners| {
                let points = corners.iter().map(|corner| self.points[*corner as usize]);
                points.fold(([f64::INFINITY; 3], [f64::NEG_INFINITY; 3]), |(low, high), p| {
                    ([0, 1, 2].map(|k| low[k].min(p[k])), [0, 1, 2].map(|k| high[k].max(p[k])))
                })
            })
            .collect()
    }

    /// The shares of the corners of a cell, or `None` if it is too flat.
    fn cell(&self, corners: [u32; 4]) -> Option<Patch> {
        let count = self.dimensions + 1;
        let place = |k: usize| self.points[corners[k] as usize];
        let edge = |k: usize| minus(place(k), place(0));
        let third = if count == 4 { edge(3) } else { [0.0, 0.0, 1.0] };
        let (a, b) = (edge(1), edge(2));
        let volume = product(a, cross(b, third)).recip();
        let rates = [
            [0.0; 3],
            scaled(cross(b, third), volume),
            scaled(cross(third, a), volume),
            scaled(cross(a, b), volume),
        ];
        let patch = Patch { corners, count, rates }.balance();
        let mut longest = 0.0_f64;
        for i in 0..count {
            for j in 0..i {
                let edge = minus(place(i), place(j));
                longest = longest.max(product(edge, edge).sqrt());
            }
        }
        // The height above a facet is one over the rate of the opposite corner.
        let steepest = patch.rates[..count].iter().map(|r| product(*r, *r).sqrt());
        let good = volume.is_finite()
            && volume > 0.0
            && steepest.fold(0.0, f64::max) * longest * FLAT < 1.0;
        good.then_some(patch)
    }

    /// Facets that belong to only one cell.
    fn find_hull(&mut self) {
        let mut uses: BTreeMap<[u32; 3], usize> = BTreeMap::new();
        for cell in &self.cells {
            for skipped in 0..cell.count {
                let mut facet = [u32::MAX; 3];
                let rest = cell.corners.iter().take(cell.count).enumerate();
                let rest = rest.filter(|(k, _)| *k != skipped);
                facet.iter_mut().zip(rest).for_each(|(target, (_, corner))| *target = *corner);
                facet.sort_unstable();
                *uses.entry(facet).or_default() += 1;
            }
        }
        self.facets = uses.into_iter().filter(|(_, uses)| *uses == 1).map(|(f, _)| f).collect();
    }

    /// The slope at each point: the mean of the cells around it, by volume.
    fn find_slopes(&mut self) {
        let mut weights = vec![0.0; self.points.len()];
        for cell in &self.cells {
            let corners = &cell.corners[..cell.count];
            let slope = corners.iter().zip(&cell.rates).fold([0.0; 3], |sum, (corner, rate)| {
                let step = scaled(*rate, self.values[*corner as usize]);
                [0, 1, 2].map(|k| sum[k] + step[k])
            });
            let edge = |k: usize| {
                minus(self.points[corners[k] as usize], self.points[corners[0] as usize])
            };
            let third = if corners.len() == 4 { edge(3) } else { [0.0, 0.0, 1.0] };
            let volume = product(edge(1), cross(edge(2), third));
            for corner in corners {
                let corner = *corner as usize;
                weights[corner] += volume;
                self.slopes[corner] = [0, 1, 2].map(|k| self.slopes[corner][k] + volume * slope[k]);
            }
        }
        for (slope, weight) in self.slopes.iter_mut().zip(weights) {
            if weight > 0.0 {
                *slope = scaled(*slope, 1.0 / weight);
            }
        }
    }

    fn scaled_place(&self, point: impl Iterator<Item = f64>) -> Vector {
        let mut place = [0.0; 3];
        for (k, x) in point.enumerate().take(3) {
            place[k] = (x - self.low[k]) * self.scale[k];
        }
        place
    }

    fn offset(&self, patch: &Patch, place: Vector) -> Vector {
        minus(place, self.points[patch.corners[0] as usize])
    }

    /// The cell a place lies in.
    fn find(&self, place: Vector) -> Option<&Patch> {
        let mut best: Option<(f64, &Patch)> = None;
        let limit = EDGE * EDGE - beyond(place);
        self.cell_tree.search(place, limit, |item| {
            let cell = &self.cells[item as usize];
            let least = cell.least(self.offset(cell, place));
            if least >= -EDGE && best.is_none_or(|(other, _)| least > other) {
                best = Some((least, cell));
            }
            (least < 0.0).then_some(limit)
        });
        best.map(|(_, cell)| cell)
    }

    /// The part of the hull closest to a place, and its [`excess`].
    fn closest(&self, place: Vector) -> Option<(f64, Patch)> {
        let mut best: Option<(f64, u32, Patch)> = None;
        self.facet_tree.search(place, f64::INFINITY, |item| {
            let (distance, patch) =
                self.project(&self.facets[item as usize][..self.dimensions], place);
            let closer = best
                .as_ref()
                .is_none_or(|(other, at, _)| distance < *other || distance == *other && item < *at);
            if closer && !distance.is_nan() {
                best = Some((distance, item, patch));
            }
            Some(best.as_ref().map_or(f64::INFINITY, |(distance, ..)| *distance))
        });
        best.map(|(distance, _, patch)| (distance, patch))
    }

    /// The point of a corner, edge or triangle closest to a place, and its
    /// [`excess`].
    fn project(&self, corners: &[u32], place: Vector) -> (f64, Patch) {
        let count = corners.len();
        let mut patch = Patch { corners: [u32::MAX; 4], count, rates: [[0.0; 3]; 4] };
        patch.corners[..count].copy_from_slice(corners);
        let at = |k: usize| self.points[corners[k] as usize];
        match count {
            2 => {
                let edge = minus(at(1), at(0));
                patch.rates[1] = scaled(edge, product(edge, edge).recip());
            }
            3 => {
                let (a, b) = (minus(at(1), at(0)), minus(at(2), at(0)));
                let normal = cross(a, b);
                let size = product(normal, normal).recip();
                patch.rates[1] = scaled(cross(b, normal), size);
                patch.rates[2] = scaled(cross(normal, a), size);
            }
            _ => {}
        }
        let patch = patch.balance();
        let offset = self.offset(&patch, place);
        if count == 1 || patch.least(offset) >= 0.0 {
            let mut foot = [0.0; 3];
            for k in 0..count {
                let part = scaled(at(k), patch.share(k, offset));
                foot = [0, 1, 2].map(|k| foot[k] + part[k]);
            }
            return (excess(place, foot), patch);
        }
        // Then the closest point lies on the boundary.
        let parts = (0..count).map(|skipped| {
            let mut rest = [0; 2];
            let others = corners.iter().enumerate().filter(|(k, _)| *k != skipped);
            rest.iter_mut().zip(others).for_each(|(target, (_, corner))| *target = *corner);
            self.project(&rest[..count - 1], place)
        });
        parts
            .reduce(|best, other| if other.0 < best.0 { other } else { best })
            .unwrap_or((f64::NAN, patch))
    }

    pub fn contains(&self, point: &[f64]) -> bool {
        let place = self.scaled_place(point.iter().copied());
        // The search treats a coordinate that is not a number as fitting.
        if !place.iter().all(|x| x.is_finite()) {
            return false;
        }
        self.covers(place)
    }

    fn covers(&self, place: Vector) -> bool {
        let limit = RANGE_SLACK * RANGE_SLACK - beyond(place);
        self.find(place).is_some()
            || self.closest(place).is_some_and(|(distance, _)| distance <= limit)
    }

    pub fn evaluate<T: Number>(&self, partial: Partial, point: &[T]) -> T {
        let number = T::from_f64;
        // The coordinates by which to differentiate, one entry for each time.
        let mut by = [0; 2];
        let mut total = 0;
        for (axis, order) in partial.0.iter().enumerate() {
            for _ in 0..*order {
                if total == 2 || axis >= self.dimensions {
                    return number(0.0);
                }
                by[total] = axis;
                total += 1;
            }
        }
        let place = self.scaled_place(point.iter().map(|x| x.real()));
        if !place.iter().all(|x| x.is_finite()) {
            return number(f64::NAN);
        }
        let inside = self.find(place);
        let Some(patch) = inside.copied().or_else(|| self.closest(place).map(|(_, patch)| patch))
        else {
            return number(f64::NAN);
        };
        let mut scaled = [number(0.0); 3];
        for (k, x) in point.iter().enumerate().take(3) {
            let distance = x.binary(Subtract, number(self.low[k]));
            scaled[k] = distance.binary(Multiply, number(self.scale[k]));
        }
        let factor = by[..total].iter().map(|axis| self.scale[*axis]).product();
        let value = if inside.is_some() || self.hold {
            self.on_patch(&patch, &by[..total], scaled)
        } else {
            self.beside_patch(&patch, &by[..total], scaled)
        };
        value.binary(Multiply, number(factor))
    }

    fn shares<T: Number>(&self, patch: &Patch, place: [T; 3]) -> [T; 4] {
        let first = self.points[patch.corners[0] as usize];
        let mut shares = [T::from_f64(0.0); 4];
        for (corner, share) in shares.iter_mut().enumerate().take(patch.count) {
            let terms = (0..3).map(|k| {
                let distance = place[k].binary(Subtract, T::from_f64(first[k]));
                (distance, T::from_f64(patch.rates[corner][k]))
            });
            let whole = T::from_f64(f64::from(u8::from(corner == 0)));
            *share = whole.binary(Add, dot(terms));
        }
        shares
    }

    /// The mean of the values by share, or its derivative.
    fn on_patch<T: Number>(&self, patch: &Patch, by: &[usize], place: [T; 3]) -> T {
        let value = |corner: usize| T::from_f64(self.values[patch.corners[corner] as usize]);
        match by {
            [] => {
                let shares = self.shares(patch, place);
                dot((0..patch.count).map(|corner| (shares[corner], value(corner))))
            }
            [axis] => dot((0..patch.count)
                .map(|corner| (T::from_f64(patch.rates[corner][*axis]), value(corner)))),
            _ => T::from_f64(0.0),
        }
    }

    /// The continuation outside, or its derivative.
    ///
    /// With shares `s` that are linear in the place `x`, the closest point is
    /// `q = sum of s p` and the result `sum of s (f + g (x - q))` for corners
    /// `p` with values `f` and slopes `g`.
    fn beside_patch<T: Number>(&self, patch: &Patch, by: &[usize], place: [T; 3]) -> T {
        let shares = self.shares(patch, place);
        let corners = 0..patch.count;
        let point = |corner: usize| self.points[patch.corners[corner] as usize];
        let slope = |corner: usize| self.slopes[patch.corners[corner] as usize];
        // How the distance to the closest point changes with one coordinate.
        let turn = |axis: usize| {
            let mut change = [0.0; 3];
            change[axis] = 1.0;
            for corner in corners.clone() {
                change = minus(change, scaled(point(corner), patch.rates[corner][axis]));
            }
            change
        };
        let gap = [0, 1, 2].map(|k| {
            let foot = dot(corners.clone().map(|c| (shares[c], T::from_f64(point(c)[k]))));
            place[k].binary(Subtract, foot)
        });
        let ahead = |corner: usize| {
            let slope = slope(corner);
            let rise = dot([0, 1, 2].map(|k| (T::from_f64(slope[k]), gap[k])));
            T::from_f64(self.values[patch.corners[corner] as usize]).binary(Add, rise)
        };
        match by {
            [] => dot(corners.map(|c| (shares[c], ahead(c)))),
            [axis] => {
                let turn = turn(*axis);
                let first =
                    dot(corners.clone().map(|c| (T::from_f64(patch.rates[c][*axis]), ahead(c))));
                let second =
                    dot(corners.map(|c| (shares[c], T::from_f64(product(slope(c), turn)))));
                first.binary(Add, second)
            }
            [a, b, ..] => {
                let (along_a, along_b) = (turn(*a), turn(*b));
                T::from_f64(
                    corners
                        .map(|c| {
                            patch.rates[c][*a] * product(slope(c), along_b)
                                + patch.rates[c][*b] * product(slope(c), along_a)
                        })
                        .sum(),
                )
            }
        }
    }
}

/// Rounds the scaled points to whole numbers for the triangulation.
fn places(points: &[Vector]) -> Result<Vec<Place>, Problem> {
    let size = f64::from(BITS).exp2();
    #[allow(clippy::cast_possible_truncation)]
    let round = |x: f64| (x * size).round() as i64;
    let places: Vec<Place> = points.iter().map(|point| point.map(round)).collect();
    let mut order: Vec<usize> = (0..places.len()).collect();
    order.sort_unstable_by_key(|index| (places[*index], *index));
    let twins = order.windows(2).filter(|pair| places[pair[0]] == places[pair[1]]);
    if let Some(pair) = twins.min_by_key(|pair| (pair[0], pair[1])) {
        return Err(Problem {
            message: format!("points {} and {} are at the same place", pair[0] + 1, pair[1] + 1),
            help: Some("keep one of them, for example with the mean of the values"),
        });
    }
    Ok(places)
}
