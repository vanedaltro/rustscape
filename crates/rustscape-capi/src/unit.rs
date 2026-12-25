//! Simulation units of FMI.

use std::path::PathBuf;
use std::time::Duration;

use rustscape::Diagnostic;
use rustscape::session::{ExportOptions, Isolation, Outcome, UnitOptions, export_kinds, unit_kind};

use crate::foreign::{In, Made, RecordIn, RecordOut, Text, Texts, Use};
use crate::message::{Messages, rustscape_messages};
use crate::model::rustscape_model;
use crate::options::{
    compile_options, options as run_options, rustscape_compile_options, rustscape_options,
};
use crate::project::rustscape_project;
use crate::status::{call, rustscape_status};

/// How to use a simulation unit.
#[repr(C)]
#[derive(Debug, Clone, Copy)]
pub struct rustscape_unit_options {
    /// The size of this struct.
    pub size: usize,
    /// The interface to use: `me` for Model Exchange, `cs` for Co-Simulation, or
    /// `auto`, the default, for Model Exchange if the unit has it.
    pub kind: Text,
    /// Seconds between two communication points of Co-Simulation, or 0 for what
    /// the unit suggests.
    pub step: f64,
    /// The relative tolerance for a solver in the unit, or 0 for what the unit
    /// suggests.
    pub tolerance: f64,
    /// Other variables of the unit that shall be outputs too.
    pub outputs: Texts,
    /// How many there are.
    pub output_count: usize,
    /// 1 to run the unit in a process of its own, so that a crash of the unit is
    /// only an error of the run. The default is 0.
    pub isolate: i32,
    /// The program `rustscape` that hosts an isolated unit, or null for the one
    /// beside this program or in the search path of the system.
    pub host: Text,
    /// How long an isolated unit may take for one answer in seconds, or 0 for a
    /// minute.
    pub time_limit: f64,
}

/// Sets the defaults. Pass the size of the struct.
#[unsafe(no_mangle)]
pub extern "C" fn rustscape_unit_options_init(
    options: RecordOut<rustscape_unit_options>,
    size: usize,
) -> rustscape_status {
    let defaults = rustscape_unit_options {
        size,
        kind: Text::of(c"auto"),
        step: 0.0,
        tolerance: 0.0,
        outputs: Texts::NONE,
        output_count: 0,
        isolate: 0,
        host: Text::NONE,
        time_limit: 0.0,
    };
    call(|| options.begin(&defaults, size, "options"))
}

/// How long a unit may take, if the program says so.
fn limit(seconds: f64) -> Outcome<Option<Duration>> {
    if seconds == 0.0 {
        return Ok(None);
    }
    let limit = Duration::try_from_secs_f64(seconds).ok().filter(|limit| !limit.is_zero());
    let text = "`time_limit` must be a positive number of seconds";
    limit.map(Some).ok_or_else(|| Diagnostic::error("invalid-setting", text).into())
}

fn unit_options(given: RecordIn<rustscape_unit_options>) -> Outcome<UnitOptions> {
    let Some(own) = given.optional("options")? else { return Ok(UnitOptions::default()) };
    let kind = own.kind.optional("kind")?.map_or(Ok(None), unit_kind)?;
    let outputs = own.outputs.get(own.output_count, "outputs")?;
    let mut isolation = Isolation::default();
    isolation.program = own.host.optional("host")?.map(PathBuf::from);
    isolation.time_limit = limit(own.time_limit)?.unwrap_or(isolation.time_limit);
    Ok(UnitOptions {
        kind,
        step: (own.step != 0.0).then_some(own.step),
        tolerance: (own.tolerance != 0.0).then_some(own.tolerance),
        outputs: outputs.into_iter().map(str::to_owned).collect(),
        isolation: (own.isolate != 0).then_some(isolation),
        ..UnitOptions::default()
    })
}

