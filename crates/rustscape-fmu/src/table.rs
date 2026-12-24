//! Instances and saved states by the numbers that the tool holds.

use std::collections::HashMap;
use std::ffi::c_void;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, LazyLock, Mutex, MutexGuard, PoisonError, RwLock, Weak};

use rustscape_fmi::standard::Status;
use rustscape_fmi::{Failure, Instance, Outcome, Saved, Unit};

use crate::callback::Logger;

/// `fmi3Instance` or `fmi3FMUState`: a number that is never used as an address.
#[repr(transparent)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Handle(pub *mut c_void);

impl Handle {
    pub const NONE: Self = Self(std::ptr::null_mut());

    fn new(number: usize) -> Self {
        Self(std::ptr::without_provenance_mut(number))
    }

    fn number(self) -> usize {
        self.0.addr()
    }
}

struct Slot {
    instance: Mutex<Instance>,
    logger: Logger,
}

static INSTANCES: LazyLock<RwLock<HashMap<usize, Arc<Slot>>>> = LazyLock::new(RwLock::default);
/// Each belongs to an instance.
static STATES: LazyLock<Mutex<HashMap<usize, (usize, Saved)>>> = LazyLock::new(Mutex::default);
/// Loaded units by their place and token.
type Units = HashMap<(PathBuf, String), Weak<Unit>>;
/// Instances of the same unit share its compiled model.
static UNITS: LazyLock<Mutex<Units>> = LazyLock::new(Mutex::default);

/// A number that looks like an aligned address and is never given out again.
fn next() -> usize {
    static NEXT: AtomicUsize = AtomicUsize::new(16);
    NEXT.fetch_add(16, Ordering::Relaxed)
}

fn locked<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    // Nothing that can panic happens while one of the tables is locked.
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

/// The unit that was extracted to a place, loaded at most once at a time.
fn unit(resources: PathBuf, token: String) -> Result<Arc<Unit>, String> {
    let key = (resources, token);
    if let Some(unit) = locked(&UNITS).get(&key).and_then(Weak::upgrade) {
        return Ok(unit);
    }
    let unit = Arc::new(Unit::load(&key.0, &key.1)?);
    let mut units = locked(&UNITS);
    units.retain(|_, unit| unit.strong_count() > 0);
    units.insert(key, Arc::downgrade(&unit));
    Ok(unit)
}

/// Makes an instance. If that fails, the logger says why.
pub fn add(
    name: Option<String>,
    resources: Option<String>,
    token: Option<String>,
    logger: Logger,
    make: impl FnOnce(Arc<Unit>) -> Outcome<Instance>,
) -> Handle {
    let work = || {
        let (Some(resources), Some(token)) = (resources, token) else {
            return Err("the path of the resources or the token is missing".to_owned());
        };
        make(unit(resources.into(), token)?).map_err(|failure| reason(&failure).to_owned())
    };
    let result = catch_unwind(AssertUnwindSafe(work));
    let result = result.unwrap_or_else(|_| Err("internal error; please report it".to_owned()));
    match result {
        Ok(instance) => {
            let number = next();
            let slot = Arc::new(Slot { instance: Mutex::new(instance), logger });
            let mut instances = INSTANCES.write().unwrap_or_else(PoisonError::into_inner);
            instances.insert(number, slot);
            Handle::new(number)
        }
        Err(text) => {
            let name = name.unwrap_or_default();
            logger.send(Status::Error, &format!("`{name}` cannot be instantiated: {text}"));
            Handle::NONE
        }
    }
}

fn reason(failure: &Failure) -> &str {
    let (Failure::Discard(text) | Failure::Error(text)) = failure;
    text
}

fn find(handle: Handle) -> Option<Arc<Slot>> {
    let instances = INSTANCES.read().unwrap_or_else(PoisonError::into_inner);
    instances.get(&handle.number()).cloned()
}

/// Runs the body of an exported function with an instance, and sends its
/// messages afterwards, when the instance can be used again.
pub fn with(handle: Handle, body: impl FnOnce(&mut Instance) -> Outcome) -> Status {
    let Some(slot) = find(handle) else { return Status::Error };
    let work = || {
        let mut instance = slot.instance.lock().map_err(|_| ())?;
        let result = body(&mut instance);
        Ok::<_, ()>((result, instance.take_messages()))
    };
    let Ok(Ok((result, messages))) = catch_unwind(AssertUnwindSafe(work)) else {
        slot.logger.send(Status::Fatal, "internal error in this instance; please report it");
        return Status::Fatal;
    };
    for (status, text) in &messages {
        slot.logger.send(*status, text);
    }
    let status = match &result {
        Ok(()) => return Status::Ok,
        Err(Failure::Discard(_)) => Status::Discard,
        Err(Failure::Error(_)) => Status::Error,
    };
    if let Err(failure) = &result {
        slot.logger.send(status, reason(failure));
    }
    status
}

/// A mistake in the use of the interface.
pub fn wrong(text: String) -> Failure {
    Failure::Error(text)
}

/// Chooses whether warnings are sent.
pub fn choose_warnings(handle: Handle, warnings: bool) {
    if let Some(slot) = find(handle) {
        slot.logger.choose(warnings);
    }
}

/// Frees an instance with everything that it saved.
pub fn remove(handle: Handle) {
    let slot = INSTANCES.write().unwrap_or_else(PoisonError::into_inner).remove(&handle.number());
    let mut states = locked(&STATES);
    let own: Vec<usize> = states
        .iter()
        .filter(|(_, (instance, _))| *instance == handle.number())
        .map(|(number, _)| *number)
        .collect();
    let own: Vec<_> = own.iter().map(|number| states.remove(number)).collect();
    drop(states);
    // A panic while something is freed must not reach the tool.
    let _ = catch_unwind(AssertUnwindSafe(move || drop((slot, own))));
}

/// Keeps a saved state, in the place of an older one if there is one.
pub fn keep(owner: Handle, old: Handle, state: Saved) -> Handle {
    let mut states = locked(&STATES);
    let known = states.get(&old.number()).is_some_and(|(own, _)| *own == owner.number());
    let handle = if known { old } else { Handle::new(next()) };
    states.insert(handle.number(), (owner.number(), state));
    handle
}

/// A copy of a saved state of an instance.
pub fn saved(owner: Handle, state: Handle) -> Result<Saved, String> {
    let states = locked(&STATES);
    let own = states.get(&state.number()).filter(|(own, _)| *own == owner.number());
    own.map(|(_, saved)| saved.clone())
        .ok_or_else(|| "this is no saved state of this instance".to_owned())
}

/// Frees a saved state.
pub fn forget(owner: Handle, state: Handle) -> Result<(), String> {
    if state == Handle::NONE {
        return Ok(());
    }
    saved(owner, state)?;
    let old = locked(&STATES).remove(&state.number());
    drop(old);
    Ok(())
}
