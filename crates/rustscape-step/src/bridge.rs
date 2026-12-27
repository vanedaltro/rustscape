//! Cuts a face that goes all around, such as the side of a cylinder, so that
//! it becomes one polygon in the plane of u and v.

use rustscape_ir::Diagnostic;

use crate::vector::{Work, lifted};

/// How many ways between two loops are tried, the shortest first.
const TRIES: usize = 48;

/// A corner of a polygon: its place in steps of u and v, and its point.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Corner {
    pub at: [f64; 2],
    pub node: usize,
}

/// A straight way from a corner of one loop to one of another.
#[derive(Debug, Clone, Copy)]
struct Bridge {
    loops: [usize; 2],
    corners: [usize; 2],
    ends: [[f64; 2]; 2],
    length: f64,
}

fn side(a: [f64; 2], b: [f64; 2], c: [f64; 2]) -> f64 {
    (b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0])
}

/// Whether two ways cross or touch. Ends at exactly the same place are no
/// touch.
fn cross(a: [[f64; 2]; 2], b: [[f64; 2]; 2]) -> bool {
    for way in 0..2 {
        let (low, high) = (a[0][way].min(a[1][way]), a[0][way].max(a[1][way]));
        if b[0][way].max(b[1][way]) < low || b[0][way].min(b[1][way]) > high {
            return false;
        }
    }
    let same = |p: [f64; 2], q: [f64; 2]| (p[0] - q[0]).abs() < 1e-9 && p[1] == q[1];
    let shared = a.iter().any(|p| b.iter().any(|q| same(*p, *q)));
    let (first, second) = (side(a[0], a[1], b[0]), side(a[0], a[1], b[1]));
    let (third, fourth) = (side(b[0], b[1], a[0]), side(b[0], b[1], a[1]));
    if shared {
        // On one line, they may still cover each other.
        let flat = first.abs().max(second.abs()) < 1e-12;
        let ways = [a, b].map(|own| [own[1][0] - own[0][0], own[1][1] - own[0][1]]);
        if !flat {
            return false;
        }
        // Away from the shared end, both must go to different sides.
        let end = usize::from(!b.iter().any(|q| same(a[0], *q)));
        let other = usize::from(!same(a[end], b[0]));
        let sign = if end == other { 1.0 } else { -1.0 };
        return sign * (ways[0][0] * ways[1][0] + ways[0][1] * ways[1][1]) > 0.0;
    }
    first * second <= 0.0 && third * fourth <= 0.0
}

/// Whether a way touches a loop, which repeats after `period`.
fn blocked(way: [[f64; 2]; 2], own: &[Corner], period: f64, turns: f64) -> bool {
    let (low, high) = (way[0][0].min(way[1][0]), way[0][0].max(way[1][0]));
    own.iter().enumerate().any(|(k, from)| {
        let mut to = own[(k + 1) % own.len()].at;
        if k + 1 == own.len() {
            to[0] += turns * period;
        }
        let (least, most) = (from.at[0].min(to[0]), from.at[0].max(to[0]));
        let mut shift = ((low - most) / period).ceil();
        while least + shift * period <= high {
            let moved = |p: [f64; 2]| [p[0] + shift * period, p[1]];
            if cross(way, [moved(from.at), moved(to)]) {
                return true;
            }
            shift += 1.0;
        }
        false
    })
}

/// Everything between a loop that goes forwards around the face below, one
/// that goes backwards above, and those of holes.
pub(crate) struct Belt<'a> {
    /// First the one below, second the one above.
    pub loops: Vec<Vec<Corner>>,
    pub period: f64,
    pub work: &'a Work,
}

/// How often the loop of this number goes around: forwards, backwards or, as a
/// hole, not at all.
fn turns(own: usize) -> f64 {
    [1.0, -1.0].get(own).copied().unwrap_or(0.0)
}

/// One polygon, and the holes in it.
pub(crate) type Cut = (Vec<Corner>, Vec<Vec<Corner>>);

