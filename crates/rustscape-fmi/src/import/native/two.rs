//! Instances of FMI 2.0.

#![allow(unsafe_code, reason = "calls the functions of a unit")]
#![deny(unsafe_op_in_unsafe_fn, clippy::undocumented_unsafe_blocks)]

use std::collections::HashMap;
use std::ffi::{CString, c_char, c_int, c_void};
use std::fmt::Write;
use std::path::Path;
use std::sync::Arc;

use super::library::{Loaded, Only};
use super::log::{self, Log};
use super::{Native, Outcome, Setup, Slot, Trouble, Update, check, runs, whole};
use crate::import::Kind;
use crate::import::document::Type;

type Component = *mut c_void;
type Saved = *mut c_void;
type Status = c_int;

/// `fmi2CallbackFunctions`.
#[repr(C)]
struct Callbacks {
    logger: unsafe extern "C" fn(*mut c_void, *const c_char, c_int, *const c_char, *const c_char),
    allocate: unsafe extern "C" fn(usize, usize) -> *mut c_void,
    free: unsafe extern "C" fn(*mut c_void),
    /// Null, because steps must be complete when the function returns.
    finished: *const c_void,
    environment: *mut c_void,
}

unsafe extern "C" {
    fn calloc(count: usize, size: usize) -> *mut c_void;
    fn free(memory: *mut c_void);
}

/// `fmi2EventInfo`.
#[repr(C)]
#[derive(Default)]
struct EventInfo {
    again: c_int,
    terminate: c_int,
    nominals_changed: c_int,
    states_changed: c_int,
    next_defined: c_int,
    next: f64,
}

type Instantiate = unsafe extern "C" fn(
    *const c_char,
    c_int,
    *const c_char,
    *const c_char,
    *const Callbacks,
    c_int,
    c_int,
) -> Component;
type Simple = unsafe extern "C" fn(Component) -> Status;
type Get<T> = unsafe extern "C" fn(Component, *const u32, usize, *mut T) -> Status;
type Set<T> = unsafe extern "C" fn(Component, *const u32, usize, *const T) -> Status;
type Read = unsafe extern "C" fn(Component, *mut f64, usize) -> Status;
type SetupExperiment = unsafe extern "C" fn(Component, c_int, f64, f64, c_int, f64) -> Status;

/// The functions of a library.
struct Functions {
    free_instance: unsafe extern "C" fn(Component),
    debug: unsafe extern "C" fn(Component, c_int, usize, *const *const c_char) -> Status,
    setup: SetupExperiment,
    enter_initialization: Simple,
    exit_initialization: Simple,
    terminate: Simple,
    get_real: Get<f64>,
    get_integer: Get<c_int>,
    get_boolean: Get<c_int>,
    set_real: Set<f64>,
    set_integer: Set<c_int>,
    set_boolean: Set<c_int>,
    exchange: Option<Exchange>,
    do_step: Option<unsafe extern "C" fn(Component, f64, f64, c_int) -> Status>,
    boolean_status: Option<unsafe extern "C" fn(Component, c_int, *mut c_int) -> Status>,
    saving: Option<Saving>,
}

struct Exchange {
    enter_event: Simple,
    update: unsafe extern "C" fn(Component, *mut EventInfo) -> Status,
    enter_continuous: Simple,
    completed: unsafe extern "C" fn(Component, c_int, *mut c_int, *mut c_int) -> Status,
    set_time: unsafe extern "C" fn(Component, f64) -> Status,
    set_states: unsafe extern "C" fn(Component, *const f64, usize) -> Status,
    get_states: Read,
    derivatives: Read,
    indicators: Read,
}

struct Saving {
    get: unsafe extern "C" fn(Component, *mut Saved) -> Status,
    set: unsafe extern "C" fn(Component, Saved) -> Status,
    free: unsafe extern "C" fn(Component, *mut Saved) -> Status,
}

