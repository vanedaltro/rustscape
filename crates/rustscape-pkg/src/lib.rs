//! Packages of models: which versions a project uses, where they come from and
//! whether they are what they were.
//!
//! A directory with a file [`MANIFEST`] is a package and a project. The file
//! names the package, its version and what it depends on. [`Project::install`]
//! chooses a version of each dependency, writes the choices to [`LOCK`] and
//! fetches them; from then on every computer gets the same ones.
//! [`Project::packages`] returns them for use, after a look at their checksums.
//!
//! A package contains models and data. Nothing in it is run while it is
//! installed, and native libraries in it are only pointed out.
//!
//! The network is used only by [`Project::install`], and only if
//! [`Install::network`] allows it.
//!
//! ```no_run
//! use rustscape_pkg::{Install, Project};
//!
//! let project = Project::open("bench")?;
//! let report = project.install(&Install { network: true, ..Install::default() })?;
//! for package in &report.packages {
//!     println!("{} {}", package.name, package.version);
//! }
//! # Ok::<(), rustscape_ir::Diagnostic>(())
//! ```

mod archive;
mod content;
mod git;
mod lock;
mod manifest;
mod process;
mod project;
mod provider;
mod resolve;
mod revision;
mod source;
mod toml_text;

pub use manifest::{Dependency, Manifest, Source};
pub use project::{Change, Install, Package, Project, Report, Update};
pub use revision::{Revision, read_revision};
pub use semver::{Version, VersionReq};
pub use toml_text::{TomlItem, TomlValue};

use rustscape_ir::Diagnostic;

/// The name of the file that describes a package.
pub const MANIFEST: &str = "rustscape.toml";

/// The name of the file with the chosen versions.
pub const LOCK: &str = "rustscape.lock";

type Outcome<T> = Result<T, Diagnostic>;
