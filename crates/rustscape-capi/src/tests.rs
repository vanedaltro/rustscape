//! What C programs cannot provoke: panics, models with functions of the
//! program, and structs of other versions. `bindings/c` tests everything else.

use std::ffi::{CStr, CString, c_void};
use std::ptr;
use std::sync::atomic::{AtomicUsize, Ordering};

use rustscape::session::{CompileOptions, CompiledModel, HostFunction, Model, Options, Project};
use rustscape::{ComponentBuilder, Expr, HostError, Library, Priority};

use crate::callback::rustscape_callback_error;
use crate::foreign::{Give, In, Made, Out, OutText, Record, RecordIn, RecordOut, Text, records};
use crate::list::{
    rustscape_signature, rustscape_signatures, rustscape_signatures_argument,
    rustscape_signatures_get, rustscape_signatures_release,
};
use crate::model::{
    Prepared, rustscape_compiled, rustscape_compiled_functions, rustscape_compiled_release,
};
use crate::object::{Opaque, add, find};
use crate::simulation::{
    Run, rustscape_simulation, rustscape_simulation_release, rustscape_simulation_run,
    rustscape_simulation_set_function, rustscape_simulation_time, rustscape_simulation_value,
};
use crate::status::{
    c_text, call, last_text, rustscape_error, rustscape_error_get, rustscape_error_info,
    rustscape_error_release, rustscape_last_error, rustscape_status,
};
use crate::version::{RUSTSCAPE_ABI_MAJOR, rustscape_abi_is_compatible};

/// `x' = law(t)` with a function of the program.
fn growing() -> CompiledModel {
    let mut library = Library::new();
    let law = library.add_host_function("law", &["s"], "1", &[None]).unwrap();
    let mut c = ComponentBuilder::new(&library, "Growing");
    let x = c.variable("x", "1").unwrap();
    c.initial(&x, 0.0, Priority::High).unwrap();
    let value = Expr::call(law, vec![Expr::time()]);
    c.equation(x.der() * Expr::quantity(1.0, "s"), value).unwrap();
    let component = c.finish().unwrap();
    let id = library.add(component);
    let model = Model::from(library.flatten(id).unwrap());
    model.compile(&CompileOptions::default()).unwrap()
}

type Handle = *mut rustscape_simulation;

fn hand_over(run: rustscape::session::Simulation) -> Handle {
    ptr::without_provenance_mut(add::<rustscape_simulation>(Run::new(run)))
}

fn run(handle: Handle) -> rustscape_status {
    rustscape_simulation_run(In::test(handle), Out::test(ptr::null_mut()))
}

fn release(handle: Handle) -> rustscape_status {
    rustscape_simulation_release(Give::test(handle))
}

fn value(handle: Handle, name: &CStr) -> f64 {
    let mut value = f64::NAN;
    let out = Out::test(&raw mut value);
    let status = rustscape_simulation_value(In::test(handle), Text::of(name), Text::NONE, out);
    assert_eq!(status, rustscape_status::Ok, "{}", last_text());
    value
}

#[test]
fn a_panic_makes_only_its_object_unusable() {
    let compiled = growing();
    let mut broken = compiled.simulate(&Options::until(1.0)).unwrap();
    let panics = |_: &[f64]| -> Result<f64, HostError> { panic!("out of cheese") };
    broken.set_function("law", HostFunction::new(panics)).unwrap();
    let mut sound = compiled.simulate(&Options::until(1.0)).unwrap();
    sound.set_function("law", HostFunction::new(|_| Ok::<_, HostError>(2.0))).unwrap();
    let (broken, sound) = (hand_over(broken), hand_over(sound));

    assert_eq!(run(broken), rustscape_status::Internal);
    assert!(last_text().contains("out of cheese"), "{}", last_text());
    // It stays refused, also by functions that only read.
    let mut time = 0.0;
    let status = rustscape_simulation_time(In::test(broken), Out::test(&raw mut time));
    assert_eq!(status, rustscape_status::Internal);
    assert!(last_text().contains("since an internal error"), "{}", last_text());

    assert_eq!(run(sound), rustscape_status::Ok, "{}", last_text());
    assert!((value(sound, c"x") - 2.0).abs() < 1e-6);
    assert_eq!((release(broken), release(sound)), (rustscape_status::Ok, rustscape_status::Ok));
}

