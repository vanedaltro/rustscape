//! `rustscape site`: the energy that a device takes from the waves in a year.

use std::path::{Path, PathBuf};

use rustscape::Diagnostic;
use rustscape::session::{
    DesignTexts, MeasuredTable, OptimiseOptions, Options, SeaShape, SeaState, SiteForces,
    SiteSearch, SiteStudy, SiteYield, SweepOptions, TableReading, density, seconds,
};
use rustscape::waves::{ReadOptions, open};

use crate::arguments::{Arguments, Command, Flag};
use crate::optimise::{count, format, to_file};
use crate::report::{complain, print};
use crate::run::{compiling, fail, options, overrides, tell};
use crate::waves::positive;
use crate::{Outcome, Verdict, check, faults, refuse};

pub const COMMAND: Command = Command {
    name: "site",
    summary: "Compute the energy of a year for a device in waves, and the best settings for it.",
    usage: "PATH [COMPONENT] --table FILE [OPTION ...]",
    flags: &[
        Flag::with(
            "--table",
            "FILE",
            "the states of the sea: a row for each with height, period, hours in a year, and\n\
             perhaps the direction",
        ),
        Flag::list(
            "--column",
            "WHAT=COLUMN",
            "what a column is if its name does not say it, as in `height = column 2`; there are\n\
             `height`, `period`, `energy period`, `crossing period`, `direction` and `hours`",
        ),
        Flag::list("--reading", "CHOICE=VALUE", "how to read the table, as for `rustscape fit`"),
        Flag::with(
            "--sea",
            "regular|pierson-moskowitz|jonswap",
            "the kind of waves (default: jonswap)",
        ),
        Flag::with("--sharpness", "NUMBER", "with `--sea jonswap`: of the peak (default: 3.3)"),
        Flag::with("--count", "NUMBER", "how many waves make a sea (default: 200)"),
        Flag::with(
            "--seeds",
            "NUMBER",
            "how many seas with other phases there are for each state (default: 5)",
        ),
        Flag::with("--seed", "NUMBER", "the seed of the first sea (default: 1)"),
        Flag::with(
            "--soft-start",
            "TIME",
            "how long the waves take to grow (default: 5 of the longest periods)",
        ),
        Flag::with(
            "--skip",
            "TIME",
            "what is left out at the start of each run (default: twice the soft start, and at\n\
             least 10 of the longest periods)",
        ),
        Flag::with(
            "--length",
            "TIME",
            "over how long each mean is taken (default: 100 of the longest periods, or 10 in\n\
             regular waves)",
        ),
        Flag::list(
            "--coefficients",
            "[PART=]FILE",
            "for a body from `rustscape waves write`: the file that it was written from",
        ),
        Flag::with("--body", "NAME|NUMBER", "with `--coefficients`: the body in the file"),
        Flag::with("--density", "DENSITY", "with `--coefficients`: as for `rustscape waves`"),
        Flag::with("--until", "FREQUENCY", "with `--coefficients`: as for `rustscape waves`"),
        Flag::with(
            "--absorbed",
            "NAME",
            "the variable with the power that the body gives to the take-off (default: the one\n\
             called `absorbed`)",
        ),
        Flag::with(
            "--delivered",
            "NAME",
            "the variable with the power that is delivered (default: the one called `delivered`)",
        ),
        Flag::list(
            "--vary",
            "NAME=VALUES",
            "search the best settings: what can be chosen, as for `rustscape optimise`",
        ),
        Flag::with(
            "--goal",
            "absorbed|delivered",
            "with `--vary`: which energy is to be large (default: delivered, if it is known)",
        ),
        Flag::list(
            "--limit",
            "LIMIT",
            "with `--vary`: what must hold in every sea, as in `max(z) <= 2 m`",
        ),
        Flag::with("--starts", "NUMBER", "with `--vary`: from how many places (default: 3)"),
        Flag::with("--runs", "NUMBER", "with `--vary`: about how many runs (default: 20000)"),
        Flag::with(
            "--tolerance",
            "NUMBER",
            "with `--vary`: ends a search when parameters change by less than this part of\n\
             their range (default: 1e-4)",
        ),
        Flag::list("--set", "NAME=VALUE", "change a parameter in all runs, as for `rustscape run`"),
        Flag::with("--threads", "NUMBER", "how many runs at the same time (default: all cores)"),
        Flag {
            name: "--output",
            short: Some("-o"),
            value: Some("FILE"),
            many: false,
            help: "write the answer to a file that ends in `.csv` or `.json`",
        },
        Flag::with("--format", "NAME", "what to print: `text` (default), `csv` or `json`"),
        Flag::with("--rtol", "NUMBER", "as for `rustscape run`"),
        Flag::with("--atol", "NUMBER", "as for `rustscape run`"),
        Flag::with("--method", "NAME", "as for `rustscape run`"),
        Flag::with("--max-step", "TIME", "longest step of the solver"),
        check::LIBRARY,
    ],
    notes: "\
The model needs waves that are parameters, as the bodies of the package `marine` and
those of `rustscape waves write --sea` have them; each state takes their place. The
energy is the sum of mean power times hours. Power absorbed is that taken from the
waves, and power delivered what is left after the losses that the model has.

A mean over a random sea depends on its phases, so there are several seas for each
state. Their scatter is shown, and how sure the mean is. All designs of a search meet
the same seas, and the best one is computed again in others.

A state that fails is named and not counted, and the exit code is 1. The answer is the
same whatever the number of cores. docs/water.md explains all of it.

examples:
  rustscape site buoy.scape --table site.csv
  rustscape site buoy.scape --table site.csv --sea regular --format csv
  rustscape site buoy.scape --table site.csv --vary \"damper.d = 10 .. 500 kN*s/m\"
  rustscape site sphere.scape --table site.csv --coefficients Sphere --absorbed absorbed
",
    work,
};

