//! The way of a wire between two ports, with level and upright lines only.

use super::{Area, Side, Spot};

/// How far a wire goes straight away from a port.
const STUB: f32 = 2.0;

/// The corners of a wire, from the first port to the second one. Of a few
/// simple ways it is the one that crosses the fewest blocks, goes back the
/// least, and then has the fewest corners and the shortest length.
pub fn between(from: (Spot, Side), to: (Spot, Side), blocks: &[Area]) -> Vec<Spot> {
    let away = |(spot, side): (Spot, Side)| {
        let out = side.out();
        (spot.0 + out.0 * STUB, spot.1 + out.1 * STUB)
    };
    let (a, b) = (away(from), away(to));
    let bounds = |pick: fn(&Area) -> [f32; 2]| blocks.iter().flat_map(pick);
    let lanes_x = [a.0, b.0, f32::midpoint(a.0, b.0).round()]
        .into_iter()
        .chain(bounds(|own| [own.left - STUB, own.right + STUB]));
    let lanes_y = [a.1, b.1, f32::midpoint(a.1, b.1).round()]
        .into_iter()
        .chain(bounds(|own| [own.top - STUB, own.bottom + STUB]));
    let upright = lanes_x.map(|x| [(x, a.1), (x, b.1)]);
    let level = lanes_y.map(|y| [(a.0, y), (b.0, y)]);
    let ways = upright.chain(level).map(|[c, d]| {
        let way = [from.0, a, c, d, b, to.0];
        (cost(&way, blocks), way)
    });
    let best = ways.min_by(|one, other| one.0.total_cmp(&other.0));
    best.map_or_else(|| vec![from.0, to.0], |(_, way)| tidy(&way))
}

fn cost(way: &[Spot], blocks: &[Area]) -> f32 {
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
        let crossed = blocks.iter().filter(|block| crosses(own[0], own[1], block)).count();
        for _ in 0..crossed {
            sum += 300.0;
        }
    }
    sum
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
        let way = between(((0.0, 5.0), Side::Right), ((20.0, 5.0), Side::Left), &[]);
        assert_eq!(way, [(0.0, 5.0), (20.0, 5.0)]);
    }

    #[test]
    fn a_wire_leaves_a_port_straight_and_goes_around_a_block() {
        let wall = Area { left: 8.0, top: 0.0, right: 12.0, bottom: 10.0 };
        let way = between(((0.0, 5.0), Side::Right), ((20.0, 5.0), Side::Left), &[wall]);
        assert_eq!((way.first(), way.last()), (Some(&(0.0, 5.0)), Some(&(20.0, 5.0))));
        assert!(way.windows(2).all(|own| !crosses(own[0], own[1], &wall)), "{way:?}");
        // To a port on the far side of its block, the wire does not turn back.
        let way = between(((0.0, 5.0), Side::Left), ((20.0, 5.0), Side::Left), &[wall]);
        assert!(way[1].0 < 0.0 && way[1].1 == 5.0, "{way:?}");
    }

    #[test]
    fn distances_end_at_the_ends_of_a_line() {
        assert_eq!(distance((5.0, 3.0), (0.0, 0.0), (10.0, 0.0)), 3.0);
        assert_eq!(distance((13.0, 4.0), (0.0, 0.0), (10.0, 0.0)), 5.0);
        assert_eq!(distance((3.0, 4.0), (0.0, 0.0), (0.0, 0.0)), 5.0);
    }
}
