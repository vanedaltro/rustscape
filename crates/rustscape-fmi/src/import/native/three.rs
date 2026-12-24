//! Instances of FMI 3.0.

#![allow(unsafe_code, reason = "calls the functions of a unit")]
#![deny(unsafe_op_in_unsafe_fn, clippy::undocumented_unsafe_blocks)]

use std::collections::HashMap;
use std::ffi::{CString, c_char, c_int, c_void};
use std::sync::Arc;

use super::library::{Loaded, Only};
use super::log::{self, Log};
use super::{Native, Outcome, Setup, Slot, Trouble, Update, check, runs, whole};
use crate::import::Kind;
use crate::import::document::Type;

type Pointer = *mut c_void;
type Status = c_int;
/// A truth value that a unit writes. It can contain anything, so it is no
/// `bool` here.
type Truth = u8;

type Logger = unsafe extern "C" fn(*mut c_void, c_int, *const c_char, *const c_char);
type InstantiateExchange = unsafe extern "C" fn(
    *const c_char,
    *const c_char,
    *const c_char,
    bool,
    bool,
    *mut c_void,
    Logger,
) -> Pointer;
type InstantiateSimulation = unsafe extern "C" fn(
    *const c_char,
    *const c_char,
    *const c_char,
    bool,
    bool,
    bool,
    bool,
    *const u32,
    usize,
    *mut c_void,
    Logger,
    *const c_void,
) -> Pointer;
type Simple = unsafe extern "C" fn(Pointer) -> Status;
type Get<T> = unsafe extern "C" fn(Pointer, *const u32, usize, *mut T, usize) -> Status;
type Set<T> = unsafe extern "C" fn(Pointer, *const u32, usize, *const T, usize) -> Status;
type Read = unsafe extern "C" fn(Pointer, *mut f64, usize) -> Status;
type DoStep = unsafe extern "C" fn(
    Pointer,
    f64,
    f64,
    bool,
    *mut Truth,
    *mut Truth,
    *mut Truth,
    *mut f64,
) -> Status;
type UpdateDiscrete = unsafe extern "C" fn(
    Pointer,
    *mut Truth,
    *mut Truth,
    *mut Truth,
    *mut Truth,
    *mut Truth,
    *mut f64,
) -> Status;

/// The functions of a library that every instance needs.
struct Functions {
    free_instance: unsafe extern "C" fn(Pointer),
    debug: unsafe extern "C" fn(Pointer, bool, usize, *const *const c_char) -> Status,
    enter_initialization: unsafe extern "C" fn(Pointer, bool, f64, f64, bool, f64) -> Status,
    exit_initialization: Simple,
    terminate: Simple,
    exchange: Option<Exchange>,
    do_step: Option<DoStep>,
    saving: Option<Saving>,
}

struct Exchange {
    enter_event: Simple,
    update: UpdateDiscrete,
    enter_continuous: Simple,
    completed: unsafe extern "C" fn(Pointer, bool, *mut Truth, *mut Truth) -> Status,
    set_time: unsafe extern "C" fn(Pointer, f64) -> Status,
    set_states: unsafe extern "C" fn(Pointer, *const f64, usize) -> Status,
    get_states: Read,
    derivatives: Read,
    indicators: Read,
}

struct Saving {
    get: unsafe extern "C" fn(Pointer, *mut Pointer) -> Status,
    set: unsafe extern "C" fn(Pointer, Pointer) -> Status,
    free: unsafe extern "C" fn(Pointer, *mut Pointer) -> Status,
}

