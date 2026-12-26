//! Faults of parts and connections, and studies that compare them.

use mlua::{AnyUserData, Lua, Table};
use rustscape::session::{Fault, FaultCase, FaultChange, FaultStudy, FaultTable, Project};

use super::arguments::{Arguments, Given};
use super::failure::{Answer, Failure};
use super::object::{Class, Methods, Object, create};
use super::project::{COMPILING, compile_options, values};
use super::results::units;
use super::simulation::settings;
use super::study::Study;
use super::tables::{channels, list, record};

/// The faults that parts state.
pub fn stated(lua: &Lua, faults: Vec<Fault>) -> mlua::Result<Table> {
    let parameter = |(name, value, description)| record!(lua, { name: name, value: value, description: description });
    list(lua, faults, |own| {
        record!(lua, {
            name: own.name,
            description: own.description,
            grows: own.grows,
            parameters: list(lua, own.parameters, parameter)?,
        })
    })
}

/// When faults began and ended.
pub fn changes(lua: &Lua, changes: &[FaultChange]) -> mlua::Result<Table> {
    list(
        lua,
        changes,
        |own| record!(lua, { fault: own.fault.as_str(), time: own.time, began: own.began }),
    )
}

/// `project:fault_study(component, options)`
pub fn study(
    lua: &Lua,
    object: &Object<Project>,
    arguments: &mut Arguments,
) -> Answer<AnyUserData> {
    let component = arguments.next_if("component").map(|own| own.text()).transpose()?;
    let mut known = vec!["overrides", "cases", "outputs", "threads", "keep", "canceller"];
    known.extend(["progress", "stop", "rtol", "atol", "method", "max_step", "record", "without"]);
    known.push("conserve_impulses");
    known.extend(&COMPILING[1..]);
    let given = arguments.options(&known)?;
    let mut sweep = Study::new(lua, &given, "canceller")?;
    if sweep.options.progress.is_some() {
        // Lua waits for this call, so no other thread may call its functions.
        sweep.options.threads = 1;
    }
    let mut study = FaultStudy {
        component,
        compile: compile_options(&given)?,
        run: settings(&given, rustscape::session::Options::default())?,
        sweep: sweep.options.clone(),
        ..FaultStudy::default()
    };
    given.read("stop", &mut study.run.stop, Given::number)?;
    given.read("overrides", &mut study.overrides, values)?;
    given.read("cases", &mut study.cases, Given::texts)?;
    given.read("outputs", &mut study.outputs, Given::texts)?;
    // The function for progress may change the project.
    let project = object.read(|own| Ok(own.clone()))?;
    let found = project.fault_study(&study);
    sweep.check()?;
    create(lua, found?)
}

impl Class for FaultTable {
    const NAME: &'static str = "table of faults";

    fn describe(&self) -> String {
        format!("with {} runs", self.cases.len())
    }

    fn add_methods(methods: &Methods<Self>) -> mlua::Result<()> {
        methods.read("outputs", 0, |lua, own, _| Ok(channels(lua, &own.outputs)?))?;
        methods.read("cases", 0, |lua, own, _| {
            let mut cases = Vec::with_capacity(own.cases.len());
            for case in &own.cases {
                cases.push(run(lua, own, case)?);
            }
            Ok(cases)
        })?;
        methods.read("to_csv", 1, |_, own, arguments| Ok(own.to_csv(units(arguments)?)))?;
        methods.read("to_json", 1, |_, own, arguments| Ok(own.to_json(units(arguments)?)))?;
        methods.read("to_text", 1, |_, own, arguments| Ok(own.to_text(units(arguments)?)))
    }
}

fn run(lua: &Lua, table: &FaultTable, own: &FaultCase) -> Answer<Table> {
    let case = record!(lua, {
        faults: own.faults.as_str(),
        status: own.status(),
        began: own.began(),
        ended: own.ended(),
        changes: changes(lua, &own.changes)?,
    })?;
    if let Some(values) = own.values() {
        let names = table.outputs.iter().map(|own| own.name.as_str());
        case.raw_set("values", lua.create_table_from(names.zip(values.iter().copied()))?)?;
    }
    if let Some(error) = own.error() {
        case.raw_set("error", Failure::from(error.clone()).object(lua)?)?;
    }
    if let Some(results) = &own.results {
        case.raw_set("results", create(lua, results.clone())?)?;
    }
    Ok(case)
}
