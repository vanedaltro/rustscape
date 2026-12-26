//! Diagrams from the sheets of the engine. A sheet says in which column and
//! row each block stands; here the columns and rows get the room that their
//! blocks need.

use std::collections::{BTreeMap, HashSet};

use super::symbol::{self, Pin, Stroke};
use super::{Block, Diagram, End, Face, Port, Role, Side, Spot, Symbol, Wire, steps};
use crate::engine::{BlockKind, Sheet, SheetBlock, SheetPort};

/// The least width and height of a column and a row, also of an empty one.
const LEAST: (i32, i32) = (8, 4);
/// The steps between two columns and two rows. Wires and names are there.
const GAP: (i32, i32) = (8, 6);

/// The most columns and rows that a text can name.
const MOST: usize = 1000;

/// The steps that some letters take in a block, at most and even.
fn letters(text: &str) -> i32 {
    let count = i32::try_from(text.chars().count()).unwrap_or(i32::MAX).min(60);
    (count * 6 + 9) / 10 / 2 * 2 + 2
}

fn role(own: &SheetPort, kind: BlockKind) -> Role {
    if own.domain.is_some() {
        return Role::Node;
    }
    // An input of the component gives its value to the parts.
    match (&*own.role, kind) {
        ("output", BlockKind::Part) | ("input", BlockKind::Port) => Role::Gives,
        ("inner", _) => Role::Inner,
        _ => Role::Takes,
    }
}

/// The strokes of a symbol in a block of this width, turned by some quarters.
fn drawing(symbol: Symbol, pins: &[Pin], wide: i32, quarters: u8) -> Face {
    let leads = symbol::leads(symbol.outline(), pins, steps(wide) / 2.0);
    let all = symbol::strokes(symbol).into_iter().chain(leads);
    Face::Drawing(all.map(|own| symbol::turned(own, quarters)).collect::<Vec<Stroke>>().into())
}

/// The block without its place.
pub fn block(own: &SheetBlock) -> Block {
    let quarters = u8::try_from(own.cell.turn / 90 % 4).unwrap_or(0);
    let symbol = match own.kind {
        BlockKind::Part => Symbol::of(&own.component),
        BlockKind::Reference => Some(Symbol::Ground),
        BlockKind::Port => None,
    };
    let kind = own.kind;
    let is_port = kind == BlockKind::Port;
    let words = if is_port { &own.name } else { symbol::sign(&own.component) };
    let is_left = |side: &str| side == "left";
    let count = |left| own.ports.iter().filter(|port| is_left(&port.side) == left).count();
    let number = |count: usize| i32::try_from(count).unwrap_or(i32::MAX / 4);
    let most = number(count(true).max(count(false))).max(1);
    let edge = if is_port { 1 } else { 2 };
    let high = 2 * edge + 2 * (most - 1);
    let wide = match &symbol {
        Some(symbol) => symbol.width(),
        None if is_port => letters(words).max(4),
        None => letters(words).max(LEAST.0),
    };
    let mut before = [0, 0];
    let mut pins = Vec::new();
    let ports = own.ports.iter().map(|port| {
        let left = is_left(&port.side);
        let own = number(count(left));
        let at = &mut before[usize::from(left)];
        // The ports of a side are around its middle.
        let offset = edge + (most - own) + 2 * *at;
        *at += 1;
        pins.push(Pin {
            side: if left { Side::Left } else { Side::Right },
            down: steps(offset) - steps(high) / 2.0,
            signal: port.domain.is_none(),
        });
        let (side, offset) = turned(left, offset, high, quarters);
        Port {
            name: port.name.clone(),
            label: if is_port { String::new() } else { port.label.clone() },
            side,
            offset,
            domain: port.domain.clone(),
            role: role(port, kind),
        }
    });
    let ports = ports.collect();
    Block {
        name: own.name.clone(),
        about: match own.kind {
            BlockKind::Part => own.component.clone(),
            BlockKind::Port => "a port of this component".to_owned(),
            BlockKind::Reference => "the reference".to_owned(),
        },
        face: symbol.map_or_else(
            || Face::Words(words.to_owned()),
            |own| drawing(own, &pins, wide, quarters),
        ),
        named: own.kind == BlockKind::Part,
        round: is_port,
        place: (0, 0),
        size: if quarters % 2 == 0 { (wide, high) } else { (high, wide) },
        ports,
    }
}

/// Where a port at the left or right side is after some quarters clockwise.
fn turned(left: bool, offset: i32, high: i32, quarters: u8) -> (Side, i32) {
    match (quarters, left) {
        (1, true) => (Side::Top, high - offset),
        (1, false) => (Side::Bottom, high - offset),
        (2, true) => (Side::Right, high - offset),
        (2, false) => (Side::Left, high - offset),
        (3, true) => (Side::Bottom, offset),
        (3, false) => (Side::Top, offset),
        (_, true) => (Side::Left, offset),
        (_, false) => (Side::Right, offset),
    }
}