impl Functions {
    fn find(library: &Loaded, kind: Kind) -> Result<Self, String> {
        // SAFETY: the types are those that the standard gives for these names,
        // and the instance keeps the library loaded while it calls them.
        unsafe {
            let exchange = match kind {
                Kind::ModelExchange => Some(Exchange {
                    enter_event: library.function("fmi3EnterEventMode")?,
                    update: library.function("fmi3UpdateDiscreteStates")?,
                    enter_continuous: library.function("fmi3EnterContinuousTimeMode")?,
                    completed: library.function("fmi3CompletedIntegratorStep")?,
                    set_time: library.function("fmi3SetTime")?,
                    set_states: library.function("fmi3SetContinuousStates")?,
                    get_states: library.function("fmi3GetContinuousStates")?,
                    derivatives: library.function("fmi3GetContinuousStateDerivatives")?,
                    indicators: library.function("fmi3GetEventIndicators")?,
                }),
                Kind::CoSimulation => None,
            };
            let do_step = match kind {
                Kind::CoSimulation => Some(library.function("fmi3DoStep")?),
                Kind::ModelExchange => None,
            };
            // Units without these say so in their description.
            let saving = (|| {
                Ok::<_, String>(Saving {
                    get: library.function("fmi3GetFMUState")?,
                    set: library.function("fmi3SetFMUState")?,
                    free: library.function("fmi3FreeFMUState")?,
                })
            })();
            Ok(Self {
                free_instance: library.function("fmi3FreeInstance")?,
                debug: library.function("fmi3SetDebugLogging")?,
                enter_initialization: library.function("fmi3EnterInitializationMode")?,
                exit_initialization: library.function("fmi3ExitInitializationMode")?,
                terminate: library.function("fmi3Terminate")?,
                exchange,
                do_step,
                saving: saving.ok(),
            })
        }
    }
}

/// An instance of a unit.
pub struct Instance {
    functions: Functions,
    pointer: Pointer,
    /// Whether nothing may be called any more.
    dead: bool,
    /// Whether the initialization is over, so that the run must be ended.
    running: bool,
    saved: HashMap<u64, Pointer>,
    count: u64,
    log: Box<Log>,
    _only: Option<Only>,
    /// Must be the last to go.
    library: Arc<Loaded>,
}

// SAFETY: the standard lets a tool call an instance from any thread, as long as
// this happens one call after the other. Every function needs `&mut self`.
unsafe impl Send for Instance {}

fn text(value: &str) -> CString {
    CString::new(value.replace('\0', " ")).unwrap_or_default()
}

fn missing(what: &str) -> Trouble {
    Trouble::Broken(format!("its library has no functions {what}"))
}

/// Calls a macro with each integer type and the names of its functions.
macro_rules! integers {
    ($kind:expr, $each:ident) => {
        match $kind {
            Type::Int8 => $each!(i8, "Int8"),
            Type::UInt8 => $each!(u8, "UInt8"),
            Type::Int16 => $each!(i16, "Int16"),
            Type::UInt16 => $each!(u16, "UInt16"),
            Type::Int32 => $each!(i32, "Int32"),
            Type::UInt32 => $each!(u32, "UInt32"),
            Type::Int64 => $each!(i64, "Int64"),
            Type::UInt64 => $each!(u64, "UInt64"),
            _ => return Err(missing("for variables of this type")),
        }
    };
}

