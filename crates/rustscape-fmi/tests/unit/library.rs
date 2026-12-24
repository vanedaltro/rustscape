//! The library of the units in the tests of the import, for both versions of
//! the standard. The tests compile it with `rustc`. It behaves well or badly
//! depending on the token in the description:
//!
//! - `ball` falls with `q` and returns with the part `p` of its speed,
//! - `follow` relaxes towards the input `u` with the time constant `p`, and
//!   begins at the input; `n` is ten times the input `d` at the last event,
//! - `clock` counts in `n` how often a quarter of a second passed, and ends the
//!   run at 8,
//! - `tenth` counts the multiples of 0.1 s, as far as `k*0.1` is one,
//! - `meter` rises at the rate `p`; a completed step above 1 asks for an event,
//!   which makes it zero and counts in `n`,
//! - `crash`, `hang`, `print` and `fail` do that after half a second, `spawn`
//!   starts another process and crashes, and `linger` does so and hangs.
#![allow(non_snake_case, clippy::missing_safety_doc)]

use std::ffi::{CStr, CString, c_char, c_int, c_void};

type Logger2 =
    unsafe extern "C" fn(*mut c_void, *const c_char, c_int, *const c_char, *const c_char, ...);
type Logger3 = unsafe extern "C" fn(*mut c_void, c_int, *const c_char, *const c_char);

#[derive(Clone, Copy)]
enum Log {
    Two(Logger2, *mut c_void),
    Three(Logger3, *mut c_void),
}

#[derive(Clone)]
struct Unit {
    token: String,
    log: Log,
    time: f64,
    x: [f64; 2],
    u: f64,
    d: i32,
    p: f64,
    q: f64,
    n: i32,
    next: f64,
    steps: i32,
}

const OK: c_int = 0;
const ERROR: c_int = 3;

impl Unit {
    fn new(token: *const c_char, log: Log) -> *mut Self {
        let token = unsafe { CStr::from_ptr(token) }.to_string_lossy().into_owned();
        if token == "refuse" {
            return std::ptr::null_mut();
        }
        let q = 9.81;
        let next = f64::INFINITY;
        let own = Self {
            token,
            log,
            time: 0.0,
            x: [1.0, 0.0],
            u: 0.0,
            d: 0,
            p: 0.5,
            q,
            n: 0,
            next,
            steps: 0,
        };
        Box::into_raw(Box::new(own))
    }

    fn say(&self, text: &str) {
        let text = CString::new(text).unwrap();
        let category = c"logStatusError".as_ptr();
        match self.log {
            Log::Two(log, at) => unsafe {
                log(at, c"unit".as_ptr(), ERROR, category, text.as_ptr(), 3_i32);
            },
            Log::Three(log, at) => unsafe { log(at, ERROR, category, text.as_ptr()) },
        }
    }

    fn initialize(&mut self) {
        match &*self.token {
            "follow" => self.x[0] = self.u,
            "meter" => self.x[0] = 0.0,
            "clock" => self.next = self.time + 0.25,
            "tenth" => self.next = 0.1,
            _ => {}
        }
    }

    fn slopes(&self) -> Result<[f64; 2], c_int> {
        if self.time > 0.5 {
            match &*self.token {
                "crash" => std::process::abort(),
                "hang" => loop {
                    std::thread::sleep(std::time::Duration::from_millis(50));
                },
                "print" => loop {
                    println!("the same line again and again");
                },
                "fail" => {
                    self.say("the value %d is wrong");
                    return Err(ERROR);
                }
                "spawn" => {
                    let _ = std::process::Command::new("sleep").arg("86399").spawn();
                    std::process::abort();
                }
                "linger" => {
                    let _ = std::process::Command::new("sleep").arg("86398").spawn();
                    loop {
                        std::thread::sleep(std::time::Duration::from_secs(1));
                    }
                }
                _ => {}
            }
        }
        Ok(match &*self.token {
            "ball" => [self.x[1], -self.q],
            "follow" => [(self.u - self.x[0]) / self.p, 0.0],
            "meter" => [self.p, 0.0],
            _ => [0.0, 0.0],
        })
    }

