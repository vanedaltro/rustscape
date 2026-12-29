//! The module for Lua.

mod arguments;
mod assembly;
mod call;
mod digital;
mod failure;
mod faults;
mod linear;
mod mixed;
mod netlist;
mod network;
mod object;
mod optimise;
mod periodic;
mod project;
mod results;
mod simulation;
mod study;
mod tables;
mod unit;
mod watch;

use std::ffi::c_int;

use mlua::{Function, Lua, Table};
use rustscape::session::{Project, hertz, seconds};

use arguments::Arguments;
use call::{function, prelude, prepare};
use failure::Answer;
use object::create;
use study::StopHandle;

/// Opens the module; Lua calls this for `require "rustscape"`.
///
/// # Safety
///
/// `state` must be a valid state of the version of Lua that the module was
/// built for.
#[expect(unsafe_code, reason = "Lua finds the function by its name and gives a raw state")]
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn luaopen_rustscape(state: *mut mlua::lua_State) -> c_int {
    // SAFETY: Lua calls this with its own valid state, as `require` does for
    // every module, and expects one value on the stack, which this leaves there.
    unsafe { Lua::entrypoint1(state, open) }
}

fn open(lua: &Lua) -> mlua::Result<Table> {
    prepare(lua)?;
    let module = lua.create_table()?;
    module.raw_set("version", env!("CARGO_PKG_VERSION"))?;
    module.raw_set("is_error", prelude::<Function>(lua, "is_error")?)?;
    add(lua, &module, "project", 0, |lua, _| create(lua, Project::new()))?;
    add(lua, &module, "open", 1, |lua, arguments| {
        create(lua, Project::open(arguments.next("path").text()?)?)
    })?;
    add(lua, &module, "from_text", 2, |lua, arguments| {
        let (path, text) = (arguments.next("path").text()?, arguments.next("text").text()?);
        create(lua, Project::from_text(&path, &text))
    })?;
    add(lua, &module, "netlist", 2, netlist::open)?;
    add(lua, &module, "netlist_from_text", 3, netlist::from_text)?;
    add(lua, &module, "assembly", 1, assembly::open)?;
    add(lua, &module, "assembly_from_text", 2, assembly::from_text)?;
    add(lua, &module, "network", 1, network::open)?;
    add(lua, &module, "network_from_text", 2, network::from_text)?;
    add(lua, &module, "network_from_matrices", 3, network::from_matrices)?;
    add(lua, &module, "line", 3, network::line)?;
    add(lua, &module, "line_on_board", 4, network::line_on_board)?;
    add(lua, &module, "line_with_impedances", 4, network::line_with_impedances)?;
    add(lua, &module, "hertz", 1, |_, arguments| Ok(hertz(&arguments.next("text").text()?)?))?;
    add(lua, &module, "seconds", 1, |_, arguments| Ok(seconds(&arguments.next("text").text()?)?))?;
    add(lua, &module, "write_changes", 1, watch::write)?;
    add(lua, &module, "read_changes", 1, watch::read)?;
    add(lua, &module, "stop", 0, |lua, _| create(lua, StopHandle::default()))?;
    add(lua, &module, "logarithmic", 3, |lua, arguments| {
        Ok(lua.create_sequence_from(frequencies(arguments)?)?)
    })?;
    add(lua, &module, "grid", 1, study::grid)?;
    add(lua, &module, "list", 2, study::list)?;
    add(lua, &module, "random", 3, study::random)?;
    add(lua, &module, "fit", 3, study::fit_several)?;
    Ok(module)
}

fn add<R: mlua::IntoLuaMulti>(
    lua: &Lua,
    module: &Table,
    name: &'static str,
    most: usize,
    call: impl Fn(&Lua, &mut Arguments) -> Answer<R> + 'static,
) -> mlua::Result<()> {
    module.raw_set(name, function(lua, name, most, call)?)
}

fn frequencies(arguments: &mut Arguments) -> Answer<Vec<f64>> {
    let (from, to) = (arguments.next("from").number()?, arguments.next("to").number()?);
    let per_decade = arguments.next("per_decade");
    let count = per_decade.whole()?;
    let count =
        u32::try_from(count).map_err(|_| per_decade.refuse("a number from 1 to 4294967295"))?;
    Ok(rustscape::session::logarithmic(from, to, count)?)
}
