//! Places for blocks and ways for wires.
//!
//! Blocks stand in a grid. Between its columns and rows there are channels
//! that only wires use, and each wire has its own track in a channel. So a
//! wire can cross another one, but it never runs along it or through a block.

use std::collections::{BTreeMap, BTreeSet, VecDeque};

use crate::picture::{BlockKind, BlockPort, Diagram, End, Side};

/// Distance of the ports at one side.
const PITCH: i32 = 20;
/// Distance of the tracks in a channel.
const TRACK: i32 = 10;
/// Space beside the tracks of a channel.
const MARGIN: i32 = 14;
/// Height of the names in a block.
const HEAD: i32 = 40;
/// Width of a letter, on average and with something to spare.
const LETTER: i32 = 7;

/// A point in the picture.
pub type Spot = (i32, i32);

/// A rectangle.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Frame {
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
}

/// Where everything is.
#[derive(Debug, Default)]
pub struct Layout {
    pub width: i32,
    pub height: i32,
    pub blocks: Vec<Frame>,
    /// Whether the sides of a block are exchanged.
    pub turned: Vec<bool>,
    /// The spots of the ports of each block.
    pub ports: Vec<Vec<Spot>>,
    /// Horizontal and vertical lines of each wire.
    pub lines: Vec<Vec<(Spot, Spot)>>,
    /// Where more than two lines of a wire meet.
    pub joints: Vec<Vec<Spot>>,
    /// The pictures inside blocks.
    pub inside: Vec<Option<Layout>>,
}

pub fn letters(text: &str) -> i32 {
    i32::try_from(text.chars().count()).unwrap_or(i32::MAX / 100).min(200) * LETTER
}

/// The blocks at the other ends of the wires of each block.
fn neighbours(diagram: &Diagram) -> Vec<BTreeSet<usize>> {
    let mut found = vec![BTreeSet::new(); diagram.blocks.len()];
    for wire in &diagram.wires {
        // In a large network everybody is near the first.
        let Some(first) = wire.ends.first() else { continue };
        for end in &wire.ends[1..] {
            if end.block != first.block {
                found[first.block].insert(end.block);
                found[end.block].insert(first.block);
            }
        }
    }
    found
}

/// The last name of a component.
pub fn short(name: &str) -> &str {
    name.rsplit('.').next().unwrap_or(name)
}

/// The columns of the blocks: signals go to the right, and the others follow
/// from the distance to where the picture begins.
fn columns(diagram: &Diagram) -> Vec<usize> {
    let count = diagram.blocks.len();
    let mut columns: Vec<Option<usize>> = vec![None; count];
    let near = neighbours(diagram);
    let begins = |block: usize| {
        let own = &diagram.blocks[block];
        let left = own.ports.first().is_some_and(|port| port.side == Side::Right);
        own.kind == BlockKind::Port && left
    };
    let order = (0..count).filter(|b| begins(*b)).chain((0..count).filter(|b| !begins(*b)));
    for start in order {
        if columns[start].is_some() || diagram.blocks[start].kind == BlockKind::Reference {
            continue;
        }
        columns[start] = Some(0);
        let mut pending = VecDeque::from([start]);
        while let Some(block) = pending.pop_front() {
            let next = columns[block].unwrap_or(0) + 1;
            for other in &near[block] {
                if columns[*other].is_none() {
                    columns[*other] = Some(next);
                    pending.push_back(*other);
                }
            }
        }
    }
    let mut columns: Vec<usize> = columns.into_iter().map(Option::unwrap_or_default).collect();
    forward(diagram, &mut columns);
    // What belongs to the edge of the component stands at the edge.
    let last = columns.iter().copied().max().unwrap_or(0);
    for (block, column) in diagram.blocks.iter().zip(&mut columns) {
        if block.kind == BlockKind::Port && block.ports[0].side == Side::Left {
            *column = last.max(1);
        }
    }
    let used: BTreeSet<usize> = columns.iter().copied().collect();
    let rank: BTreeMap<usize, usize> = used.into_iter().zip(0..).collect();
    columns.iter().map(|column| rank[column]).collect()
}

