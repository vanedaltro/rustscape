//! The way of a wire between two ports, with level and upright lines only.

use super::{Area, Side, Spot};

/// How far a wire goes straight away from a port.
const STUB: f32 = 2.0;
/// Other distances, if a wire would lie upon another one, as beside ports in a row.
const STUBS: [f32; 4] = [STUB, STUB + 1.0, STUB + 2.0, STUB - 1.0];
/// How far around the two ports a way can lead.
const NEAR: f32 = 6.0;

/// Which ends of a wire to join, so that all are joined and the lines are short.
pub fn pairs(ends: &[(Spot, Side)]) -> Vec<(usize, usize)> {
    let far = |a: usize, b: usize| {
        let (a, b) = (ends[a].0, ends[b].0);
        (a.0 - b.0).abs() + (a.1 - b.1).abs()
    };
    let mut left: Vec<usize> = (1..ends.len()).collect();
    // The nearest end that is joined already, for each of the others.
    let mut nearest = vec![0; ends.len()];
    let mut found = Vec::new();
    while !left.is_empty() {
        let next = (0..left.len()).min_by(|a, b| {
            far(left[*a], nearest[left[*a]]).total_cmp(&far(left[*b], nearest[left[*b]]))
        });
        let end = left.swap_remove(next.unwrap_or(0));
        found.push((nearest[end], end));
        for own in &left {
            if far(*own, end) < far(*own, nearest[*own]) {
                nearest[*own] = end;
            }
        }
    }
    found
}

/// The corners of a way from one port to another. Of a few simple ways it is
/// the one that crosses the fewest blocks, goes back the least, and then lies
/// the least upon the lines of other wires, `taken`, and has the fewest corners
/// and the shortest length.
pub fn between(
    from: (Spot, Side),
    to: (Spot, Side),
    blocks: &[Area],
    taken: &[[Spot; 2]],
) -> Vec<Spot> {
    let (a, b) = (away(from, STUB), away(to, STUB));
    // Only what is near can be in the way.
    let near = Area {
        left: a.0.min(b.0) - NEAR,
        top: a.1.min(b.1) - NEAR,
        right: a.0.max(b.0) + NEAR,
        bottom: a.1.max(b.1) + NEAR,
    };
    let meets = |own: &Area| {
        own.left < near.right
            && own.right > near.left
            && own.top < near.bottom
            && own.bottom > near.top
    };
    let blocks: Vec<Area> = blocks.iter().filter(|own| meets(own)).copied().collect();
    let around = |[a, b]: &[Spot; 2]| {
        let (left, top) = (a.0.min(b.0) - 1.0, a.1.min(b.1) - 1.0);
        meets(&Area { left, top, right: a.0.max(b.0) + 1.0, bottom: a.1.max(b.1) + 1.0 })
    };
    let taken: Vec<[Spot; 2]> = taken.iter().filter(|own| around(own)).copied().collect();
    let aside = |at: f32| [at, at - 1.0, at + 1.0];
    let bounds = |pick: fn(&Area) -> [f32; 2]| blocks.iter().flat_map(pick).flat_map(aside);
    let middle = |a: f32, b: f32| {
        let middle = f32::midpoint(a, b).round();
        [a, b].into_iter().chain([0.0, -1.0, 1.0, -2.0, 2.0].map(|by| middle + by))
    };
    let lanes_x = middle(a.0, b.0).chain(bounds(|own| [own.left - STUB, own.right + STUB]));
    let lanes_y = middle(a.1, b.1).chain(bounds(|own| [own.top - STUB, own.bottom + STUB]));
    let upright = lanes_x.map(|x| [(x, a.1), (x, b.1)]);
    let level = lanes_y.map(|y| [(a.0, y), (b.0, y)]);
    let inner: Vec<_> = upright.chain(level).collect();
    let cheapest = |[one, other]: [f32; 2]| {
        let (near, far) = (away(from, one), away(to, other));
        // Corners at the usual distance move along with it.
        let moved = |spot: Spot| {
            let by = |was: f32, a: f32, b: f32, near: f32, far: f32| match was {
                _ if was == a => near,
                _ if was == b => far,
                _ => was,
            };
            (by(spot.0, a.0, b.0, near.0, far.0), by(spot.1, a.1, b.1, near.1, far.1))
        };
        let ways = inner.iter().map(|[c, d]| {
            let way = [from.0, near, moved(*c), moved(*d), far, to.0];
            (cost(&way, &blocks, &taken), way)
        });
        ways.min_by(|one, other| one.0.total_cmp(&other.0))
    };
    let mut best = cheapest([STUB; 2]);
    let is_upon = |way: &[Spot]| {
        way.windows(2).any(|own| taken.iter().any(|other| covers([own[0], own[1]], *other)))
    };
    if best.as_ref().is_some_and(|own| is_upon(&own.1)) {
        let pairs = STUBS.iter().flat_map(|one| STUBS.map(|other| [*one, other]));
        best = pairs.filter_map(cheapest).min_by(|one, other| one.0.total_cmp(&other.0));
    }
    best.map_or_else(|| vec![from.0, to.0], |(_, way)| tidy(&way))
}

