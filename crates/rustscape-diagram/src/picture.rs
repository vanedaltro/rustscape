//! Pictures of what is connected to what.

use rustscape_ir::{ComponentId, Diagnostic, Library};
use rustscape_lang::model::Project;
use serde::Serialize;

use crate::{layout, network, svg};

/// The most parts in a picture with several levels.
const MOST_PARTS: usize = 20_000;

/// What a wire carries.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Carrier {
    /// The quantities of a domain, by its name.
    Domain(String),
    /// A value that one block computes and others use.
    Signal,
}

/// The side of a block at which a port is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
#[allow(missing_docs)]
pub enum Side {
    Left,
    Right,
}

/// What a connection point does for its component.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Role {
    /// It is a node, or a member of one that is a bundle.
    Node,
    /// It is a signal into the component.
    Input,
    /// It is a signal out of the component.
    Output,
    /// It is a value inside that an equation uses, so nothing can be connected.
    Inner,
}

/// A connection point of a block.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct BlockPort {
    /// The name of the node, input or output.
    pub name: String,
    /// What is written beside it.
    pub label: String,
    /// The side that its component asks for.
    pub side: Side,
    /// What it connects to.
    pub carrier: Carrier,
    /// What it does.
    pub role: Role,
}

/// What a block stands for.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum BlockKind {
    /// A part of the component.
    Part,
    /// A connection point of the component itself.
    Port,
    /// The reference that `*` stands for in a connection.
    Reference,
}

/// Something with connection points.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct Block {
    /// The name in the component.
    pub name: String,
    /// The full name of the component of a part, or empty.
    pub component: String,
    /// What it is.
    pub kind: BlockKind,
    /// The connection points.
    pub ports: Vec<BlockPort>,
    /// Whether it consists of others.
    pub composite: bool,
    /// What is inside, if this is shown.
    pub inside: Option<Box<Diagram>>,
    /// The column and row that a comment asks for.
    pub place: Option<(usize, usize)>,
    /// The degrees by which a comment turns it clockwise: 0, 90, 180 or 270.
    pub turn: u16,
}

/// One end of a wire: a block and one of its ports, by position.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[allow(missing_docs)]
pub struct End {
    pub block: usize,
    pub port: usize,
}

/// Everything that is joined to one network, or one signal with those who use
/// it. The source of a signal comes first.
#[derive(Debug, Clone, PartialEq, Eq)]
#[allow(missing_docs)]
#[non_exhaustive]
pub struct Wire {
    pub carrier: Carrier,
    pub ends: Vec<End>,
}

/// Where a block stands in the grid of a picture.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct Cell {
    /// The column, from the left and from zero.
    pub column: usize,
    /// The row, from the top and from zero.
    pub row: usize,
    /// The degrees by which it is turned clockwise. Without a comment that says
    /// so, this is 180 if its ports are easier to reach that way.
    pub turn: u16,
}

/// The parts of a component and the connections between them.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct Diagram {
    /// The full name of the component.
    pub name: String,
    /// Its parts, then its own ports, then references.
    pub blocks: Vec<Block>,
    /// The connections.
    pub wires: Vec<Wire>,
}

/// Says that a component can be built only inside others.
pub fn open_type(name: &str) -> Diagnostic {
    let text = format!("`{name}` has inputs of open type, so it has no diagram of its own");
    let help = "ask for the diagram of a component that contains it";
    Diagnostic::error("not-drawable", text).help(help)
}

impl Diagram {
    /// Finds the parts and connections of a component. `overrides` is as for
    /// `Project::model`. Parts that consist of others are closed boxes, unless
    /// `levels` is more than one.
    ///
    /// # Errors
    ///
    /// Returns the mistakes in the component, or one error if there is no such
    /// component or a picture with so many levels would have too many parts.
    pub fn new(
        project: &Project,
        name: &str,
        overrides: &[(&str, &str)],
        levels: usize,
    ) -> Result<Self, Vec<Diagnostic>> {
        let built = project.build(name, overrides)?.ok_or_else(|| vec![open_type(name)])?;
        Self::draw(project, &built.library, built.component, levels)
    }

    /// Like [`new`](Self::new) for a component that a program built without a
    /// file, so that no comment says where its parts stand.
    ///
    /// # Errors
    ///
    /// Fails if a picture with so many levels would have too many parts.
    pub fn of(
        library: &Library,
        component: ComponentId,
        levels: usize,
    ) -> Result<Self, Vec<Diagnostic>> {
        Self::draw(&Project::new(), library, component, levels)
    }

    fn draw(
        project: &Project,
        library: &Library,
        component: ComponentId,
        levels: usize,
    ) -> Result<Self, Vec<Diagnostic>> {
        if levels > 1 {
            // A few components within each other can stand for billions of parts.
            let count = network::count(library, component, levels);
            if count > MOST_PARTS {
                let name = &library.component(component).name;
                let text = format!("a picture of `{name}` would show {count} parts");
                let help = format!(
                    "show fewer levels, or draw one of its parts; {MOST_PARTS} parts are possible"
                );
                return Err(vec![Diagnostic::error("not-drawable", text).help(help)]);
            }
        }
        Ok(network::diagram(project, library, component, levels.max(1), false))
    }

    /// Where each block stands: where a comment asks for, or else where its
    /// connections suggest.
    #[must_use]
    pub fn cells(&self) -> Vec<Cell> {
        let (columns, rows, turned) = layout::cells(self);
        let turn = |block: usize| match self.blocks[block].turn {
            0 if turned[block] => 180,
            turn => turn,
        };
        (0..columns.len())
            .map(|block| Cell { column: columns[block], row: rows[block], turn: turn(block) })
            .collect()
    }

    /// Whether there is nothing to show: a component without parts.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.blocks.iter().all(|block| block.kind != BlockKind::Part)
    }

    /// The picture as SVG. The same diagram always gives the same text.
    #[must_use]
    pub fn svg(&self) -> String {
        svg::draw(self, false)
    }

    /// The picture as SVG with two sets of colours: the reader gets a dark
    /// background where dark pages are preferred, and that of [`svg`](Self::svg)
    /// elsewhere.
    #[must_use]
    pub fn adaptive_svg(&self) -> String {
        svg::draw(self, true)
    }
}
