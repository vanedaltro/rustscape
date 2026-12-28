//! What a build without the feature `foreign` leaves out.
//!
//! Models in other languages than Scape and libraries of others come from files
//! or are native code, and the pages of a browser have neither. The engine for
//! them is built without this feature. Whatever holds such a model also holds a
//! [`Foreign`], which only [`foreign`] gives. Without the feature there is no
//! such value, so the compiler knows that nothing of this kind ever exists and
//! leaves out all that would work on it.

use crate::Diagnostic;

#[cfg(feature = "foreign")]
type Inner = ();

/// Has no values.
#[cfg(not(feature = "foreign"))]
#[derive(Debug, Clone, Copy)]
enum Inner {}

/// A proof that this build has the parts for models of others.
#[derive(Debug, Clone, Copy)]
pub struct Foreign(
    #[cfg_attr(feature = "foreign", expect(dead_code, reason = "only its type counts"))] Inner,
);

impl Foreign {
    /// Does nothing where there is such a value, and tells the compiler where
    /// there is none that what follows never happens. It does not see this by
    /// itself behind a reference.
    #[cfg_attr(feature = "foreign", expect(clippy::unused_self, reason = "other builds use it"))]
    pub const fn holds(self) {
        #[cfg(not(feature = "foreign"))]
        match self.0 {}
    }
}

/// Whether this build has these parts.
pub const HERE: bool = cfg!(feature = "foreign");

/// The proof.
///
/// # Errors
///
/// Fails if the build is without the feature `foreign`.
#[cfg(feature = "foreign")]
#[expect(clippy::unnecessary_wraps, reason = "other builds fail")]
pub const fn foreign() -> Result<Foreign, Diagnostic> {
    Ok(Foreign(()))
}

#[cfg(not(feature = "foreign"))]
pub fn foreign() -> Result<Foreign, Diagnostic> {
    let text = "this build of the engine reads only models in Scape and `.ssc`";
    let error = Diagnostic::error("not-in-this-build", text);
    Err(error.help("build it with the feature `foreign`"))
}
