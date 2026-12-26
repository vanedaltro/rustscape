//! Blocks with ports and wires between them. These structures know nothing of
//! the window and nothing of the text of a model; they are what a window needs
//! to draw a diagram and to find what is below the mouse.

pub mod camera;
mod example;
mod route;
mod symbol;
mod view;

pub use example::motor;
pub use view::DiagramView;

/// A place or a distance, in steps of the grid.
pub type Spot = (f32, f32);

/// The side of a block that a port is at.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Side {
    Left,
    Top,
    Right,
    Bottom,
}

impl Side {
    /// The direction away from the block.
    fn out(self) -> Spot {
        match self {
            Self::Left => (-1.0, 0.0),
            Self::Top => (0.0, -1.0),
            Self::Right => (1.0, 0.0),
            Self::Bottom => (0.0, 1.0),
        }
    }
}

/// What a wire carries, which decides its colour.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Field {
    Electrical,
    Rotational,
}

/// What is drawn in a block.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Symbol {
    Battery,
    Resistor,
    Inductor,
    Machine,
    Inertia,
    Damper,
    Ground,
    Frame,
}

/// A place at the edge of a block where wires begin.
#[derive(Clone, Debug, PartialEq)]
pub struct Port {
    pub name: String,
    pub side: Side,
    /// Steps from the left or upper corner of the side.
    pub offset: i32,
    pub field: Field,
}

/// A part of a model.
#[derive(Clone, Debug, PartialEq)]
pub struct Block {
    pub name: String,
    /// What the part is, in words.
    pub about: String,
    pub symbol: Symbol,
    /// The left upper corner and the size, in steps of the grid.
    pub place: (i32, i32),
    pub size: (i32, i32),
    pub ports: Vec<Port>,
}

/// A port, by the number of its block and its own number there.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct End {
    pub block: usize,
    pub port: usize,
}

/// A connection of two ports.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Wire {
    pub from: End,
    pub to: End,
}

/// Something that can be selected.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Item {
    Block(usize),
    Wire(usize),
}

/// Blocks and wires.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Diagram {
    pub blocks: Vec<Block>,
    pub wires: Vec<Wire>,
}

/// An area with its left, upper, right and lower edge.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Area {
    pub left: f32,
    pub top: f32,
    pub right: f32,
    pub bottom: f32,
}

impl Area {
    fn contains(&self, (x, y): Spot) -> bool {
        self.left <= x && x <= self.right && self.top <= y && y <= self.bottom
    }

    fn joined(self, other: Self) -> Self {
        Self {
            left: self.left.min(other.left),
            top: self.top.min(other.top),
            right: self.right.max(other.right),
            bottom: self.bottom.max(other.bottom),
        }
    }
}

#[expect(clippy::cast_precision_loss, reason = "a diagram is far smaller than what f32 can count")]
fn steps(count: i32) -> f32 {
    count as f32
}

impl Block {
    /// The area without the name below it.
    pub fn area(&self) -> Area {
        let (left, top) = (steps(self.place.0), steps(self.place.1));
        Area { left, top, right: left + steps(self.size.0), bottom: top + steps(self.size.1) }
    }

    /// Whether the name is below the block. It is at the left if a wire can
    /// leave the block downwards.
    pub fn is_named_below(&self) -> bool {
        self.ports.iter().all(|own| own.side != Side::Bottom)
    }

    /// The area with a name below, which wires go around.
    fn room(&self) -> Area {
        let area = self.area();
        let name = if self.is_named_below() { 2.0 } else { 0.0 };
        Area { bottom: area.bottom + name, ..area }
    }

    /// Where a port is.
    pub fn spot(&self, port: &Port) -> Spot {
        let area = self.area();
        let along = steps(port.offset);
        match port.side {
            Side::Left => (area.left, area.top + along),
            Side::Top => (area.left + along, area.top),
            Side::Right => (area.right, area.top + along),
            Side::Bottom => (area.left + along, area.bottom),
        }
    }
}

impl Diagram {
    fn end(&self, end: End) -> Option<(Spot, Side, Field)> {
        let block = self.blocks.get(end.block)?;
        let port = block.ports.get(end.port)?;
        Some((block.spot(port), port.side, port.field))
    }

