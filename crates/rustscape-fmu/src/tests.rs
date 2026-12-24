//! Uses the library as an importing tool does, through its C functions.
#![allow(clippy::unwrap_used)]

use std::ffi::{CStr, CString, c_char, c_void};
use std::io::Read;
use std::path::PathBuf;
use std::sync::Mutex;
use std::sync::atomic::{AtomicU32, Ordering};

use rustscape_compile::InputDerivative;
use rustscape_fmi::standard::Status;
use rustscape_fmi::{ExportOptions, RUNTIME_MARK, export};
use rustscape_ir::{
    BinaryOp, ComponentBuilder, Diagnostic, Expr, Library, Model, Priority, Stop, Trigger,
};

use crate::callback::LogMessage;
use crate::exchange::*;
use crate::foreign::{In, Out, Text};
use crate::life::*;
use crate::refused::*;
use crate::simulation::fmi3DoStep;
use crate::state::*;
use crate::table::Handle;
use crate::values::*;

fn q(value: f64, unit: &str) -> Expr {
    Expr::quantity(value, unit)
}

/// A capacitor that follows an input.
fn relax(c: &mut ComponentBuilder) -> Result<(), Diagnostic> {
    let u = c.input("u", "V", q(0.0, "V"))?;
    let tau = c.parameter("tau", 2.0, "s")?;
    let v = c.variable("v", "V")?;
    c.initial(&v, q(1.0, "V"), Priority::High)?;
    let passed = v.combine(BinaryOp::Greater, q(3.0, "V"));
    let count = c.discrete("count", "1", 0.0)?;
    c.when(passed, &[(&count, count.previous() + 1.0)])?;
    c.equation(tau * v.der(), u - &v)
}

/// Two inertias with a gear between them and friction.
fn gear(c: &mut ComponentBuilder) -> Result<(), Diagnostic> {
    let (a, b) = (c.variable("a", "rad/s")?, c.variable("b", "rad/s")?);
    let torque = c.variable("torque", "N*m")?;
    c.initial(&a, q(10.0, "rad/s"), Priority::High)?;
    let rad = q(1.0, "rad");
    c.equation(q(2.0, "kg*m^2") * a.der() / &rad, -&torque)?;
    let drag = q(0.5, "N*m*s/rad") * &b;
    c.equation(q(4.0, "kg*m^2") * b.der() / &rad, &torque / 3.0 - drag)?;
    c.equation(&b, 3.0 * &a)
}

fn model(define: impl FnOnce(&mut ComponentBuilder) -> Result<(), Diagnostic>) -> Model {
    let mut library = Library::new();
    let mut builder = ComponentBuilder::new(&library, "Test");
    define(&mut builder).unwrap();
    let component = builder.finish().unwrap();
    let id = library.add(component);
    library.flatten(id).unwrap()
}

/// An extracted unit, removed at the end of a test.
struct Extracted {
    directory: PathBuf,
    token: CString,
    description: String,
}

impl Drop for Extracted {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.directory);
    }
}

impl Extracted {
    fn new(model: &Model, adjustable: &[&str]) -> Self {
        let mut options = ExportOptions::default();
        options.compiler.adjustable = adjustable.iter().map(ToString::to_string).collect();
        Self::with(model, options)
    }

