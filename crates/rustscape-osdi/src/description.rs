//! What a library says about its models, after it was checked.

use std::fmt;

/// The versions of the interface that can be loaded.
pub(crate) const SUPPORTED: [Version; 2] = [Version(0, 4), Version(0, 5)];

/// A version of the interface.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Version(pub u32, pub u32);

impl fmt::Display for Version {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}.{}", self.0, self.1)
    }
}

/// What values a parameter takes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ValueKind {
    /// Any number.
    Number,
    /// Whole numbers.
    Whole,
    /// Texts.
    Text,
}

/// A value for a parameter, or a part of an array.
#[derive(Debug, Clone, PartialEq)]
pub enum Item {
    /// A number.
    Number(f64),
    /// A whole number.
    Whole(i32),
    /// A text.
    Text(String),
}

/// A node of a model. The first ones are its terminals.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Node {
    /// Name.
    pub name: String,
    /// The unit of its potential, or of the flow that it stands for.
    pub unit: String,
    /// The unit of what must add up to zero there.
    pub residual_unit: String,
    /// Whether it is no node, but the flow of a branch.
    pub is_flow: bool,
}

/// A parameter or a result of a model.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Quantity {
    /// The name in the source text of the model.
    pub name: String,
    /// Other names for the same.
    pub others: Vec<String>,
    /// What it is.
    pub description: String,
    /// Its unit as the model writes it.
    pub unit: String,
    /// What values it takes.
    pub kind: ValueKind,
    /// How many elements it has, or `None` if it is no array.
    pub length: Option<usize>,
    /// Whether every device has its own value.
    pub of_instance: bool,
}

/// A derivative that a model gives: that of the balance of a node, or `row`,
/// by the unknown of another, or `column`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Slope {
    pub row: usize,
    pub column: usize,
    pub resistive: bool,
    pub reactive: bool,
}

/// How noise depends on the frequency.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum NoiseLaw {
    White,
    Flicker,
    Table,
}

/// A source of noise from one node to another, or to the reference.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Noise {
    pub name: String,
    pub from: Option<usize>,
    pub to: Option<usize>,
    pub law: NoiseLaw,
}

/// The unknown of one node is that of another some time ago.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Delay {
    pub input: usize,
    pub output: usize,
    /// Whether the model gives a longest delay.
    pub is_bounded: bool,
}

/// A compact model.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Description {
    pub(crate) name: String,
    pub(crate) nodes: Vec<Node>,
    pub(crate) terminals: usize,
    pub(crate) slopes: Vec<Slope>,
    pub(crate) collapsible: Vec<(usize, Option<usize>)>,
    pub(crate) noise: Vec<Noise>,
    pub(crate) parameters: Vec<Quantity>,
    pub(crate) results: Vec<Quantity>,
    pub(crate) delays: Vec<Delay>,
    pub(crate) states: usize,
    pub(crate) has_step_bound: bool,
    pub(crate) reads_time: bool,
}

impl Description {
    /// Its name.
    #[must_use]
    pub fn name(&self) -> &str {
        &self.name
    }

    /// The nodes that can be connected, in their order.
    #[must_use]
    pub fn terminals(&self) -> &[Node] {
        &self.nodes[..self.terminals]
    }

    /// The nodes and flows inside.
    #[must_use]
    pub fn internal(&self) -> &[Node] {
        &self.nodes[self.terminals..]
    }

    /// The parameters, first those that every device has for itself.
    #[must_use]
    pub fn parameters(&self) -> &[Quantity] {
        &self.parameters
    }

    /// What the model calculates about its operating point.
    #[must_use]
    pub fn results(&self) -> &[Quantity] {
        &self.results
    }

    /// The names of its sources of noise.
    pub fn noise(&self) -> impl Iterator<Item = &str> {
        self.noise.iter().map(|source| source.name.as_str())
    }
}