/// Adds a simulation unit of FMI 2.0 or 3.0 as a component.
///
/// `name` is its name in models, or null for that of the file. `options` can be
/// null. The file is read now, but nothing of it runs. Each run then loads the
/// library in it, which is code of others with all rights of the program that
/// hosts it. `notes` gets what the user should know, and can be null.
#[unsafe(no_mangle)]
pub extern "C" fn rustscape_project_add_unit(
    project: Use<rustscape_project>,
    path: Text,
    name: Text,
    options: RecordIn<rustscape_unit_options>,
    notes: Made<rustscape_messages>,
) -> rustscape_status {
    call(|| {
        if !notes.is_null() {
            notes.clear("notes")?;
        }
        let options = unit_options(options)?;
        let (path, name) = (path.get("path")?, name.optional("name")?);
        let own = project.get()?;
        let unit = own.write().add_unit(path, name, options)?;
        notes.put(Messages::new(unit.notes()));
        Ok(())
    })
}

/// How to export a model as a simulation unit.
#[repr(C)]
#[derive(Debug, Clone, Copy)]
pub struct rustscape_export_options {
    /// The size of this struct.
    pub size: usize,
    /// What the unit is for: `cs` for Co-Simulation, `me` for Model Exchange,
    /// `both`, or `auto`, the default, for all that the model allows.
    pub kinds: Text,
    /// The name of the libraries in the unit, or null for one made from that of
    /// the model.
    pub name: Text,
    /// Variables that are outputs, besides the declared ones.
    pub outputs: Texts,
    /// How many there are.
    pub output_count: usize,
    /// Runtime libraries for the platforms on which the unit shall run. Without
    /// any, it is the one beside this program, for systems like this one.
    pub runtimes: Texts,
    /// How many there are.
    pub runtime_count: usize,
}

/// Sets the defaults. Pass the size of the struct.
#[unsafe(no_mangle)]
pub extern "C" fn rustscape_export_options_init(
    options: RecordOut<rustscape_export_options>,
    size: usize,
) -> rustscape_status {
    let defaults = rustscape_export_options {
        size,
        kinds: Text::of(c"auto"),
        name: Text::NONE,
        outputs: Texts::NONE,
        output_count: 0,
        runtimes: Texts::NONE,
        runtime_count: 0,
    };
    call(|| options.begin(&defaults, size, "options"))
}

/// Writes a model as a unit of FMI 3.0, which other tools can run.
///
/// `path` should end in `.fmu`. `compile` says which parameters are tunable, and
/// `run` has the usual length of a run and the settings of the solver for
/// Co-Simulation. All three structs can be null. `notes` gets what the user should
/// know, such as why Model Exchange is not possible, and can be null.
#[unsafe(no_mangle)]
pub extern "C" fn rustscape_model_export_unit(
    model: In<rustscape_model>,
    path: Text,
    options: RecordIn<rustscape_export_options>,
    compile: RecordIn<rustscape_compile_options>,
    run: RecordIn<rustscape_options>,
    notes: Made<rustscape_messages>,
) -> rustscape_status {
    call(|| {
        if !notes.is_null() {
            notes.clear("notes")?;
        }
        let path = path.get("path")?;
        let mut wanted = ExportOptions {
            compile: compile_options(compile)?,
            run: run_options(run)?,
            ..ExportOptions::default()
        };
        if let Some(own) = options.optional("options")? {
            wanted.kinds = own.kinds.optional("kinds")?.map_or(Ok(wanted.kinds), export_kinds)?;
            wanted.name = own.name.optional("name")?.map(str::to_owned);
            let outputs = own.outputs.get(own.output_count, "outputs")?;
            wanted.outputs = outputs.into_iter().map(str::to_owned).collect();
            let runtimes = own.runtimes.get(own.runtime_count, "runtimes")?;
            wanted.runtimes = runtimes.into_iter().map(PathBuf::from).collect();
        }
        let unit = model.get()?.model().export_unit(&wanted)?;
        unit.save(path)?;
        notes.put(Messages::new(&unit.notes));
        Ok(())
    })
}