#[test]
fn functions_of_the_program_are_described() {
    let compiled = add::<rustscape_compiled>(Prepared::new(growing()));
    let compiled: *mut rustscape_compiled = ptr::without_provenance_mut(compiled);
    let mut list: *mut rustscape_signatures = ptr::null_mut();
    let status = rustscape_compiled_functions(In::test(compiled), Made::test(&raw mut list));
    assert_eq!(status, rustscape_status::Ok);
    // SAFETY: the struct has only numbers and pointers.
    let mut own: rustscape_signature = unsafe { std::mem::zeroed() };
    own.size = size_of::<rustscape_signature>();
    let status = rustscape_signatures_get(In::test(list), 0, RecordOut::test(&raw mut own));
    assert_eq!(status, rustscape_status::Ok, "{}", last_text());
    assert_eq!((own.name.get("name").unwrap(), own.argument_count), ("law", 1));
    assert_eq!(own.result.get("result").unwrap(), "1");
    let argument = |position| {
        let mut unit = Text::NONE;
        let status = rustscape_signatures_argument(
            In::test(list),
            0,
            position,
            OutText::test(&raw mut unit),
        );
        (status, unit)
    };
    let (status, unit) = argument(0);
    assert_eq!((status, unit.get("unit").unwrap()), (rustscape_status::Ok, "s"));
    assert_eq!(argument(1).0, rustscape_status::InvalidArgument);
    assert_eq!(rustscape_signatures_release(Give::test(list)), rustscape_status::Ok);
    assert_eq!(rustscape_compiled_release(Give::test(compiled)), rustscape_status::Ok);
}

/// Something that can be shared.
struct Thing {
    _private: [u8; 0],
}

impl Opaque for Thing {
    type Value = String;
    const NAME: &'static str = "thing";
}

#[test]
fn a_panic_makes_shared_objects_unusable_too() {
    let (one, other) = (add::<Thing>("one".to_owned()), add::<Thing>("other".to_owned()));
    let status = call(|| {
        let own = find::<Thing>(one)?;
        panic!("{} is wrong", *own);
    });
    assert_eq!(status, rustscape_status::Internal);
    assert!(last_text().contains("one is wrong"), "{}", last_text());
    assert_eq!(find::<Thing>(one).err().unwrap().code(), "internal");
    assert_eq!(*find::<Thing>(other).unwrap(), "other");
}

#[test]
fn an_object_in_use_outlives_its_release() {
    let number = add::<Thing>("here".to_owned());
    let pointer: *mut Thing = ptr::without_provenance_mut(number);
    let used = find::<Thing>(number).unwrap();
    assert!(Give::test(pointer).release().is_ok());
    assert_eq!(*used, "here");
    assert_eq!(Give::test(pointer).release().unwrap_err().code(), "invalid-argument");
    // Another kind of object is not released by mistake.
    let run = hand_over(growing().simulate(&Options::until(1.0)).unwrap());
    let wrong = Give::<Thing>::test(run.cast()).release().unwrap_err();
    assert!(wrong.message().contains("another kind"), "{wrong}");
    assert_eq!(release(run), rustscape_status::Ok);
}

/// What the C functions below get as their pointer.
#[derive(Default)]
struct Counts {
    calls: AtomicUsize,
    released: AtomicUsize,
}

extern "C" fn law(user: *mut c_void, arguments: *const f64, count: usize, result: *mut f64) -> i32 {
    // SAFETY: the tests pass `Counts` that live until the end of the test, and
    // the library a list with this length and room for the result.
    let (counts, time) = unsafe { (&*user.cast::<Counts>(), *arguments) };
    counts.calls.fetch_add(1, Ordering::Relaxed);
    assert_eq!(count, 1);
    if time > 1.0 {
        rustscape_callback_error(Text::of(c"too late"), user, Some(freed));
        return 7;
    }
    // SAFETY: as above.
    unsafe { *result = 3.0 * time };
    0
}

extern "C" fn freed(user: *mut c_void) {
    // SAFETY: as in `law`.
    unsafe { &*user.cast::<Counts>() }.released.fetch_add(1, Ordering::Relaxed);
}