    fn with(model: &Model, mut options: ExportOptions) -> Self {
        static COUNT: AtomicU32 = AtomicU32::new(0);
        let number = COUNT.fetch_add(1, Ordering::Relaxed);
        let name = format!("rustscape-fmu-{}-{number}", std::process::id());
        let directory = std::env::temp_dir().join(name);
        std::fs::create_dir_all(directory.join("resources")).unwrap();
        // The export only looks at the header and the mark.
        let mut library = b"\x7fELF\x02\x01\x01\0\0\0\0\0\0\0\0\0\x03\0\x3e\0".to_vec();
        library.extend(RUNTIME_MARK.as_bytes());
        let runtime = directory.join("runtime.so");
        std::fs::write(&runtime, library).unwrap();
        options.runtimes = vec![runtime];
        options.settings.relative_tolerance = 1e-9;
        let unit = export(model, &options).unwrap();
        let mut archive = zip::ZipArchive::new(std::io::Cursor::new(unit.archive)).unwrap();
        let mut file = |name: &str| {
            let mut text = String::new();
            archive.by_name(name).unwrap().read_to_string(&mut text).unwrap();
            text
        };
        std::fs::write(directory.join("resources/model.json"), file("resources/model.json"))
            .unwrap();
        let description = file("modelDescription.xml");
        let token = description.split("instantiationToken=\"").nth(1).unwrap();
        let token = CString::new(token.split('"').next().unwrap()).unwrap();
        Self { directory, token, description }
    }

    fn resources(&self) -> CString {
        CString::new(format!("{}/", self.directory.join("resources").display())).unwrap()
    }

    fn reference(&self, name: &str) -> u32 {
        let line = self.description.split(&format!("name=\"{name}\" valueReference=\"")).nth(1);
        line.unwrap().split('"').next().unwrap().parse().unwrap()
    }

    fn simulation(&self, log: &Log) -> Handle {
        self.simulation_with(&self.token, log)
    }

    fn simulation_with(&self, token: &CStr, log: &Log) -> Handle {
        let (environment, function) = log.parts();
        fmi3InstantiateCoSimulation(
            Text::new(c"test"),
            Text::new(token),
            Text::new(&self.resources()),
            false,
            true,
            false,
            false,
            In(std::ptr::null()),
            0,
            environment,
            function,
            std::ptr::null(),
        )
    }

    fn exchange(&self, log: &Log) -> Handle {
        let (environment, function) = log.parts();
        fmi3InstantiateModelExchange(
            Text::new(c"test"),
            Text::new(&self.token),
            Text::new(&self.resources()),
            false,
            true,
            environment,
            function,
        )
    }
}

/// Collects messages through the callback.
#[derive(Default)]
struct Log(Mutex<Vec<(Status, String, String)>>);

impl Log {
    fn parts(&self) -> (*mut c_void, LogMessage) {
        (std::ptr::from_ref(self).cast_mut().cast(), Some(receive))
    }

    fn take(&self) -> Vec<(Status, String, String)> {
        std::mem::take(&mut self.0.lock().unwrap())
    }

    #[track_caller]
    fn is_silent(&self) {
        let list = self.take();
        assert_eq!(list.len(), 0, "{list:?}");
    }

    /// The only message, which is an error.
    #[track_caller]
    fn error(&self) -> String {
        let list = self.take();
        assert_eq!(list.len(), 1, "{list:?}");
        assert_eq!((list[0].0, list[0].1.as_str()), (Status::Error, "logStatusError"));
        list[0].2.clone()
    }
}

unsafe extern "C" fn receive(
    environment: *mut c_void,
    status: Status,
    category: *const c_char,
    message: *const c_char,
) {
    // SAFETY: the environment is a `Log` that lives as long as its instances,
    // and the library sends texts that end with a zero.
    let (log, category, message) =
        unsafe { (&*environment.cast::<Log>(), CStr::from_ptr(category), CStr::from_ptr(message)) };
    let text = |text: &CStr| text.to_str().unwrap().to_owned();
    log.0.lock().unwrap().push((status, text(category), text(message)));
}

fn get(instance: Handle, reference: u32) -> f64 {
    let mut value = f64::NAN;
    let status = fmi3GetFloat64(instance, In(&raw const reference), 1, Out(&raw mut value), 1);
    assert_eq!(status, Status::Ok);
    value
}

fn set(instance: Handle, reference: u32, value: f64) -> Status {
    fmi3SetFloat64(instance, In(&raw const reference), 1, In(&raw const value), 1)
}

