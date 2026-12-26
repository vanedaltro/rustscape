//! Recorded results.

use mlua::{Lua, Table, Value};
use rustscape::results::ExportUnits;
use rustscape::session::{Error, Results};

use super::arguments::Arguments;
use super::arguments::{Given, kind, to_number};
use super::failure::{Answer, wrong};
use super::object::{Class, Methods, create};
use super::tables::{channels, list, numbers, record};

/// One recorded variable or the times, without a copy.
pub struct Column {
    results: Results,
    /// The position among the columns, or the times.
    index: Option<usize>,
}

impl Column {
    fn values(&self) -> Result<&[f64], Error> {
        match self.index {
            Some(index) => self.results.column_at(index),
            None => self.results.times(),
        }
    }

    fn name(&self) -> &str {
        self.index.map_or("time", |index| &self.results.inner().columns()[index].name)
    }
}

/// The position from zero on that a key stands for, if it is a number from one
/// on.
pub fn position(key: &Value) -> Option<usize> {
    let given = Given::new("", key.clone());
    to_number(key)?;
    given.count().ok()?.checked_sub(1)
}

impl Class for Column {
    const NAME: &'static str = "column";
    const IS_LIST: bool = true;

    fn describe(&self) -> String {
        format!("`{}` with {} values", self.name(), self.results.len())
    }

    fn length(&self) -> Answer<usize> {
        Ok(self.results.len())
    }

    fn item(&self, _: &Lua, key: &Value) -> Answer<Value> {
        if to_number(key).is_none() {
            let text = format!("a column has no {}", described(key));
            return Err(wrong(text).help("index it with whole numbers from 1 on").into());
        }
        let value = position(key).map(|row| Ok::<_, Error>(self.values()?.get(row).copied()));
        Ok(value.transpose()?.flatten().map_or(Value::Nil, Value::Number))
    }

    fn add_methods(methods: &Methods<Self>) -> mlua::Result<()> {
        methods.read("name", 0, |_, own, _| Ok(own.name().to_owned()))?;
        methods.read("values", 0, |lua, own, _| Ok(numbers(lua, own.values()?)?))
    }
}

fn described(key: &Value) -> String {
    match key {
        Value::String(text) => format!("`{}`", text.to_string_lossy()),
        other => kind(other),
    }
}

/// One recorded moment as a table.
fn row(lua: &Lua, own: &Results, row: usize) -> Answer<Value> {
    let Some(time) = own.times()?.get(row).copied() else { return Ok(Value::Nil) };
    let table = lua.create_table()?;
    for (k, column) in own.inner().columns().iter().enumerate() {
        table.raw_set(column.name.as_str(), own.column_at(k)?.get(row).copied())?;
    }
    table.raw_set("time", time)?;
    Ok(Value::Table(table))
}

fn column(lua: &Lua, own: &Results, name: &str) -> Answer<Value> {
    let column = Column { index: Some(own.index(name)?), results: own.clone() };
    // Reports now if the values are not in memory.
    column.values()?;
    Ok(Value::UserData(create(lua, column)?))
}

impl Class for Results {
    const NAME: &'static str = "results";
    const IS_LIST: bool = true;

    fn describe(&self) -> String {
        format!("of `{}` with {} rows", self.model(), self.len())
    }

    fn length(&self) -> Answer<usize> {
        Ok(self.len())
    }

    /// A number stands for a row, and a name for a column.
    fn item(&self, lua: &Lua, key: &Value) -> Answer<Value> {
        if to_number(key).is_some() {
            return position(key).map_or(Ok(Value::Nil), |k| row(lua, self, k));
        }
        column(lua, self, &Given::new("a key of results", key.clone()).text()?)
    }

    fn add_methods(methods: &Methods<Self>) -> mlua::Result<()> {
        methods.read("model", 0, |_, own, _| Ok(own.model().to_owned()))?;
        methods.read("columns", 0, |lua, own, _| Ok(channels(lua, &own.columns())?))?;
        methods.read("times", 0, |lua, own, _| {
            own.times()?;
            create(lua, Column { results: own.clone(), index: None })
        })?;
        methods.read("column", 1, |lua, own, arguments| {
            column(lua, own, &arguments.next("name").text()?)
        })?;
        methods.read("values", 2, |lua, own, arguments| {
            let (name, unit) = (arguments.next("name").text()?, arguments.unit()?);
            Ok(numbers(lua, &own.values(&name, unit.as_deref())?)?)
        })?;
        methods.read("phasor_frequency", 0, |_, own, _| Ok(own.phasor_frequency()))?;
        methods.read("amplitude", 2, |lua, own, arguments| {
            let (name, unit) = (arguments.next("name").text()?, arguments.unit()?);
            Ok(numbers(lua, &own.amplitude(&name, unit.as_deref())?)?)
        })?;
        methods.read("phase", 1, |lua, own, arguments| {
            Ok(numbers(lua, &own.phase(&arguments.next("name").text()?)?)?)
        })?;
        methods.read("waveform", 3, |lua, own, arguments| {
            let name = arguments.next("name").text()?;
            let times = arguments.next("times").numbers()?;
            Ok(numbers(lua, &own.waveform(&name, &times, arguments.unit()?.as_deref())?)?)
        })?;
        methods.read("modes", 1, |_, own, arguments| {
            let modes = own.modes(&arguments.next("name").text()?)?;
            Ok(modes.map(<[String]>::to_vec))
        })?;
        methods.read("mode_changes", 0, |lua, own, _| Ok(mode_changes(lua, own)?))?;
        methods.read("events", 0, |lua, own, _| {
            Ok(list(
                lua,
                own.events(),
                |(before, after)| record!(lua, { before: before + 1, after: after + 1 }),
            )?)
        })?;
        methods.read("save", 2, |_, own, arguments| {
            let path = arguments.next("path").text()?;
            Ok(own.save(path, units(arguments)?)?)
        })
    }
}

/// Reads which units a file has.
pub fn units(arguments: &mut Arguments) -> Answer<ExportUnits> {
    let Some(given) = arguments.next_if("units") else { return Ok(ExportUnits::default()) };
    match given.text()?.as_str() {
        "declared" => Ok(ExportUnits::Declared),
        "si" => Ok(ExportUnits::Si),
        other => {
            let text = format!("there are no units `{other}`");
            Err(wrong(text).help("choose `declared` or `si`").into())
        }
    }
}

fn mode_changes(lua: &Lua, own: &Results) -> mlua::Result<Table> {
    list(
        lua,
        own.mode_changes(),
        |own| record!(lua, { time: own.time, chart: own.chart, from: own.from, to: own.to }),
    )
}