/// Moves blocks to the right of those whose signals they use, except where
/// signals go round in a loop.
fn forward(diagram: &Diagram, columns: &mut [usize]) {
    let mut follows: Vec<Vec<usize>> = vec![Vec::new(); columns.len()];
    for wire in diagram.wires.iter().filter(|wire| wire.carrier == crate::picture::Carrier::Signal)
    {
        let Some((source, users)) = wire.ends.split_first() else { continue };
        follows[source.block].extend(users.iter().map(|end| end.block));
    }
    // An order in which each block comes before those that follow it; what
    // would close a loop is left out.
    let mut state = vec![0_u8; columns.len()];
    let mut order = Vec::new();
    let mut edges: Vec<Vec<usize>> = vec![Vec::new(); columns.len()];
    let mut starts: Vec<usize> = (0..columns.len()).collect();
    starts.sort_by_key(|block| (columns[*block], *block));
    for start in starts {
        if state[start] != 0 {
            continue;
        }
        let mut stack = vec![(start, 0)];
        state[start] = 1;
        while let Some((block, position)) = stack.last_mut() {
            let block = *block;
            if let Some(next) = follows[block].get(*position).copied() {
                *position += 1;
                if state[next] != 1 {
                    edges[block].push(next);
                }
                if state[next] == 0 {
                    state[next] = 1;
                    stack.push((next, 0));
                }
            } else {
                state[block] = 2;
                order.push(block);
                stack.pop();
            }
        }
    }
    for block in order.into_iter().rev() {
        for next in &edges[block] {
            columns[*next] = columns[*next].max(columns[block] + 1);
        }
    }
}

/// The rows of the blocks: near the middle of their neighbours.
fn rows(diagram: &Diagram, columns: &[usize]) -> Vec<usize> {
    let count = columns.iter().copied().max().map_or(0, |last| last + 1);
    let mut grid: Vec<Vec<usize>> = vec![Vec::new(); count];
    for (block, column) in columns.iter().enumerate() {
        grid[*column].push(block);
    }
    let near = neighbours(diagram);
    let mut rows = vec![0_usize; columns.len()];
    let number = |grid: &[Vec<usize>], rows: &mut Vec<usize>| {
        for column in grid {
            for (row, block) in column.iter().enumerate() {
                rows[*block] = row;
            }
        }
    };
    number(&grid, &mut rows);
    for round in 0..8 {
        let order: Vec<usize> =
            if round % 2 == 0 { (0..count).collect() } else { (0..count).rev().collect() };
        for column in order {
            let middle = |block: &usize| {
                let own = &near[*block];
                // Scaled, so that whole numbers are enough.
                let sum: usize = own.iter().map(|other| rows[*other]).sum();
                if own.is_empty() { rows[*block] * 1000 } else { sum * 1000 / own.len() }
            };
            let mut list = grid[column].clone();
            // References hang below the others.
            let low = |block: &usize| diagram.blocks[*block].kind == BlockKind::Reference;
            list.sort_by_cached_key(|block| (low(block), middle(block), rows[*block]));
            grid[column] = list;
            number(&grid, &mut rows);
        }
    }
    // Parts with one neighbour at their left can stand beside it.
    for (column, blocks) in grid.iter().enumerate().skip(1) {
        let mut least = 0;
        for block in blocks {
            let left = near[*block].iter().filter(|other| columns[**other] < column);
            let wanted = left.map(|other| rows[*other]).min().unwrap_or(0);
            rows[*block] = wanted.max(least);
            least = rows[*block] + 1;
        }
    }
    rows
}

/// Puts blocks with a wish where they want to be, and moves others away.
fn wishes(diagram: &Diagram, columns: &mut [usize], rows: &mut [usize]) {
    let mut taken = BTreeSet::new();
    let mut fixed = vec![false; columns.len()];
    for (block, own) in diagram.blocks.iter().enumerate() {
        if let Some(place) = own.place.filter(|place| taken.insert(*place)) {
            (columns[block], rows[block]) = place;
            fixed[block] = true;
        }
    }
    if taken.is_empty() {
        return;
    }
    for block in (0..columns.len()).filter(|block| !fixed[*block]) {
        while !taken.insert((columns[block], rows[block])) {
            rows[block] += 1;
        }
    }
}

/// The size of a block, with the picture inside it.
fn size(diagram: &Diagram, block: usize, inside: Option<&Layout>) -> (i32, i32) {
    let own = &diagram.blocks[block];
    let widest = |side: Side| {
        let labels = own.ports.iter().filter(|port| port.side == side);
        labels.map(|port| letters(&port.label)).max().unwrap_or(0)
    };
    let count = |side: Side| own.ports.iter().filter(|port| port.side == side).count();
    let most = i32::try_from(count(Side::Left).max(count(Side::Right))).unwrap_or(0);
    match own.kind {
        BlockKind::Reference => (24, 24),
        BlockKind::Port => (letters(&own.name) + 20, 24),
        BlockKind::Part => {
            let name = letters(&own.name).max(letters(short(&own.component))) + 20;
            let ports = widest(Side::Left) + widest(Side::Right) + 36;
            let (width, height) = inside.map_or((0, 0), |inside| (inside.width, inside.height));
            let own = HEAD + most * PITCH;
            (name.max(ports).max(80).max(width + ports), own.max(HEAD + height + 8))
        }
    }
}