fn work(arguments: &Arguments) -> Outcome<Verdict> {
    let (path, component) = match arguments.free.as_slice() {
        [] => return refuse("name a model file or a directory"),
        [path] => (path, None),
        [path, component] => (path, Some(component.to_string_lossy().into_owned())),
        _ => return refuse("too many arguments; there is one path and one component"),
    };
    let shown = format(arguments.text("--format")?)?;
    let output = arguments.raw("--output").map(|path| to_file(Path::new(path))).transpose()?;
    let search = search(arguments)?;
    let (study, notes) = match study(arguments, component)? {
        Ok(own) => own,
        Err(verdict) => return Ok(verdict),
    };
    tell(&notes);
    let project = check::project(arguments, &[PathBuf::from(path)])?;
    let (text, good) = match search {
        None => match project.site_yield(&study) {
            Ok(found) => {
                report(&found);
                let good = found.failed().next().is_none();
                (found.write(output.as_ref().map_or(shown, |own| own.1)), good)
            }
            Err(error) => return Ok(fail(&error)),
        },
        Some(search) => match project.site_optimise(&study, &search) {
            Ok(found) => {
                report(&found.best);
                tell(&found.found.notes);
                if let Some(fresh) = &found.fresh {
                    report_failures(fresh);
                }
                if !found.found.kept() {
                    complain("no design was found that keeps all limits");
                }
                (found.write(output.as_ref().map_or(shown, |own| own.1)), found.is_good())
            }
            Err(error) if error.code() == "invalid-question" => return refuse(error.message()),
            Err(error) => return Ok(fail(&error)),
        },
    };
    match output {
        Some((path, _)) => {
            if let Err(problem) = std::fs::write(&path, text) {
                return refuse(format!("cannot write `{}`: {problem}", path.display()));
            }
        }
        None => print(&text)?,
    }
    Ok(if good { Verdict::Good } else { Verdict::Bad })
}

/// Says what is behind an answer: failures, warnings of the runs, and notes.
fn report(found: &SiteYield) {
    report_failures(found);
    let mut known: Vec<(&Diagnostic, Vec<String>)> = Vec::new();
    for (k, own) in found.states.iter().enumerate() {
        for one in &own.warnings {
            let is_same = |other: &Diagnostic| {
                if one.code.is_some() {
                    other.code == one.code
                } else {
                    other.message == one.message
                }
            };
            match known.iter_mut().find(|(other, _)| is_same(other)) {
                Some((_, states)) => states.push((k + 1).to_string()),
                None => known.push((one, vec![(k + 1).to_string()])),
            }
        }
    }
    for (own, states) in known {
        complain(&format!("in the states {}, the first of them says:", states.join(", ")));
        tell([own]);
    }
    tell(&found.notes);
}

fn report_failures(found: &SiteYield) {
    for (k, own) in found.failed() {
        complain(&format!("state {} failed and is not counted:", k + 1));
        tell(&own.errors);
    }
}

/// What to search, if anything.
fn search(arguments: &Arguments) -> Outcome<Option<SiteSearch>> {
    let absorbed = match arguments.text("--goal")? {
        None | Some("delivered") => false,
        Some("absorbed") => true,
        Some(other) => {
            return refuse(format!("`--goal` is `absorbed` or `delivered`, not `{other}`"));
        }
    };
    if !arguments.has("--vary") {
        let list = ["--goal", "--limit", "--starts", "--runs", "--tolerance"];
        if let Some(flag) = list.iter().find(|own| arguments.has(own)) {
            return refuse(format!("`{flag}` needs `--vary`, what can be chosen"));
        }
        return Ok(None);
    }
    let mut texts = DesignTexts::default();
    for text in arguments.texts("--vary")? {
        texts.vary(text);
    }
    for text in arguments.texts("--limit")? {
        texts.limit(text);
    }
    let known = OptimiseOptions::default();
    let search = OptimiseOptions {
        starts: count(arguments, "--starts")?.unwrap_or(3),
        runs: count(arguments, "--runs")?.unwrap_or(known.runs),
        tolerance: crate::quantity::number(arguments, "--tolerance")?.unwrap_or(1e-4),
        ..known
    };
    Ok(Some(SiteSearch { texts, absorbed, search }))
}

