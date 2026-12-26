//! Diagrams from the sheets of the engine. A sheet says in which column and
//! row each block stands; here the columns and rows get the room that their
//! blocks need.

use std::collections::BTreeMap;

use super::{Block, Diagram, End, Face, Port, Side, Symbol, Wire, short};
use crate::engine::{BlockKind, Sheet, SheetBlock};

/// The least width and height of a column and a row, also of an empty one.
const LEAST: (i32, i32) = (8, 4);
/// The steps between two columns and two rows. Wires and names are there.
const GAP: (i32, i32) = (8, 6);

/// The steps that some letters take in a block, at most and even.
fn letters(text: &str) -> i32 {
    let count = i32::try_from(text.chars().count()).unwrap_or(i32::MAX).min(60);
    (count * 6 + 9) / 10 / 2 * 2 + 2
}

/// The block without its place.
fn block(own: &SheetBlock) -> Block {
    let quarters = u8::try_from(own.cell.turn / 90 % 4).unwrap_or(0);
    let symbol = match own.kind {
        BlockKind::Part => Symbol::of(&own.component),
        BlockKind::Reference => Some(Symbol::Ground),
        BlockKind::Port => None,
    };
    let is_port = own.kind == BlockKind::Port;
    let words = if is_port { &own.name } else { short(&own.component) };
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
    let ports = own.ports.iter().map(|port| {
        let left = is_left(&port.side);
        let own = number(count(left));
        let at = &mut before[usize::from(left)];
        // The ports of a side are around its middle.
        let offset = edge + (most - own) + 2 * *at;
        *at += 1;
        let (side, offset) = turned(left, offset, high, quarters);
        Port {
            name: port.name.clone(),
            label: if is_port { String::new() } else { port.label.clone() },
            side,
            offset,
            domain: port.domain.clone(),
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
        face: symbol
            .map_or_else(|| Face::Words(words.to_owned()), |own| Face::Symbol(own, quarters)),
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
}

/// The diagram of a sheet.
pub fn diagram(sheet: &Sheet) -> Diagram {
    let mut blocks: Vec<Block> = sheet.blocks.iter().map(block).collect();
    let cells = || sheet.blocks.iter().map(|own| own.cell).zip(&blocks);
    let columns =
        Lanes::new(cells().map(|(own, block)| (own.column, block.size.0)), LEAST.0, GAP.0);
    let rows = Lanes::new(cells().map(|(own, block)| (own.row, block.size.1)), LEAST.1, GAP.1);
    for (own, block) in sheet.blocks.iter().zip(&mut blocks) {
        let (cell, size) = (own.cell, block.size);
        block.place = (columns.place(cell.column, size.0), rows.place(cell.row, size.1));
    }
    let wires = sheet.wires.iter().map(|own| Wire {
        domain: own.domain.clone(),
        ends: own.ends.iter().map(|(block, port)| End { block: *block, port: *port }).collect(),
    });
    Diagram::new(blocks, wires.collect())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::{Cell, SheetPort, SheetWire};

    fn part(name: &str, sides: &[&str], cell: Cell) -> SheetBlock {
        let port = |(number, side): (usize, &&str)| SheetPort {
            name: format!("p{number}"),
            label: String::new(),
            side: (*side).to_owned(),
            domain: None,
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
        let own = diagram(&sheet);
        let (_, ways) = own.wires().next().unwrap();
        assert_eq!(ways[0].len(), 2, "a straight wire: {ways:?}");
        let areas: Vec<_> = own.blocks().iter().map(Block::area).collect();
        assert!(areas[0].right < areas[1].left && areas[1].right < areas[2].left);
        assert!(areas[1].bottom < areas[2].top);
        let ports = &own.blocks()[1].ports;
        assert_eq!(ports.iter().map(|own| own.offset).collect::<Vec<_>>(), [4, 2, 4, 6]);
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
