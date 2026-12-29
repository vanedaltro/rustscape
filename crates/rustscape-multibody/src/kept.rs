//! Lists of parts that a build of the engine can leave out.
//!
//! The engine that every visitor of the pages loads has no water. Without the
//! feature `water` a [`Kept`] list has no room for anything, so the compiler
//! sees that nothing is ever in it and leaves out all code that works on its
//! elements. What was to be put there is not lost without a word: the mechanism
//! has a mistake then, and [`lacks_water`] says so to the program around it,
//! which can load an engine that has all parts.

#[cfg(feature = "water")]
pub(crate) use whole::miss;
#[cfg(feature = "water")]
pub use whole::{Kept, lacks_water};
#[cfg(not(feature = "water"))]
pub(crate) use without::miss;
#[cfg(not(feature = "water"))]
pub use without::{Kept, lacks_water};

/// Whether anything can be put in a [`Kept`] list. Code behind this constant is not
/// even translated without the feature.
pub(crate) const HAS_ROOM: bool = cfg!(feature = "water");

#[cfg(feature = "water")]
mod whole {
    /// A list that has everything.
    #[derive(Debug, Clone)]
    pub struct Kept<T>(Vec<T>);

    impl<T> Kept<T> {
        pub const fn new() -> Self {
            Self(Vec::new())
        }

        pub fn push(&mut self, own: T) {
            self.0.push(own);
        }

        /// Whether something was to be in the list and is not.
        #[expect(clippy::unused_self, reason = "the other list needs it")]
        pub const fn is_missing(&self) -> bool {
            false
        }
    }

    /// Remembers that something was to be in the list, if it has no room.
    pub(crate) const fn miss<T>(_: &mut Kept<T>) {}

    impl<T> From<Vec<T>> for Kept<T> {
        fn from(list: Vec<T>) -> Self {
            Self(list)
        }
    }

    impl<T> std::ops::Deref for Kept<T> {
        type Target = [T];

        fn deref(&self) -> &[T] {
            &self.0
        }
    }

    /// Whether a mechanism needed water, and this build has none. That is only
    /// possible without the feature `water`.
    #[must_use]
    pub const fn lacks_water() -> bool {
        false
    }
}

#[cfg(not(feature = "water"))]
mod without {
    use std::marker::PhantomData;
    use std::sync::atomic::{AtomicBool, Ordering};

    static LACKS: AtomicBool = AtomicBool::new(false);

    /// A list that stays empty and remembers whether it should have.
    #[derive(Debug, Clone)]
    pub struct Kept<T> {
        missing: bool,
        kind: PhantomData<T>,
    }

    impl<T> Kept<T> {
        pub const fn new() -> Self {
            Self { missing: false, kind: PhantomData }
        }

        pub fn push(&mut self, own: T) {
            drop(own);
            self.missing = true;
            LACKS.store(true, Ordering::Relaxed);
        }

        /// Whether something was to be in the list and is not.
        pub const fn is_missing(&self) -> bool {
            self.missing
        }
    }

    /// Remembers that something was to be in the list, if it has no room.
    pub(crate) fn miss<T>(own: &mut Kept<T>) {
        own.missing = true;
        LACKS.store(true, Ordering::Relaxed);
    }

    impl<T> From<Vec<T>> for Kept<T> {
        /// Lists are made from the elements of others, of which there are none.
        fn from(list: Vec<T>) -> Self {
            debug_assert!(list.is_empty(), "nothing can come from an empty list");
            Self::new()
        }
    }

    impl<T> std::ops::Deref for Kept<T> {
        type Target = [T];

        fn deref(&self) -> &[T] {
            &[]
        }
    }

    /// Whether a mechanism needed water since the program began, and this build
    /// has none, because it was made without the feature `water`.
    #[must_use]
    pub fn lacks_water() -> bool {
        LACKS.load(Ordering::Relaxed)
    }
}

impl<'k, T> IntoIterator for &'k Kept<T> {
    type Item = &'k T;
    type IntoIter = std::slice::Iter<'k, T>;

    fn into_iter(self) -> Self::IntoIter {
        self.iter()
    }
}