#[test]
fn equations_call_functions_of_c() {
    let counts = Counts::default();
    let released = || counts.released.load(Ordering::Relaxed);
    let user = (&raw const counts).cast_mut().cast::<c_void>();
    let handle = hand_over(growing().simulate(&Options::until(2.0)).unwrap());
    let set = |name: &CStr| {
        let name = Text::of(name);
        rustscape_simulation_set_function(In::test(handle), name, Some(law), user, Some(freed))
    };
    // A function that is not taken is given back at once.
    assert_eq!(set(c"lore"), rustscape_status::Error);
    assert_eq!(released(), 1);

    assert_eq!(set(c"law"), rustscape_status::Ok);
    assert_eq!(run(handle), rustscape_status::Error);
    assert!(counts.calls.load(Ordering::Relaxed) > 0);
    // The integral of 3 t from 0 to 1.
    let mut time = 0.0;
    let _ = rustscape_simulation_time(In::test(handle), Out::test(&raw mut time));
    assert!((0.5..=1.0).contains(&time), "{time}");
    assert!((value(handle, c"x") - 1.5 * time * time).abs() < 1e-5);

    let mut error: *mut rustscape_error = ptr::null_mut();
    let _ = rustscape_last_error(Made::test(&raw mut error));
    // SAFETY: the struct has only numbers and pointers.
    let mut info: rustscape_error_info = unsafe { std::mem::zeroed() };
    info.size = size_of::<rustscape_error_info>();
    let _ = rustscape_error_get(In::test(error), RecordOut::test(&raw mut info));
    assert_eq!(info.code.get("code").unwrap(), "host-function-failed");
    assert!(info.message.get("message").unwrap().contains("too late"));
    assert_eq!((info.has_original, info.original_status, info.original), (1, 7, user));
    assert!(info.time > 1.0);

    // The function goes with the simulation, and the object of the error with
    // the last error.
    assert_eq!(released(), 1);
    assert_eq!(release(handle), rustscape_status::Ok);
    assert_eq!(released(), 2);
    assert_eq!(rustscape_error_release(Give::test(error)), rustscape_status::Ok);
    assert_eq!(released(), 2);
    crate::status::rustscape_clear_last_error();
    assert_eq!(released(), 3);
}

extern "C" fn fails(_: *mut c_void, _: *const f64, _: usize, _: *mut f64) -> i32 {
    rustscape_callback_error(Text::of(c"broken"), ptr::null_mut(), Some(misused));
    1
}

extern "C" fn misused(_: *mut c_void) {
    assert_eq!(release(ptr::without_provenance_mut(3)), rustscape_status::InvalidArgument);
}

#[test]
fn errors_of_a_release_function_do_not_hide_the_last_error() {
    let handle = hand_over(growing().simulate(&Options::until(2.0)).unwrap());
    let user = ptr::null_mut();
    let status = rustscape_simulation_set_function(
        In::test(handle),
        Text::of(c"law"),
        Some(fails),
        user,
        None,
    );
    assert_eq!(status, rustscape_status::Ok);
    assert_eq!(run(handle), rustscape_status::Error);
    // The next error takes the place of this one, whose object is released.
    assert_eq!(run(ptr::null_mut()), rustscape_status::InvalidArgument);
    assert!(last_text().contains("the pointer is null"), "{}", last_text());
    assert_eq!(release(handle), rustscape_status::Ok);
}

/// A struct that has grown by `more` after version 1.0.
#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq)]
struct Grown {
    size: usize,
    first: f64,
    more: f64,
}

/// The same in the header of an older or a newer program.
#[repr(C)]
struct Old {
    size: usize,
    first: f64,
}

#[repr(C)]
struct New {
    known: Grown,
    newest: f64,
}

records! {
    Grown { .. first .. more }
}