/// The place at a distance from a port, straight away from its block.
fn away((spot, side): (Spot, Side), far: f32) -> Spot {
    let out = side.out();
    (spot.0 + out.0 * far, spot.1 + out.1 * far)
}

fn cost(way: &[Spot], blocks: &[Area], taken: &[[Spot; 2]]) -> f32 {
    let mut sum = 0.0;
    let mut last: Option<Spot> = None;
    for own in way.windows(2) {
        let step = (own[1].0 - own[0].0, own[1].1 - own[0].1);
        let length = step.0.abs() + step.1.abs();
        if length == 0.0 {
            continue;
        }
        let direction = (step.0 / length, step.1 / length);
        sum += length;
        if let Some(last) = last {
            let same = last.0 * direction.0 + last.1 * direction.1;
            // Back on itself, or around a corner.
            sum += if same < 0.0 {
                1000.0
            } else if same == 0.0 {
                4.0
            } else {
                0.0
            };
        }
        last = Some(direction);
        for _ in blocks.iter().filter(|block| crosses(own[0], own[1], &wider(block))) {
            sum += 300.0;
        }
        for _ in taken.iter().filter(|other| covers([own[0], own[1]], **other)) {
            sum += 60.0;
        }
    }
    sum
}

/// A block with a narrow margin, since a wire upon its edge cannot be seen.
/// Each way leaves the margins of its own blocks, so this is the same for all.
fn wider(own: &Area) -> Area {
    const BY: f32 = 0.5;
    Area { left: own.left - BY, top: own.top - BY, right: own.right + BY, bottom: own.bottom + BY }
}

/// Whether two level or two upright lines lie upon each other.
fn covers(a: [Spot; 2], b: [Spot; 2]) -> bool {
    let shared = |a: (f32, f32), b: (f32, f32)| {
        a.0.min(a.1).max(b.0.min(b.1)) < a.0.max(a.1).min(b.0.max(b.1))
    };
    let [level, upright] = [
        a[0].1 == a[1].1 && b[0].1 == b[1].1 && a[0].1 == b[0].1,
        a[0].0 == a[1].0 && b[0].0 == b[1].0 && a[0].0 == b[0].0,
    ];
    (level && shared((a[0].0, a[1].0), (b[0].0, b[1].0)))
        || (upright && shared((a[0].1, a[1].1), (b[0].1, b[1].1)))
}

/// Whether a line goes through the inside of an area.
fn crosses(a: Spot, b: Spot, area: &Area) -> bool {
    a.0.min(b.0) < area.right
        && a.0.max(b.0) > area.left
        && a.1.min(b.1) < area.bottom
        && a.1.max(b.1) > area.top
}

/// Leaves out places where the way has no corner.
fn tidy(way: &[Spot]) -> Vec<Spot> {
    let mut corners: Vec<Spot> = Vec::with_capacity(way.len());
    for own in way {
        if corners.last() == Some(own) {
            continue;
        }
        if let [.., a, b] = corners[..]
            && ((a.0 == b.0 && b.0 == own.0) || (a.1 == b.1 && b.1 == own.1))
        {
            corners.pop();
        }
        corners.push(*own);
    }
    corners
}

/// Where at least three lines of a wire meet. Two wires that cross each other
/// look the same without a mark at these places.
pub fn joints(ways: &[Vec<Spot>]) -> Vec<Spot> {
    let lines: Vec<[Spot; 2]> =
        ways.iter().flat_map(|way| way.windows(2).map(|own| [own[0], own[1]])).collect();
    let mut found: Vec<Spot> = Vec::new();
    for spot in ways.iter().flatten() {
        if found.contains(spot) {
            continue;
        }
        // To the left, up, to the right and down.
        let mut sides = [false; 4];
        for [a, b] in &lines {
            if a.1 == spot.1 && b.1 == spot.1 {
                let (from, to) = (a.0.min(b.0), a.0.max(b.0));
                sides[0] |= from < spot.0 && spot.0 <= to;
                sides[2] |= from <= spot.0 && spot.0 < to;
            } else if a.0 == spot.0 && b.0 == spot.0 {
                let (from, to) = (a.1.min(b.1), a.1.max(b.1));
                sides[1] |= from < spot.1 && spot.1 <= to;
                sides[3] |= from <= spot.1 && spot.1 < to;
            }
        }
        if sides.iter().filter(|own| **own).count() > 2 {
            found.push(*spot);
        }
    }
    found
}

