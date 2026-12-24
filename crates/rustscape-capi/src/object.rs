//! The objects that a program holds.
//!
//! A program gets numbers in the form of pointers. They are never used as
//! addresses, and none is given out twice, so every mistake with a released
//! object is noticed.

use std::any::Any;
use std::collections::HashMap;
use std::ops::Deref;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, LazyLock, PoisonError, RwLock};

use rustscape::Diagnostic;
use rustscape::session::Outcome;

use crate::foreign::Out;
use crate::status::{call, invalid, rustscape_status};

/// A type of the header that C programs know only by name.
pub trait Opaque: 'static {
    /// What stands behind it.
    type Value: Send + Sync + 'static;
    /// How messages call it.
    const NAME: &'static str;
}

struct Entry<V> {
    value: V,
    /// A panic happened while the object was in use.
    broken: AtomicBool,
}

type Objects = HashMap<usize, Arc<dyn Any + Send + Sync>>;

static OBJECTS: LazyLock<RwLock<Objects>> = LazyLock::new(RwLock::default);
static NEXT: AtomicUsize = AtomicUsize::new(STEP);

/// Numbers look like aligned addresses, which debuggers and sanitizers expect.
const STEP: usize = 16;

/// An object in use. It stays alive even if the program releases it meanwhile.
pub struct Ref<V> {
    entry: Arc<Entry<V>>,
    /// Whether this thread was unwinding before.
    unwinding: bool,
}

impl<V> Deref for Ref<V> {
    type Target = V;

    fn deref(&self) -> &V {
        &self.entry.value
    }
}

impl<V> Drop for Ref<V> {
    fn drop(&mut self) {
        if std::thread::panicking() && !self.unwinding {
            self.entry.broken.store(true, Ordering::Relaxed);
        }
    }
}

/// Keeps an object and returns its number.
pub fn add<T: Opaque>(value: T::Value) -> usize {
    let entry: Arc<Entry<T::Value>> = Arc::new(Entry { value, broken: AtomicBool::new(false) });
    let mut objects = OBJECTS.write().unwrap_or_else(PoisonError::into_inner);
    loop {
        let number = NEXT.fetch_add(STEP, Ordering::Relaxed);
        // Numbers of 32 bits can begin again from the start.
        if number != 0 && !objects.contains_key(&number) {
            objects.insert(number, entry);
            return number;
        }
    }
}

fn entry<T: Opaque>(objects: &Objects, number: usize) -> Outcome<Arc<Entry<T::Value>>> {
    let name = T::NAME;
    if number == 0 {
        return Err(invalid(format!("a {name} is needed, but the pointer is null")));
    }
    let Some(found) = objects.get(&number) else {
        return Err(invalid(format!("this is not a {name}, or it was released before")));
    };
    let entry = Arc::clone(found).downcast();
    entry.map_err(|_| invalid(format!("this is an object of another kind, not a {name}")))
}

/// Looks an object up.
pub fn find<T: Opaque>(number: usize) -> Outcome<Ref<T::Value>> {
    let objects = OBJECTS.read().unwrap_or_else(PoisonError::into_inner);
    let entry = entry::<T>(&objects, number)?;
    if entry.broken.load(Ordering::Relaxed) {
        return Err(broken(T::NAME));
    }
    Ok(Ref { entry, unwinding: std::thread::panicking() })
}

/// The error for an object that a panic happened in.
pub fn broken(name: &str) -> rustscape::session::Error {
    let text = format!("this {name} cannot be used since an internal error happened in it");
    Diagnostic::error("internal", text).help("release it; others are not affected").into()
}

/// Forgets an object. If a function is using it, it goes when this ends.
pub fn remove<T: Opaque>(number: usize) -> Outcome<()> {
    let mut objects = OBJECTS.write().unwrap_or_else(PoisonError::into_inner);
    let entry = entry::<T>(&objects, number)?;
    let removed = objects.remove(&number);
    drop(objects);
    // This can call a function of the program, which may use other objects.
    drop((removed, entry));
    Ok(())
}

/// Says how many objects the program has not released yet.
///
/// This helps to find forgotten ones, which other tools do not report. Other
/// threads may make and release objects at the same time.
#[unsafe(no_mangle)]
pub extern "C" fn rustscape_object_count(count: Out<usize>) -> rustscape_status {
    call(|| {
        let objects = OBJECTS.read().unwrap_or_else(PoisonError::into_inner);
        count.put(objects.len(), "count")
    })
}
