//! The front end for Verilog-AMS and its analog subset, Verilog-A.
//!
//! [`Project`] collects source texts. They are read by a preprocessor, a
//! parser for the whole grammar, and a check of their meaning, which ends in a
//! [`model::Design`]: all instances, the nodes that connect them, and the
//! statements of the analog blocks with resolved names and explicit types.
//!
//! What only the digital part of the language has is parsed, and is an error in
//! a file that ends in `.va`. Files that end in `.vams` can have it.
//!
//! ```
//! use rustscape_vams::Project;
//!
//! let text = r#"
//! `include "disciplines.vams"
//! module resistor(p, n);
//!     inout p, n;
//!     electrical p, n;
//!     parameter real r = 1k from (0:inf);
//!     analog I(p, n) <+ V(p, n) / r;
//! endmodule
//! "#;
//! let program = Project::new().source("resistor.va", text).parse();
//! let design = program.design(&["resistor"], &[]).unwrap();
//! assert_eq!(design.nodes.len(), 2);
//! ```
//!
//! [`Project::model`] turns a design into a model of `rustscape-ir`, which can
//! be compiled and solved like any other.
//!
//! Which part of the language is supported is described in
//! `docs/language/verilog-a.md`.

mod build;
mod digital;
mod lexer;
mod literal;
mod mixed;
pub mod model;
mod preprocess;
mod report;
mod source;
pub mod syntax;
mod token;

pub use build::{Conditions, Modules};
pub use digital::DigitalDesign;
pub use mixed::{
    AnalogOutput, DigitalInput, Flow, InsertedConverter, MixedDesign, MixedOptions, Plane,
};
pub use model::{Program, Project};
pub use preprocess::{MAX_INCLUDE_DEPTH, MAX_MACRO_DEPTH};
pub use source::{FileId, Sources, Span};
pub use syntax::Place;
pub use token::{Expansion, ExpansionId, Expansions, Token, TokenKind};
