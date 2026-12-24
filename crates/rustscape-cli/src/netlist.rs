//! `rustscape run` for SPICE netlists.

use std::path::{Path, PathBuf};

use rustscape::session::{Computed, Format, Netlist, Options};
use rustscape::spice::{self, Analysis, Dialect};

use crate::arguments::Arguments;
use crate::report::complain;
use crate::run::{fail, finish, on_screen, open, tell};
use crate::{Outcome, Verdict, refuse};

/// Runs one analysis of a netlist.
pub fn work(
    arguments: &Arguments,
    path: &Path,
    parameters: Vec<(String, String)>,
    given: Options,
    target: Option<&(PathBuf, Format)>,
) -> Outcome<Verdict> {
    if arguments.free.len() > 1 {
        return refuse("a netlist has no components to choose from");
    }
    if arguments.has("--stop") {
        return refuse("the netlist says how long to simulate; `--stop` is for models");
    }
    let dialect = arguments.text("--dialect")?.unwrap_or("ngspice");
    let Some(dialect) = Dialect::from_name(dialect) else {
        return refuse(format!(
            "there is no dialect `{dialect}`; there are `ngspice`, `ltspice` and `pspice`"
        ));
    };
    if !path.exists() {
        return refuse(format!("there is no file `{}`", path.display()));
    }
    let libraries = arguments.texts("--library")?.into_iter().map(PathBuf::from).collect();
    let netlist = match Netlist::open(path, &spice::Options { dialect, libraries, parameters }) {
        Ok(netlist) => netlist,
        Err(error) => return Ok(fail(&error)),
    };
    tell(&netlist.warnings());
    let analysis = choose(&netlist, arguments.text("--analysis")?)?;
    let options = combined(arguments, netlist.options(&analysis), given);
    if matches!(analysis, Analysis::Transient { .. }) {
        return match netlist.simulate(&analysis, &options) {
            Ok(run) => {
                let known = run.warnings();
                tell(&known);
                finish(arguments, run, target, &known)
            }
            Err(error) => Ok(fail(&error)),
        };
    }
    for name in ["--summary", "--energy", "--interval"] {
        if arguments.has(name) {
            return refuse(format!("`{name}` has a meaning only for `.tran`"));
        }
    }
    if target.is_some_and(|(_, format)| *format != Format::Csv) {
        return refuse(format!("the results of `.{}` can be written only as CSV", analysis.name()));
    }
    // Before the analysis, so that a wrong name costs no time.
    let output = target.map(open).transpose()?;
    let table = match netlist.run(&analysis, &options) {
        Ok(Computed::Table(table)) => table,
        Ok(_) => return refuse("this analysis has no table"),
        Err(error) => return Ok(fail(&error)),
    };
    tell(&table.warnings);
    match output {
        Some((file, _)) => table.write_csv(file)?,
        None => on_screen(|screen| table.write_csv(screen))?,
    }
    Ok(Verdict::Good)
}

/// The analysis with a name or number, or the only one.
fn choose(netlist: &Netlist, wanted: Option<&str>) -> Outcome<Analysis> {
    let all = netlist.analyses();
    let list = || {
        let names = all.iter().zip(1..).map(|(own, k)| format!("{k} (`{}`)", own.name()));
        names.collect::<Vec<_>>().join(", ")
    };
    let Some(wanted) = wanted else {
        return match all {
            [] => {
                complain("note: the netlist asks for no analysis; this is its operating point");
                Ok(Analysis::OperatingPoint)
            }
            [only] => Ok(only.clone()),
            _ => refuse(format!("the netlist has several analyses: {}; add `--analysis`", list())),
        };
    };
    if let Ok(number) = wanted.parse::<usize>() {
        return match number.checked_sub(1).and_then(|k| all.get(k)) {
            Some(own) => Ok(own.clone()),
            None => refuse(format!("the netlist has no analysis {number}")),
        };
    }
    let name = wanted.trim_start_matches('.').to_ascii_lowercase();
    let mut found = all.iter().filter(|own| own.name() == name);
    match (found.next(), found.next()) {
        (Some(own), None) => Ok(own.clone()),
        (Some(_), Some(_)) => refuse(format!(
            "the netlist has several analyses `{name}`; choose by number: {}",
            list()
        )),
        // Every circuit has an operating point.
        (None, _) if name == "op" => Ok(Analysis::OperatingPoint),
        (None, _) => refuse(format!("the netlist has no analysis `{name}`")),
    }
}

/// What the netlist wants, unless the arguments say something else.
fn combined(arguments: &Arguments, own: Options, given: Options) -> Options {
    Options {
        stop: own.stop,
        rtol: if arguments.has("--rtol") { given.rtol } else { own.rtol },
        max_step: given.max_step.or(own.max_step),
        without: [own.without, given.without].concat(),
        ..given
    }
}