    /// Returns whether the states changed and whether the run shall end.
    fn event(&mut self) -> (bool, bool) {
        match &*self.token {
            "ball" if self.x[0] <= 0.0 && self.x[1] < 0.0 => {
                self.x = [0.0, -self.p * self.x[1]];
                self.n += 1;
                (true, false)
            }
            "meter" if self.x[0] > 1.0 => {
                self.x[0] = 0.0;
                self.n += 1;
                (true, false)
            }
            "clock" if self.time >= self.next => {
                self.n += 1;
                self.next += 0.25;
                (false, self.n == 8)
            }
            "tenth" if self.time >= self.next => {
                self.n += 1;
                self.next = 0.1 * f64::from(self.n + 1);
                (false, false)
            }
            "follow" => {
                self.n = 10 * self.d;
                (false, false)
            }
            _ => (false, false),
        }
    }

    /// The exact solution for constant inputs, or many short steps.
    fn step(&mut self, time: f64, step: f64) -> Result<bool, c_int> {
        let mut end = false;
        if self.token == "follow" {
            self.x[0] = self.u + (self.x[0] - self.u) * (-step / self.p).exp();
            self.n = 10 * self.d;
        } else {
            for k in 1..=100 {
                self.time = time + step * f64::from(k) / 100.0;
                let slopes = self.slopes()?;
                self.x[0] += slopes[0] * step / 100.0;
                self.x[1] += slopes[1] * step / 100.0;
                end |= self.event().1;
            }
        }
        self.time = time + step;
        self.steps += 1;
        Ok(end)
    }

    fn real(&self, reference: u32) -> Option<f64> {
        Some(match reference {
            1 => self.u,
            2 => self.x[0],
            3 => self.x[1],
            4 => self.slopes().ok()?[0],
            5 => self.slopes().ok()?[1],
            6 => self.p,
            8 => self.x[0] + self.u,
            10 => self.q,
            _ => return None,
        })
    }

    fn set_real(&mut self, reference: u32, value: f64) -> c_int {
        match reference {
            1 => self.u = value,
            6 => self.p = value,
            10 => self.q = value,
            _ => return ERROR,
        }
        OK
    }

    fn whole(&self, reference: u32) -> Option<i32> {
        match reference {
            7 => Some(self.n),
            9 => Some(self.d),
            11 => Some(self.steps),
            _ => None,
        }
    }
}

unsafe fn unit<'a>(at: *mut Unit) -> &'a mut Unit {
    unsafe { &mut *at }
}

unsafe fn list<'a, T>(at: *const T, count: usize) -> &'a [T] {
    if count == 0 { &[] } else { unsafe { std::slice::from_raw_parts(at, count) } }
}

/// Reads values, or fails for a variable that does not exist.
unsafe fn read<T>(
    references: *const u32,
    count: usize,
    values: *mut T,
    get: impl Fn(u32) -> Option<T>,
) -> c_int {
    for (k, reference) in unsafe { list(references, count) }.iter().enumerate() {
        let Some(value) = get(*reference) else { return ERROR };
        unsafe { values.add(k).write(value) };
    }
    OK
}

// --- FMI 2.0

#[repr(C)]
pub struct Callbacks {
    logger: Logger2,
    allocate: *const c_void,
    free: *const c_void,
    finished: *const c_void,
    environment: *mut c_void,
}

#[repr(C)]
pub struct EventInfo {
    again: c_int,
    terminate: c_int,
    nominals: c_int,
    states: c_int,
    defined: c_int,
    next: f64,
}

#[unsafe(no_mangle)]
unsafe extern "C" fn fmi2Instantiate(
    _name: *const c_char,
    _kind: c_int,
    token: *const c_char,
    _resources: *const c_char,
    callbacks: *const Callbacks,
    _visible: c_int,
    _log: c_int,
) -> *mut Unit {
    let callbacks = unsafe { &*callbacks };
    Unit::new(token, Log::Two(callbacks.logger, callbacks.environment))
}

#[unsafe(no_mangle)]
unsafe extern "C" fn fmi2FreeInstance(at: *mut Unit) {
    drop(unsafe { Box::from_raw(at) });
}

#[unsafe(no_mangle)]
extern "C" fn fmi2SetDebugLogging(
    _at: *mut Unit,
    _on: c_int,
    _count: usize,
    _names: *const *const c_char,
) -> c_int {
    OK
}

#[unsafe(no_mangle)]
unsafe extern "C" fn fmi2SetupExperiment(
    at: *mut Unit,
    _known: c_int,
    _tolerance: f64,
    time: f64,
    _stops: c_int,
    _stop: f64,
) -> c_int {
    unsafe { unit(at) }.time = time;
    OK
}

