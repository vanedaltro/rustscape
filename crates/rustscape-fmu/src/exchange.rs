//! Model Exchange.

use rustscape_fmi::Instance;
use rustscape_fmi::standard::Status;

use crate::foreign::{In, Out};
use crate::table::{Handle, with, wrong};

/// Begins to handle events.
#[unsafe(no_mangle)]
pub extern "C" fn fmi3EnterEventMode(instance: Handle) -> Status {
    with(instance, Instance::enter_event_mode)
}

/// Lets everything happen that is due.
#[unsafe(no_mangle)]
pub extern "C" fn fmi3UpdateDiscreteStates(
    instance: Handle,
    again: Out<bool>,
    terminate: Out<bool>,
    nominals_changed: Out<bool>,
    values_changed: Out<bool>,
    next_defined: Out<bool>,
    next: Out<f64>,
) -> Status {
    with(instance, |own| {
        let update = own.update_discrete_states()?;
        again.set(false).map_err(wrong)?;
        terminate.set(false).map_err(wrong)?;
        nominals_changed.set(update.nominals_changed).map_err(wrong)?;
        values_changed.set(update.values_changed).map_err(wrong)?;
        next_defined.set(update.next.is_some()).map_err(wrong)?;
        next.set(update.next.unwrap_or(0.0)).map_err(wrong)
    })
}

/// Continues with the integration.
#[unsafe(no_mangle)]
pub extern "C" fn fmi3EnterContinuousTimeMode(instance: Handle) -> Status {
    with(instance, Instance::enter_continuous_time_mode)
}

/// Accepts a step of the solver.
#[unsafe(no_mangle)]
pub extern "C" fn fmi3CompletedIntegratorStep(
    instance: Handle,
    _never_back: bool,
    event_needed: Out<bool>,
    terminate: Out<bool>,
) -> Status {
    with(instance, |own| {
        event_needed.set(own.completed_integrator_step()?).map_err(wrong)?;
        terminate.set(false).map_err(wrong)
    })
}

/// Chooses the time.
#[unsafe(no_mangle)]
pub extern "C" fn fmi3SetTime(instance: Handle, time: f64) -> Status {
    with(instance, |own| own.set_time(time))
}

/// Chooses the states.
#[unsafe(no_mangle)]
pub extern "C" fn fmi3SetContinuousStates(
    instance: Handle,
    states: In<f64>,
    count: usize,
) -> Status {
    with(instance, |own| own.set_continuous_states(&states.read(count).map_err(wrong)?))
}

/// The states.
#[unsafe(no_mangle)]
pub extern "C" fn fmi3GetContinuousStates(
    instance: Handle,
    states: Out<f64>,
    count: usize,
) -> Status {
    with(instance, |own| states.write(&own.continuous_states()?, count).map_err(wrong))
}

/// How fast the states change.
#[unsafe(no_mangle)]
pub extern "C" fn fmi3GetContinuousStateDerivatives(
    instance: Handle,
    derivatives: Out<f64>,
    count: usize,
) -> Status {
    with(instance, |own| {
        derivatives.write(&own.continuous_state_derivatives()?, count).map_err(wrong)
    })
}

/// Typical sizes of the states.
#[unsafe(no_mangle)]
pub extern "C" fn fmi3GetNominalsOfContinuousStates(
    instance: Handle,
    nominals: Out<f64>,
    count: usize,
) -> Status {
    with(instance, |own| {
        nominals.write(&own.nominals_of_continuous_states()?, count).map_err(wrong)
    })
}

/// Numbers that change their signs at events.
#[unsafe(no_mangle)]
pub extern "C" fn fmi3GetEventIndicators(
    instance: Handle,
    indicators: Out<f64>,
    count: usize,
) -> Status {
    with(instance, |own| indicators.write(&own.event_indicators()?, count).map_err(wrong))
}

/// How many event indicators there are.
#[unsafe(no_mangle)]
pub extern "C" fn fmi3GetNumberOfEventIndicators(instance: Handle, count: Out<usize>) -> Status {
    with(instance, |own| count.set(own.sizes()?.1).map_err(wrong))
}

/// How many states there are.
#[unsafe(no_mangle)]
pub extern "C" fn fmi3GetNumberOfContinuousStates(instance: Handle, count: Out<usize>) -> Status {
    with(instance, |own| count.set(own.sizes()?.0).map_err(wrong))
}
