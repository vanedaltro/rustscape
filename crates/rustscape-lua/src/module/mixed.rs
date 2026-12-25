//! Models with a digital and an analog part.

use mlua::{Lua, Table, Value};
use rustscape::session::{
    Edge, End, Link, MixedModel, MixedOptions, MixedSimulation, MixedSnapshot, Simulation, level,
};
use rustscape::verilog::{Flow, InsertedConverter};

use super::arguments::{Arguments, Given};
use super::failure::{Answer, messages, wrong};
use super::object::{Class, Methods, create};
use super::project::{COMPILING, compile_options};
use super::simulation::{
    Analog, Canceller, add_found, add_inputs, add_snapshots, ending, options as run_options,
};
use super::tables::{list, record, signals, trace};

/// Reads the options of `mixed`.
pub fn mixed_options(arguments: &mut Arguments) -> Answer<MixedOptions> {
    let known = [&["rules", "detailed", "links"][..], &COMPILING].concat();
    let given = arguments.options(&known)?;
    let mut own = MixedOptions { compile: compile_options(&given)?, ..MixedOptions::default() };
    given.read("rules", &mut own.rules, |given| given.text().map(Some))?;
    given.read("detailed", &mut own.detailed, Given::boolean)?;
    given.read("links", &mut own.links, links)?;
    Ok(own)
}

/// Links such as `{ from = { pin = "on" }, to = { levels = "u", low = 0, high = 5 } }`.
pub fn links(given: &Given) -> Answer<Vec<Link>> {
    given.list(|given| {
        let own = given.fields(&["from", "to"])?;
        Ok(Link::new(end(own.need("from")?)?, end(own.need("to")?)?))
    })
}

fn end(given: &Given) -> Answer<End> {
    let kinds = ["pin", "net", "levels", "threshold", "number"];
    let own = given.fields(&[&kinds[..], &["low", "high", "rising", "falling"][..]].concat())?;
    let found: Vec<_> =
        kinds.iter().filter_map(|kind| own.get(kind).map(|name| (*kind, name))).collect();
    let &[(kind, name)] = found.as_slice() else {
        let text =
            "the end of a link needs one of `pin`, `net`, `levels`, `threshold` and `number`";
        return Err(wrong(text).into());
    };
    let (mut low, mut high) = (0.0, 0.0);
    let allowed: &[&str] = match kind {
        "levels" => {
            (low, high) = (own.need("low")?.number()?, own.need("high")?.number()?);
            &["low", "high"]
        }
        "threshold" => {
            high = own.need("rising")?.number()?;
            low = high;
            own.read("falling", &mut low, Given::number)?;
            &["rising", "falling"]
        }
        _ => &[],
    };
    for option in ["low", "high", "rising", "falling"] {
        if own.get(option).is_some() && !allowed.contains(&option) {
            let text = format!("`{option}` has no meaning for an end of the kind `{kind}`");
            return Err(wrong(text).into());
        }
    }
    Ok(End::of_kind(kind, &name.text()?, low, high)?)
}

fn converter(lua: &Lua, own: &InsertedConverter) -> mlua::Result<Table> {
    let parameters = lua.create_table()?;
    own.parameters
        .iter()
        .try_for_each(|(name, value)| parameters.raw_set(name.as_str(), value.as_str()))?;
    let flow = match own.flow {
        Flow::ToDigital => "to-digital",
        Flow::ToAnalog => "to-analog",
        Flow::Both => "both",
    };
    record!(lua, {
        path: own.path.as_str(),
        module: own.module.as_str(),
        rule: own.rule.as_str(),
        flow: flow,
        analog: own.disciplines.0.as_str(),
        digital: own.disciplines.1.as_str(),
        above: own.above.as_str(),
        below: own.below.clone(),
        parameters: parameters,
    })
}

impl Class for MixedModel {
    const NAME: &'static str = "mixed model";

    fn describe(&self) -> String {
        format!("`{}`", self.analog().name())
    }

    fn add_methods(methods: &Methods<Self>) -> mlua::Result<()> {
        methods.read("analog", 0, |lua, own, _| create(lua, own.analog().clone()))?;
        methods.read("digital", 0, |lua, own, _| {
            let made = own.digital().cloned().map(|own| create(lua, own)).transpose()?;
            Ok(made.map_or(Value::Nil, Value::UserData))
        })?;
        methods.read("pins", 0, |_, own, _| Ok(own.pins().to_vec()))?;
        methods.read("converters", 0, |lua, own, _| {
            Ok(list(lua, own.converters(), |own| converter(lua, own))?)
        })?;
        methods.read("warnings", 0, |lua, own, _| Ok(messages(lua, own.warnings())?))?;
        methods.read("simulate", 1, |lua, own, arguments| {
            create(lua, own.simulate(&run_options(arguments)?)?)
        })
    }
}

impl Analog for MixedSimulation {
    fn analog(&self) -> &Simulation {
        self.analog()
    }