/// Columns or rows. Those without blocks have the least size.
#[derive(Clone, Debug)]
struct Lanes {
    largest: BTreeMap<usize, i32>,
    least: i32,
    gap: i32,
}

impl Lanes {
    /// The sizes of blocks with the numbers of their columns or rows.
    fn new(sizes: impl Iterator<Item = (usize, i32)>, least: i32, gap: i32) -> Self {
        let mut largest = BTreeMap::new();
        for (number, size) in sizes {
            let own = largest.entry(number).or_insert(least);
            *own = size.max(*own);
        }
        Self { largest, least, gap }
    }

    /// Where something of this size begins that stands in the middle.
    fn place(&self, number: usize, size: i32) -> i32 {
        let usual = i32::try_from(number).unwrap_or(i32::MAX / 100);
        let more: i32 = self.largest.range(..number).map(|own| own.1 - self.least).sum();
        let own = self.largest.get(&number).copied().unwrap_or(self.least);
        usual.saturating_mul(self.least + self.gap) + more + (own - size) / 2
    }

    /// The number of the one whose middle is the nearest to a place.
    fn nearest(&self, at: f32) -> usize {
        // The middles have the order of the numbers.
        let middle = |number| steps(self.place(number, 0));
        let mut range = (0, MOST - 1);
        while range.1 - range.0 > 1 {
            let half = usize::midpoint(range.0, range.1);
            *(if middle(half) <= at { &mut range.0 } else { &mut range.1 }) = half;
        }
        if at - middle(range.0) <= middle(range.1) - at { range.0 } else { range.1 }
    }
}

/// A column and a row.
pub type Cell = (usize, usize);

/// The columns and rows of a diagram.
#[derive(Clone, Debug)]
pub struct Grid {
    columns: Lanes,
    rows: Lanes,
}

impl Default for Grid {
    fn default() -> Self {
        Self::new(&[], &[])
    }
}

impl Grid {
    fn new(cells: &[Cell], sizes: &[(i32, i32)]) -> Self {
        let both = || cells.iter().zip(sizes);
        Self {
            columns: Lanes::new(both().map(|(cell, size)| (cell.0, size.0)), LEAST.0, GAP.0),
            rows: Lanes::new(both().map(|(cell, size)| (cell.1, size.1)), LEAST.1, GAP.1),
        }
    }

    /// The left upper corner of a block of this size in a cell.
    pub fn place(&self, cell: Cell, size: (i32, i32)) -> (i32, i32) {
        (self.columns.place(cell.0, size.0), self.rows.place(cell.1, size.1))
    }

    /// The middle of a cell.
    pub fn middle(&self, cell: Cell) -> Spot {
        let (x, y) = self.place(cell, (0, 0));
        (steps(x), steps(y))
    }

    /// The cell whose middle is the nearest to a place.
    pub fn nearest(&self, at: Spot) -> Cell {
        (self.columns.nearest(at.0), self.rows.nearest(at.1))
    }
}

/// Cells after moving them all by the same columns and rows, or nothing if one
/// would leave the grid.
pub fn shifted(cells: &[Cell], by: (i32, i32)) -> Option<Vec<Cell>> {
    let one = |own: usize, by: i32| {
        let new = usize::try_from(i32::try_from(own).ok()?.checked_add(by)?).ok()?;
        (new < MOST).then_some(new)
    };
    cells.iter().map(|own| Some((one(own.0, by.0)?, one(own.1, by.1)?))).collect()
}

/// The shift of some cells that is the nearest to a wanted one and leads to
/// cells that are free. It is not much further away than `far` cells.
fn free_within(
    cells: &[Cell],
    wanted: (i32, i32),
    taken: &HashSet<Cell>,
    far: i32,
) -> Option<(i32, i32)> {
    let is_free =
        |by| shifted(cells, by).is_some_and(|new| new.iter().all(|own| !taken.contains(own)));
    let around = (-far..=far).flat_map(|y| (-far..=far).map(move |x| (x, y)));
    let mut around: Vec<_> = around.collect();
    // Of those as far away, first the one below and then the one at the right.
    around.sort_by_key(|(x, y)| (x * x + y * y, -y, -x));
    around.into_iter().map(|(x, y)| (wanted.0 + x, wanted.1 + y)).find(|by| is_free(*by))
}

/// How far away something that is moved goes, if its place is taken.
const FAR: i32 = 12;

/// The nearest free place for cells that are moved, if there is one nearby.
pub fn free(cells: &[Cell], wanted: (i32, i32), taken: &[Cell]) -> Option<(i32, i32)> {
    free_within(cells, wanted, &taken.iter().copied().collect(), FAR)
}

/// The nearest free place for something new, which has to go somewhere. In a
/// large model it can be far away.
pub fn room(cells: &[Cell], wanted: (i32, i32), taken: &[Cell]) -> Option<(i32, i32)> {
    let taken = taken.iter().copied().collect();
    [1, 4, 16].into_iter().find_map(|more| free_within(cells, wanted, &taken, FAR * more))
}

