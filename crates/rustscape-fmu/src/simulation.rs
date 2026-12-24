//! Co-Simulation.

use rustscape_fmi::standard::Status;

use crate::foreign::Out;
use crate::table::{Handle, with, wrong};

/// Simulates to the next time at which values are exchanged.
#[unsafe(no_mangle)]
pub extern "C" fn fmi3DoStep(
    instance: Handle,
    current: f64,
    length: f64,
    _never_back: bool,
    event_needed: Out<bool>,
    terminate: Out<bool>,
    early: Out<bool>,
    reached: Out<f64>,
) -> Status {
    with(instance, |own| {
        event_needed.set(false).map_err(wrong)?;
        early.set(false).map_err(wrong)?;
        let (time, ended) = own.do_step(current, length)?;
        terminate.set(ended).map_err(wrong)?;
        reached.set(time).map_err(wrong)
    })
}