fn initialize(instance: Handle, start: f64) {
    assert_eq!(fmi3EnterInitializationMode(instance, false, 0.0, start, false, 0.0), Status::Ok);
    assert_eq!(fmi3ExitInitializationMode(instance), Status::Ok);
}

fn step(instance: Handle, current: f64, length: f64) -> Status {
    let (mut event, mut terminate, mut early, mut reached) = (true, true, true, f64::NAN);
    let status = fmi3DoStep(
        instance,
        current,
        length,
        true,
        Out(&raw mut event),
        Out(&raw mut terminate),
        Out(&raw mut early),
        Out(&raw mut reached),
    );
    if status == Status::Ok {
        assert!(!event && !terminate && !early);
        assert!((reached - current - length).abs() < 1e-12);
    }
    status
}

#[track_caller]
fn close(actual: f64, expected: f64, tolerance: f64) {
    assert!((actual - expected).abs() <= tolerance, "{actual} instead of {expected}");
}

/// Two instances with different inputs, parameters, starts and start times.
#[test]
fn instances_are_independent() {
    let unit = Extracted::new(&model(relax), &["tau"]);
    let [u, v, tau, time] = ["u", "v", "tau", "time"].map(|name| unit.reference(name));
    let log = Log::default();
    let (one, two) = (unit.simulation(&log), unit.simulation(&log));
    assert_ne!(one, two);
    assert_eq!(get(one, tau).to_bits(), 2.0_f64.to_bits());
    assert_eq!(get(one, v).to_bits(), 1.0_f64.to_bits());
    assert_eq!(set(one, u, 5.0), Status::Ok);
    assert_eq!(set(two, tau, 0.5), Status::Ok);
    assert_eq!(set(two, v, 4.0), Status::Ok);
    initialize(one, 0.0);
    initialize(two, 10.0);
    for k in 0..20 {
        let time = 0.1 * f64::from(k);
        assert_eq!(step(one, time, 0.1), Status::Ok);
        assert_eq!(step(two, 10.0 + time, 0.1), Status::Ok);
    }
    close(get(one, time), 2.0, 1e-12);
    close(get(two, time), 12.0, 1e-12);
    close(get(one, v), 5.0 - 4.0 * (-1.0_f64).exp(), 1e-7);
    close(get(two, v), 4.0 * (-4.0_f64).exp(), 1e-7);
    // It passes 3 V.
    close(get(one, unit.reference("count")), 1.0, 0.0);
    // A tunable parameter and an input change between steps.
    assert_eq!((set(one, tau, 1.0), set(one, u, 0.0)), (Status::Ok, Status::Ok));
    let before = get(one, v);
    assert_eq!(step(one, get(one, time), 1.0), Status::Ok);
    close(get(one, v), before * (-1.0_f64).exp(), 1e-7);
    fmi3FreeInstance(one);
    assert_eq!(step(two, 12.0, 0.1), Status::Ok);
    assert_eq!(fmi3Terminate(two), Status::Ok);
    get(two, v);
    fmi3FreeInstance(two);
    log.is_silent();
}

/// A model that ends its run asks the tool to end, and a pause changes nothing.
#[test]
fn a_model_can_end_the_run() {
    let ending = model(|c| {
        let x = c.variable("x", "1")?;
        c.equation(&x, Expr::time() / q(1.0, "s"))?;
        c.stop_on(&Trigger::Timer(q(0.5, "s"), None), Stop::Pause)?;
        c.stop_on(&Trigger::Timer(q(1.25, "s"), None), Stop::Finish)
    });
    let unit = Extracted::new(&ending, &[]);
    let log = Log::default();
    let one = unit.simulation(&log);
    initialize(one, 0.0);
    assert_eq!(step(one, 0.0, 1.0), Status::Ok);
    let (mut unused, mut terminate, mut reached) = (false, false, f64::NAN);
    let status = fmi3DoStep(
        one,
        1.0,
        1.0,
        true,
        Out(&raw mut unused),
        Out(&raw mut terminate),
        Out(&raw mut unused),
        Out(&raw mut reached),
    );
    assert_eq!((status, terminate), (Status::Ok, true));
    close(reached, 1.25, 1e-12);
    close(get(one, unit.reference("x")), 1.25, 1e-9);
    fmi3FreeInstance(one);
}

