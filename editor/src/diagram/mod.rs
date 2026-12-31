//! Blocks with ports and wires between them. These structures know nothing of
//! the window and nothing of the text of a model; they are what a window needs
//! to draw a diagram and to find what is below the mouse. [`grid`] makes them
//! from the sheets of the engine.

mod actions;
pub mod camera;
mod clip;
pub mod grid;
mod hand;
mod picture;
mod route;
pub mod symbol;
mod view;

use std::rc::Rc;

pub use actions::bind_keys;
pub use picture::stroke;
pub use symbol::{Stroke, Symbol};
pub use view::{Chosen, DiagramView, Dragged};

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
#[derive(Clone, Debug, PartialEq)]
pub enum Face {
    /// The lines of a symbol and those from the ports to it, seen from the
    /// middle of the block.
    Drawing(Rc<[Stroke]>),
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
    pub role: Role,
}

/// What a port does for a signal.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Role {
    /// It has a domain and no signal.
    #[default]
    Node,
    /// It gives a value to the others of its wire.
    Gives,
    /// It takes the value of another one.
    Takes,
    /// A value inside of a part, which cannot be connected.
    Inner,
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
    /// Where lines of a wire meet. Other lines only cross each other.
    joints: Vec<Vec<Spot>>,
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

    /// The area between two corners.
    pub fn between(a: Spot, b: Spot) -> Self {
        Self { left: a.0.min(b.0), top: a.1.min(b.1), right: a.0.max(b.0), bottom: a.1.max(b.1) }
    }

    /// Whether all of another area is in this one.
    fn covers(&self, other: &Self) -> bool {
        self.contains((other.left, other.top)) && self.contains((other.right, other.bottom))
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
    // Files with tests are named here too.
    let stem = name.strip_suffix(".test.toml").unwrap_or(name);
    &name[stem.rfind('.').map_or(0, |at| at + 1)..]
}

impl Block {
    /// The area without the name beside it.
    pub fn area(&self) -> Area {
        let (left, top) = (steps(self.place.0), steps(self.place.1));
        Area { left, top, right: left + steps(self.size.0), bottom: top + steps(self.size.1) }
    }

    pub fn middle(&self) -> Spot {
        let area = self.area();
        (f32::midpoint(area.left, area.right), f32::midpoint(area.top, area.bottom))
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
        let mut own = Self { blocks, wires, ways: Vec::new(), joints: Vec::new() };
        own.ways = own.routed();
        own.joints = own.ways.iter().map(|ways| route::joints(ways)).collect();
        own
    }

    pub fn blocks(&self) -> &[Block] {
        &self.blocks
    }

    /// The wires with their ways. All ways of a wire together join its ends.
    pub fn wires(&self) -> impl Iterator<Item = (&Wire, &[Way])> {
        self.wires.iter().zip(self.ways.iter().map(Vec::as_slice))
    }

    /// Where lines of each wire meet.
    pub fn joints(&self) -> impl Iterator<Item = &[Spot]> {
        self.joints.iter().map(Vec::as_slice)
    }

    fn port(&self, end: End) -> Option<&Port> {
        self.blocks.get(end.block)?.ports.get(end.port)
    }

    /// The nearest port that is not further away than `near`.
    pub fn port_at(&self, at: Spot, near: f32) -> Option<End> {
        self.port_where(at, near, |_| true)
    }

    /// The nearest of the ports that are wanted.
    pub fn port_where(&self, at: Spot, near: f32, wanted: impl Fn(End) -> bool) -> Option<End> {
        let ports = self.blocks.iter().enumerate().flat_map(|(block, own)| {
            own.ports
                .iter()
                .enumerate()
                .map(move |(port, one)| (own.spot(one), End { block, port }))
        });
        ports
            .map(|(spot, end)| ((spot.0 - at.0).hypot(spot.1 - at.1), end))
            .filter(|(far, end)| *far <= near && wanted(*end))
            .min_by(|a, b| a.0.total_cmp(&b.0))
            .map(|(_, end)| end)
    }

    fn wire_of(&self, end: End) -> Option<&Wire> {
        self.wires.iter().find(|own| own.ends.contains(&end))
    }

    /// Whether two ports can be joined, as far as this can be seen without the
    /// engine. The engine decides.
    pub fn fits(&self, one: End, other: End) -> bool {
        let (Some(a), Some(b)) = (self.port(one), self.port(other)) else { return false };
        let joined = self.wire_of(one).is_some_and(|own| own.ends.contains(&other));
        if one == other || joined || a.domain != b.domain {
            return false;
        }
        let is_free = |end| self.wire_of(end).is_none();
        match (a.role, b.role) {
            (Role::Node, Role::Node) => true,
            (Role::Gives, Role::Takes) => is_free(other),
            (Role::Takes, Role::Gives) => is_free(one),
            _ => false,
        }
    }

