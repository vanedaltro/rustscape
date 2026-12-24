//! Versions.

use std::ffi::CStr;

use crate::foreign::{Out, Text};
use crate::status::{call, rustscape_status};

/// The version of the binary interface that this header describes.
///
/// A program works with every library that has the same major number and at
/// least the same minor number.
pub const RUSTSCAPE_ABI_MAJOR: u32 = 1;
/// Grows when functions, fields at the end of structs, or constants are added.
pub const RUSTSCAPE_ABI_MINOR: u32 = 0;

/// Gives the version of the binary interface of the library that is loaded.
#[unsafe(no_mangle)]
pub extern "C" fn rustscape_abi_version(major: Out<u32>, minor: Out<u32>) -> rustscape_status {
    call(|| {
        major.offer(RUSTSCAPE_ABI_MAJOR);
        minor.offer(RUSTSCAPE_ABI_MINOR);
        Ok(())
    })
}

/// Whether a program made with a header of this version can use the library that
/// is loaded: 1 if so, 0 if not. Pass `RUSTSCAPE_ABI_MAJOR` and
/// `RUSTSCAPE_ABI_MINOR`.
#[unsafe(no_mangle)]
pub extern "C" fn rustscape_abi_is_compatible(major: u32, minor: u32) -> i32 {
    // The comparison is trivial only as long as the minor number is zero.
    #[allow(clippy::absurd_extreme_comparisons)]
    let known = minor <= RUSTSCAPE_ABI_MINOR;
    i32::from(major == RUSTSCAPE_ABI_MAJOR && known)
}

const VERSION: &CStr =
    match CStr::from_bytes_with_nul(concat!(env!("CARGO_PKG_VERSION"), "\0").as_bytes()) {
        Ok(version) => version,
        Err(_) => panic!("the version of a package has no zero byte"),
    };

/// The version of rustscape as a text such as `1.2.0`. It is always valid.
#[unsafe(no_mangle)]
pub extern "C" fn rustscape_version() -> Text {
    Text::of(VERSION)
}
