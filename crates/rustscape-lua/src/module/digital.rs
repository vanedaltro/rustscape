//! Designs in digital Verilog.

use mlua::{Lua, Table};
use rustscape::session::{
    DigitalModel, DigitalOptions, DigitalSignal, DigitalSimulation, DigitalSnapshot,
};

use super::arguments::{Arguments, Given};
use super::failure::{Answer, messages};
use super::object::{Class, Methods, Object, create};
use super::simulation::{Canceller, ending};
use super::tables::{list, numbers, record, written};

impl Class for DigitalModel {
    const NAME: &'static str = "digital model";

    fn describe(&self) -> String {
        "of a design in digital Verilog".into()
    }

    fn add_methods(methods: &Methods<Self>) -> mlua::Result<()> {
        methods.read("warnings", 0, |lua, own, _| Ok(messages(lua, own.warnings())?))?;
        methods.read("simulate", 1, |lua, own, arguments| {
            create(lua, own.simulate(&options(arguments)?)?)
        })
    }
}

fn options(arguments: &mut Arguments) -> Answer<DigitalOptions> {
    let given = arguments.options(&["stop", "record", "without"])?;
    let mut own = DigitalOptions::default();
    given.read("stop", &mut own.stop, |given| given.number().map(Some))?;
    given.read("record", &mut own.record, Given::texts)?;
    given.read("without", &mut own.without, Given::texts)?;
    Ok(own)
}

impl Class for DigitalSimulation {
    const NAME: &'static str = "digital run";

    fn describe(&self) -> String {
        format!("at {} s", self.time())
    }

    fn add_methods(methods: &Methods<Self>) -> mlua::Result<()> {
        add_running(methods)?;
        add_values(methods)?;
        add_records(methods)
    }
}

fn add_running(methods: &Methods<DigitalSimulation>) -> mlua::Result<()> {
    methods.change("advance_to", 1, |_, own, arguments| {
        Ok(ending(own.advance_to(arguments.next("time").number()?)?))
    })?;
    methods.change("advance_by", 1, |_, own, arguments| {
        Ok(ending(own.advance_by(arguments.next("time").number()?)?))
    })?;
    methods.change("run", 0, |_, own, _| Ok(ending(own.run()?)))?;
    methods.read("time", 0, |_, own, _| Ok(own.time()))?;
    methods.read("next_time", 0, |_, own, _| Ok(own.next_time()))?;
    methods.read("precision", 0, |_, own, _| Ok(own.precision()))?;
    methods.read("canceller", 0, |lua, own, _| create(lua, Canceller(own.canceller())))?;
    methods.change("snapshot", 0, |lua, own, _| create(lua, own.snapshot()))?;
    methods.change("restore", 1, |_, own, arguments| {
        let snapshot: Object<DigitalSnapshot> = arguments.next("snapshot").object()?;
        Ok(own.restore(&*snapshot.value()?)?)
    })
}

fn add_values(methods: &Methods<DigitalSimulation>) -> mlua::Result<()> {
    methods
        .read("signals", 0, |lua, own, _| Ok(list(lua, own.signals(), |own| signal(lua, own))?))?;
    methods.read(
        "value",
        1,
        |_, own, arguments| Ok(own.value(&arguments.next("name").text()?)?),
    )?;
    methods.read("bits", 1, |_, own, arguments| Ok(own.bits(&arguments.next("name").text()?)?))?;
    methods.change("set", 2, |_, own, arguments| {
        let name = arguments.next("name").text()?;
        Ok(own.set(&name, arguments.next("value").number()?)?)
    })?;
    methods.change("set_bits", 2, |_, own, arguments| {
        let name = arguments.next("name").text()?;
        Ok(own.set_bits(&name, &arguments.next("bits").text()?)?)
    })?;
    methods
        .change("undrive", 1, |_, own, arguments| Ok(own.undrive(&arguments.next("name").text()?)?))
}

fn add_records(methods: &Methods<DigitalSimulation>) -> mlua::Result<()> {
    methods.change("take_messages", 0, |lua, own, _| Ok(written(lua, own.take_messages())?))?;
    methods.read("trace", 1, |lua, own, arguments| {
        let own = own.trace(&arguments.next("name").text()?)?;
        Ok(record!(lua, {
            times: numbers(lua, &own.times)?,
            values: numbers(lua, &own.values)?,
            bits: own.bits,
        })?)
    })?;
    methods.read("save", 1, |_, own, arguments| Ok(own.save(arguments.next("path").text()?)?))
}

fn signal(lua: &Lua, own: DigitalSignal) -> mlua::Result<Table> {
    let pair = |own: (i64, i64)| lua.create_sequence_from([own.0, own.1]);
    record!(lua, {
        name: own.name,
        kind: own.kind,
        width: own.width,
        is_signed: own.signed,
        range: own.range.map(pair).transpose()?,
        elements: own.elements.map(pair).transpose()?,
    })
}

impl Class for DigitalSnapshot {
    const NAME: &'static str = "digital snapshot";

    fn describe(&self) -> String {
        "of a digital run".into()
    }

    fn add_methods(_: &Methods<Self>) -> mlua::Result<()> {
        Ok(())
    }
}