/// Which blocks have their sides exchanged: those with a comment that asks for
/// it, and those that are easier to reach that way.
fn turned(diagram: &Diagram, columns: &[usize]) -> Vec<bool> {
    let mut balance = vec![0_i32; columns.len()];
    for wire in &diagram.wires {
        for end in &wire.ends {
            let own = &diagram.blocks[end.block].ports[end.port];
            let outward = if own.side == Side::Left { -1 } else { 1 };
            let others = wire.ends.iter().filter(|other| other.block != end.block);
            // Large networks say little about the direction.
            for other in others.take(4) {
                let direction = columns[other.block].cmp(&columns[end.block]) as i32;
                balance[end.block] += direction * outward;
            }
        }
    }
    let part = |block: usize| diagram.blocks[block].kind != BlockKind::Port;
    // An open block has its picture inside, which would not turn with it.
    let closed = |block: usize| diagram.blocks[block].inside.is_none();
    let asked = |block: usize| match diagram.blocks[block].turn {
        0 => balance[block] < 0,
        turn => turn == 180,
    };
    (0..columns.len()).map(|b| asked(b) && part(b) && closed(b)).collect()
}

/// The channel beside a port: channel `k` is left of column `k`.
fn channel(layout: &Layout, diagram: &Diagram, columns: &[usize], end: End) -> usize {
    let left =
        (diagram.blocks[end.block].ports[end.port].side == Side::Left) != layout.turned[end.block];
    columns[end.block] + usize::from(!left)
}

/// The tracks of one channel.
#[derive(Debug, Clone, Default)]
struct Channel {
    /// Each wire with its track, counted from zero.
    tracks: BTreeMap<usize, i32>,
}

/// The tracks of a vertical channel. Ports at the same height on both sides
/// need the track of the left one to be left of the other.
///
/// Returns `None` if this leads in a circle.
fn order(wires: &BTreeMap<usize, Vec<(i32, bool)>>) -> Option<Channel> {
    let mut before: BTreeMap<usize, BTreeSet<usize>> =
        wires.keys().map(|wire| (*wire, BTreeSet::new())).collect();
    // Only a picture of two versions has several wires at one port.
    let mut heights: BTreeMap<i32, [BTreeSet<usize>; 2]> = BTreeMap::new();
    for (wire, ends) in wires {
        for (y, right) in ends {
            heights.entry(*y).or_default()[usize::from(*right)].insert(*wire);
        }
    }
    for [lefts, rights] in heights.values() {
        for right in rights {
            before.get_mut(right)?.extend(lefts.iter().filter(|left| *left != right));
        }
    }
    let mut channel = Channel::default();
    while !before.is_empty() {
        let next = *before.iter().find(|(_, others)| others.is_empty())?.0;
        before.remove(&next);
        for others in before.values_mut() {
            others.remove(&next);
        }
        let track = i32::try_from(channel.tracks.len()).unwrap_or(0);
        channel.tracks.insert(next, track);
    }
    Some(channel)
}

/// The column and row of each block, and whether its sides are exchanged.
pub fn cells(diagram: &Diagram) -> (Vec<usize>, Vec<usize>, Vec<bool>) {
    let mut columns = columns(diagram);
    let mut rows = rows(diagram, &columns);
    wishes(diagram, &mut columns, &mut rows);
    let turned = turned(diagram, &columns);
    (columns, rows, turned)
}

pub fn arrange(diagram: &Diagram) -> Layout {
    arrange_with(diagram, &[])
}

/// Like [`arrange`] with room for notes at the bottom of each block: their
/// width and height.
pub fn arrange_with(diagram: &Diagram, notes: &[(i32, i32)]) -> Layout {
    let (columns, rows, turned) = cells(diagram);
    let mut layout = Layout { turned, ..Layout::default() };
    layout.inside =
        diagram.blocks.iter().map(|block| block.inside.as_deref().map(arrange)).collect();
    // Ports at different heights cannot be in each other's way.
    if !place(diagram, (&columns, &rows), notes, false, &mut layout) {
        place(diagram, (&columns, &rows), notes, true, &mut layout);
    }
    layout
}