#[test]
fn programs_of_other_versions_are_understood() {
    assert_eq!(Grown::FIRST, size_of::<Old>());
    let read = |pointer: *const Grown| RecordIn::test(pointer).get("options");
    let old = [Old { size: size_of::<Old>(), first: 1.0 }, Old { size: 9, first: 9.0 }];
    let seen = read(old.as_ptr().cast()).unwrap();
    assert_eq!((seen.first, seen.more), (1.0, 0.0));

    let known = Grown { size: size_of::<New>(), first: 1.0, more: 2.0 };
    let mut new = New { known, newest: 0.0 };
    assert_eq!(read((&raw const new).cast()).unwrap().more, 2.0);
    // An option that would be ignored is refused.
    new.newest = 3.0;
    assert_eq!(read((&raw const new).cast()).unwrap_err().code(), "invalid-argument");

    // The library writes only what the program has room for.
    let mut old = old;
    let out: RecordOut<Grown> = RecordOut::test(old.as_mut_ptr().cast());
    out.put(&Grown { size: 0, first: 5.0, more: 6.0 }, "record").unwrap();
    assert_eq!((old[0].size, old[0].first), (size_of::<Old>(), 5.0));
    assert_eq!((old[1].size, old[1].first), (9, 9.0));
    let out: RecordOut<Grown> = RecordOut::test((&raw mut new).cast());
    out.put(&Grown { size: 0, first: 5.0, more: 6.0 }, "record").unwrap();
    assert_eq!((new.known.size, new.known.more, new.newest), (size_of::<New>(), 6.0, 0.0));

    for size in [0, size_of::<Old>() - 1, 5000, usize::MAX] {
        let wrong = Grown { size, first: 0.0, more: 0.0 };
        assert_eq!(read(&raw const wrong).unwrap_err().code(), "invalid-argument", "{size}");
    }
}

#[test]
fn versions_agree() {
    assert_eq!(env!("RUSTSCAPE_SONAME_MAJOR"), RUSTSCAPE_ABI_MAJOR.to_string());
    assert_eq!(rustscape_abi_is_compatible(RUSTSCAPE_ABI_MAJOR, 0), 1);
    assert_eq!(rustscape_abi_is_compatible(RUSTSCAPE_ABI_MAJOR, 1000), 0);
    assert_eq!(rustscape_abi_is_compatible(RUSTSCAPE_ABI_MAJOR + 1, 0), 0);
}

#[test]
fn texts_with_zero_bytes_stay_whole() {
    assert_eq!(c_text("a\0b"), CString::new("a\u{fffd}b").unwrap());
    let error = Project::from_text("a.scape", "component a\0\nend").model(None, &[]);
    assert_ne!(call(|| error.map(|_| ())), rustscape_status::Ok);
}

#[cfg(unix)]
mod compiled_models {
    use super::*;
    use crate::foreign::{Texts, Use};
    use crate::project::{
        rustscape_project, rustscape_project_add_path, rustscape_project_from_text,
        rustscape_project_model, rustscape_project_release,
    };

    include!("../../rustscape-osdi/tests/library/build.rs");

    /// The other languages have the same operation.
    #[test]
    fn a_library_is_loaded_by_its_path() {
        let name = |end| format!("rustscape-c-{}.{end}", std::process::id());
        let [library, trace] = ["osdi", "loaded"].map(|end| std::env::temp_dir().join(name(end)));
        compile_models(5, &library, &trace);
        let text = c"component bench\ncomponents\nd = diode;\nend\nend\n";
        let mut project: *mut rustscape_project = ptr::null_mut();
        let made = Made::test(&raw mut project);
        let status = rustscape_project_from_text(Text::of(c"bench.scape"), Text::of(text), made);
        assert_eq!(status, rustscape_status::Ok, "{}", last_text());
        let build = || {
            let mut model = ptr::null_mut();
            let made = Made::test(&raw mut model);
            let (none, own) = (Texts::NONE, In::test(project));
            let status = rustscape_project_model(own, Text::NONE, none, Texts::NONE, 0, made);
            if !model.is_null() {
                crate::model::rustscape_model_release(Give::test(model));
            }
            status
        };
        assert_eq!(build(), rustscape_status::Error);
        assert!(last_text().contains("nothing is called `diode`"), "{}", last_text());
        let path = CString::new(library.to_str().unwrap()).unwrap();
        let status = rustscape_project_add_path(Use::test(project), Text::of(&path));
        assert_eq!(status, rustscape_status::Ok, "{}", last_text());
        assert_eq!(build(), rustscape_status::Ok, "{}", last_text());
        assert!(trace.exists());
        rustscape_project_release(Give::test(project));
        for path in [library, trace] {
            std::fs::remove_file(path).unwrap();
        }
    }
}