/// The diagram of a sheet, with its columns and rows.
pub fn diagram(sheet: &Sheet) -> (Diagram, Grid) {
    let mut blocks: Vec<Block> = sheet.blocks.iter().map(block).collect();
    let cells: Vec<Cell> = sheet.blocks.iter().map(|own| (own.cell.column, own.cell.row)).collect();
    let sizes: Vec<_> = blocks.iter().map(|own| own.size).collect();
    let grid = Grid::new(&cells, &sizes);
    for (cell, block) in cells.iter().zip(&mut blocks) {
        block.place = grid.place(*cell, block.size);
    }
    let wires = sheet.wires.iter().map(|own| Wire {
        domain: own.domain.clone(),
        ends: own.ends.iter().map(|(block, port)| End { block: *block, port: *port }).collect(),
    });
    (Diagram::new(blocks, wires.collect()), grid)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::{Cell, SheetWire};

    fn part(name: &str, sides: &[&str], cell: Cell) -> SheetBlock {
        let port = |(number, side): (usize, &&str)| SheetPort {
            name: format!("p{number}"),
            label: String::new(),
            side: (*side).to_owned(),
            ..SheetPort::default()
        };
        SheetBlock {
            name: name.to_owned(),
            component: "a.long_name_of_a_component".to_owned(),
            ports: sides.iter().enumerate().map(port).collect(),
            cell,
            ..SheetBlock::default()
        }
    }

    #[test]
    fn blocks_have_room_and_ports_opposite_each_other_are_level() {
        let cell = |column, row| Cell { column, row, turn: 0 };
        let sheet = Sheet {
            blocks: vec![
                part("a", &["left", "right"], cell(0, 0)),
                part("b", &["left", "right", "right", "right"], cell(1, 0)),
                part("c", &["left"], cell(5, 3)),
            ],
            wires: vec![SheetWire { domain: None, ends: vec![(0, 1), (1, 0)] }],
            ..Sheet::default()
        };
        let (own, grid) = diagram(&sheet);
        let (_, ways) = own.wires().next().unwrap();
        assert_eq!(ways[0].len(), 2, "a straight wire: {ways:?}");
        let areas: Vec<_> = own.blocks().iter().map(Block::area).collect();
        assert!(areas[0].right < areas[1].left && areas[1].right < areas[2].left);
        assert!(areas[1].bottom < areas[2].top);
        let ports = &own.blocks()[1].ports;
        assert_eq!(ports.iter().map(|own| own.offset).collect::<Vec<_>>(), [4, 2, 4, 6]);
        for (own, area) in sheet.blocks.iter().zip(&areas) {
            let cell = (own.cell.column, own.cell.row);
            let middle = grid.middle(cell);
            assert!(area.contains(middle));
            assert_eq!(grid.nearest((middle.0 + 3.0, middle.1 - 2.0)), cell);
        }
        assert_eq!(grid.nearest((-90.0, 1e9)), (0, MOST - 1));
    }

    #[test]
    fn blocks_go_to_the_nearest_cells_that_are_free() {
        assert_eq!(free(&[(2, 2)], (1, 0), &[(1, 1)]), Some((1, 0)));
        assert_eq!(free(&[(2, 2)], (-1, -1), &[(1, 1)]), Some((-1, 0)));
        assert_eq!(free(&[(0, 0), (1, 0)], (-5, 0), &[(0, 0)]), Some((-0, 1)));
        assert_eq!(free(&[(0, 0)], (-50, 0), &[]), None);
        assert_eq!(shifted(&[(0, 5), (999, 0)], (1, 0)), None);
        // A new part has room also in the corner of a large model.
        let all: Vec<_> = (0..900).map(|own| (own % 30, own / 30)).collect();
        assert_eq!(
            (free(&[(0, 1)], (0, 0), &all), room(&[(0, 1)], (0, 0), &all)),
            (None, Some((0, 29)))
        );
    }

    #[test]
    fn ports_turn_clockwise_with_their_block() {
        let sides = |turn| {
            let own =
                block(&part("a", &["left", "left", "right"], Cell { column: 0, row: 0, turn }));
            (own.size.1, own.ports.iter().map(|own| (own.side, own.offset)).collect::<Vec<_>>())
        };
        let (left, right) = (Side::Left, Side::Right);
        assert_eq!(sides(0), (6, vec![(left, 2), (left, 4), (right, 3)]));
        assert_eq!(sides(180), (6, vec![(right, 4), (right, 2), (left, 3)]));
        assert_eq!(sides(90).1, [(Side::Top, 4), (Side::Top, 2), (Side::Bottom, 3)]);
        assert_eq!(sides(270).1, [(Side::Bottom, 2), (Side::Bottom, 4), (Side::Top, 3)]);
    }
}
