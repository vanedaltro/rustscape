//! Looking at a run while it goes on, and repeating what changed in it.

use mlua::{Lua, Table};
use rustscape::Pose;
use rustscape::session::{
    InputChange, Picture, RunState, Watch, WatchOptions, read_changes, write_changes,
};

use super::arguments::{Arguments, Given};
use super::failure::Answer;
use super::object::{Class, Methods, create};
use super::simulation::{Running, ending};
use super::tables::{channels, list, numbers, record};

/// Follows a run between the parts of an advance.
pub struct Looking(Watch);

impl Class for Looking {
    const NAME: &'static str = "watch";

    fn describe(&self) -> String {
        "of a simulation".into()
    }

    fn add_methods(methods: &Methods<Self>) -> mlua::Result<()> {
        methods.read("bodies", 0, |lua, own, _| {
            Ok(lua.create_sequence_from(own.0.bodies().iter().map(String::as_str))?)
        })?;
        methods.read("variables", 0, |lua, own, _| Ok(channels(lua, own.0.variables())?))?;
        methods.change("latest", 0, |lua, own, _| {
            Ok(own.0.latest().map(|own| picture(lua, &own)).transpose()?)
        })?;
        methods.read("is_over", 0, |_, own, _| Ok(own.0.is_over()))?;
        methods.read("pause", 0, |_, own, _| {
            own.0.pause();
            Ok(())
        })?;
        methods.read("resume", 0, |_, own, _| {
            own.0.resume();
            Ok(())
        })?;
        methods.read("is_paused", 0, |_, own, _| Ok(own.0.is_paused()))?;
        methods.read("pace", 0, |_, own, _| Ok(own.0.pace()))?;
        methods.read("set_pace", 1, |_, own, arguments| {
            let pace = arguments.next_if("pace").map(|own| own.number()).transpose()?;
            Ok(own.0.set_pace(pace)?)
        })?;
        methods.read("set", 3, |_, own, arguments| {
            let name = arguments.next("name").text()?;
            let (value, unit) = (arguments.next("value").number()?, arguments.unit()?);
            Ok(own.0.set(&name, value, unit.as_deref())?)
        })
    }
}

fn picture(lua: &Lua, own: &Picture) -> mlua::Result<Table> {
    let place = |own: &Pose| record!(lua, { position: numbers(lua, &own.position)?, turn: numbers(lua, &own.turn)? });
    let state = match own.state {
        RunState::Paused => "paused",
        RunState::Resting => "resting",
        _ => "running",
    };
    record!(lua, {
        time: own.time,
        places: list(lua, &own.places, place)?,
        values: numbers(lua, &own.values)?,
        behind: own.behind,
        state: state,
        number: own.number,
    })
}

fn noted(lua: &Lua, changes: &[InputChange]) -> mlua::Result<Table> {
    list(
        lua,
        changes,
        |own| record!(lua, { time: own.time, name: own.name.as_str(), value: own.value }),
    )
}

fn given(changes: &Given) -> Answer<Vec<InputChange>> {
    changes.list(|own| {
        let own = own.fields(&["time", "name", "value"])?;
        let (time, name) = (own.need("time")?.number()?, own.need("name")?.text()?);
        Ok(InputChange::new(time, name, own.need("value")?.number()?))
    })
}

/// Adds what a simulation can do for those who look at it.
pub fn add(methods: &Methods<Running>) -> mlua::Result<()> {
    methods.change("watch", 1, |lua, own, arguments| {
        let given = arguments.options(&["variables", "rate", "pace", "paused"])?;
        let mut options = WatchOptions::default();
        given.read("variables", &mut options.variables, Given::texts)?;
        given.read("rate", &mut options.rate, Given::number)?;
        given.read("pace", &mut options.pace, |given| given.number().map(Some))?;
        given.read("paused", &mut options.paused, Given::boolean)?;
        create(lua, Looking(own.0.watch(&options)?))
    })?;
    methods.change("advance_for", 2, |_, own, arguments| {
        let time = arguments.next("time").number()?;
        Ok(own.0.advance_for(time, arguments.next("seconds").number()?)?.map(ending))
    })?;
    methods.read("changes", 0, |lua, own, _| Ok(noted(lua, own.0.changes())?))?;
    // `repeat` is a word of the language.
    methods.change("repeat_changes", 1, |_, own, arguments| {
        Ok(own.0.repeat(&given(&arguments.next("changes"))?)?)
    })
}

/// `rustscape.write_changes(changes)`
pub fn write(_: &Lua, arguments: &mut Arguments) -> Answer<String> {
    Ok(write_changes(&given(&arguments.next("changes"))?))
}

/// `rustscape.read_changes(text)`
pub fn read(lua: &Lua, arguments: &mut Arguments) -> Answer<Table> {
    Ok(noted(lua, &read_changes(&arguments.next("text").text()?)?)?)
}
