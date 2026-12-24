//! The include files that are part of the language.
//!
//! `disciplines.vams`, `constants.vams` and `driver_access.vams` are the
//! unmodified files of edition 2.4, which their notice allows to distribute.
//! Edition 2023 changes only the constants. These changes are in a file of our
//! own, which stands before the original one.
//!
//! `connect.vams` and `connect_modules.vams` are our own: converters between
//! digital and electrical nets, and rules that use them.

const DISCIPLINES: &str = include_str!("../../include/disciplines.vams");
const CONSTANTS: &str = include_str!("../../include/constants.vams");
const CONSTANTS_2023: &str = include_str!("../../include/constants_2023.vams");
const DRIVER_ACCESS: &str = include_str!("../../include/driver_access.vams");

const CONNECT: &str = include_str!("../../include/connect.vams");
const CONNECT_MODULES: &str = include_str!("../../include/connect_modules.vams");

/// The text of a standard file, by the name in the directive. The names
/// ending in `.h` were used by the first editions of the language.
pub(super) fn text(name: &str) -> Option<&'static str> {
    match name {
        "disciplines.vams" | "discipline.h" | "disciplines.h" => Some(DISCIPLINES),
        "constants.vams" | "constants.h" => Some(CONSTANTS_2023),
        "accellera/constants.vams" => Some(CONSTANTS),
        "driver_access.vams" => Some(DRIVER_ACCESS),
        "connect.vams" => Some(CONNECT),
        "connect_modules.vams" => Some(CONNECT_MODULES),
        _ => None,
    }
}