/// The distance of a place from a line between two others.
pub fn distance(at: Spot, a: Spot, b: Spot) -> f32 {
    let (x, y) = (b.0 - a.0, b.1 - a.1);
    let square = x * x + y * y;
    let part = if square == 0.0 {
        0.0
    } else {
        (((at.0 - a.0) * x + (at.1 - a.1) * y) / square).clamp(0.0, 1.0)
    };
    (at.0 - a.0 - part * x).hypot(at.1 - a.1 - part * y)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ports_opposite_each_other_have_a_straight_wire() {
        let way = between(((0.0, 5.0), Side::Right), ((20.0, 5.0), Side::Left), &[], &[]);
        assert_eq!(way, [(0.0, 5.0), (20.0, 5.0)]);
    }

    #[test]
    fn a_wire_leaves_a_port_straight_and_goes_around_a_block() {
        let wall = Area { left: 8.0, top: 0.0, right: 12.0, bottom: 10.0 };
        let way = between(((0.0, 5.0), Side::Right), ((20.0, 5.0), Side::Left), &[wall], &[]);
        assert_eq!((way.first(), way.last()), (Some(&(0.0, 5.0)), Some(&(20.0, 5.0))));
        assert!(way.windows(2).all(|own| !crosses(own[0], own[1], &wall)), "{way:?}");
        // To a port on the far side of its block, the wire does not turn back.
        let way = between(((0.0, 5.0), Side::Left), ((20.0, 5.0), Side::Left), &[wall], &[]);
        assert!(way[1].0 < 0.0 && way[1].1 == 5.0, "{way:?}");
    }

    #[test]
    fn a_wire_does_not_lie_upon_another_one() {
        let ends = (((0.0, 0.0), Side::Right), ((20.0, 10.0), Side::Left));
        let first = between(ends.0, ends.1, &[], &[]);
        let taken: Vec<_> = first.windows(2).map(|own| [own[0], own[1]]).collect();
        let second = between(((0.0, 2.0), Side::Right), ((20.0, 12.0), Side::Left), &[], &taken);
        let upon = |own: &[Spot]| taken.iter().any(|other| covers([own[0], own[1]], *other));
        assert!(!second.windows(2).any(upon), "{first:?} {second:?}");
    }

    /// As from a robot to its motors, which stand beside it below each other.
    #[test]
    fn wires_from_ports_in_a_row_have_lines_of_their_own() {
        let robot = Area { left: -8.0, top: 0.0, right: 0.0, bottom: 8.0 };
        let motors = (1..4_u8).map(|own| {
            let top = f32::from(own) * 12.0 - 10.0;
            Area { left: 24.0, top, right: 32.0, bottom: top + 4.0 }
        });
        let blocks: Vec<Area> = std::iter::once(robot).chain(motors).collect();
        let mut taken: Vec<[Spot; 2]> = Vec::new();
        for own in 0..3_u8 {
            let own = f32::from(own);
            let port = ((0.0, 2.0 + 2.0 * own), Side::Right);
            let way = between(port, ((32.0, 4.0 + 12.0 * own), Side::Right), &blocks, &taken);
            let lines: Vec<_> = way.windows(2).map(|own| [own[0], own[1]]).collect();
            for line in &lines {
                assert!(line[0].0 == line[1].0 || line[0].1 == line[1].1, "{way:?}");
                assert!(!taken.iter().any(|other| covers(*line, *other)), "{way:?} {taken:?}");
            }
            taken.extend(lines);
        }
    }

    #[test]
    fn all_ends_are_joined_by_short_lines() {
        let ends = [0.0, 30.0, 10.0, 20.0].map(|x| ((x, 0.0), Side::Top));
        assert_eq!(pairs(&ends), [(0, 2), (2, 3), (3, 1)]);
        assert_eq!(pairs(&ends[..1]), []);
        assert_eq!(pairs(&[]), []);
    }

    #[test]
    fn lines_of_a_wire_meet_where_three_come_together() {
        let ways =
            [vec![(0.0, 0.0), (10.0, 0.0), (10.0, 5.0)], vec![(0.0, 0.0), (6.0, 0.0), (6.0, 8.0)]];
        assert_eq!(joints(&ways), [(6.0, 0.0)]);
        assert_eq!(joints(&ways[..1]), []);
    }

    #[test]
    fn distances_end_at_the_ends_of_a_line() {
        assert_eq!(distance((5.0, 3.0), (0.0, 0.0), (10.0, 0.0)), 3.0);
        assert_eq!(distance((13.0, 4.0), (0.0, 0.0), (10.0, 0.0)), 5.0);
        assert_eq!(distance((3.0, 4.0), (0.0, 0.0), (0.0, 0.0)), 5.0);
    }
}
