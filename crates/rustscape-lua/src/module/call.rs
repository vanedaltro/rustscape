//! Calls from Lua into Rust, and the functions of the program that they call.

use std::cell::RefCell;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::atomic::{AtomicU64, Ordering};

use mlua::{Function, IntoLuaMulti, Lua, MultiValue, Table, Value};
use rustscape::HostError;

use super::arguments::{Arguments, kind, to_number};
use super::failure::{Answer, Failure, wrong};

/// The parts of `prelude.lua`.
#[derive(Clone)]
struct Prelude(Table);

/// Runs `prelude.lua`, once for each Lua state.
pub fn prepare(lua: &Lua) -> mlua::Result<()> {
    if lua.app_data_ref::<Prelude>().is_none() {
        let chunk = lua.load(include_str!("prelude.lua")).set_name("=rustscape");
        lua.set_app_data(Prelude(chunk.eval()?));
    }
    Ok(())
}

/// A part of `prelude.lua`.
pub fn prelude<T: mlua::FromLua>(lua: &Lua, name: &str) -> mlua::Result<T> {
    let table = lua.app_data_ref::<Prelude>().map(|own| own.0.clone());
    table.ok_or_else(|| mlua::Error::runtime("the module is not open"))?.raw_get(name)
}

/// How many calls into the module can be inside each other, through functions
/// of the program. `LuaJIT` has no limit of its own, and the stack would end:
/// each call needs up to 30 KiB, and a thread can have only 512 KiB.
const MOST_NESTED: usize = 10;

/// What belongs to one call into the module.
struct Frame {
    /// The state and coroutine that called.
    lua: Lua,
    /// What functions of the program raised during the call, by number. This is
    /// a table, because Rust can refer to only about 8000 values of `LuaJIT`.
    raised: Option<Table>,
}

thread_local! {
    /// The calls that this thread is in; a function of the program can call the
    /// module again.
    static FRAMES: RefCell<Vec<Frame>> = const { RefCell::new(Vec::new()) };
}

/// Ends the call when it goes out of scope.
struct Entered;

impl Entered {
    fn new(lua: &Lua) -> Self {
        let frame = Frame { lua: lua.clone(), raised: None };
        FRAMES.with_borrow_mut(|frames| frames.push(frame));
        Self
    }
}

impl Drop for Entered {
    fn drop(&mut self) {
        // Values must not be released while the list is borrowed.
        let last = FRAMES.with_borrow_mut(Vec::pop);
        drop(last);
    }
}

fn number() -> u64 {
    static LAST: AtomicU64 = AtomicU64::new(0);
    LAST.fetch_add(1, Ordering::Relaxed)
}

/// Makes a function for Lua. It takes at most `most` arguments, and raises
/// error objects.
pub fn function<R: IntoLuaMulti>(
    lua: &Lua,
    name: &'static str,
    most: usize,
    call: impl Fn(&Lua, &mut Arguments) -> Answer<R> + 'static,
) -> mlua::Result<Function> {
    let guarded = move |lua: &Lua, values: MultiValue| {
        let _entered = Entered::new(lua);
        let compute = || {
            if FRAMES.with_borrow(Vec::len) > MOST_NESTED {
                let text = "too many simulations wait for each other";
                return Err(wrong(text).help("a function starts a run that calls it again").into());
            }
            let mut arguments = Arguments::new(name, values, most)?;
            Ok(call(lua, &mut arguments)?.into_lua_multi(lua)?)
        };
        let answer = catch_unwind(AssertUnwindSafe(compute));
        match answer.unwrap_or_else(|panic| Err(Failure::panic(&*panic))) {
            Ok(mut values) => {
                values.push_front(Value::Boolean(true));
                Ok(values)
            }
            Err(failure) => (false, failure.table(lua)?).into_lua_multi(lua),
        }
    };
    prelude::<Function>(lua, "raising")?.call(lua.create_function(guarded)?)
}

/// The number of something that a function of the program raised.
struct Raised(u64);

/// The number of what a function raised, if the error comes from one.
pub fn raised(error: &HostError) -> Option<u64> {
    error.value::<Raised>().map(|own| own.0)
}