#[unsafe(no_mangle)]
extern "C" fn fmi2EnterInitializationMode(_at: *mut Unit) -> c_int {
    OK
}

#[unsafe(no_mangle)]
unsafe extern "C" fn fmi2ExitInitializationMode(at: *mut Unit) -> c_int {
    unsafe { unit(at) }.initialize();
    OK
}

#[unsafe(no_mangle)]
extern "C" fn fmi2Terminate(_at: *mut Unit) -> c_int {
    OK
}

#[unsafe(no_mangle)]
unsafe extern "C" fn fmi2GetReal(at: *mut Unit, r: *const u32, n: usize, v: *mut f64) -> c_int {
    unsafe { read(r, n, v, |r| unit(at).real(r)) }
}

#[unsafe(no_mangle)]
unsafe extern "C" fn fmi2GetInteger(at: *mut Unit, r: *const u32, n: usize, v: *mut i32) -> c_int {
    unsafe { read(r, n, v, |r| unit(at).whole(r)) }
}

#[unsafe(no_mangle)]
unsafe extern "C" fn fmi2GetBoolean(_at: *mut Unit, r: *const u32, n: usize, v: *mut i32) -> c_int {
    unsafe { read(r, n, v, |_| None) }
}

#[unsafe(no_mangle)]
unsafe extern "C" fn fmi2SetReal(at: *mut Unit, r: *const u32, n: usize, v: *const f64) -> c_int {
    let pairs = unsafe { list(r, n).iter().zip(list(v, n)) };
    pairs.map(|(r, v)| unsafe { unit(at) }.set_real(*r, *v)).max().unwrap_or(OK)
}

#[unsafe(no_mangle)]
unsafe extern "C" fn fmi2SetInteger(
    at: *mut Unit,
    r: *const u32,
    n: usize,
    v: *const i32,
) -> c_int {
    for (r, v) in unsafe { list(r, n).iter().zip(list(v, n)) } {
        if *r != 9 {
            return ERROR;
        }
        unsafe { unit(at) }.d = *v;
    }
    OK
}

#[unsafe(no_mangle)]
extern "C" fn fmi2SetBoolean(_at: *mut Unit, _r: *const u32, _n: usize, _v: *const i32) -> c_int {
    ERROR
}

#[unsafe(no_mangle)]
extern "C" fn fmi2EnterEventMode(_at: *mut Unit) -> c_int {
    OK
}

#[unsafe(no_mangle)]
unsafe extern "C" fn fmi2NewDiscreteStates(at: *mut Unit, info: *mut EventInfo) -> c_int {
    let own = unsafe { unit(at) };
    let (states, terminate) = own.event();
    let (defined, next) = (c_int::from(own.next.is_finite()), own.next);
    let info_now = EventInfo {
        again: 0,
        terminate: terminate.into(),
        nominals: 0,
        states: states.into(),
        defined,
        next,
    };
    unsafe { info.write(info_now) };
    OK
}

#[unsafe(no_mangle)]
extern "C" fn fmi2EnterContinuousTimeMode(_at: *mut Unit) -> c_int {
    OK
}

#[unsafe(no_mangle)]
unsafe extern "C" fn fmi2CompletedIntegratorStep(
    at: *mut Unit,
    _forever: c_int,
    event: *mut c_int,
    terminate: *mut c_int,
) -> c_int {
    let own = unsafe { unit(at) };
    own.steps += 1;
    unsafe { event.write((own.token == "meter" && own.x[0] > 1.0).into()) };
    unsafe { terminate.write(0) };
    OK
}

#[unsafe(no_mangle)]
unsafe extern "C" fn fmi2SetTime(at: *mut Unit, time: f64) -> c_int {
    unsafe { unit(at) }.time = time;
    OK
}

#[unsafe(no_mangle)]
unsafe extern "C" fn fmi2SetContinuousStates(at: *mut Unit, x: *const f64, n: usize) -> c_int {
    unsafe { unit(at) }.x[..n].copy_from_slice(unsafe { list(x, n) });
    OK
}

#[unsafe(no_mangle)]
unsafe extern "C" fn fmi2GetContinuousStates(at: *mut Unit, x: *mut f64, n: usize) -> c_int {
    unsafe { x.copy_from_nonoverlapping(unit(at).x.as_ptr(), n) };
    OK
}