#[test]
fn going_back_gives_the_same_again() {
    let unit = Extracted::new(&model(relax), &[]);
    let (u, v) = (unit.reference("u"), unit.reference("v"));
    let log = Log::default();
    let one = unit.simulation(&log);
    set(one, u, 5.0);
    initialize(one, 0.0);
    step(one, 0.0, 0.7);
    let mut state = Handle::NONE;
    assert_eq!(fmi3GetFMUState(one, Out(&raw mut state)), Status::Ok);
    let saved = state;
    step(one, 0.7, 1.0);
    let first = get(one, v);
    // Even after everything was forgotten.
    assert_eq!(fmi3Reset(one), Status::Ok);
    assert_eq!(get(one, v).to_bits(), 1.0_f64.to_bits());
    assert_eq!(fmi3SetFMUState(one, state), Status::Ok);
    assert_eq!(get(one, u).to_bits(), 5.0_f64.to_bits());
    step(one, 0.7, 1.0);
    assert_eq!(get(one, v).to_bits(), first.to_bits());
    // The same place is used again.
    assert_eq!(fmi3GetFMUState(one, Out(&raw mut state)), Status::Ok);
    assert_eq!(state, saved);
    assert_eq!(fmi3FreeFMUState(one, Out(&raw mut state)), Status::Ok);
    assert_eq!(state, Handle::NONE);
    assert_eq!(fmi3FreeFMUState(one, Out(&raw mut state)), Status::Ok);
    log.is_silent();
    assert_eq!(fmi3SetFMUState(one, saved), Status::Error);
    assert!(log.error().contains("no saved state"));
    fmi3FreeInstance(one);
}

/// A state belongs to a run with its own tolerance, also if the instance was
/// used for a rougher run since.
#[test]
fn a_state_brings_its_tolerance() {
    let unit = Extracted::new(&model(relax), &[]);
    let log = Log::default();
    let own = unit.simulation(&log);
    let v = unit.reference("v");
    let begin = |tolerance: f64| {
        assert_eq!(fmi3EnterInitializationMode(own, true, tolerance, 0.0, false, 0.0), Status::Ok);
        assert_eq!(fmi3ExitInitializationMode(own), Status::Ok);
    };
    begin(1e-9);
    assert_eq!(step(own, 0.0, 0.5), Status::Ok);
    let mut state = Handle::NONE;
    assert_eq!(fmi3GetFMUState(own, Out(&raw mut state)), Status::Ok);
    assert_eq!(step(own, 0.5, 2.0), Status::Ok);
    let precise = get(own, v);
    close(precise, (-1.25_f64).exp(), 1e-7);
    assert_eq!(fmi3Reset(own), Status::Ok);
    begin(0.1);
    assert_eq!(step(own, 0.0, 0.5), Status::Ok);
    assert_eq!(fmi3SetFMUState(own, state), Status::Ok);
    assert_eq!(step(own, 0.5, 2.0), Status::Ok);
    assert_eq!(get(own, v).to_bits(), precise.to_bits());
    assert_eq!(fmi3FreeFMUState(own, Out(&raw mut state)), Status::Ok);
    fmi3FreeInstance(own);
    log.is_silent();
}

