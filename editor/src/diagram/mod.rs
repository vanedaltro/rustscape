//! Blocks with ports and wires between them. These structures know nothing of
//! the window and nothing of the text of a model; they are what a window needs
//! to draw a diagram and to find what is below the mouse. [`grid`] makes them
//! from the sheets of the engine.

pub mod camera;
pub mod grid;
mod route;
pub mod symbol;
mod view;

pub use symbol::Symbol;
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

/// What is drawn in a block.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Face {
    /// A drawing, turned clockwise by so many quarters.
    Symbol(Symbol, u8),
    /// Words, for what has no symbol.
    Words(String),
}

/// A place at the edge of a block where wires begin.
#[derive(Clone, Debug, PartialEq)]
pub struct Port {
    pub name: String,
    /// What is written beside it.
    pub label: String,
    pub side: Side,
    /// Steps from the left or upper corner of the side.
    pub offset: i32,
    /// The full name of its domain, or nothing for a signal.
    pub domain: Option<String>,
}

/// A part of a model, one of its own ports, or a reference.
#[derive(Clone, Debug, PartialEq)]
pub struct Block {
    pub name: String,
    /// What it is, in words.
    pub about: String,
    pub face: Face,
    /// Whether its name stands beside it. Otherwise its face says it.
    pub named: bool,
    /// Whether its corners are round, as those of ports.
    pub round: bool,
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

/// A connection of two or more ports.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Wire {
    pub domain: Option<String>,
    pub ends: Vec<End>,
}

/// The corners of a line from one port of a wire to another.
pub type Way = Vec<Spot>;

/// Something that can be selected.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Item {
    Block(usize),
    Wire(usize),
}

/// Blocks and wires.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Diagram {
    blocks: Vec<Block>,
    wires: Vec<Wire>,
    /// The ways of each wire. Finding them takes too long for each picture.
    ways: Vec<Vec<Way>>,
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

/// The last name of a component or a domain.
pub fn short(name: &str) -> &str {
    name.rsplit('.').next().unwrap_or(name)
}

impl Block {
    /// The area without the name beside it.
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
        let name = if self.named && self.is_named_below() { 2.0 } else { 0.0 };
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
    /// Finds the ways of the wires between blocks that have their places.
    pub fn new(blocks: Vec<Block>, wires: Vec<Wire>) -> Self {
        let mut own = Self { blocks, wires, ways: Vec::new() };
        own.ways = own.routed();
        own
    }

    pub fn blocks(&self) -> &[Block] {
        &self.blocks
    }

    /// The wires with their ways. All ways of a wire together join its ends.
    pub fn wires(&self) -> impl Iterator<Item = (&Wire, &[Way])> {
        self.wires.iter().zip(self.ways.iter().map(Vec::as_slice))
    }

    fn end(&self, end: End) -> Option<(Spot, Side)> {
        let block = self.blocks.get(end.block)?;
        let port = block.ports.get(end.port)?;
        Some((block.spot(port), port.side))
    }

    /// The name of a port with that of its block.
    fn end_name(&self, end: End) -> Option<String> {
        let block = self.blocks.get(end.block)?;
        let port = block.ports.get(end.port)?;
        Some(if block.named { format!("{}.{}", block.name, port.name) } else { block.name.clone() })
    }

    /// What something is, in words.
    pub fn about(&self, item: Item) -> Option<String> {
        const MOST: usize = 5;
        match item {
            Item::Block(own) => {
                let own = self.blocks.get(own)?;
                Some(format!("{}: {}", own.name, own.about))
            }
            Item::Wire(own) => {
                let own = self.wires.get(own)?;
                let mut names: Vec<_> =
                    own.ends.iter().filter_map(|end| self.end_name(*end)).collect();
                if names.len() > MOST {
                    let more = names.len() - MOST;
                    names.truncate(MOST);
                    names.push(format!("{more} more"));
                }
                let domain = own.domain.as_deref().map_or("signal", short);
                Some(format!("{}, {domain}", names.join(" to ")))
            }
        }
    }

    fn routed(&self) -> Vec<Vec<Way>> {
        let areas: Vec<Area> = self.blocks.iter().map(Block::room).collect();
        let mut taken: Vec<[Spot; 2]> = Vec::new();
        let routed = self.wires.iter().map(|wire| {
            let ends: Vec<_> = wire.ends.iter().filter_map(|end| self.end(*end)).collect();
            let ways: Vec<Way> = route::pairs(&ends)
                .into_iter()
                .map(|(from, to)| route::between(ends[from], ends[to], &areas, &taken))
                .collect();
            taken.extend(ways.iter().flat_map(|way| way.windows(2).map(|own| [own[0], own[1]])));
            ways
        });
        routed.collect()
    }

