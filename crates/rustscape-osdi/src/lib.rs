//! Compact models that another tool has compiled.
//!
//! A compiler such as `OpenVAF` turns a model in Verilog-A into a library with
//! the interface OSDI. This crate loads such a library, in version 0.4 or 0.5 of
//! the interface, and offers each model in it as a component. `docs/osdi.md`
//! describes it for users.
//!
//! **A library is native code.** It can do anything that this program can, such
//! as reading, sending and deleting files, from the moment it is loaded. This
//! crate checks what a library says about itself, so that mistakes become
//! messages, but no check makes foreign code harmless. Therefore a library is
//! loaded only by [`Devices::load`], with a file that the caller names.
//!
//! [`Devices`] is a [`Guest`](rustscape_ir::Guest) for a project in another
//! language. [`Parts`] finds the devices in the model that comes out of it and
//! attaches them to a run.

mod build;
mod charge;
mod description;
mod devices;
mod native;
mod plan;
mod run;

pub use description::{Description, Item, Node, Quantity, ValueKind, Version};
pub use devices::{Devices, Library};
pub use run::{Attached, Parts};
