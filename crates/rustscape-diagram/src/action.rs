//! What can be done to a diagram.

use serde::{Deserialize, Serialize};

/// Something that a user does to a diagram.
///
/// Blocks have the names of the diagram. An end of a connection is a block and
/// its port, as in `coil.p` or `cell(2).p`, the name of a port of the component
/// itself, or `*` for the reference.
///
/// As JSON, an action is an object with its name in `act` and the fields below,
/// for example `{"act": "rename", "block": "r", "name": "load"}`. What is
/// optional can be left out.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "act", rename_all = "lowercase", deny_unknown_fields)]
pub enum Action {
    /// Adds a part.
    Add {
        /// The full name of its component.
        component: String,
        /// Its name; without one, a free name is found.
        #[serde(default)]
        name: Option<String>,
        /// Its column and row.
        #[serde(default)]
        place: Option<(usize, usize)>,
        /// By how many degrees it is turned.
        #[serde(default)]
        turn: u16,
        /// Values of parameters, as they are written in a text.
        #[serde(default)]
        parameters: Vec<(String, String)>,
    },
    /// Removes parts with their connections. What was connected to each other
    /// through a port of a removed part stays connected.
    Remove {
        /// The parts.
        blocks: Vec<String>,
    },
    /// Gives a part another name, everywhere in the file.
    Rename {
        /// The part.
        block: String,
        /// The new name.
        name: String,
    },
    /// Puts blocks into columns and rows.
    Move {
        /// Blocks with their columns and rows. Without a place, a block stands
        /// where its connections suggest.
        places: Vec<(String, Option<(usize, usize)>)>,
    },
    /// Turns a block clockwise.
    Turn {
        /// The block.
        block: String,
        /// 90, 180 or 270 degrees from how it is without a hint, or 0 for no hint.
        degrees: u16,
    },
    /// Connects ports with each other.
    Connect {
        /// The ports, in any order.
        ends: Vec<String>,
    },
    /// Removes one `connect` of the text. What other connections join stays
    /// connected.
    Disconnect {
        /// Its position in [`Sheet::connections`](crate::Sheet::connections).
        connection: usize,
    },
    /// Takes one end off its wire. All others stay connected.
    Detach {
        /// The end.
        end: String,
        /// Another end of the wire, which is needed only for `*`.
        #[serde(default)]
        from: Option<String>,
    },
    /// Removes a whole wire.
    Cut {
        /// One of its ends, but not `*`.
        end: String,
    },
    /// Sets a parameter of a part, or goes back to its default.
    Set {
        /// The part.
        block: String,
        /// The parameter.
        parameter: String,
        /// The value as it is written in a text, or nothing for the default.
        #[serde(default)]
        value: Option<String>,
        /// The unit, if `value` is without one.
        #[serde(default)]
        unit: Option<String>,
    },
    /// Gives a parameter that the component itself declares another value.
    Value {
        /// The parameter.
        parameter: String,
        /// The value as it is written in a text.
        value: String,
        /// The unit, if `value` is without one.
        #[serde(default)]
        unit: Option<String>,
    },
    /// Makes a part one of another component, with the same values and
    /// connections. The other one has to have the same ports.
    Replace {
        /// The part.
        block: String,
        /// The full name of the other component.
        component: String,
    },
    /// Adds copies of parts, with the connections among them.
    Copy {
        /// The parts.
        blocks: Vec<String>,
        /// How many columns and rows away the copies stand of those parts that
        /// have a place.
        #[serde(default)]
        by: (i32, i32),
    },
}