    /// The corners of a wire from its beginning to its end, and what it carries.
    pub fn route(&self, wire: &Wire) -> Option<(Vec<Spot>, Field)> {
        let (from, to) = (self.end(wire.from)?, self.end(wire.to)?);
        let areas: Vec<Area> = self.blocks.iter().map(Block::room).collect();
        Some((route::between((from.0, from.1), (to.0, to.1), &areas), from.2))
    }

    /// What is at a place. Blocks are before wires, which may be `near` away.
    pub fn hit(&self, at: Spot, near: f32) -> Option<Item> {
        let block = self.blocks.iter().rposition(|own| own.area().contains(at));
        if let Some(block) = block {
            return Some(Item::Block(block));
        }
        let distance = |wire| {
            let (corners, _) = self.route(wire)?;
            corners.windows(2).map(|own| route::distance(at, own[0], own[1])).reduce(f32::min)
        };
        let wires = self.wires.iter().enumerate();
        wires
            .filter_map(|(number, wire)| Some((distance(wire)?, number)))
            .filter(|(distance, _)| *distance <= near)
            .min_by(|a, b| a.0.total_cmp(&b.0))
            .map(|(_, number)| Item::Wire(number))
    }

    /// Moves blocks by steps of the grid.
    pub fn shift(&mut self, items: impl IntoIterator<Item = Item>, (x, y): (i32, i32)) {
        for item in items {
            if let Item::Block(number) = item
                && let Some(block) = self.blocks.get_mut(number)
            {
                block.place = (block.place.0 + x, block.place.1 + y);
            }
        }
    }

    /// The area of all blocks with their names, or nothing without blocks.
    pub fn area(&self) -> Option<Area> {
        // Letters are narrower than a step at any size.
        let name = |own: &Block| {
            if own.is_named_below() { 0.0 } else { own.name.chars().map(|_| 0.6).sum() }
        };
        let whole = |own: &Block| {
            let area = own.room();
            Area { left: area.left - 0.7 - name(own), ..area }
        };
        self.blocks.iter().map(whole).reduce(Area::joined)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_wire_of_the_example_leads_from_port_to_port() {
        let diagram = motor();
        assert_ne!(diagram.wires.len(), 0);
        for wire in &diagram.wires {
            let (corners, field) = diagram.route(wire).unwrap();
            let (from, to) = (diagram.end(wire.from).unwrap(), diagram.end(wire.to).unwrap());
            assert_eq!(field, to.2, "a wire joins ports of one field");
            assert_eq!((corners.first(), corners.last()), (Some(&from.0), Some(&to.0)));
            for own in corners.windows(2) {
                assert!(own[0].0 == own[1].0 || own[0].1 == own[1].1, "{corners:?}");
            }
        }
    }

    #[test]
    fn a_moved_block_takes_its_wires_along() {
        let mut diagram = motor();
        let block = &diagram.blocks[1];
        let area = block.area();
        let middle = (f32::midpoint(area.left, area.right), f32::midpoint(area.top, area.bottom));
        assert_eq!(diagram.hit(middle, 0.5), Some(Item::Block(1)));
        diagram.shift([Item::Block(1), Item::Wire(0), Item::Block(99)], (3, -20));
        assert_eq!(diagram.hit((middle.0 + 3.0, middle.1 - 20.0), 0.5), Some(Item::Block(1)));
        let wire = diagram.wires.iter().find(|own| own.to.block == 1).unwrap();
        let (corners, _) = diagram.route(wire).unwrap();
        assert_eq!(corners.last(), Some(&diagram.end(wire.to).unwrap().0));
    }

    #[test]
    fn wires_are_found_beside_their_middle() {
        let diagram = motor();
        let (corners, _) = diagram.route(&diagram.wires[0]).unwrap();
        let (a, b) = (corners[1], corners[2]);
        let middle = (f32::midpoint(a.0, b.0), f32::midpoint(a.1, b.1));
        let beside =
            if a.0 == b.0 { (middle.0 + 0.4, middle.1) } else { (middle.0, middle.1 + 0.4) };
        assert_eq!(diagram.hit(beside, 0.5), Some(Item::Wire(0)));
        assert_eq!(diagram.hit((-500.0, -500.0), 0.5), None);
    }
}
