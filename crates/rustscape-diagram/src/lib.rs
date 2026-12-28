//! Block diagrams of components, and changes of models through them.
//!
//! [`Diagram`] has the parts and connections of a component and draws them.
//! [`Sheet`] is a diagram that can be changed: it knows where each block and
//! connection stands in the text, and turns an [`Action`] into a few small
//! [`Edit`]s of that text, or says why it cannot be done.
//!
//! [`Comparison`] says what differs between two versions of a component and draws
//! it.
//!
//! ```
//! use std::sync::Arc;
//!
//! use rustscape_diagram::{Action, Sheet, apply};
//! use rustscape_lang::model::Project;
//!
//! let text = "component lamp\n    % A lamp\n    components\n        \
//!             wire = foundation.electrical.elements.resistor; % The filament\n    end\nend\n";
//! let project = Arc::new(Project::new().source("lamp.scape", text));
//! let sheet = Sheet::new(&project, "lamp").unwrap();
//! let place = Action::Move { places: vec![("wire".into(), Some((2, 0)))] };
//! let change = sheet.change(&place).unwrap();
//! assert!(change.sheet.text().contains("resistor; % The filament at(2, 0)\n"));
//! assert_eq!(apply(change.sheet.text(), &change.undo).unwrap(), text);
//! ```
//!
//! # The text is the model
//!
//! Nothing but the text is changed or kept. Lines that an action does not
//! concern stay as they are, byte for byte, and adding something and removing
//! it again gives the same text. After each change the new text is compiled and
//! its diagram compared with what the action asks for. If they differ, the
//! action is refused, so a change can never do more than it says.
//!
//! What no `connect` or declaration of its own stands for cannot be changed in
//! the diagram: what is inherited, in a loop or under a condition, and single
//! elements of arrays. Bodies and joints of a mechanism can be moved, turned and
//! set, but not added, removed or connected.
//!
//! # Hints for the picture
//!
//! The comment behind a part, node, input, output, body or joint can end in
//! hints:
//!
//! | Hint | Meaning |
//! |---|---|
//! | `at(2, 0)` | In the third column from the left and the first row from the top |
//! | `turn(90)` | Turned clockwise by 90, 180 or 270 degrees |
//!
//! Each can be there once, in any order; `turn` is written first. They are no
//! part of the text that tools show for the comment. `docs/packages.md`
//! describes them for users.

mod action;
pub mod chain;
mod change;
mod compare;
mod edit;
mod hints;
mod layout;
mod mechanism;
mod names;
mod network;
mod picture;
mod sheet;
mod svg;
mod wiring;

pub use action::Action;
pub use change::Change;
pub use compare::{
    ChangeKind, Comparison, ConnectionDifference, OtherDifference, PartDifference, Position,
    ValueDifference, Written,
};
pub use edit::{Edit, apply};
pub use hints::without_hints;
pub use picture::{Block, BlockKind, BlockPort, Carrier, Cell, Diagram, End, Role, Side, Wire};
pub use sheet::{BlockText, ConnectionEnd, ConnectionText, Setting, Sheet};