#[test]
fn mistakes_are_errors() {
    let unit = Extracted::new(&model(relax), &["tau"]);
    let (u, v) = (unit.reference("u"), unit.reference("v"));
    let log = Log::default();
    assert_eq!(unit.simulation_with(c"other", &log), Handle::NONE);
    assert!(log.error().contains("token"));
    let one = unit.simulation(&log);
    let mut value = 0.0;
    for (reference, part) in [(unit.reference("count"), "no value yet"), (4000, "no variable")] {
        let out = Out(&raw mut value);
        assert_eq!(fmi3GetFloat64(one, In(&raw const reference), 1, out, 1), Status::Error);
        assert!(log.error().contains(part));
    }
    assert_eq!(step(one, 0.0, 1.0), Status::Error);
    assert!(log.error().contains("fmi3DoStep is not allowed before the initialization"));
    assert_eq!(set(one, u, f64::NAN), Status::Error);
    assert!(log.error().contains("`u` cannot be NaN"));
    initialize(one, 0.0);
    assert_eq!(set(one, v, 1.0), Status::Error);
    assert!(log.error().contains("`v` cannot be set in Step Mode"));
    for (current, length) in [(1.0, 1.0), (0.0, 0.0), (0.0, -1.0), (0.0, f64::INFINITY)] {
        assert_eq!(step(one, current, length), Status::Error);
        log.error();
    }
    let null = In::<u32>(std::ptr::null());
    assert_eq!(fmi3GetFloat64(one, null, 0, Out(std::ptr::null_mut()), 0), Status::Ok);
    assert_eq!(fmi3GetFloat64(one, null, 1, Out(&raw mut value), 1), Status::Error);
    log.error();
    assert_eq!(fmi3GetFloat64(one, In(&raw const v), 1, Out(&raw mut value), 2), Status::Error);
    log.error();
    assert_eq!(fmi3GetInt32(one, std::ptr::null(), 0, std::ptr::null_mut(), 0), Status::Ok);
    assert_eq!(fmi3GetInt32(one, std::ptr::null(), 1, std::ptr::null_mut(), 1), Status::Error);
    assert!(log.error().contains("Int32"));
    assert_eq!(fmi3EnterStepMode(one), Status::Error);
    log.error();
    assert_eq!(fmi3SetTime(one, 0.0), Status::Error);
    assert!(log.error().contains("only for Model Exchange"));
    // It still works.
    assert_eq!(step(one, 0.0, 1.0), Status::Ok);
    fmi3FreeInstance(one);
    // A released instance, an address, and nothing at all.
    for wrong in [one, Handle((&raw mut value).cast()), Handle::NONE] {
        assert_eq!(step(wrong, 1.0, 1.0), Status::Error);
        fmi3FreeInstance(wrong);
    }
    log.is_silent();
}

#[test]
fn a_changed_unit_is_refused() {
    let unit = Extracted::new(&model(relax), &[]);
    let path = unit.directory.join("resources/model.json");
    let text = std::fs::read_to_string(&path).unwrap();
    std::fs::write(&path, text.replace("tau", "tao")).unwrap();
    let log = Log::default();
    assert_eq!(unit.simulation(&log), Handle::NONE);
    assert!(log.error().contains("changed"));
    std::fs::remove_file(&path).unwrap();
    assert_eq!(unit.simulation(&log), Handle::NONE);
    assert!(log.error().contains("cannot read"));
}

#[test]
fn messages_can_be_chosen() {
    let unit = Extracted::new(&model(relax), &[]);
    let log = Log::default();
    let one = unit.simulation(&log);
    let choose = |name: &CStr| {
        let name = Text::new(name);
        fmi3SetDebugLogging(one, true, 1, In(&raw const name))
    };
    assert_eq!(choose(c"logStatusError"), Status::Ok);
    assert_eq!(fmi3SetDebugLogging(one, false, 0, In(std::ptr::null())), Status::Ok);
    assert_eq!(choose(c"other"), Status::Error);
    assert!(log.error().contains("`other`"));
    fmi3FreeInstance(one);
}

