//! Words and numbers of the FMI 3.0 standard, for export and import.

use std::fmt;

/// The version of the standard, as units and libraries state it.
pub const VERSION: &str = "3.0";

/// The file that describes a unit.
pub const DESCRIPTION: &str = "modelDescription.xml";

/// How a function of a unit ended.
#[repr(i32)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Status {
    /// It did what it should.
    Ok = 0,
    /// It did what it should, and there is a message.
    Warning = 1,
    /// There is no result for these values. Others can be tried.
    Discard = 2,
    /// The instance can only be reset or freed.
    Error = 3,
    /// No instance of the unit can be used any more.
    Fatal = 4,
}

/// What a variable is for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[allow(missing_docs)]
pub enum Causality {
    Independent,
    Parameter,
    Input,
    Output,
    Local,
}

/// When a variable can change.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[allow(missing_docs)]
pub enum Variability {
    Tunable,
    Discrete,
    Continuous,
}

/// Where the value of a variable at the start comes from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Initial {
    /// The value in the description.
    Exact,
    /// A search that begins at the value in the description.
    Approx,
    /// Other variables.
    Calculated,
}

macro_rules! words {
    ($type:ty: $($variant:ident $word:literal),+) => {
        /// Writes the word that the standard uses.
        impl fmt::Display for $type {
            fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str(match self { $(Self::$variant => $word),+ })
            }
        }
    };
}

words!(Causality: Independent "independent", Parameter "parameter", Input "input",
    Output "output", Local "local");
words!(Variability: Tunable "tunable", Discrete "discrete", Continuous "continuous");
words!(Initial: Exact "exact", Approx "approx", Calculated "calculated");