#[unsafe(no_mangle)]
unsafe extern "C" fn fmi2GetDerivatives(at: *mut Unit, x: *mut f64, n: usize) -> c_int {
    match unsafe { unit(at) }.slopes() {
        Ok(slopes) => unsafe { x.copy_from_nonoverlapping(slopes.as_ptr(), n) },
        Err(status) => return status,
    }
    OK
}

#[unsafe(no_mangle)]
unsafe extern "C" fn fmi2GetEventIndicators(at: *mut Unit, x: *mut f64, n: usize) -> c_int {
    if n > 0 {
        unsafe { x.write(unit(at).x[0]) };
    }
    OK
}

#[unsafe(no_mangle)]
unsafe extern "C" fn fmi2DoStep(at: *mut Unit, time: f64, step: f64, _forever: c_int) -> c_int {
    match unsafe { unit(at) }.step(time, step) {
        Ok(false) => OK,
        // It wants to end.
        Ok(true) => 2,
        Err(status) => status,
    }
}

#[unsafe(no_mangle)]
unsafe extern "C" fn fmi2GetBooleanStatus(at: *mut Unit, _kind: c_int, value: *mut c_int) -> c_int {
    unsafe { value.write((unit(at).n == 8).into()) };
    OK
}

#[unsafe(no_mangle)]
unsafe extern "C" fn fmi2GetFMUstate(at: *mut Unit, state: *mut *mut Unit) -> c_int {
    unsafe { state.write(Box::into_raw(Box::new(unit(at).clone()))) };
    OK
}

#[unsafe(no_mangle)]
unsafe extern "C" fn fmi2SetFMUstate(at: *mut Unit, state: *mut Unit) -> c_int {
    unsafe { *at = (*state).clone() };
    OK
}

#[unsafe(no_mangle)]
unsafe extern "C" fn fmi2FreeFMUstate(_at: *mut Unit, state: *mut *mut Unit) -> c_int {
    drop(unsafe { Box::from_raw(state.replace(std::ptr::null_mut())) });
    OK
}

// --- FMI 3.0

#[unsafe(no_mangle)]
extern "C" fn fmi3InstantiateModelExchange(
    _name: *const c_char,
    token: *const c_char,
    _resources: *const c_char,
    _visible: bool,
    _log: bool,
    environment: *mut c_void,
    logger: Logger3,
) -> *mut Unit {
    Unit::new(token, Log::Three(logger, environment))
}

#[unsafe(no_mangle)]
extern "C" fn fmi3InstantiateCoSimulation(
    _name: *const c_char,
    token: *const c_char,
    _resources: *const c_char,
    _visible: bool,
    _log: bool,
    _events: bool,
    _early: bool,
    _inside: *const u32,
    _count: usize,
    environment: *mut c_void,
    logger: Logger3,
    _update: *const c_void,
) -> *mut Unit {
    Unit::new(token, Log::Three(logger, environment))
}

#[unsafe(no_mangle)]
unsafe extern "C" fn fmi3FreeInstance(at: *mut Unit) {
    drop(unsafe { Box::from_raw(at) });
}

#[unsafe(no_mangle)]
extern "C" fn fmi3SetDebugLogging(
    _at: *mut Unit,
    _on: bool,
    _count: usize,
    _names: *const *const c_char,
) -> c_int {
    OK
}

#[unsafe(no_mangle)]
unsafe extern "C" fn fmi3EnterInitializationMode(
    at: *mut Unit,
    _known: bool,
    _tolerance: f64,
    time: f64,
    _stops: bool,
    _stop: f64,
) -> c_int {
    unsafe { unit(at) }.time = time;
    OK
}

#[unsafe(no_mangle)]
unsafe extern "C" fn fmi3ExitInitializationMode(at: *mut Unit) -> c_int {
    unsafe { fmi2ExitInitializationMode(at) }
}

#[unsafe(no_mangle)]
extern "C" fn fmi3Terminate(_at: *mut Unit) -> c_int {
    OK
}

#[unsafe(no_mangle)]
unsafe extern "C" fn fmi3GetFloat64(
    at: *mut Unit,
    r: *const u32,
    n: usize,
    v: *mut f64,
    _: usize,
) -> c_int {
    unsafe { fmi2GetReal(at, r, n, v) }
}

#[unsafe(no_mangle)]
unsafe extern "C" fn fmi3SetFloat64(
    at: *mut Unit,
    r: *const u32,
    n: usize,
    v: *const f64,
    _: usize,
) -> c_int {
    unsafe { fmi2SetReal(at, r, n, v) }
}