impl Functions {
    fn find(library: &Loaded, kind: Kind) -> Result<Self, String> {
        // SAFETY: the types are those that the standard gives for these names,
        // and the instance keeps the library loaded while it calls them.
        unsafe {
            let exchange = match kind {
                Kind::ModelExchange => Some(Exchange {
                    enter_event: library.function("fmi2EnterEventMode")?,
                    update: library.function("fmi2NewDiscreteStates")?,
                    enter_continuous: library.function("fmi2EnterContinuousTimeMode")?,
                    completed: library.function("fmi2CompletedIntegratorStep")?,
                    set_time: library.function("fmi2SetTime")?,
                    set_states: library.function("fmi2SetContinuousStates")?,
                    get_states: library.function("fmi2GetContinuousStates")?,
                    derivatives: library.function("fmi2GetDerivatives")?,
                    indicators: library.function("fmi2GetEventIndicators")?,
                }),
                Kind::CoSimulation => None,
            };
            let do_step = match kind {
                Kind::CoSimulation => Some(library.function("fmi2DoStep")?),
                Kind::ModelExchange => None,
            };
            // Units without these say so in their description.
            let saving = (|| {
                Ok::<_, String>(Saving {
                    get: library.function("fmi2GetFMUstate")?,
                    set: library.function("fmi2SetFMUstate")?,
                    free: library.function("fmi2FreeFMUstate")?,
                })
            })();
            Ok(Self {
                free_instance: library.function("fmi2FreeInstance")?,
                debug: library.function("fmi2SetDebugLogging")?,
                setup: library.function("fmi2SetupExperiment")?,
                enter_initialization: library.function("fmi2EnterInitializationMode")?,
                exit_initialization: library.function("fmi2ExitInitializationMode")?,
                terminate: library.function("fmi2Terminate")?,
                get_real: library.function("fmi2GetReal")?,
                get_integer: library.function("fmi2GetInteger")?,
                get_boolean: library.function("fmi2GetBoolean")?,
                set_real: library.function("fmi2SetReal")?,
                set_integer: library.function("fmi2SetInteger")?,
                set_boolean: library.function("fmi2SetBoolean")?,
                exchange,
                do_step,
                boolean_status: library.function("fmi2GetBooleanStatus").ok(),
                saving: saving.ok(),
            })
        }
    }
}

/// An instance of a unit.
pub struct Instance {
    functions: Functions,
    component: Component,
    /// Whether nothing may be called any more.
    dead: bool,
    /// Whether the initialization is over, so that the run must be ended.
    running: bool,
    saved: HashMap<u64, Saved>,
    count: u64,
    log: Box<Log>,
    /// The unit may keep the address.
    _callbacks: Box<Callbacks>,
    _only: Option<Only>,
    /// Must be the last to go.
    _library: Arc<Loaded>,
}

// SAFETY: the standard lets a tool call an instance from any thread, as long as
// this happens one call after the other. Every function needs `&mut self`.
unsafe impl Send for Instance {}