/// The horizontal channel of a wire that needs one: near the middle of its
/// ends.
fn crossing(diagram: &Diagram, wire: usize, rows: &[usize]) -> usize {
    let ends = &diagram.wires[wire].ends;
    let sum: usize = ends.iter().map(|end| rows[end.block]).sum();
    sum / ends.len().max(1) + 1
}

/// Places blocks and wires. Returns whether no two wires share a line, which
/// is certain if the ports are `staggered`.
fn place(
    diagram: &Diagram,
    (columns, rows): (&[usize], &[usize]),
    notes: &[(i32, i32)],
    staggered: bool,
    layout: &mut Layout,
) -> bool {
    let sizes: Vec<(i32, i32)> = (0..columns.len())
        .map(|block| {
            let (width, height) = size(diagram, block, layout.inside[block].as_ref());
            let (wide, high) = notes.get(block).copied().unwrap_or_default();
            (width.max(wide), height + high)
        })
        .collect();
    let (wide, high) = (count(columns), count(rows));
    let mut widths = vec![0; wide];
    let mut heights = vec![0; high];
    for (block, (width, height)) in sizes.iter().enumerate() {
        widths[columns[block]] = widths[columns[block]].max(*width);
        heights[rows[block]] = heights[rows[block]].max(*height + 8);
    }
    // Which channels each wire uses.
    let used: Vec<BTreeSet<usize>> = diagram
        .wires
        .iter()
        .map(|wire| wire.ends.iter().map(|end| channel(layout, diagram, columns, *end)).collect())
        .collect();
    let mut lanes = vec![Channel::default(); high + 1];
    for (wire, channels) in used.iter().enumerate() {
        if channels.len() > 1 {
            let lane = &mut lanes[crossing(diagram, wire, rows)].tracks;
            let track = i32::try_from(lane.len()).unwrap_or(0);
            lane.insert(wire, track);
        }
    }
    let gap = |channel: &Channel, least: i32| {
        let tracks = i32::try_from(channel.tracks.len()).unwrap_or(0);
        (tracks * TRACK + 2 * MARGIN).max(least)
    };
    let mut tops = Vec::with_capacity(high);
    let mut y = gap(&lanes[0], 0);
    for (row, height) in heights.iter().enumerate() {
        tops.push(y);
        y += height + gap(&lanes[row + 1], 0);
    }
    layout.height = y;
    // The heights of ports decide the order of the tracks beside them.
    let shift = |block: usize| if staggered && columns[block] % 2 == 1 { 8 } else { 0 };
    let ports: Vec<Vec<i32>> = (0..columns.len())
        .map(|block| {
            let top = tops[rows[block]] + shift(block);
            port_heights(diagram, block).into_iter().map(|y| top + y).collect()
        })
        .collect();
    let Some(channels) = channels(diagram, columns, &ports, layout) else { return false };
    let mut lefts = Vec::with_capacity(wide + 1);
    let mut x = 0;
    for (position, channel) in channels.iter().enumerate() {
        lefts.push(x);
        x += gap(channel, if position == 0 || position == wide { 0 } else { 40 });
        x += widths.get(position).copied().unwrap_or(0);
    }
    layout.width = x;
    let edge =
        |column: usize| lefts[column] + gap(&channels[column], if column == 0 { 0 } else { 40 });
    layout.blocks = (0..columns.len())
        .map(|block| {
            let (width, height) = sizes[block];
            let x = edge(columns[block]) + (widths[columns[block]] - width) / 2;
            Frame { x, y: tops[rows[block]] + shift(block), width, height }
        })
        .collect();
    let blocks = &layout.blocks;
    let left = |end: End| channel(layout, diagram, columns, end) == columns[end.block];
    let spots = (0..columns.len()).map(|block| {
        let spot = |(port, y): (usize, &i32)| {
            let (own, end) = (blocks[block], End { block, port });
            (if left(end) { own.x } else { own.x + own.width }, *y)
        };
        ports[block].iter().enumerate().map(spot).collect()
    });
    let spots: Vec<Vec<Spot>> = spots.collect();
    let track = |position: usize, wire: usize| {
        lefts[position] + MARGIN + channels[position].tracks[&wire] * TRACK
    };
    let lane = |wire: usize| {
        let row = crossing(diagram, wire, rows);
        let top = if row == 0 { 0 } else { tops[row - 1] + heights[row - 1] };
        top + MARGIN + lanes[row].tracks[&wire] * TRACK
    };
    let mut routes = Vec::new();
    for (wire, own) in diagram.wires.iter().enumerate() {
        let ends = own.ends.iter().map(|end| {
            let position = channel(layout, diagram, columns, *end);
            (spots[end.block][end.port], track(position, wire))
        });
        let lane = (used[wire].len() > 1).then(|| lane(wire));
        routes.push(route(&ends.collect::<Vec<_>>(), lane));
    }
    layout.joints = routes.iter().map(|lines| joints(lines)).collect();
    (layout.ports, layout.lines) = (spots, routes);
    true
}

