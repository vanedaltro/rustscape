//! Functions of the program.
//!
//! They return 0 if they succeeded. With any other number the run stops, and the
//! error that the caller of the run gets has this number. A function can attach
//! an object of its own to the error with `rustscape_callback_error`.
//!
//! A function must return normally: a C++ exception or `longjmp` must not leave
//! it. It must not use the simulation that calls it, which is refused, and must
//! depend on nothing but its arguments. `rustscape_simulation_sweep` and
//! `rustscape_simulation_sweep_with` call it from several threads at the same
//! time.

use std::cell::RefCell;
use std::ffi::c_void;
use std::ptr;
use std::sync::Arc;

use rustscape::HostError;
use rustscape::session::{HostFunction, InputFunction, Outcome};

use crate::foreign::{RecordIn, RecordOut, Text, Use};
use crate::optimise::rustscape_search_progress;
use crate::simulation::rustscape_simulation;
use crate::status::{call, invalid, rustscape_status};

/// Gives the value of an input, or its rate of change, at a time in seconds.
pub type rustscape_time_function =
    Option<unsafe extern "C" fn(user: *mut c_void, time: f64, result: *mut f64) -> i32>;

/// Computes a function that the equations of a model call, in SI units.
pub type rustscape_equation_function = Option<
    unsafe extern "C" fn(
        user: *mut c_void,
        arguments: *const f64,
        count: usize,
        result: *mut f64,
    ) -> i32,
>;

/// Is told how many samples of a study are finished, and how many there are.
/// The study stops if it returns something else than 0.
pub type rustscape_progress_function =
    Option<unsafe extern "C" fn(user: *mut c_void, finished: usize, count: usize) -> i32>;

/// Is told how far the search for the best design has come. The struct and its
/// numbers exist only during the call. With something else than 0 the search
/// ends and fails with the error of this function. To keep the best design so
/// far, cancel the search instead.
pub type rustscape_search_function = Option<
    unsafe extern "C" fn(user: *mut c_void, progress: *const rustscape_search_progress) -> i32,
>;

/// Computes `count` numbers from the simulation of a sample, which has not
/// started yet. The simulation belongs to the library and exists only during the
/// call; do not release it.
pub type rustscape_sample_function = Option<
    unsafe extern "C" fn(
        user: *mut c_void,
        simulation: Use<rustscape_simulation>,
        outputs: *mut f64,
        count: usize,
    ) -> i32,
>;

/// Frees something of the program.
pub type rustscape_release_function = Option<unsafe extern "C" fn(object: *mut c_void)>;

/// An object of the program that the library keeps, and frees when nothing needs
/// it any more.
#[derive(Debug)]
struct Owned {
    pointer: *mut c_void,
    release: rustscape_release_function,
}

// SAFETY: the library never uses the pointer itself. It only gives it to
// functions of the program, and the header says that they are called from
// several threads.
unsafe impl Send for Owned {}
// SAFETY: as above.
unsafe impl Sync for Owned {}

impl Drop for Owned {
    fn drop(&mut self) {
        if let Some(release) = self.release {
            // SAFETY: the program supplied both together for this purpose, and
            // this happens once.
            unsafe { release(self.pointer) }
        }
    }
}

/// How a function of the program failed.
#[derive(Debug)]
pub struct Raised {
    /// What it returned.
    pub status: i32,
    object: Option<Owned>,
}

impl Raised {
    /// What the program attached, or null.
    pub fn value(&self) -> *mut c_void {
        self.object.as_ref().map_or(ptr::null_mut(), |own| own.pointer)
    }
}

thread_local! {
    /// What a running function of the program says about its failure.
    static PENDING: RefCell<Option<(String, Owned)>> = const { RefCell::new(None) };
}

fn swap_pending(new: Option<(String, Owned)>) -> Option<(String, Owned)> {
    PENDING.try_with(|pending| pending.replace(new)).ok().flatten()
}

/// Calls a function of the program and reads its result.
fn ask(body: impl FnOnce(*mut f64) -> i32) -> Result<f64, HostError> {
    let mut result = f64::NAN;
    judge(|| body(&raw mut result))?;
    Ok(result)
}

/// Calls a function of the program, which says whether it succeeded.
fn judge(body: impl FnOnce() -> i32) -> Result<(), HostError> {
    drop(swap_pending(None));
    let status = body();
    let pending = swap_pending(None);
    if status == 0 {
        return Ok(());
    }
    let (message, object) = match pending {
        Some((message, object)) => (message, Some(object)),
        None => (format!("a function of the program returned {status}"), None),
    };
    Err(HostError::new(message, Raised { status, object }))
}

/// Says why a function of the program fails. Call it in this function just
/// before returning a number other than 0.
///
/// `message` becomes part of the error; null is allowed. `object` is anything of
/// the program, such as an exception; `rustscape_error_get` gives it back. The
/// library calls `release` with it once, when nothing needs the error any more,
/// or at once if this function fails. `release` can be null.
#[unsafe(no_mangle)]
pub extern "C" fn rustscape_callback_error(
    message: Text,
    object: *mut c_void,
    release: rustscape_release_function,
) -> rustscape_status {
    let object = Owned { pointer: object, release };
    call(move || {
        let text = message.optional("message")?.unwrap_or("a function of the program failed");
        drop(swap_pending(Some((text.to_owned(), object))));
        Ok(())
    })
}

