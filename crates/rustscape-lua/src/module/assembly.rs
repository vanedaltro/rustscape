//! Mechanisms from the assemblies of CAD files.

use mlua::{AnyUserData, Lua, Table, Value};
use rustscape::session::{
    Assembly, AssemblyBody, AssemblyJoint, AssemblyOptions, AssemblyPart, AssemblyText, JointChoice,
};
use rustscape::step::Site;

use super::arguments::{Arguments, Given, to_number};
use super::failure::{Answer, messages};
use super::object::{Class, Methods, create};
use super::project::values;
use super::tables::{list, numbers, record};

/// `rustscape.assembly(path)`
pub fn open(lua: &Lua, arguments: &mut Arguments) -> Answer<AnyUserData> {
    create(lua, Assembly::open(arguments.next("path").text()?)?)
}

/// `rustscape.assembly_from_text(name, text)`
pub fn from_text(lua: &Lua, arguments: &mut Arguments) -> Answer<AnyUserData> {
    let (name, text) = (arguments.next("name").text()?, arguments.next("text").text()?);
    create(lua, Assembly::read(&name, text.as_bytes())?)
}

/// The table of options with the names that count here.
fn options(arguments: &mut Arguments, known: &[&str]) -> Answer<AssemblyOptions> {
    let given = arguments.options(known)?;
    let mut own = AssemblyOptions::default();
    given.read("density", &mut own.density, |given| Ok(Some(given.number()?)))?;
    given.read("masses", &mut own.masses, values)?;
    given.read("name", &mut own.name, |given| Ok(Some(given.text()?)))?;
    given.read("file", &mut own.file, |given| Ok(Some(given.text()?)))?;
    Ok(own)
}

/// A joint of the list, which counts from one here: its number, or a table.
fn choice(own: &Assembly, given: &Given) -> Answer<JointChoice> {
    let place = |given: &Given| -> Answer<usize> {
        let (number, count) = (given.count()?, own.joints().len());
        let place = number.checked_sub(1).filter(|place| *place < count);
        let expected = || format!("the number of a joint; there are {count}");
        Ok(place.ok_or_else(|| given.refuse(&expected()))?)
    };
    if to_number(&given.value).is_some() || !matches!(given.value, Value::Table(_)) {
        return Ok(JointChoice::new(place(given)?));
    }
    let fields = given.fields(&["joint", "name", "kind"])?;
    let mut choice = JointChoice::new(place(fields.need("joint")?)?);
    fields.read("name", &mut choice.name, |given| Ok(Some(given.text()?)))?;
    fields.read("kind", &mut choice.kind, |given| Ok(Some(given.text()?)))?;
    Ok(choice)
}

fn base(arguments: &mut Arguments) -> Answer<Option<String>> {
    arguments.next_if("base").map(|own| own.text()).transpose()
}

impl Class for Assembly {
    const NAME: &'static str = "assembly";

    fn describe(&self) -> String {
        format!("with {} bodies", self.bodies().len())
    }

    fn add_methods(methods: &Methods<Self>) -> mlua::Result<()> {
        methods.read("warnings", 0, |lua, own, _| Ok(messages(lua, own.warnings())?))?;
        methods
            .read("bodies", 0, |lua, own, _| Ok(list(lua, own.bodies(), |own| body(lua, &own))?))?;
        methods
            .read("joints", 0, |lua, own, _| Ok(list(lua, own.joints(), |own| joint(lua, own))?))?;
        methods.read("notes", 0, |lua, own, _| Ok(messages(lua, own.notes())?))?;
        methods.read("parts", 1, |lua, own, arguments| {
            let parts = own.parts(&options(arguments, &["density", "masses"])?)?;
            Ok(list(lua, parts, |own| part(lua, own))?)
        })?;
        methods.read("features", 1, |lua, own, arguments| {
            let part = arguments.next_if("part").map(|own| own.text()).transpose()?;
            Ok(list(lua, own.features(part.as_deref())?, |own| feature(lua, &own))?)
        })?;
        methods.read("write", 1, |lua, own, arguments| {
            let options = options(arguments, &["density", "masses", "name", "file"])?;
            Ok(text(lua, own.write(&options)?)?)
        })?;
        methods.read("accept", 3, |lua, own, arguments| {
            let old = arguments.next("text").text()?;
            let joints = arguments.next("joints").list(|given| choice(own, given))?;
            Ok(text(lua, own.accept(&old, &joints, base(arguments)?.as_deref())?)?)
        })?;
        methods.read("accept_clear", 2, |lua, own, arguments| {
            let old = arguments.next("text").text()?;
            Ok(text(lua, own.accept_clear(&old, base(arguments)?.as_deref())?)?)
        })?;
        methods.read("update", 2, |lua, own, arguments| {
            let old = arguments.next("text").text()?;
            let options = options(arguments, &["density", "masses", "file"])?;
            Ok(text(lua, own.update(&old, &options)?)?)
        })
    }
}

/// A matrix as a list of rows.
fn rows(lua: &Lua, own: [[f64; 3]; 3]) -> mlua::Result<Table> {
    list(lua, own, |row| numbers(lua, &row))
}

fn body(lua: &Lua, own: &AssemblyBody) -> mlua::Result<Table> {
    record!(lua, {
        name: own.name.as_str(),
        path: own.path.as_str(),
        part: own.part.as_str(),
        position: numbers(lua, &own.position)?,
        rotation: rows(lua, own.rotation)?,
    })
}

fn joint(lua: &Lua, own: &AssemblyJoint) -> mlua::Result<Table> {
    record!(lua, {
        kind: own.kind,
        others: own.others.clone(),
        confidence: own.confidence,
        clear: own.clear,
        reason: own.reason.as_str(),
        bodies: own.bodies.to_vec(),
        position: numbers(lua, &own.position)?,
        axis: numbers(lua, &own.axis)?,
    })
}

fn part(lua: &Lua, own: AssemblyPart) -> mlua::Result<Table> {
    let mass = own.mass.as_ref();
    record!(lua, {
        name: own.name,
        bodies: own.bodies,
        solids: own.solids,
        volume: own.volume.map(|own| own.0),
        volume_error: own.volume.map(|own| own.1),
        mass: mass.map(|own| own.mass),
        centre: own.centre.map(|own| numbers(lua, &own)).transpose()?,
        inertia: mass.map(|own| rows(lua, own.inertia)).transpose()?,
        problem: own.problem.map(|own| own.message),
    })
}

fn feature(lua: &Lua, own: &Site) -> mlua::Result<Table> {
    record!(lua, {
        kind: own.kind.word(),
        position: numbers(lua, &own.frame.position)?,
        axis: numbers(lua, &own.frame.rotation.map(|row| row[2]))?,
        radius: own.radius,
        length: own.length,
        area: own.area,
    })
}

fn text(lua: &Lua, own: AssemblyText) -> mlua::Result<Table> {
    let change = |own: rustscape::session::AssemblyChange| record!(lua, { kind: own.kind, bodies: own.bodies, text: own.text });
    record!(lua, {
        text: own.text,
        changes: list(lua, own.changes, change)?,
        messages: messages(lua, &own.messages)?,
    })
}
