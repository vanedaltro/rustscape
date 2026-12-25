//! Simulation units of FMI.

use std::path::PathBuf;
use std::time::Duration;

use mlua::{Lua, Table};
use rustscape::session::{
    ExportOptions, Isolation, Model, Project, UnitOptions, export_kinds, method, unit_kind,
};

use super::arguments::{Arguments, Given};
use super::failure::{Answer, messages};
use super::project::compile_options;

const USE: [&str; 7] = ["kind", "step", "tolerance", "outputs", "isolate", "host", "time_limit"];

const EXPORT: [&str; 11] = [
    "kinds",
    "name",
    "outputs",
    "runtimes",
    "adjustable",
    "input_derivatives",
    "stop",
    "rtol",
    "atol",
    "method",
    "max_step",
];

/// `add_unit` of a project.
pub fn add(lua: &Lua, own: &mut Project, arguments: &mut Arguments) -> Answer<Table> {
    let path = arguments.next("path").text()?;
    let name = arguments.next_if("name").map(|given| given.text()).transpose()?;
    let given = arguments.options(&USE)?;
    let mut options = UnitOptions::default();
    given.read("kind", &mut options.kind, |given| Ok(unit_kind(&given.text()?)?))?;
    given.read("step", &mut options.step, |given| given.number().map(Some))?;
    given.read("tolerance", &mut options.tolerance, |given| given.number().map(Some))?;
    given.read("outputs", &mut options.outputs, Given::texts)?;
    let (mut isolation, mut isolate) = (Isolation::default(), false);
    given.read("isolate", &mut isolate, Given::boolean)?;
    given.read("host", &mut isolation.program, |given| Ok(Some(given.text()?.into())))?;
    given.read("time_limit", &mut isolation.time_limit, |given| {
        let limit = Duration::try_from_secs_f64(given.number()?).ok();
        let limit = limit.filter(|limit| !limit.is_zero());
        let expected = "a positive number of seconds";
        Ok(limit.ok_or_else(|| given.refuse(expected).with_code("invalid-setting"))?)
    })?;
    options.isolation = isolate.then_some(isolation);
    let notes = own.add_unit(path, name.as_deref(), options)?.notes().to_vec();
    Ok(messages(lua, &notes)?)
}

/// `export_unit` of a model.
pub fn export(lua: &Lua, own: &Model, arguments: &mut Arguments) -> Answer<Table> {
    let path = arguments.next("path").text()?;
    let given = arguments.options(&EXPORT)?;
    let mut options = ExportOptions { compile: compile_options(&given)?, ..Default::default() };
    given.read("kinds", &mut options.kinds, |given| Ok(export_kinds(&given.text()?)?))?;
    given.read("name", &mut options.name, |given| given.text().map(Some))?;
    given.read("outputs", &mut options.outputs, Given::texts)?;
    given.read("runtimes", &mut options.runtimes, |given| {
        Ok(given.texts()?.into_iter().map(PathBuf::from).collect())
    })?;
    let run = &mut options.run;
    given.read("stop", &mut run.stop, Given::number)?;
    given.read("rtol", &mut run.rtol, Given::number)?;
    given.read("atol", &mut run.atol, Given::number)?;
    given.read("method", &mut run.method, |given| Ok(method(&given.text()?)?))?;
    given.read("max_step", &mut run.max_step, |given| given.number().map(Some))?;
    let unit = own.export_unit(&options)?;
    unit.save(path)?;
    Ok(messages(lua, &unit.notes)?)
}
