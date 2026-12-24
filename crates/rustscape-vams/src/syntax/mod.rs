//! Syntax: the grammar of the whole language, the digital part included.
//!
//! The parser accepts everything the grammar allows and puts the rest into
//! error nodes. What this release cannot simulate is rejected later, by its
//! meaning, so the message can say what is missing.

mod kind;
mod parser;
mod tree;

pub use kind::Kind;
pub(crate) use parser::parse;
pub use tree::{Element, Leaf, Node, Place, SyntaxTree};

/// Blocks, brackets and calls that may be nested. All later steps can call
/// themselves this deep.
pub const MAX_NESTING: usize = 200;
