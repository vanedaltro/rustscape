//! Analyses of SPICE netlists.

use std::path::PathBuf;

use mlua::{AnyUserData, Lua};
use rustscape::session::{Computed, Netlist, NetlistAnalysis, NetlistOptions, Table, dialect};

use super::arguments::Arguments;
use super::failure::{Answer, messages, wrong};
use super::object::{Class, Methods, create};
use super::project::values;
use super::simulation::{Running, options_without_stop};
use super::tables::{list, numbers, record};

/// `rustscape.netlist`.
pub fn open(lua: &Lua, arguments: &mut Arguments) -> Answer<AnyUserData> {
    let path = arguments.next("path").text()?;
    create(lua, Netlist::open(path, &options(arguments)?)?)
}

/// `rustscape.netlist_from_text`.
pub fn from_text(lua: &Lua, arguments: &mut Arguments) -> Answer<AnyUserData> {
    let (name, text) = (arguments.next("name").text()?, arguments.next("text").text()?);
    create(lua, Netlist::from_text(&name, &text, &options(arguments)?)?)
}

fn options(arguments: &mut Arguments) -> Answer<NetlistOptions> {
    let given = arguments.options(&["dialect", "libraries", "parameters"])?;
    let mut own = NetlistOptions::default();
    given.read("dialect", &mut own.dialect, |given| Ok(dialect(&given.text()?)?))?;
    given.read("libraries", &mut own.libraries, |given| {
        Ok(given.texts()?.into_iter().map(PathBuf::from).collect())
    })?;
    given.read("parameters", &mut own.parameters, values)?;
    Ok(own)
}

/// The analysis with the position that comes next, counted from one.
fn analysis<'a>(own: &'a Netlist, arguments: &mut Arguments) -> Answer<&'a NetlistAnalysis> {
    let position = arguments.next("analysis").count()?;
    let all = own.analyses();
    let found = position.checked_sub(1).and_then(|index| all.get(index));
    let text = || format!("there is no analysis {position}; there are {}", all.len());
    Ok(found.ok_or_else(|| wrong(text()))?)
}

impl Class for Netlist {
    const NAME: &'static str = "netlist";

    fn describe(&self) -> String {
        format!("`{}` with {} analyses", self.title(), self.analyses().len())
    }

    fn add_methods(methods: &Methods<Self>) -> mlua::Result<()> {
        methods.read("title", 0, |_, own, _| Ok(own.title().to_owned()))?;
        methods.read("warnings", 0, |lua, own, _| Ok(messages(lua, &own.warnings())?))?;
        methods.read("analyses", 0, |lua, own, _| {
            Ok(list(lua, own.analyses(), |own| Ok(own.name()))?)
        })?;
        methods.read("model", 1, |lua, own, arguments| {
            create(lua, own.model(analysis(own, arguments)?)?)
        })?;
        methods.read("run", 2, |lua, own, arguments| {
            let analysis = analysis(own, arguments)?;
            let options = options_without_stop(arguments, own.options(analysis))?;
            match own.run(analysis, &options)? {
                Computed::Table(table) => create(lua, table),
                Computed::Run(results) => create(lua, results),
                _ => Err(wrong("this analysis has an unknown result").into()),
            }
        })?;
        methods.read("simulate", 2, |lua, own, arguments| {
            let analysis = analysis(own, arguments)?;
            let options = options_without_stop(arguments, own.options(analysis))?;
            create(lua, Running::new(own.simulate(analysis, &options)?))
        })
    }
}

impl Class for Table {
    const NAME: &'static str = "netlist table";

    fn describe(&self) -> String {
        format!("with {} columns and {} rows", self.columns.len(), self.len())
    }

    fn add_methods(methods: &Methods<Self>) -> mlua::Result<()> {
        methods.read("columns", 0, |lua, own, _| {
            Ok(list(
                lua,
                &own.columns,
                |own| record!(lua, { name: own.name.as_str(), unit: own.unit.as_str() }),
            )?)
        })?;
        methods.read("column", 1, |lua, own, arguments| {
            Ok(numbers(lua, own.column(&arguments.next("name").text()?)?)?)
        })?;
        methods.read("warnings", 0, |lua, own, _| Ok(messages(lua, &own.warnings)?))?;
        methods.read("save", 1, |_, own, arguments| Ok(own.save(arguments.next("path").text()?)?))
    }
}