    /// What is at a place. Blocks are before wires, which may be `near` away.
    pub fn hit(&self, at: Spot, near: f32) -> Option<Item> {
        let block = self.blocks.iter().rposition(|own| own.area().contains(at));
        if let Some(block) = block {
            return Some(Item::Block(block));
        }
        let distance = |ways: &Vec<Way>| {
            let lines = ways.iter().flat_map(|way| way.windows(2));
            lines.map(|own| route::distance(at, own[0], own[1])).reduce(f32::min)
        };
        self.ways
            .iter()
            .enumerate()
            .filter_map(|(number, ways)| Some((distance(ways)?, number)))
            .filter(|(distance, _)| *distance <= near)
            .min_by(|a, b| a.0.total_cmp(&b.0))
            .map(|(_, number)| Item::Wire(number))
    }

    /// The same thing in a newer diagram: a block of the same name, or a wire
    /// that joins the same ports.
    pub fn same(&self, item: Item, new: &Self) -> Option<Item> {
        match item {
            Item::Block(own) => {
                let own = self.blocks.get(own)?;
                let place = new.blocks.iter().position(|other| other.name == own.name);
                place.map(Item::Block)
            }
            Item::Wire(own) => {
                let names = |diagram: &Self, wire: &Wire| {
                    wire.ends.iter().map(|end| diagram.end_name(*end)).collect::<Vec<_>>()
                };
                let own = names(self, self.wires.get(own)?);
                new.wires.iter().position(|other| names(new, other) == own).map(Item::Wire)
            }
        }
    }

    /// The area of all blocks with their names, or nothing without blocks.
    pub fn area(&self) -> Option<Area> {
        // Letters are narrower than a step at any size.
        let name = |own: &Block| own.name.chars().map(|_| 0.6).sum::<f32>();
        let whole = |own: &Block| {
            let area = own.room();
            if !own.named {
                area
            } else if own.is_named_below() {
                let more = (name(own) - (area.right - area.left)).max(0.0) / 2.0;
                Area { left: area.left - more, right: area.right + more, ..area }
            } else {
                Area { left: area.left - 0.7 - name(own), ..area }
            }
        };
        self.blocks.iter().map(whole).reduce(Area::joined)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Two blocks beside each other and one below, joined by one wire.
    fn three() -> Diagram {
        let block = |name: &str, place, side| Block {
            name: name.to_owned(),
            about: "a part".to_owned(),
            face: Face::Words("part".to_owned()),
            named: true,
            round: false,
            place,
            size: (8, 4),
            ports: vec![Port {
                name: "p".to_owned(),
                label: "p".to_owned(),
                side,
                offset: 2,
                domain: Some("x.electrical".to_owned()),
            }],
        };
        let blocks = vec![
            block("a", (0, 0), Side::Right),
            block("b", (20, 0), Side::Left),
            block("c", (20, 10), Side::Left),
        ];
        let ends = [0, 1, 2].map(|block| End { block, port: 0 }).to_vec();
        Diagram::new(blocks, vec![Wire { domain: Some("x.electrical".to_owned()), ends }])
    }

    #[test]
    fn the_ways_of_a_wire_join_all_its_ends() {
        let own = three();
        let (_, ways) = own.wires().next().unwrap();
        assert_eq!(ways.len(), 2);
        let ends: Vec<Spot> = ways.iter().flat_map(|way| [way[0], way[way.len() - 1]]).collect();
        for spot in [(8.0, 2.0), (20.0, 2.0), (20.0, 12.0)] {
            assert!(ends.contains(&spot), "{ends:?}");
        }
        for line in ways.iter().flat_map(|way| way.windows(2)) {
            assert!(line[0].0 == line[1].0 || line[0].1 == line[1].1, "{ways:?}");
        }
        assert_eq!(own.about(Item::Wire(0)).unwrap(), "a.p to b.p to c.p, electrical");
        assert_eq!(own.about(Item::Block(1)).unwrap(), "b: a part");
    }

    #[test]
    fn things_are_found_below_the_mouse() {
        let own = three();
        assert_eq!(own.hit((4.0, 2.0), 0.5), Some(Item::Block(0)));
        assert_eq!(own.hit((9.0, 2.4), 0.5), Some(Item::Wire(0)));
        assert_eq!(own.hit((-500.0, -500.0), 0.5), None);
    }

    #[test]
    fn things_are_found_again_in_a_newer_diagram() {
        let old = three();
        let mut blocks = old.blocks.clone();
        blocks.swap(0, 2);
        let ends = [2, 1, 0].map(|block| End { block, port: 0 }).to_vec();
        let new = Diagram::new(blocks, vec![Wire { domain: None, ends }]);
        assert_eq!(old.same(Item::Block(0), &new), Some(Item::Block(2)));
        assert_eq!(old.same(Item::Wire(0), &new), Some(Item::Wire(0)));
        assert_eq!(old.same(Item::Wire(0), &Diagram::default()), None);
    }
}