/// A path as `file://` URI.
fn uri(path: &Path) -> String {
    let text = path.to_string_lossy();
    // On Windows, a path that was made canonical begins with these characters.
    let text = text.strip_prefix(r"\\?\").unwrap_or(&text).replace('\\', "/");
    let mut uri = "file://".to_owned();
    if !text.starts_with('/') {
        uri.push('/');
    }
    for byte in text.bytes() {
        match byte {
            b'a'..=b'z' | b'A'..=b'Z' | b'0'..=b'9' | b'/' | b':' | b'.' | b'-' | b'_' | b'~' => {
                uri.push(char::from(byte));
            }
            _ => {
                let _ = write!(uri, "%{byte:02X}");
            }
        }
    }
    uri
}

fn text(value: &str) -> CString {
    CString::new(value.replace('\0', " ")).unwrap_or_default()
}

fn missing(what: &str) -> Trouble {
    Trouble::Broken(format!("its library has no functions {what}"))
}

impl Instance {
    pub fn new(setup: &Setup, library: &Arc<Loaded>) -> Outcome<Self> {
        let only = setup.once_per_process.then(|| library.take()).transpose();
        let only = only.map_err(Trouble::Broken)?;
        let functions = Functions::find(library, setup.kind).map_err(Trouble::Broken)?;
        // SAFETY: the type is that of the standard.
        let instantiate: Instantiate =
            unsafe { library.function("fmi2Instantiate") }.map_err(Trouble::Broken)?;
        let log = Box::new(Log::default());
        let callbacks = Box::new(Callbacks {
            logger: log::two,
            allocate: calloc,
            free,
            finished: std::ptr::null(),
            environment: log.address(),
        });
        let (name, token, place) =
            (text(&setup.name), text(&setup.token), text(&uri(&setup.resources)));
        let kind = match setup.kind {
            Kind::ModelExchange => 0,
            Kind::CoSimulation => 1,
        };
        // SAFETY: the texts live during the call, and the callbacks and the log
        // as long as the instance.
        let component = unsafe {
            let (name, token, place) = (name.as_ptr(), token.as_ptr(), place.as_ptr());
            instantiate(name, kind, token, place, &raw const *callbacks, 0, 0)
        };
        if component.is_null() {
            let messages = log.take().join("; ");
            let more = if messages.is_empty() { String::new() } else { format!(": {messages}") };
            return Err(Trouble::Broken(format!("`fmi2Instantiate` made no instance{more}")));
        }
        let mut own = Self {
            functions,
            component,
            dead: false,
            running: false,
            saved: HashMap::new(),
            count: 0,
            log,
            _callbacks: callbacks,
            _only: only,
            _library: Arc::clone(library),
        };
        own.ask_for_errors(&setup.categories);
        Ok(own)
    }

    /// Asks for messages about errors. They are only for people, so it does not
    /// matter if this fails.
    fn ask_for_errors(&mut self, categories: &[String]) {
        if categories.is_empty() {
            return;
        }
        let names: Vec<CString> = categories.iter().map(|name| text(name)).collect();
        let pointers: Vec<*const c_char> = names.iter().map(|name| name.as_ptr()).collect();
        let _ = self.call("fmi2SetDebugLogging", |own, component| {
            // SAFETY: the list and its texts live during the call.
            unsafe { (own.debug)(component, 1, pointers.len(), pointers.as_ptr()) }
        });
    }

    /// Calls a function, unless the instance is dead.
    fn call(
        &mut self,
        name: &str,
        function: impl FnOnce(&Functions, Component) -> Status,
    ) -> Outcome<()> {
        if self.dead {
            return Err(Trouble::Broken("the unit failed before".to_owned()));
        }
        let status = function(&self.functions, self.component);
        self.dead = status == 4;
        // After an error, the instance can only be freed.
        self.running &= !matches!(status, 3 | 4);
        check(status, name, &self.log)
    }

    /// Like `call` for functions of Model Exchange.
    fn exchange(
        &mut self,
        name: &str,
        function: impl FnOnce(&Exchange, Component) -> Status,
    ) -> Outcome<()> {
        if self.functions.exchange.is_none() {
            return Err(missing("for Model Exchange"));
        }
        self.call(name, |own, component| {
            own.exchange.as_ref().map_or(3, |own| function(own, component))
        })
    }

    fn saving(&self) -> Outcome<&Saving> {
        self.functions.saving.as_ref().ok_or_else(|| missing("to save its state"))
    }

    fn state(&self, saved: u64) -> Outcome<Saved> {
        let known = self.saved.get(&saved).copied();
        known.ok_or_else(|| Trouble::Broken("this state was not saved".to_owned()))
    }

    fn keep(&mut self, state: Saved) -> u64 {
        self.count += 1;
        self.saved.insert(self.count, state);
        self.count
    }
}

impl Native for Instance {
    fn set(&mut self, slots: &[Slot], values: &[f64]) -> Outcome<()> {
        for (kind, slots, places) in runs(slots) {
            let list: Vec<u32> = slots.iter().map(|slot| slot.reference).collect();
            let values = &values[places];
            if kind.is_real() {
                self.call("fmi2SetReal", |own, component| {
                    // SAFETY: both lists have the stated length, because
                    // variables of FMI 2.0 have one value each.
                    unsafe { (own.set_real)(component, list.as_ptr(), list.len(), values.as_ptr()) }
                })?;
                continue;
            }
            let numbers = slots.iter().zip(values).map(|(slot, value)| match kind {
                Type::Boolean => Ok(c_int::from(*value >= 0.5)),
                #[allow(clippy::cast_possible_truncation, reason = "the range was checked")]
                _ => whole(slot, *value).map(|value| value as c_int),
            });
            let numbers = numbers.collect::<Outcome<Vec<c_int>>>()?;
            let (name, boolean) = match kind {
                Type::Boolean => ("fmi2SetBoolean", true),
                _ => ("fmi2SetInteger", false),
            };
            self.call(name, |own, component| {
                let function = if boolean { own.set_boolean } else { own.set_integer };
                // SAFETY: as above.
                unsafe { function(component, list.as_ptr(), list.len(), numbers.as_ptr()) }
            })?;
        }
        Ok(())
    }

    fn get(&mut self, slots: &[Slot], values: &mut [f64]) -> Outcome<()> {
        for (kind, slots, places) in runs(slots) {
            let list: Vec<u32> = slots.iter().map(|slot| slot.reference).collect();
            let values = &mut values[places];
            if kind.is_real() {
                self.call("fmi2GetReal", |own, component| {
                    // SAFETY: both lists have the stated length.
                    unsafe {
                        (own.get_real)(component, list.as_ptr(), list.len(), values.as_mut_ptr())
                    }
                })?;
                continue;
            }
            let mut numbers: Vec<c_int> = vec![0; list.len()];
            let (name, boolean) = match kind {
                Type::Boolean => ("fmi2GetBoolean", true),
                _ => ("fmi2GetInteger", false),
            };
            self.call(name, |own, component| {
                let function = if boolean { own.get_boolean } else { own.get_integer };
                // SAFETY: as above.
                unsafe { function(component, list.as_ptr(), list.len(), numbers.as_mut_ptr()) }
            })?;
            for (value, number) in values.iter_mut().zip(numbers) {
                *value = if boolean { f64::from(u8::from(number != 0)) } else { f64::from(number) };
            }
        }
        Ok(())
    }

    fn enter_initialization(
        &mut self,
        time: f64,
        stop: Option<f64>,
        tolerance: f64,
    ) -> Outcome<()> {
        let (known, end) = (c_int::from(stop.is_some()), stop.unwrap_or(0.0));
        self.call("fmi2SetupExperiment", |own, component| {
            // SAFETY: only numbers are passed.
            unsafe { (own.setup)(component, 1, tolerance, time, known, end) }
        })?;
        self.call("fmi2EnterInitializationMode", |own, component| {
            // SAFETY: the instance exists.
            unsafe { (own.enter_initialization)(component) }
        })
    }

    fn exit_initialization(&mut self) -> Outcome<()> {
        self.call("fmi2ExitInitializationMode", |own, component| {
            // SAFETY: the instance exists.
            unsafe { (own.exit_initialization)(component) }
        })?;
        self.running = true;
        Ok(())
    }

    fn enter_event_mode(&mut self) -> Outcome<()> {
        // SAFETY: the instance exists.
        self.exchange("fmi2EnterEventMode", |own, component| unsafe {
            (own.enter_event)(component)
        })
    }

    fn update_discrete(&mut self) -> Outcome<Update> {
        let mut info = EventInfo::default();
        self.exchange("fmi2NewDiscreteStates", |own, component| {
            // SAFETY: the structure has the layout of the standard.
            unsafe { (own.update)(component, &raw mut info) }
        })?;
        Ok(Update {
            again: info.again != 0,
            terminate: info.terminate != 0,
            states_changed: info.states_changed != 0,
            next: (info.next_defined != 0).then_some(info.next),
        })
    }

    fn enter_continuous_mode(&mut self) -> Outcome<()> {
        // SAFETY: the instance exists.
        self.exchange("fmi2EnterContinuousTimeMode", |own, component| unsafe {
            (own.enter_continuous)(component)
        })
    }

    fn set_time(&mut self, time: f64) -> Outcome<()> {
        // SAFETY: only a number is passed.
        self.exchange("fmi2SetTime", |own, component| unsafe { (own.set_time)(component, time) })
    }

    fn set_states(&mut self, values: &[f64]) -> Outcome<()> {
        self.exchange("fmi2SetContinuousStates", |own, component| {
            // SAFETY: the list has the stated length.
            unsafe { (own.set_states)(component, values.as_ptr(), values.len()) }
        })
    }

    fn states(&mut self, values: &mut [f64]) -> Outcome<()> {
        self.exchange("fmi2GetContinuousStates", |own, component| {
            // SAFETY: as above.
            unsafe { (own.get_states)(component, values.as_mut_ptr(), values.len()) }
        })
    }

    fn derivatives(&mut self, values: &mut [f64]) -> Outcome<()> {
        self.exchange("fmi2GetDerivatives", |own, component| {
            // SAFETY: as above.
            unsafe { (own.derivatives)(component, values.as_mut_ptr(), values.len()) }
        })
    }

    fn indicators(&mut self, values: &mut [f64]) -> Outcome<()> {
        self.exchange("fmi2GetEventIndicators", |own, component| {
            // SAFETY: as above.
            unsafe { (own.indicators)(component, values.as_mut_ptr(), values.len()) }
        })
    }

    fn completed_step(&mut self) -> Outcome<(bool, bool)> {
        let (mut event, mut terminate) = (0, 0);
        self.exchange("fmi2CompletedIntegratorStep", |own, component| {
            // SAFETY: both results live during the call. An earlier state may be
            // restored later, so the first number is false.
            unsafe { (own.completed)(component, 0, &raw mut event, &raw mut terminate) }
        })?;
        Ok((event != 0, terminate != 0))
    }

    fn do_step(&mut self, time: f64, step: f64) -> Outcome<bool> {
        if self.functions.do_step.is_none() {
            return Err(missing("for Co-Simulation"));
        }
        let result = self.call("fmi2DoStep", |own, component| {
            // SAFETY: only numbers are passed.
            own.do_step.map_or(3, |function| unsafe { function(component, time, step, 0) })
        });
        let Err(Trouble::Discard(reason)) = result else { return result.map(|()| false) };
        // A unit that wants to end says so like this. 3 is `fmi2Terminated`.
        let mut terminated = 0;
        let asked = self.call("fmi2GetBooleanStatus", |own, component| {
            // SAFETY: the result lives during the call.
            own.boolean_status
                .map_or(3, |function| unsafe { function(component, 3, &raw mut terminated) })
        });
        if asked.is_ok() && terminated != 0 { Ok(true) } else { Err(Trouble::Discard(reason)) }
    }

    fn save(&mut self) -> Outcome<u64> {
        let function = self.saving()?.get;
        let mut state = std::ptr::null_mut();
        // SAFETY: a null pointer asks for a new state.
        self.call("fmi2GetFMUstate", |_, component| unsafe {
            function(component, &raw mut state)
        })?;
        Ok(self.keep(state))
    }

    fn load(&mut self, saved: u64) -> Outcome<()> {
        let (function, state) = (self.saving()?.set, self.state(saved)?);
        // SAFETY: the state came from this instance and was not freed.
        self.call("fmi2SetFMUstate", |_, component| unsafe { function(component, state) })
    }

    fn free(&mut self, saved: u64) {
        let Some(mut state) = self.saved.remove(&saved) else { return };
        let Ok(function) = self.saving().map(|own| own.free) else { return };
        // SAFETY: as above, and nobody can name the state any more.
        let _ = self.call("fmi2FreeFMUstate", |_, component| unsafe {
            function(component, &raw mut state)
        });
    }
}

impl Drop for Instance {
    fn drop(&mut self) {
        let mut saved: Vec<u64> = self.saved.keys().copied().collect();
        saved.sort_unstable();
        for saved in saved {
            self.free(saved);
        }
        if self.running {
            // SAFETY: the instance exists.
            let _ =
                self.call("fmi2Terminate", |own, component| unsafe { (own.terminate)(component) });
        }
        if !self.dead {
            // SAFETY: nobody uses the instance afterwards.
            unsafe { (self.functions.free_instance)(self.component) };
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn paths_become_addresses() {
        assert_eq!(uri(Path::new("/tmp/a b/ü%")), "file:///tmp/a%20b/%C3%BC%25");
        assert_eq!(uri(Path::new(r"\\?\C:\units\a")), "file:///C:/units/a");
    }
}
