//! Exchange of models with other tools as units of the Functional Mock-up
//! Interface, FMI 3.0 (<https://fmi-standard.org>).
//!
//! # Export
//!
//! [`export()`] turns a model into a unit that another tool can run, for
//! Co-Simulation with the solver inside or for Model Exchange, where the other
//! tool integrates. A unit is a ZIP archive with
//!
//! - `modelDescription.xml`, which lists the variables,
//! - `resources/model.json`, the equations and the settings of the solver,
//! - `binaries/PLATFORM/NAME.dylib`, `.so` or `.dll`: the engine as a shared
//!   library, for each platform on which the unit shall run.
//!
//! The library is the same for all models and was compiled before, by the crate
//! `rustscape-fmu`. It reads the equations when a unit is loaded. Whoever
//! exports a model therefore needs no compiler, and can add libraries for
//! platforms other than his own.
//!
//! # Running
//!
//! [`Unit`] and [`Instance`] are what this library does, without its C
//! interface. They contain no `unsafe` code.
//!
//! # Import
//!
//! With the feature `import`, units of other tools become components; see the
//! module `import`. Its submodule `native`, which loads their libraries and
//! calls them, is the only one in this crate with `unsafe` code.

#[cfg_attr(target_arch = "wasm32", path = "archive_absent.rs")]
mod archive;
mod description;
mod export;
#[cfg(feature = "import")]
pub mod import;
mod instance;
mod interface;
mod package;
mod platform;
pub mod standard;
mod unit;

pub use export::{Export, ExportOptions, Kinds, export, installed_runtime};
pub use instance::{EventUpdate, Failure, Initialization, Instance, Message, Outcome, Saved};
pub use platform::{Library, runtime_name};
pub use unit::Unit;

/// Marks a library as a runtime for units, followed by the version of the
/// stored model that it reads. The export looks for it.
pub const RUNTIME_MARK: &str = "rustscape-fmu-runtime-format-1;";