/// The tracks of all vertical channels, if no two wires need to share a line.
fn channels(
    diagram: &Diagram,
    columns: &[usize],
    ports: &[Vec<i32>],
    layout: &Layout,
) -> Option<Vec<Channel>> {
    let mut wires = vec![BTreeMap::<usize, Vec<(i32, bool)>>::new(); count(columns) + 1];
    for (wire, own) in diagram.wires.iter().enumerate() {
        for end in &own.ends {
            let position = channel(layout, diagram, columns, *end);
            let right = columns[end.block] == position;
            let height = ports[end.block][end.port];
            wires[position].entry(wire).or_default().push((height, right));
        }
    }
    wires.iter().map(order).collect()
}

fn count(positions: &[usize]) -> usize {
    positions.iter().copied().max().map_or(0, |last| last + 1)
}

/// The heights of the ports below the top of their block.
fn port_heights(diagram: &Diagram, block: usize) -> Vec<i32> {
    let own = &diagram.blocks[block];
    let mut next = [HEAD + 8; 2];
    let height = |port: &BlockPort| {
        if own.kind != BlockKind::Part {
            return 12;
        }
        let next = &mut next[usize::from(port.side == Side::Right)];
        *next += PITCH;
        *next - PITCH
    };
    own.ports.iter().map(height).collect()
}

/// The lines of a wire: from each port to its track, along the tracks, and
/// along the lane between them.
fn route(ends: &[(Spot, i32)], lane: Option<i32>) -> Vec<(Spot, Spot)> {
    let mut lines = Vec::new();
    let mut tracks: BTreeMap<i32, (i32, i32)> = BTreeMap::new();
    for ((x, y), track) in ends {
        lines.push(((*x.min(track), *y), (*x.max(track), *y)));
        let (low, high) = tracks.entry(*track).or_insert((*y, *y));
        (*low, *high) = ((*low).min(*y), (*high).max(*y));
    }
    if let Some(lane) = lane {
        for (low, high) in tracks.values_mut() {
            (*low, *high) = ((*low).min(lane), (*high).max(lane));
        }
        let xs = || tracks.keys().copied();
        if let (Some(first), Some(last)) = (xs().min(), xs().max()) {
            lines.push(((first, lane), (last, lane)));
        }
    }
    lines.extend(tracks.iter().map(|(x, (low, high))| ((*x, *low), (*x, *high))));
    lines.retain(|(from, to)| from != to);
    lines
}

/// Where at least three lines of one wire meet.
fn joints(lines: &[(Spot, Spot)]) -> Vec<Spot> {
    let mut found = BTreeSet::new();
    let ends: BTreeSet<Spot> = lines.iter().flat_map(|(from, to)| [*from, *to]).collect();
    for (x, y) in ends {
        let arms = lines.iter().map(|((x0, y0), (x1, y1))| {
            let inside = (*x0..=*x1).contains(&x) && (*y0..=*y1).contains(&y);
            let at_end = (x, y) == (*x0, *y0) || (x, y) == (*x1, *y1);
            if inside { if at_end { 1 } else { 2 } } else { 0 }
        });
        if arms.sum::<i32>() > 2 {
            found.insert((x, y));
        }
    }
    found.into_iter().collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_wire_with_three_ends_has_a_joint() {
        let lines = route(&[((0, 0), 10), ((20, 0), 10), ((20, 30), 10)], None);
        assert_eq!(joints(&lines), [(10, 0)]);
        assert_eq!(joints(&route(&[((0, 0), 10), ((20, 30), 10)], None)), []);
        let lines = route(&[((0, 0), 10), ((100, 0), 90)], Some(50));
        assert_eq!(lines.len(), 5);
        assert_eq!(joints(&lines), []);
    }

    #[test]
    fn tracks_keep_wires_at_one_height_apart() {
        // Wire 1 comes from the left and wire 0 leaves to the right.
        let wires = BTreeMap::from([(0, vec![(5, true)]), (1, vec![(5, false)])]);
        let channel = order(&wires).unwrap();
        assert!(channel.tracks[&1] < channel.tracks[&0]);
        let circle =
            BTreeMap::from([(0, vec![(5, true), (25, false)]), (1, vec![(5, false), (25, true)])]);
        assert!(order(&circle).is_none());
    }
}