/// Keeps a value until the end of the present call. The engine can carry its
/// number, but no value of Lua.
pub fn stay(value: Value) -> mlua::Result<u64> {
    let own = number();
    keep(own, value)?;
    Ok(own)
}

/// What stays until the end of this call, such as what a function of the program
/// raised: the same value and not a copy.
pub fn original(wanted: u64) -> Option<Value> {
    let raised = FRAMES.with_borrow(|frames| frames.last()?.raised.clone())?;
    raised.raw_get(key(wanted)).ok()
}

/// A function of the program.
///
/// The engine keeps only its number. The function itself belongs to the Lua
/// object that uses it: held from Rust, a function that refers to its own
/// simulation could never be collected.
#[derive(Debug, Clone, Copy)]
pub struct Callback(mlua::Integer);

impl Callback {
    pub fn new(lua: &Lua, function: &Function) -> mlua::Result<Self> {
        Ok(Self(prelude::<Function>(lua, "number")?.call(function)?))
    }

    /// Calls the function with a value that is made for it.
    pub fn call_with(
        self,
        make: impl FnOnce(&Lua) -> mlua::Result<Value>,
    ) -> Result<Value, HostError> {
        let lua = FRAMES.with_borrow(|frames| frames.last().map(|frame| frame.lua.clone()));
        let lua = lua.ok_or_else(|| failed("a function of Lua was called from another thread"))?;
        self.call(make(&lua).map_err(|error| failed(&error.to_string()))?)
    }

    /// Calls the function in the coroutine that called the module.
    pub fn call(self, arguments: impl IntoLuaMulti) -> Result<Value, HostError> {
        let lua = FRAMES.with_borrow(|frames| frames.last().map(|frame| frame.lua.clone()));
        let Some(lua) = lua else {
            return Err(failed("a function of Lua was called from another thread"));
        };
        let attempt = || -> mlua::Result<(bool, Value)> {
            let mut values = arguments.into_lua_multi(&lua)?;
            values.push_front(Value::Integer(self.0));
            prelude::<Function>(&lua, "call")?.call(values)
        };
        match attempt() {
            Ok((true, value)) => Ok(value),
            Ok((false, value)) => Err(raise(value)),
            Err(error) => Err(failed(&error.to_string())),
        }
    }

    /// Calls a function that gives a number.
    pub fn number(self, arguments: impl IntoLuaMulti) -> Result<f64, HostError> {
        let value = self.call(arguments)?;
        to_number(&value).ok_or_else(|| {
            failed(&format!("the function gave {} instead of a number", kind(&value)))
        })
    }
}

/// Keys are texts, because numbers of `LuaJIT` are exact only up to 2^53.
fn key(number: u64) -> String {
    format!("{number:x}")
}

fn failed(text: &str) -> HostError {
    HostError::new(text, ())
}

/// Notes a value that was raised for the end of the present call.
fn raise(value: Value) -> HostError {
    let text = match &value {
        // Other bindings and programs often raise tables with this field.
        Value::Table(table) if !has_text(table) => match table.raw_get("message") {
            Ok(Value::String(text)) => text.to_string_lossy(),
            _ => "it raised a table".to_owned(),
        },
        Value::String(text) => text.to_string_lossy(),
        value => value.to_string().unwrap_or_else(|_| format!("it raised {}", kind(value))),
    };
    let own = number();
    // Without memory for it, the error has only its text.
    let _ = keep(own, value);
    HostError::new(text, Raised(own))
}

fn keep(own: u64, value: Value) -> mlua::Result<()> {
    let last =
        |frames: &Vec<Frame>| frames.last().map(|frame| (frame.lua.clone(), frame.raised.clone()));
    let Some((lua, raised)) = FRAMES.with_borrow(last) else { return Ok(()) };
    // A new table can start the collector and with it functions of the program
    // that use the module, so the list of calls must not be borrowed.
    let table = raised.map_or_else(|| lua.create_table(), Ok)?;
    table.raw_set(key(own), value)?;
    FRAMES.with_borrow_mut(|frames| {
        if let Some(frame) = frames.last_mut() {
            frame.raised = Some(table);
        }
    });
    Ok(())
}

fn has_text(table: &Table) -> bool {
    table.metatable().is_some_and(|own| own.contains_key("__tostring").unwrap_or(false))
}
