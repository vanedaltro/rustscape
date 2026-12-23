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
//! goes through the sections of a definition, `members`, `parts` and `domains`
//! evaluate what they declare, `equations` and `connect` what relates it, and
//! `plan` hands the result to the builder of `rustscape_ir`. `expression`,
//! `access`, `branching` and `definitions` evaluate expressions; `lowering` and
//! `reduction` contain what the functions of [`crate::value`] mean for values
//! that change during a run.
//! `unsupported` lists the parts of the language that are still missing.

mod access;
mod attributes;
mod branching;
mod connect;
mod definitions;
mod domains;
mod elaborate;
mod equations;
mod expression;
mod foundation;
mod index;
mod lowering;
mod members;
mod overrides;
mod parts;
mod plan;
mod project;
mod reduction;
mod report;
mod scope;
mod session;
mod term;
mod unsupported;

use std::sync::LazyLock;

use rustscape_units::Registry;

pub use project::Project;

/// The units that model files can use.
fn units() -> &'static Registry {
    static UNITS: LazyLock<Registry> = LazyLock::new(Registry::standard);
    &UNITS
}