impl Belt<'_> {
    /// The shortest free way from one loop to another, not from the corner
    /// `not`.
    fn shortest(
        &self,
        a: usize,
        b: usize,
        not: Option<usize>,
    ) -> Result<Option<Bridge>, Diagnostic> {
        let (from, to) = (&self.loops[a], &self.loops[b]);
        self.work.spend(from.len() * to.len() / 16)?;
        let mut found: Vec<Bridge> = Vec::new();
        for (i, start) in from.iter().enumerate().filter(|(i, _)| Some(*i) != not) {
            let ways = to.iter().enumerate().map(|(k, end)| {
                let end = [lifted(end.at[0], start.at[0], self.period), end.at[1]];
                let (across, along) = (end[0] - start.at[0], end[1] - start.at[1]);
                let length = across * across + along * along;
                Bridge { loops: [a, b], corners: [i, k], ends: [start.at, end], length }
            });
            found.extend(ways.min_by(|a, b| a.length.total_cmp(&b.length)));
        }
        found.sort_by(|a, b| a.length.total_cmp(&b.length));
        for own in found.into_iter().take(TRIES) {
            self.work.spend(self.loops.iter().map(Vec::len).sum::<usize>() / 4)?;
            let free = |(k, other): (usize, &Vec<Corner>)| {
                !blocked(own.ends, other, self.period, turns(k))
            };
            if self.loops.iter().enumerate().all(free) {
                return Ok(Some(own));
            }
        }
        Ok(None)
    }

    /// Free ways from the loop below to the one above, through holes if there
    /// is no other way.
    fn path(&self) -> Result<Option<Vec<Bridge>>, Diagnostic> {
        if let Some(own) = self.shortest(0, 1, None)? {
            return Ok(Some(vec![own]));
        }
        // Loops that are reached, with the way that leads there.
        let mut reached: Vec<Option<Bridge>> = vec![None; self.loops.len()];
        let mut open: Vec<Bridge> = Vec::new();
        let mut last = 0;
        loop {
            let entry = reached[last].map(|own| own.corners[1]);
            for (other, known) in reached.iter().enumerate().skip(1) {
                if other != last && known.is_none() {
                    open.extend(self.shortest(last, other, entry)?);
                }
            }
            open.retain(|own| reached[own.loops[1]].is_none());
            let crosses = |own: &Bridge| {
                reached.iter().flatten().any(|other| {
                    [-1.0, 0.0, 1.0].iter().any(|k| {
                        let moved = other.ends.map(|p| [p[0] + k * self.period, p[1]]);
                        cross(own.ends, moved)
                    })
                })
            };
            open.retain(|own| !crosses(own));
            let best = (0..open.len()).min_by(|a, b| open[*a].length.total_cmp(&open[*b].length));
            let Some(best) = best else { return Ok(None) };
            let own = open.swap_remove(best);
            last = own.loops[1];
            reached[last] = Some(own);
            if last == 1 {
                break;
            }
        }
        let mut path = Vec::new();
        while let Some(own) = reached[last] {
            path.push(own);
            last = own.loops[0];
        }
        path.reverse();
        Ok(Some(path))
    }

    /// One polygon with the way from below to above on both sides, and the
    /// holes that this way does not touch. `between` makes corners along a
    /// way.
    pub fn cut(
        mut self,
        between: &mut dyn FnMut([[f64; 2]; 2]) -> Vec<Corner>,
    ) -> Result<Option<Cut>, Diagnostic> {
        let Some(path) = self.path()? else { return Ok(None) };
        let inner: Vec<Vec<Corner>> = path.iter().map(|own| between(own.ends)).collect();
        let mut polygon: Vec<Corner> = Vec::new();
        // Corners from one to another, moved so that the first is near `u`.
        let period = self.period;
        let walk = |polygon: &mut Vec<Corner>,
                    own: &[Corner],
                    from: usize,
                    count: usize,
                    turns: f64,
                    u: f64| {
            let by = lifted(own[from].at[0], u, period) - own[from].at[0];
            for k in 0..count {
                let at = from + k;
                let round = if at >= own.len() { turns * period } else { 0.0 };
                let Corner { at: [u, v], node } = own[at % own.len()];
                polygon.push(Corner { at: [u + by + round, v], node });
            }
        };
        let add = |polygon: &mut Vec<Corner>, own: &[Corner], u: f64| {
            let Some(first) = own.first() else { return };
            let by = lifted(first.at[0], u, period) - first.at[0];
            polygon
                .extend(own.iter().map(|p| Corner { at: [p.at[0] + by, p.at[1]], node: p.node }));
        };
        let last = |polygon: &[Corner]| polygon.last().map_or(0.0, |own| own.at[0]);
        let below = &self.loops[0];
        let start = path[0].corners[0];
        walk(&mut polygon, below, start, below.len() + 1, 1.0, below[start].at[0]);
        for (k, own) in path.iter().enumerate() {
            let u = last(&polygon);
            add(&mut polygon, &inner[k], u);
            let u = last(&polygon);
            let to = &self.loops[own.loops[1]];
            let entry = own.corners[1];
            let count = match path.get(k + 1) {
                Some(next) => (next.corners[0] + to.len() - entry) % to.len() + 1,
                None => to.len() + 1,
            };
            walk(&mut polygon, to, entry, count, turns(own.loops[1]), u);
        }
        for (k, own) in path.iter().enumerate().rev() {
            let mut back = inner[k].clone();
            back.reverse();
            let u = last(&polygon);
            add(&mut polygon, &back, u);
            if k > 0 {
                let u = last(&polygon);
                let to = &self.loops[own.loops[0]];
                let (from, end) = (own.corners[0], path[k - 1].corners[1]);
                let count = (end + to.len() - from) % to.len() + 1;
                walk(&mut polygon, to, from, count, 0.0, u);
            }
        }
        let used: Vec<usize> = path.iter().flat_map(|own| own.loops).collect();
        let mut place = 0;
        self.loops.retain(|_| {
            place += 1;
            !used.contains(&(place - 1))
        });
        Ok(Some((polygon, self.loops)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn area(own: &[Corner]) -> f64 {
        (0..own.len())
            .map(|k| {
                let ([a, b], [c, d]) = (own[k].at, own[(k + 1) % own.len()].at);
                (a * d - b * c) / 2.0
            })
            .sum()
    }

    fn around(v: f64, forwards: bool, count: usize, node: usize) -> Vec<Corner> {
        let at = |k: usize| crate::vector::real(k) * 10.0 / crate::vector::real(count);
        let corner = |k| Corner { at: [if forwards { at(k) } else { -at(k) }, v], node: node + k };
        (0..count).map(corner).collect()
    }

    fn hole(u: f64, v: f64, wide: f64, node: usize) -> Vec<Corner> {
        let corners = [[u, v], [u, v + 1.0], [u + wide, v + 1.0], [u + wide, v]];
        corners.iter().enumerate().map(|(k, at)| Corner { at: *at, node: node + k }).collect()
    }

    #[test]
    fn a_belt_becomes_a_polygon() {
        let work = Work::new(1_000_000);
        let loops =
            vec![around(0.0, true, 20, 0), around(5.0, false, 17, 100), hole(9.5, 1.0, 1.0, 200)];
        let belt = Belt { loops, period: 10.0, work: &work };
        let (polygon, holes) = belt.cut(&mut |_| Vec::new()).unwrap().unwrap();
        assert_eq!((polygon.len(), holes.len()), (21 + 18, 1));
        assert!((area(&polygon) - 50.0).abs() < 1e-12);
    }

    /// Two rows of holes leave no straight way.
    #[test]
    fn a_way_leads_through_holes() {
        let work = Work::new(10_000_000);
        let mut loops = vec![around(0.0, true, 20, 0), around(5.0, false, 17, 100)];
        for k in 0..5 {
            let u = 2.0 * f64::from(k);
            loops.push(hole(u, 1.0, 1.9, 200 + 10 * loops.len()));
            loops.push(hole(u + 1.0, 3.0, 1.9, 200 + 10 * loops.len()));
        }
        let belt = Belt { loops, period: 10.0, work: &work };
        let (polygon, holes) = belt.cut(&mut |_| Vec::new()).unwrap().unwrap();
        let inside = area(&polygon) + holes.iter().map(|own| area(own)).sum::<f64>();
        assert!((inside - (50.0 - 10.0 * 1.9)).abs() < 1e-9, "{inside}");
        assert!(holes.len() < 10);
    }
}