    fn analog_mut(&mut self) -> &mut Simulation {
        self.analog_mut()
    }
}

impl Class for MixedSimulation {
    const NAME: &'static str = "mixed run";

    fn describe(&self) -> String {
        format!("of `{}` at {} s", self.analog().model().name(), self.time())
    }

    fn add_methods(methods: &Methods<Self>) -> mlua::Result<()> {
        add_inputs(methods)?;
        add_running(methods)?;
        add_found(methods)?;
        add_digital(methods)?;
        methods.change("take_messages", 0, |lua, own, _| {
            Ok(list(
                lua,
                own.take_messages(),
                |own| record!(lua, { time: own.time, level: level(own.level), text: own.text }),
            )?)
        })?;
        add_snapshots(methods, Self::snapshot, Self::restore)
    }
}

fn add_running(methods: &Methods<MixedSimulation>) -> mlua::Result<()> {
    methods.change("start", 0, |_, own, _| Ok(own.start()?))?;
    methods.change("advance_to", 1, |_, own, arguments| {
        Ok(ending(own.advance_to(arguments.next("time").number()?)?))
    })?;
    methods.change("advance_by", 1, |_, own, arguments| {
        Ok(ending(own.advance_by(arguments.next("time").number()?)?))
    })?;
    methods.change("run", 0, |_, own, _| Ok(ending(own.run()?)))?;
    methods.change("finish", 0, |_, own, _| Ok(own.finish()?))?;
    methods.read("time", 0, |_, own, _| Ok(own.time()))?;
    methods.read("canceller", 0, |lua, own, _| create(lua, Canceller(own.canceller())))?;
    methods.change("exchange", 2, |lua, own, arguments| {
        let edges = arguments.next("edges").list(edge)?;
        let pins = own.model().pins().len();
        if let Some(edge) = edges.iter().find(|edge| edge.pin >= pins) {
            return Err(wrong(format!("there is no pin {}", edge.pin + 1)).into());
        }
        let changed = own.exchange(&edges, arguments.next("time").whole()?)?;
        Ok(list(
            lua,
            changed,
            |own| record!(lua, { time: own.time, pin: own.pin + 1, level: own.level }),
        )?)
    })?;
    methods.read("level", 1, |_, own, arguments| {
        let position = arguments.next("pin").count()?;
        let level = position.checked_sub(1).and_then(|index| own.level(index));
        Ok(level.ok_or_else(|| wrong(format!("there is no pin {position}")))?)
    })
}

/// A change of a pin, whose position is counted from one.
fn edge(given: &Given) -> Answer<Edge> {
    let own = given.fields(&["time", "pin", "level"])?;
    let pin = own.need("pin")?;
    let position = pin.count()?.checked_sub(1);
    let position = position.ok_or_else(|| pin.refuse("a position from 1 on"))?;
    let (time, level) = (own.need("time")?.whole()?, own.need("level")?.boolean()?);
    Ok(Edge { time, pin: position, level })
}

fn add_digital(methods: &Methods<MixedSimulation>) -> mlua::Result<()> {
    methods.read("signals", 0, |lua, own, _| Ok(signals(lua, own.signals())?))?;
    methods.read("digital_value", 1, |_, own, arguments| {
        Ok(own.digital_value(&arguments.next("name").text()?)?)
    })?;
    methods.read("digital_bits", 1, |_, own, arguments| {
        Ok(own.digital_bits(&arguments.next("name").text()?)?)
    })?;
    methods.change("set_digital", 2, |_, own, arguments| {
        let name = arguments.next("name").text()?;
        Ok(own.set_digital_value(&name, arguments.next("value").number()?)?)
    })?;
    methods.change("set_digital_bits", 2, |_, own, arguments| {
        let name = arguments.next("name").text()?;
        Ok(own.set_digital_bits(&name, &arguments.next("bits").text()?)?)
    })?;
    methods.change("undrive_digital", 1, |_, own, arguments| {
        Ok(own.undrive_digital(&arguments.next("name").text()?)?)
    })?;
    methods.change("record_digital", 2, |_, own, arguments| {
        let record = arguments.next("record").texts()?;
        let without = arguments.next_if("without").map(|given| given.texts()).transpose()?;
        Ok(own.record_digital(&record, &without.unwrap_or_default())?)
    })?;
    methods.read("trace", 1, |lua, own, arguments| {
        Ok(trace(lua, own.trace(&arguments.next("name").text()?)?)?)
    })?;
    methods.read("save_digital", 1, |_, own, arguments| {
        Ok(own.save_digital(arguments.next("path").text()?)?)
    })
}

impl Class for MixedSnapshot {
    const NAME: &'static str = "mixed snapshot";

    fn describe(&self) -> String {
        "of a mixed run".into()
    }

    fn add_methods(_: &Methods<Self>) -> mlua::Result<()> {
        Ok(())
    }
}
