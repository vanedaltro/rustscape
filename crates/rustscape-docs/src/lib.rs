//! Reference pages and network diagrams of model packages.
//!
//! [`Diagram`] shows what is connected to what in a component, and
//! [`Package::pages`] writes a page for each area of a package with everything
//! that its users need, from its source. Links are checked and examples are
//! run, so that pages cannot claim what is not so. [`Entry`] has the same about
//! one component for programs that show it in their own way.

mod catalogue;
mod example;
mod links;
mod page;
mod part;

pub use catalogue::{Entry, Field, PortKind};
pub use page::{Package, Pages};
pub use rustscape_diagram::{Block, BlockKind, BlockPort, Carrier, Diagram, End, Side, Wire};
