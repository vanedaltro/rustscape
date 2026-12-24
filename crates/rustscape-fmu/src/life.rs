//! Making, starting and freeing instances.

use std::ffi::{c_char, c_void};

use rustscape_fmi::standard::Status;
use rustscape_fmi::{Initialization, Instance};

use crate::callback::{LogMessage, Logger};
use crate::foreign::{In, Text};
use crate::table::{Handle, add, choose_warnings, remove, with, wrong};

/// The version of the standard.
#[unsafe(no_mangle)]
pub extern "C" fn fmi3GetVersion() -> *const c_char {
    c"3.0".as_ptr()
}

/// Makes an instance whose states the tool integrates.
#[unsafe(no_mangle)]
pub extern "C" fn fmi3InstantiateModelExchange(
    name: Text,
    token: Text,
    resources: Text,
    _visible: bool,
    logging: bool,
    environment: *mut c_void,
    log: LogMessage,
) -> Handle {
    let logger = Logger::new(environment, log, logging);
    add(name.read(), resources.read(), token.read(), logger, Instance::model_exchange)
}

/// Makes an instance that contains its solver.
#[unsafe(no_mangle)]
pub extern "C" fn fmi3InstantiateCoSimulation(
    name: Text,
    token: Text,
    resources: Text,
    _visible: bool,
    logging: bool,
    event_mode: bool,
    _early_return: bool,
    _intermediate: In<u32>,
    _intermediate_count: usize,
    environment: *mut c_void,
    log: LogMessage,
    _update: *const c_void,
) -> Handle {
    let logger = Logger::new(environment, log, logging);
    add(name.read(), resources.read(), token.read(), logger, |unit| {
        if event_mode {
            return Err(wrong(
                "the description says that Co-Simulation has no Event Mode; events happen inside \
                 the steps"
                    .to_owned(),
            ));
        }
        Instance::co_simulation(unit)
    })
}

/// Not offered by these units.
#[unsafe(no_mangle)]
pub extern "C" fn fmi3InstantiateScheduledExecution(
    _name: Text,
    _token: Text,
    _resources: Text,
    _visible: bool,
    logging: bool,
    environment: *mut c_void,
    log: LogMessage,
    _clock: *const c_void,
    _lock: *const c_void,
    _unlock: *const c_void,
) -> Handle {
    let logger = Logger::new(environment, log, logging);
    logger.send(Status::Error, "this unit has no Scheduled Execution");
    Handle::NONE
}

/// Frees an instance and the states that it saved.
#[unsafe(no_mangle)]
pub extern "C" fn fmi3FreeInstance(instance: Handle) {
    remove(instance);
}

/// Chooses which messages are sent. Errors always are.
#[unsafe(no_mangle)]
pub extern "C" fn fmi3SetDebugLogging(
    instance: Handle,
    on: bool,
    count: usize,
    categories: In<Text>,
) -> Status {
    let mut warnings = on;
    let status = with(instance, |_| {
        let categories = categories.read(count).map_err(wrong)?;
        let names: Vec<String> =
            categories.into_iter().map(|name| name.read().unwrap_or_default()).collect();
        for name in &names {
            if !matches!(name.as_str(), "logStatusWarning" | "logStatusError") {
                return Err(wrong(format!("there is no category `{name}`")));
            }
        }
        warnings &= names.is_empty() || names.iter().any(|name| name == "logStatusWarning");
        Ok(())
    });
    if status == Status::Ok {
        choose_warnings(instance, warnings);
    }
    status
}

/// Says how the run starts.
#[unsafe(no_mangle)]
pub extern "C" fn fmi3EnterInitializationMode(
    instance: Handle,
    has_tolerance: bool,
    tolerance: f64,
    start: f64,
    has_stop: bool,
    stop: f64,
) -> Status {
    with(instance, |own| {
        own.enter_initialization_mode(Initialization {
            tolerance: has_tolerance.then_some(tolerance),
            start,
            stop: has_stop.then_some(stop),
        })
    })
}

/// Finds a consistent start.
#[unsafe(no_mangle)]
pub extern "C" fn fmi3ExitInitializationMode(instance: Handle) -> Status {
    with(instance, Instance::exit_initialization_mode)
}

/// Ends the run.
#[unsafe(no_mangle)]
pub extern "C" fn fmi3Terminate(instance: Handle) -> Status {
    with(instance, Instance::terminate)
}

/// Returns to the state after the instantiation.
#[unsafe(no_mangle)]
pub extern "C" fn fmi3Reset(instance: Handle) -> Status {
    with(instance, |own| {
        own.reset();
        Ok(())
    })
}
