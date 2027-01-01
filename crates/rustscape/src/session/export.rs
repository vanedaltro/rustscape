//! Writing models for other tools.

use std::path::PathBuf;

use super::project::Model;
use super::{CompileOptions, Options, Outcome, UnitKind};
use crate::Diagnostic;
use crate::fmi::{Export, Kinds, export, installed_runtime};
use crate::solver::Start;

/// How to export a model as an FMI unit.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct ExportOptions {
    /// What the unit is for. [`export_kinds`] reads the names of the command
    /// line.
    pub kinds: Kinds,
    /// The name of the libraries in the unit, or else one made from that of the
    /// model.
    pub name: Option<String>,
    /// Variables that are outputs, in addition to the declared outputs of the
    /// component.
    pub outputs: Vec<String>,
    /// Which parameters are tunable in the unit, and what is known about the
    /// rates of its inputs.
    pub compile: CompileOptions,
    /// The usual length of a run, and the settings of the solver for
    /// Co-Simulation. What concerns recording has no effect.
    pub run: Options,
    /// Runtime libraries for the platforms on which the unit shall run. Without
    /// any, it is the one that was installed with this program, and the unit
    /// runs only on systems like this one.
    pub runtimes: Vec<PathBuf>,
}

/// Finds what a unit is for by its name on the command line: `auto`, `cs`, `me`
/// or `both`.
///
/// # Errors
///
/// Fails for another name.
pub fn export_kinds(name: &str) -> Outcome<Kinds> {
    match name {
        "auto" => Ok(Kinds::Automatic),
        "cs" => Ok(Kinds::CoSimulation),
        "me" => Ok(Kinds::ModelExchange),
        "both" => Ok(Kinds::Both),
        _ => {
            let text = format!("a unit is `auto`, `cs`, `me` or `both`, not `{name}`");
            Err(Diagnostic::error("invalid-setting", text).into())
        }
    }
}

/// Finds how to use a unit by its name on the command line: `me`, `cs` or `auto`,
/// which leaves the choice to the unit.
///
/// # Errors
///
/// Fails for another name.
pub fn unit_kind(name: &str) -> Outcome<Option<UnitKind>> {
    match name {
        "auto" => Ok(None),
        "me" => Ok(Some(UnitKind::ModelExchange)),
        "cs" => Ok(Some(UnitKind::CoSimulation)),
        _ => {
            let text = format!("a unit can be used as `auto`, `me` or `cs`, not as `{name}`");
            Err(Diagnostic::error("invalid-setting", text).into())
        }
    }
}

impl Model {
    /// Exports the model as a unit of FMI 3.0, which other tools can run. Write
    /// `archive` of the result to a file that ends in `.fmu`. No compiler is
    /// needed; the unit contains a finished library that reads the equations.
    ///
    /// # Errors
    ///
    /// Fails if the model cannot be compiled or used in the wanted way, calls
    /// functions of the program, or there is no runtime library.
    pub fn export_unit(&self, options: &ExportOptions) -> Outcome<Export> {
        options.run.check()?;
        if *self.source().start() == Start::Steady {
            let text = "a unit begins at its initial values, and a program in Verilog-A does not";
            return Err(Diagnostic::error("not-exportable", text)
                .help(
                    "a program can add the file with `add_verilog` and export a component or \
                     module of that project; `rustscape export` has no option for it",
                )
                .into());
        }
        if !self.source().units().is_empty() {
            let text = "the model contains simulation units or compiled models of others, which \
                        an exported unit cannot contain";
            return Err(Diagnostic::error("not-exportable", text).into());
        }
        let mut outputs = self.outputs();
        outputs.extend(options.outputs.iter().cloned());
        let runtimes = match options.runtimes.as_slice() {
            [] => vec![installed_runtime()?],
            named => named.to_vec(),
        };
        let mut settings = options.run.settings();
        // It depends on the length of the run in the other tool.
        settings.max_step = options.run.max_step;
        let options = crate::fmi::ExportOptions {
            kinds: options.kinds,
            name: options.name.clone(),
            outputs,
            compiler: options.compile.for_compiler(),
            settings,
            stop: options.run.stop,
            runtimes,
        };
        let mut unit =
            export(self.equations(), &options).map_err(|errors| self.source().explain(errors))?;
        unit.notes = unit.notes.into_iter().map(|note| self.source().with_line(note)).collect();
        Ok(unit)
    }
}