type Made<T> = Outcome<Result<T, Verdict>>;

/// The site and how to compute it, with what to know about the table.
fn study(arguments: &Arguments, component: Option<String>) -> Made<(SiteStudy, Vec<Diagnostic>)> {
    let Some(file) = arguments.text("--table")? else {
        return refuse("`site` needs `--table`, a file with the states of the sea");
    };
    let sharpness = positive(arguments, "--sharpness", "")?;
    let shape = match arguments.text("--sea")? {
        None | Some("jonswap") => SeaShape::Irregular(sharpness.unwrap_or(3.3)),
        Some(own) if sharpness.is_some() => {
            return refuse(format!("`--sharpness` has no meaning with `--sea {own}`"));
        }
        Some("pierson-moskowitz") => SeaShape::Irregular(1.0),
        Some("regular") => {
            let list = ["--count", "--seeds", "--seed"];
            if let Some(flag) = list.iter().find(|own| arguments.has(own)) {
                return refuse(format!("`--sea regular` is one wave, without `{flag}`"));
            }
            SeaShape::Regular
        }
        Some(other) => {
            return refuse(format!(
                "`--sea` is `regular`, `pierson-moskowitz` or `jonswap`, not `{other}`"
            ));
        }
    };
    let known = SiteStudy::default();
    let time = |name: &str| -> Outcome<Option<f64>> {
        Ok(arguments.text(name)?.map(seconds).transpose()?)
    };
    let mut study = SiteStudy {
        component,
        overrides: overrides(arguments)?,
        compile: compiling(arguments)?,
        // The runs share the processors, not the steps of one run.
        run: Options { threads: 1, ..options(arguments)? },
        shape,
        waves: count(arguments, "--count")?.unwrap_or(known.waves),
        seeds: count(arguments, "--seeds")?.unwrap_or(known.seeds),
        seed: count(arguments, "--seed")?.unwrap_or(known.seed),
        soft_start: time("--soft-start")?,
        skip: time("--skip")?,
        length: time("--length")?,
        absorbed: arguments.text("--absorbed")?.map(str::to_owned),
        delivered: arguments.text("--delivered")?.map(str::to_owned),
        sweep: SweepOptions { threads: faults::threads(arguments)?, ..SweepOptions::default() },
        ..known
    };
    let forces = match forces(arguments)? {
        Ok(forces) => forces,
        Err(verdict) => return Ok(Err(verdict)),
    };
    study.forces = forces;
    let bytes = match std::fs::read(file) {
        Ok(bytes) => bytes,
        Err(problem) => return refuse(format!("cannot read `{file}`: {problem}")),
    };
    let mut reading = TableReading::default();
    for text in arguments.texts("--reading")? {
        let Some((name, value)) = text.split_once('=') else {
            return refuse(format!("`--reading` needs CHOICE=VALUE, not `{text}`"));
        };
        let value = if value.trim().is_empty() { value } else { value.trim() };
        reading.set(name.trim(), value)?;
    }
    let given: Vec<String> = arguments.texts("--column")?.into_iter().map(str::to_owned).collect();
    let sharpness = match shape {
        SeaShape::Irregular(own) => Some(own),
        _ => None,
    };
    let read = MeasuredTable::read(file, &bytes, &reading)
        .and_then(|table| SeaState::read(&table, &given, sharpness));
    match read {
        Ok((states, notes)) => {
            study.states = states;
            Ok(Ok((study, notes)))
        }
        Err(error) => Ok(Err(fail(&error))),
    }
}

/// The coefficients of the bodies whose forces are parameters.
fn forces(arguments: &Arguments) -> Made<Vec<SiteForces>> {
    let files = arguments.texts("--coefficients")?;
    if files.is_empty() {
        let list = ["--body", "--density", "--until"];
        if let Some(flag) = list.iter().find(|own| arguments.has(own)) {
            return refuse(format!("`{flag}` needs `--coefficients`"));
        }
    }
    let density = arguments.text("--density")?.map(density).transpose()?;
    let until = positive(arguments, "--until", "rad/s")?;
    let mut found = Vec::new();
    for text in files {
        let (part, file) = text.split_once('=').unwrap_or(("", text));
        let read = open(Path::new(file.trim()), &ReadOptions { density })
            .and_then(|own| if let Some(last) = until { own.until(last) } else { Ok(own) })
            .and_then(|own| {
                let bodies = match arguments.text("--body") {
                    Ok(Some(name)) => vec![own.body(name)?],
                    _ => (0..own.bodies.len()).collect(),
                };
                Ok((own, bodies))
            });
        match read {
            Ok((coefficients, bodies)) => {
                found.push(SiteForces { part: part.trim().to_owned(), coefficients, bodies });
            }
            Err(error) => {
                tell([&error]);
                return Ok(Err(Verdict::Bad));
            }
        }
    }
    Ok(Ok(found))
}