impl Instance {
    pub fn new(setup: &Setup, library: &Arc<Loaded>) -> Outcome<Self> {
        let only = setup.once_per_process.then(|| library.take()).transpose();
        let only = only.map_err(Trouble::Broken)?;
        let functions = Functions::find(library, setup.kind).map_err(Trouble::Broken)?;
        let log = Box::new(Log::default());
        let place = setup.resources.to_string_lossy();
        let place = place.strip_prefix(r"\\?\").unwrap_or(&place);
        let place = format!("{place}{}", std::path::MAIN_SEPARATOR);
        let (name, token, place) = (text(&setup.name), text(&setup.token), text(&place));
        let (function, pointer) = match setup.kind {
            Kind::ModelExchange => {
                let function = "fmi3InstantiateModelExchange";
                // SAFETY: the type is that of the standard. The texts live
                // during the call, and the log as long as the instance.
                let pointer = unsafe {
                    let instantiate: InstantiateExchange =
                        library.function(function).map_err(Trouble::Broken)?;
                    let (name, token, place) = (name.as_ptr(), token.as_ptr(), place.as_ptr());
                    instantiate(name, token, place, false, false, log.address(), log::three)
                };
                (function, pointer)
            }
            Kind::CoSimulation => {
                let function = "fmi3InstantiateCoSimulation";
                // SAFETY: as above. The unit handles events itself and gets no
                // function for values within a step.
                let pointer = unsafe {
                    let instantiate: InstantiateSimulation =
                        library.function(function).map_err(Trouble::Broken)?;
                    instantiate(
                        name.as_ptr(),
                        token.as_ptr(),
                        place.as_ptr(),
                        false,
                        false,
                        false,
                        false,
                        std::ptr::null(),
                        0,
                        log.address(),
                        log::three,
                        std::ptr::null(),
                    )
                };
                (function, pointer)
            }
        };
        if pointer.is_null() {
            let messages = log.take().join("; ");
            let more = if messages.is_empty() { String::new() } else { format!(": {messages}") };
            return Err(Trouble::Broken(format!("`{function}` made no instance{more}")));
        }
        let mut own = Self {
            functions,
            pointer,
            dead: false,
            running: false,
            saved: HashMap::new(),
            count: 0,
            log,
            _only: only,
            library: Arc::clone(library),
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
        let _ = self.call("fmi3SetDebugLogging", |own, pointer| {
            // SAFETY: the list and its texts live during the call.
            unsafe { (own.debug)(pointer, true, pointers.len(), pointers.as_ptr()) }
        });
    }

    /// Calls a function, unless the instance is dead.
    fn call(
        &mut self,
        name: &str,
        function: impl FnOnce(&Functions, Pointer) -> Status,
    ) -> Outcome<()> {
        if self.dead {
            return Err(Trouble::Broken("the unit failed before".to_owned()));
        }
        let status = function(&self.functions, self.pointer);
        self.dead = status == 4;
        // After an error, the instance can only be freed.
        self.running &= !matches!(status, 3 | 4);
        check(status, name, &self.log)
    }

    /// Like `call` for functions of Model Exchange.
    fn exchange(
        &mut self,
        name: &str,
        function: impl FnOnce(&Exchange, Pointer) -> Status,
    ) -> Outcome<()> {
        if self.functions.exchange.is_none() {
            return Err(missing("for Model Exchange"));
        }
        self.call(name, |own, pointer| {
            own.exchange.as_ref().map_or(3, |own| function(own, pointer))
        })
    }

    /// Calls `fmi3Set...` for a type.
    ///
    /// # Safety
    ///
    /// `T` must be the type in the name of the function.
    unsafe fn set_as<T>(&mut self, kind: &str, list: &[u32], values: &[T]) -> Outcome<()> {
        let name = format!("fmi3Set{kind}");
        // SAFETY: the caller chose the type that belongs to the name.
        let function: Set<T> = unsafe { self.library.function(&name) }.map_err(Trouble::Broken)?;
        self.call(&name, |_, pointer| {
            // SAFETY: both lists have the stated lengths.
            unsafe { function(pointer, list.as_ptr(), list.len(), values.as_ptr(), values.len()) }
        })
    }

    /// Calls `fmi3Get...` for a type.
    ///
    /// # Safety
    ///
    /// `T` must be the type in the name of the function, and every pattern of
    /// bits a value of it.
    unsafe fn get_as<T>(&mut self, kind: &str, list: &[u32], values: &mut [T]) -> Outcome<()> {
        let name = format!("fmi3Get{kind}");
        // SAFETY: the caller chose the type that belongs to the name.
        let function: Get<T> = unsafe { self.library.function(&name) }.map_err(Trouble::Broken)?;
        self.call(&name, |_, pointer| {
            // SAFETY: both lists have the stated lengths.
            unsafe {
                function(pointer, list.as_ptr(), list.len(), values.as_mut_ptr(), values.len())
            }
        })
    }

    fn saving(&self) -> Outcome<&Saving> {
        self.functions.saving.as_ref().ok_or_else(|| missing("to save its state"))
    }

    fn state(&self, saved: u64) -> Outcome<Pointer> {
        let known = self.saved.get(&saved).copied();
        known.ok_or_else(|| Trouble::Broken("this state was not saved".to_owned()))
    }

    fn keep(&mut self, state: Pointer) -> u64 {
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
            match kind {
                // SAFETY: the type belongs to the name, here and below.
                Type::Float64 => unsafe { self.set_as("Float64", &list, values)? },
                Type::Float32 => {
                    #[allow(clippy::cast_possible_truncation, reason = "it has fewer digits")]
                    let values: Vec<f32> = values.iter().map(|value| *value as f32).collect();
                    // SAFETY: as above.
                    unsafe { self.set_as("Float32", &list, &values)? };
                }
                Type::Boolean => {
                    let values: Vec<bool> = values.iter().map(|value| *value >= 0.5).collect();
                    // SAFETY: as above.
                    unsafe { self.set_as("Boolean", &list, &values)? };
                }
                _ => {
                    let owners =
                        slots.iter().flat_map(|slot| std::iter::repeat_n(slot, slot.count));
                    let numbers = owners.zip(values).map(|(slot, value)| whole(slot, *value));
                    let numbers = numbers.collect::<Outcome<Vec<f64>>>()?;
                    macro_rules! each {
                        ($type:ty, $name:literal) => {{
                            #[allow(
                                clippy::cast_possible_truncation,
                                clippy::cast_sign_loss,
                                reason = "the range was checked"
                            )]
                            let values: Vec<$type> =
                                numbers.iter().map(|value| *value as $type).collect();
                            // SAFETY: as above.
                            unsafe { self.set_as($name, &list, &values)? }
                        }};
                    }
                    integers!(kind, each);
                }
            }
        }
        Ok(())
    }

    fn get(&mut self, slots: &[Slot], values: &mut [f64]) -> Outcome<()> {
        for (kind, slots, places) in runs(slots) {
            let list: Vec<u32> = slots.iter().map(|slot| slot.reference).collect();
            let values = &mut values[places];
            match kind {
                // SAFETY: the type belongs to the name, here and below.
                Type::Float64 => unsafe { self.get_as("Float64", &list, values)? },
                Type::Float32 => {
                    let mut own = vec![0.0_f32; values.len()];
                    // SAFETY: as above.
                    unsafe { self.get_as("Float32", &list, &mut own)? };
                    values.iter_mut().zip(own).for_each(|(value, own)| *value = f64::from(own));
                }
                Type::Boolean => {
                    let mut own: Vec<Truth> = vec![0; values.len()];
                    // SAFETY: a truth value of C has one byte, whose value need
                    // not be valid for this type.
                    unsafe { self.get_as("Boolean", &list, &mut own)? };
                    let truth = |own| f64::from(u8::from(own != 0));
                    values.iter_mut().zip(own).for_each(|(value, own)| *value = truth(own));
                }
                _ => {
                    macro_rules! each {
                        ($type:ty, $name:literal) => {{
                            let mut own: Vec<$type> = vec![0; values.len()];
                            // SAFETY: as above.
                            unsafe { self.get_as($name, &list, &mut own)? };
                            #[allow(
                                clippy::cast_precision_loss,
                                clippy::cast_lossless,
                                reason = "equations have no larger numbers"
                            )]
                            values.iter_mut().zip(own).for_each(|(value, own)| *value = own as f64);
                        }};
                    }
                    integers!(kind, each);
                }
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
        self.call("fmi3EnterInitializationMode", |own, pointer| {
            let end = stop.unwrap_or(0.0);
            // SAFETY: only numbers are passed.
            unsafe {
                (own.enter_initialization)(pointer, true, tolerance, time, stop.is_some(), end)
            }
        })
    }

    fn exit_initialization(&mut self) -> Outcome<()> {
        self.call("fmi3ExitInitializationMode", |own, pointer| {
            // SAFETY: the instance exists.
            unsafe { (own.exit_initialization)(pointer) }
        })?;
        self.running = true;
        Ok(())
    }

    fn enter_event_mode(&mut self) -> Outcome<()> {
        // SAFETY: the instance exists.
        self.exchange("fmi3EnterEventMode", |own, pointer| unsafe { (own.enter_event)(pointer) })
    }

    fn update_discrete(&mut self) -> Outcome<Update> {
        let [mut again, mut terminate, mut nominals, mut states, mut defined]: [Truth; 5] = [0; 5];
        let mut next = 0.0;
        self.exchange("fmi3UpdateDiscreteStates", |own, pointer| {
            // SAFETY: all results live during the call.
            unsafe {
                (own.update)(
                    pointer,
                    &raw mut again,
                    &raw mut terminate,
                    &raw mut nominals,
                    &raw mut states,
                    &raw mut defined,
                    &raw mut next,
                )
            }
        })?;
        Ok(Update {
            again: again != 0,
            terminate: terminate != 0,
            states_changed: states != 0,
            next: (defined != 0).then_some(next),
        })
    }

    fn enter_continuous_mode(&mut self) -> Outcome<()> {
        // SAFETY: the instance exists.
        self.exchange("fmi3EnterContinuousTimeMode", |own, pointer| unsafe {
            (own.enter_continuous)(pointer)
        })
    }

    fn set_time(&mut self, time: f64) -> Outcome<()> {
        // SAFETY: only a number is passed.
        self.exchange("fmi3SetTime", |own, pointer| unsafe { (own.set_time)(pointer, time) })
    }

    fn set_states(&mut self, values: &[f64]) -> Outcome<()> {
        self.exchange("fmi3SetContinuousStates", |own, pointer| {
            // SAFETY: the list has the stated length.
            unsafe { (own.set_states)(pointer, values.as_ptr(), values.len()) }
        })
    }

    fn states(&mut self, values: &mut [f64]) -> Outcome<()> {
        self.exchange("fmi3GetContinuousStates", |own, pointer| {
            // SAFETY: as above.
            unsafe { (own.get_states)(pointer, values.as_mut_ptr(), values.len()) }
        })
    }

    fn derivatives(&mut self, values: &mut [f64]) -> Outcome<()> {
        self.exchange("fmi3GetContinuousStateDerivatives", |own, pointer| {
            // SAFETY: as above.
            unsafe { (own.derivatives)(pointer, values.as_mut_ptr(), values.len()) }
        })
    }

    fn indicators(&mut self, values: &mut [f64]) -> Outcome<()> {
        self.exchange("fmi3GetEventIndicators", |own, pointer| {
            // SAFETY: as above.
            unsafe { (own.indicators)(pointer, values.as_mut_ptr(), values.len()) }
        })
    }

    fn completed_step(&mut self) -> Outcome<(bool, bool)> {
        let (mut event, mut terminate): (Truth, Truth) = (0, 0);
        self.exchange("fmi3CompletedIntegratorStep", |own, pointer| {
            // SAFETY: both results live during the call. An earlier state may be
            // restored later, so the first value is false.
            unsafe { (own.completed)(pointer, false, &raw mut event, &raw mut terminate) }
        })?;
        Ok((event != 0, terminate != 0))
    }

    fn do_step(&mut self, time: f64, step: f64) -> Outcome<bool> {
        let Some(function) = self.functions.do_step else {
            return Err(missing("for Co-Simulation"));
        };
        let [mut event, mut terminate, mut early]: [Truth; 3] = [0; 3];
        let mut reached = time;
        self.call("fmi3DoStep", |_, pointer| {
            // SAFETY: all results live during the call.
            unsafe {
                function(
                    pointer,
                    time,
                    step,
                    false,
                    &raw mut event,
                    &raw mut terminate,
                    &raw mut early,
                    &raw mut reached,
                )
            }
        })?;
        if early != 0 && terminate == 0 {
            let text = "`fmi3DoStep` returned early, which it may not";
            return Err(Trouble::Broken(text.to_owned()));
        }
        Ok(terminate != 0)
    }

    fn save(&mut self) -> Outcome<u64> {
        let function = self.saving()?.get;
        let mut state = std::ptr::null_mut();
        // SAFETY: a null pointer asks for a new state.
        self.call("fmi3GetFMUState", |_, pointer| unsafe { function(pointer, &raw mut state) })?;
        Ok(self.keep(state))
    }

    fn load(&mut self, saved: u64) -> Outcome<()> {
        let (function, state) = (self.saving()?.set, self.state(saved)?);
        // SAFETY: the state came from this instance and was not freed.
        self.call("fmi3SetFMUState", |_, pointer| unsafe { function(pointer, state) })
    }

    fn free(&mut self, saved: u64) {
        let Some(mut state) = self.saved.remove(&saved) else { return };
        let Ok(function) = self.saving().map(|own| own.free) else { return };
        // SAFETY: as above, and nobody can name the state any more.
        let _ = self
            .call("fmi3FreeFMUState", |_, pointer| unsafe { function(pointer, &raw mut state) });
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
            let _ = self.call("fmi3Terminate", |own, pointer| unsafe { (own.terminate)(pointer) });
        }
        if !self.dead {
            // SAFETY: nobody uses the instance afterwards.
            unsafe { (self.functions.free_instance)(self.pointer) };
        }
    }
}