/// Euler's method through the C functions: the tool sees one state for two
/// inertias, and reaches the closed form.
#[test]
fn another_solver_sees_one_speed() {
    let unit = Extracted::new(&model(gear), &[]);
    assert_eq!(unit.description.matches("<ContinuousStateDerivative").count(), 1);
    let log = Log::default();
    let one = unit.exchange(&log);
    initialize(one, 0.0);
    let (mut count, mut indicators) = (0, 0);
    fmi3GetNumberOfContinuousStates(one, Out(&raw mut count));
    fmi3GetNumberOfEventIndicators(one, Out(&raw mut indicators));
    assert_eq!((count, indicators), (1, 0));
    let mut flags = [true; 5];
    let mut next = f64::NAN;
    let [again, terminate, nominals, values, defined] = flags.each_mut().map(|f| Out(&raw mut *f));
    let next = Out(&raw mut next);
    let status = fmi3UpdateDiscreteStates(one, again, terminate, nominals, values, defined, next);
    assert_eq!((status, flags), (Status::Ok, [false; 5]));
    assert_eq!(fmi3EnterContinuousTimeMode(one), Status::Ok);
    let end = |steps: i32| {
        let h = 1.0 / f64::from(steps);
        let (mut x, mut slope) = (10.0, f64::NAN);
        for k in 0..steps {
            assert_eq!(fmi3SetTime(one, h * f64::from(k)), Status::Ok);
            assert_eq!(fmi3SetContinuousStates(one, In(&raw const x), 1), Status::Ok);
            let out = Out(&raw mut slope);
            assert_eq!(fmi3GetContinuousStateDerivatives(one, out, 1), Status::Ok);
            let (mut event, mut stop) = (true, true);
            let (event_out, stop_out) = (Out(&raw mut event), Out(&raw mut stop));
            fmi3CompletedIntegratorStep(one, true, event_out, stop_out);
            assert!(!event && !stop);
            x += h * slope;
        }
        x
    };
    // da/dt = -4.5/38 a: Euler's method gives powers.
    let rate = 4.5 / 38.0;
    close(end(10), 10.0 * (1.0_f64 - 0.1 * rate).powi(10), 1e-12);
    close(end(1000), 10.0 * (-rate).exp(), 1e-3);
    let speed = get(one, unit.reference("a"));
    close(get(one, unit.reference("b")), 3.0 * speed, 1e-12);
    // Impossible values are only discarded.
    let bad = f64::NAN;
    assert_eq!(fmi3SetContinuousStates(one, In(&raw const bad), 1), Status::Discard);
    assert_eq!(fmi3SetContinuousStates(one, In(&raw const bad), 0), Status::Error);
    fmi3FreeInstance(one);
}

/// An input whose rate the model needs, for both kinds.
#[test]
fn rates_come_from_the_tool() {
    let driven = model(|c| {
        let u = c.input("u", "m", q(0.0, "m"))?;
        let (v, x) = (c.variable("v", "m/s")?, c.variable("x", "m")?);
        c.equation(&x, u)?;
        c.equation(v, x.der())
    });
    let mut options = ExportOptions::default();
    options.compiler.input_derivatives.insert("u".to_owned(), InputDerivative::Supplied);
    let unit = Extracted::with(&driven, options);
    let [u, rate, v, x] = ["u", "der(u)", "v", "x"].map(|name| unit.reference(name));
    let log = Log::default();
    let one = unit.simulation(&log);
    set(one, u, 1.0);
    set(one, rate, 3.0);
    initialize(one, 0.0);
    step(one, 0.0, 0.5);
    close(get(one, x), 1.0 + 3.0 * 0.5, 1e-12);
    close(get(one, v), 3.0, 1e-9);
    fmi3FreeInstance(one);
    let one = unit.exchange(&log);
    initialize(one, 0.0);
    fmi3EnterContinuousTimeMode(one);
    set(one, u, 7.0);
    set(one, rate, -2.0);
    close(get(one, x), 7.0, 1e-12);
    close(get(one, v), -2.0, 1e-9);
    fmi3FreeInstance(one);
    log.is_silent();
}

#[test]
fn the_version_is_that_of_the_standard() {
    // SAFETY: the library returns a constant text.
    let version = unsafe { CStr::from_ptr(fmi3GetVersion()) };
    assert_eq!(version.to_str(), Ok(rustscape_fmi::standard::VERSION));
}
