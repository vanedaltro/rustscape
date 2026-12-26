//! From model files to models.
//!
//! A [`Project`] knows where files are. [`Project::check`] looks for mistakes
//! in all of them, and [`Project::model`] builds one component with everything
//! it contains into a [`Model`](rustscape_ir::Model) that can be compiled and
//! simulated.
//!
//! ```
//! use rustscape_lang::model::Project;
//!
//! let project = Project::new().source(
//!     "tank.scape",
//!     "component tank
//!        parameters
//!          area = {2, 'm^2'};
//!        end
//!        variables
//!          level = {value = {1, 'm'}, priority = priority.high};
//!        end
//!        equations
//!          area*der(level) == {-0.1, 'm^3/s'};
//!        end
//!      end",
//! );
//! assert!(project.check().is_empty());
//! let model = project.model("tank", &[("area", "50 cm^2")]).expect("a valid model");
//! assert_eq!(model.balance(), 0);
//! ```
//!
//! The work is divided as follows. `index` finds files and names, `elaborate`
//! goes through the sections of a definition, `members`, `parts`, `nodes` and
//! `domains` evaluate what they declare, `objects` arranges nodes and parts,
//! `equations` and `connect` evaluate what relates them, and `plan` hands the result to the builder of `rustscape_ir`. `expression`,
//! `access`, `branching`, `elementwise` and `definitions` evaluate expressions,
//! `functions` those of users with their enumerations; `lowering` and
//! `reduction` contain what the functions of [`crate::value`] mean for values
//! that change during a run, `operators` and `tables` what `delay`, `integ` and
//! lookup tables mean. `events`, `charts` and `assertions` are about moments,
//! `supply` about components from files in other languages,
//! `changes` is about what a component changes in its base, `inside` about what
//! a user changes in the parts of a model, and `propagation` about the units of
//! signals in loops. `faults` turns those that are chosen into equations, and
//! `choice` reads the text that chooses them. `foreign` is
//! about components in other languages, and `inspect` is what tools show of a
//! project. `workspace` does the same as `project` for editors, where files
//! change while they are looked at.

mod access;
mod annotations;
mod assertions;
mod attributes;
mod branching;
mod changes;
mod charts;
mod choice;
mod connect;
mod definitions;
mod domains;
mod elaborate;
mod elementwise;
mod equations;
mod events;
mod expression;
mod external;
mod faults;
mod foreign;
mod foundation;
mod functions;
mod hosts;
mod index;
mod inside;
mod inspect;
mod lowering;
mod mechanism;
mod members;
mod nodes;
mod objects;
mod operators;
mod overrides;
mod parts;
mod plan;
mod project;
mod propagation;
mod reduction;
mod report;
mod scope;
mod session;
mod setup;
mod supply;
mod tables;
mod term;
mod workspace;

use std::sync::LazyLock;

use rustscape_units::Registry;

pub use choice::ChosenFault;
pub use external::ExternalFunction;
pub use inspect::{Built, Described, Listing, Nature};
pub use project::Project;
pub use supply::{Supplied, Supplier, Supply};
pub use workspace::{Check, Checked, Fact, Facts, File, Reference, Shape, Workspace};

/// The units that model files can use.
fn units() -> &'static Registry {
    static UNITS: LazyLock<Registry> = LazyLock::new(Registry::standard);
    &UNITS
}