#[unsafe(no_mangle)]
unsafe extern "C" fn fmi3GetInt32(
    at: *mut Unit,
    r: *const u32,
    n: usize,
    v: *mut i32,
    _: usize,
) -> c_int {
    unsafe { fmi2GetInteger(at, r, n, v) }
}

#[unsafe(no_mangle)]
unsafe extern "C" fn fmi3SetInt32(
    at: *mut Unit,
    r: *const u32,
    n: usize,
    v: *const i32,
    _: usize,
) -> c_int {
    unsafe { fmi2SetInteger(at, r, n, v) }
}

#[unsafe(no_mangle)]
extern "C" fn fmi3EnterEventMode(_at: *mut Unit) -> c_int {
    OK
}

#[unsafe(no_mangle)]
unsafe extern "C" fn fmi3UpdateDiscreteStates(
    at: *mut Unit,
    again: *mut bool,
    terminate: *mut bool,
    nominals: *mut bool,
    states: *mut bool,
    defined: *mut bool,
    next: *mut f64,
) -> c_int {
    let own = unsafe { unit(at) };
    let (changed, end) = own.event();
    unsafe {
        again.write(false);
        terminate.write(end);
        nominals.write(false);
        states.write(changed);
        defined.write(own.next.is_finite());
        next.write(own.next);
    }
    OK
}

#[unsafe(no_mangle)]
extern "C" fn fmi3EnterContinuousTimeMode(_at: *mut Unit) -> c_int {
    OK
}

#[unsafe(no_mangle)]
unsafe extern "C" fn fmi3CompletedIntegratorStep(
    at: *mut Unit,
    _forever: bool,
    event: *mut bool,
    terminate: *mut bool,
) -> c_int {
    let (mut one, mut two) = (0, 0);
    unsafe { fmi2CompletedIntegratorStep(at, 0, &mut one, &mut two) };
    unsafe { event.write(one != 0) };
    unsafe { terminate.write(two != 0) };
    OK
}

#[unsafe(no_mangle)]
unsafe extern "C" fn fmi3SetTime(at: *mut Unit, time: f64) -> c_int {
    unsafe { fmi2SetTime(at, time) }
}

#[unsafe(no_mangle)]
unsafe extern "C" fn fmi3SetContinuousStates(at: *mut Unit, x: *const f64, n: usize) -> c_int {
    unsafe { fmi2SetContinuousStates(at, x, n) }
}

#[unsafe(no_mangle)]
unsafe extern "C" fn fmi3GetContinuousStates(at: *mut Unit, x: *mut f64, n: usize) -> c_int {
    unsafe { fmi2GetContinuousStates(at, x, n) }
}

#[unsafe(no_mangle)]
unsafe extern "C" fn fmi3GetContinuousStateDerivatives(
    at: *mut Unit,
    x: *mut f64,
    n: usize,
) -> c_int {
    unsafe { fmi2GetDerivatives(at, x, n) }
}

#[unsafe(no_mangle)]
unsafe extern "C" fn fmi3GetEventIndicators(at: *mut Unit, x: *mut f64, n: usize) -> c_int {
    unsafe { fmi2GetEventIndicators(at, x, n) }
}

#[unsafe(no_mangle)]
unsafe extern "C" fn fmi3DoStep(
    at: *mut Unit,
    time: f64,
    step: f64,
    _forever: bool,
    event: *mut bool,
    terminate: *mut bool,
    early: *mut bool,
    reached: *mut f64,
) -> c_int {
    match unsafe { unit(at) }.step(time, step) {
        Ok(end) => unsafe {
            event.write(false);
            terminate.write(end);
            early.write(false);
            reached.write(time + step);
        },
        Err(status) => return status,
    }
    OK
}

#[unsafe(no_mangle)]
unsafe extern "C" fn fmi3GetFMUState(at: *mut Unit, state: *mut *mut Unit) -> c_int {
    unsafe { fmi2GetFMUstate(at, state) }
}

#[unsafe(no_mangle)]
unsafe extern "C" fn fmi3SetFMUState(at: *mut Unit, state: *mut Unit) -> c_int {
    unsafe { fmi2SetFMUstate(at, state) }
}

#[unsafe(no_mangle)]
unsafe extern "C" fn fmi3FreeFMUState(at: *mut Unit, state: *mut *mut Unit) -> c_int {
    unsafe { fmi2FreeFMUstate(at, state) }
}