    /// The end that stands for a wire in a change. That of a signal is the one
    /// that gives the value. A reference has no name of its own.
    pub fn main_end(&self, wire: usize) -> Option<String> {
        let own = self.wires.get(wire)?;
        let has_name = |end: &&End| self.blocks.get(end.block).is_some_and(|own| own.name != "*");
        self.end_name(*own.ends.iter().find(has_name)?)
    }

    /// Everything that is wholly in an area.
    pub fn within(&self, area: &Area) -> impl Iterator<Item = Item> {
        let blocks = self.blocks.iter().enumerate();
        let blocks = blocks.filter(|(_, own)| area.covers(&own.area()));
        let is_in = |ways: &Vec<Way>| {
            !ways.is_empty() && ways.iter().flatten().all(|spot| area.contains(*spot))
        };
        let wires = self.ways.iter().enumerate().filter(move |(_, ways)| is_in(ways));
        blocks.map(|(own, _)| Item::Block(own)).chain(wires.map(|(own, _)| Item::Wire(own)))
    }

    /// The way of a new wire from a port to a place.
    pub fn way(&self, from: End, to: Spot, goal: Option<End>) -> Option<Way> {
        let from = self.end(from)?;
        // Towards a free place it comes from the side where the port is.
        let side = if to.0 < from.0.0 { Side::Right } else { Side::Left };
        let to = goal.and_then(|own| self.end(own)).unwrap_or((to, side));
        let areas: Vec<Area> = self.blocks.iter().map(Block::room).collect();
        Some(route::between(from, to, &areas, &[]))
    }

    fn end(&self, end: End) -> Option<(Spot, Side)> {
        let block = self.blocks.get(end.block)?;
        let port = block.ports.get(end.port)?;
        Some((block.spot(port), port.side))
    }

    /// The name of a port with that of its block.
    pub fn end_name(&self, end: End) -> Option<String> {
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
        // A name below a block belongs to it.
        let block = self.blocks.iter().rposition(|own| own.room().contains(at));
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

    /// The same port in a newer diagram.
    pub fn same_end(&self, end: End, new: &Self) -> Option<End> {
        let Item::Block(block) = self.same(Item::Block(end.block), new)? else { return None };
        let name = &self.port(end)?.name;
        let port = new.blocks[block].ports.iter().position(|own| own.name == *name)?;
        Some(End { block, port })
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
                role: Role::Node,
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
    fn ports_are_joined_if_they_fit() {
        let own = three();
        let end = |block| End { block, port: 0 };
        assert_eq!(own.port_at((8.3, 2.2), 0.5), Some(end(0)));
        assert_eq!(own.port_at((9.0, 2.2), 0.5), None);
        assert_eq!(own.port_where((8.3, 2.2), 20.0, |own| own != end(0)), Some(end(1)));
        assert!(!own.fits(end(0), end(1)), "they are joined already");
        assert_eq!(own.main_end(0).unwrap(), "a.p");
        let mut blocks = own.blocks.clone();
        blocks.push(blocks[0].clone());
        blocks[0].ports[0].domain = None;
        blocks[0].ports[0].role = Role::Gives;
        blocks[1].ports[0].domain = None;
        blocks[1].ports[0].role = Role::Takes;
        let new = Diagram::new(blocks.clone(), Vec::new());
        assert!(new.fits(end(0), end(1)) && new.fits(end(1), end(0)) && new.fits(end(2), end(3)));
        assert!(!new.fits(end(0), end(2)) && !new.fits(end(1), end(1)));
        let ends = vec![end(0), end(1)];
        let new = Diagram::new(blocks, vec![Wire { domain: None, ends }]);
        assert!(!new.fits(end(0), end(1)));
    }

    #[test]
    fn a_frame_takes_what_is_wholly_in_it() {
        let own = three();
        let within = |area: Area| own.within(&area).collect::<Vec<_>>();
        let all = Area::between((30.0, 20.0), (-5.0, -5.0));
        assert_eq!(
            within(all),
            [0, 1, 2].map(Item::Block).into_iter().chain([Item::Wire(0)]).collect::<Vec<_>>()
        );
        assert_eq!(within(Area::between((-1.0, -1.0), (22.0, 5.0))), [Item::Block(0)]);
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
        let end = |block| End { block, port: 0 };
        assert_eq!(old.same_end(end(0), &new), Some(end(2)));
        assert_eq!(old.same_end(end(0), &Diagram::default()), None);
    }
}