/// A function that supplies an input. `rustscape_input_function_init` sets the
/// defaults.
#[repr(C)]
#[derive(Debug, Clone, Copy)]
pub struct rustscape_input_function {
    /// The size of this struct.
    pub size: usize,
    /// Gives the value.
    pub value: rustscape_time_function,
    /// Gives the rate of change for each second, or null. It is needed if the
    /// rate matters to the model and was declared as `supplied` when compiling.
    pub rate: rustscape_time_function,
    /// Is passed to both functions.
    pub user: *mut c_void,
    /// Is called with `user` once, when nothing needs the functions any more. It
    /// can be null.
    pub release: rustscape_release_function,
    /// Seconds between samples, or 0 for a hundredth of `stop`.
    pub every: f64,
    /// 1 if the solver can ask at any time, because the function is smooth;
    /// otherwise it is sampled.
    pub continuous: i32,
    /// The unit of the results, or null for SI units.
    pub unit: Text,
}

/// Sets the defaults. Pass the size of the struct.
#[unsafe(no_mangle)]
pub extern "C" fn rustscape_input_function_init(
    function: RecordOut<rustscape_input_function>,
    size: usize,
) -> rustscape_status {
    let defaults = rustscape_input_function {
        size,
        value: None,
        rate: None,
        user: ptr::null_mut(),
        release: None,
        every: 0.0,
        continuous: 0,
        unit: Text::NONE,
    };
    call(|| function.begin(&defaults, size, "function"))
}

type Timed = unsafe extern "C" fn(*mut c_void, f64, *mut f64) -> i32;

/// Asks the program for something at a time.
fn timed(
    user: &Arc<Owned>,
    function: Timed,
) -> impl Fn(f64) -> Result<f64, HostError> + Send + Sync + 'static {
    let user = Arc::clone(user);
    move |time| {
        // SAFETY: the program promised that the function can be called with this
        // pointer until `release`, and that it returns normally.
        ask(|result| unsafe { function(user.pointer, time, result) })
    }
}

/// Takes an input function over from the program. If this fails, `release` has
/// been called, except if the struct itself cannot be read.
pub fn input_function(given: RecordIn<rustscape_input_function>) -> Outcome<InputFunction> {
    let given = given.get("function")?;
    let user = Arc::new(Owned { pointer: given.user, release: given.release });
    let value = given.value.ok_or_else(|| invalid("`value` of the function is null"))?;
    let mut function = InputFunction::new(timed(&user, value));
    if let Some(rate) = given.rate {
        function = function.with_rate(timed(&user, rate));
    }
    if given.continuous != 0 {
        function = function.continuous();
    } else if given.every != 0.0 {
        function = function.every(given.every);
    }
    Ok(match given.unit.optional("unit")? {
        Some(unit) => function.in_unit(unit),
        None => function,
    })
}

/// Takes a function for equations over from the program. If this fails, `release`
/// has been called.
pub fn equation_function(
    function: rustscape_equation_function,
    user: *mut c_void,
    release: rustscape_release_function,
) -> Outcome<HostFunction> {
    let user = Owned { pointer: user, release };
    let function = function.ok_or_else(|| invalid("`function` is null"))?;
    Ok(HostFunction::new(move |arguments: &[f64]| {
        let user = &user;
        // SAFETY: as for functions of time; the arguments are a list with this
        // length.
        ask(|result| unsafe { function(user.pointer, arguments.as_ptr(), arguments.len(), result) })
    }))
}

/// A function for the samples of a study with its pointer. The program keeps
/// both alive during the study.
pub fn sample_function(
    function: rustscape_sample_function,
    user: *mut c_void,
    count: usize,
) -> Outcome<impl Fn(Use<rustscape_simulation>) -> Result<Vec<f64>, HostError> + Send + Sync> {
    let function = function.ok_or_else(|| invalid("`compute` is null"))?;
    let user = Owned { pointer: user, release: None };
    Ok(move |simulation| {
        let user = &user;
        let mut outputs = vec![f64::NAN; count];
        // SAFETY: as for progress functions; there is room for `count` numbers.
        judge(|| unsafe { function(user.pointer, simulation, outputs.as_mut_ptr(), count) })?;
        Ok(outputs)
    })
}

/// A progress function with its pointer. The program keeps both alive during
/// the study.
pub fn progress(
    function: rustscape_progress_function,
    user: *mut c_void,
) -> Option<impl Fn(usize, usize) -> i32 + Send + Sync + 'static> {
    let function = function?;
    let user = Owned { pointer: user, release: None };
    Some(move |finished: usize, count: usize| {
        let user = &user;
        // SAFETY: the study calls this only until it ends, and the program keeps
        // the pointer valid for so long.
        unsafe { function(user.pointer, finished, count) }
    })
}

/// A function for the progress of a search with its pointer. The program keeps
/// both alive during the search.
pub fn search_progress(
    function: rustscape_search_function,
    user: *mut c_void,
) -> Option<impl Fn(&rustscape_search_progress) -> Result<(), HostError> + Send + Sync + 'static> {
    let function = function?;
    let user = Owned { pointer: user, release: None };
    Some(move |progress: &rustscape_search_progress| {
        let user = &user;
        // SAFETY: as for progress functions of studies; the struct stays during
        // the call.
        judge(|| unsafe { function(user.pointer, ptr::from_ref(progress)) })
    })
}
