//! Saving the state of an instance and returning to it.

use rustscape_fmi::standard::Status;

use crate::foreign::Out;
use crate::table::{Handle, forget, keep, saved, with, wrong};

/// Saves the state, in the place of an older one if the tool gives one.
#[unsafe(no_mangle)]
pub extern "C" fn fmi3GetFMUState(instance: Handle, state: Out<Handle>) -> Status {
    with(instance, |own| {
        let old = state.get().map_err(wrong)?;
        state.set(keep(instance, old, own.save())).map_err(wrong)
    })
}

/// Returns to a saved state.
#[unsafe(no_mangle)]
pub extern "C" fn fmi3SetFMUState(instance: Handle, state: Handle) -> Status {
    with(instance, |own| own.restore(&saved(instance, state).map_err(wrong)?))
}

/// Frees a saved state.
#[unsafe(no_mangle)]
pub extern "C" fn fmi3FreeFMUState(instance: Handle, state: Out<Handle>) -> Status {
    with(instance, |_| {
        // A null pointer is allowed, and nothing happens.
        if state.0.is_null() {
            return Ok(());
        }
        forget(instance, state.get().map_err(wrong)?).map_err(wrong)?;
        state.set(Handle::NONE).map_err(wrong)
    })
}
