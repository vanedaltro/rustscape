//! `rustscape touchstone`: shows and converts files with S-parameters, and makes models
//! of them.

use std::path::Path;

use rustscape::rf::RationalOptions;
use rustscape::session::RadioNetwork;

use crate::arguments::{Arguments, Command, Flag};
use crate::cad::save;
use crate::networks::{self, SHOWING, trimmed};
use crate::optimise::count;
use crate::quantity::number;
use crate::report::{complain, print};
use crate::run::{fail, tell};
use crate::{Outcome, Verdict, refuse};

pub const COMMAND: Command = Command {
    name: "touchstone",
    summary: "Show, convert and model files with S-parameters.",
    usage: "show|convert|model FILE [OPTION ...]",
    flags: &[
        SHOWING[0],
        SHOWING[1],
        SHOWING[2],
        SHOWING[3],
        SHOWING[4],
        SHOWING[5],
        SHOWING[6],
        SHOWING[7],
        Flag::switch("--group-delay", "with `show`: also the delay of groups of waves"),
        Flag::with("--name", "NAME", "with `model`: the name of the component"),
        Flag::with(
            "--error",
            "NUMBER",
            "with `model`: the largest difference of an S-parameter (default: 0.005)",
        ),
        Flag::with("--poles", "NUMBER", "with `model`: the most poles (default: 40)"),
        Flag::with(
            "--gain",
            "NUMBER",
            "with `model`: how far above 1 the largest gain of the file may be by errors of\n\
             measurement (default: 0.001)",
        ),
        Flag::switch("--overwrite", "with `model`: let the new text take the place of an old one"),
    ],
    notes: "\
`show` prints a table: S-parameters in decibels, for two ports also stability, largest
gains and noise figures if the file has noise.
`convert` writes the file that `--output` names: another version, other parameters,
units or references, or a table.
`model` makes a component in Scape for runs over time, which never gives out more
energy than it got. It is refused if the file itself does.

docs/radio.md explains all of it.

examples:
  rustscape touchstone show amplifier.s2p
  rustscape touchstone convert old.s2p --numbers DB --frequency-unit GHz -o new.s2p
  rustscape touchstone model filter.s2p --name filter -o models/filter.scape
",
    work,
};

/// Options that only `model` has, and those that it does not have.
const MODEL: [&str; 5] = ["--name", "--error", "--poles", "--gain", "--overwrite"];

fn work(arguments: &Arguments) -> Outcome<Verdict> {
    const ACTIONS: &str = "`show`, `convert` or `model`";
    let Some((action, rest)) = arguments.free.split_first() else {
        return refuse(format!("say what to do: {ACTIONS}"));
    };
    let action = &*action.to_string_lossy();
    if !["show", "convert", "model"].contains(&action) {
        return refuse(format!("there is no `{action}`; use {ACTIONS}"));
    }
    let [file] = rest else {
        return refuse(format!("name one file, as in `rustscape touchstone {action} filter.s2p`"));
    };
    let shown = SHOWING.iter().map(|own| own.name).filter(|own| *own != "--output");
    let foreign: Vec<&str> = match action {
        "model" => shown.chain(["--group-delay"]).collect(),
        "convert" => MODEL.into_iter().chain(["--format"]).collect(),
        _ => MODEL.into_iter().chain(["--output"]).collect(),
    };
    if let Some(flag) = foreign.into_iter().find(|own| arguments.has(own)) {
        return refuse(format!("`{flag}` has no meaning with `{action}`"));
    }
    if action == "convert" && !arguments.has("--output") {
        return refuse("name the new file with `--output`");
    }
    let wishes = if action == "model" { None } else { Some(networks::wishes(arguments)?) };
    let network = match RadioNetwork::open(file) {
        Ok(network) => network,
        Err(error) if error.code() == "unreadable" => return Err(error.into()),
        Err(error) => return Ok(fail(&error)),
    };
    match wishes {
        Some(wishes) => networks::finish(network, &wishes, arguments.has("--group-delay")),
        None => model(arguments, file.as_ref(), &network),
    }
}

fn model(arguments: &Arguments, file: &Path, network: &RadioNetwork) -> Outcome<Verdict> {
    tell(network.warnings());
    let mut options = RationalOptions::default();
    options.error = number(arguments, "--error")?.unwrap_or(options.error);
    options.poles = count(arguments, "--poles")?.unwrap_or(options.poles);
    options.gain = number(arguments, "--gain")?.unwrap_or(options.gain);
    let stem = file.file_stem().unwrap_or_default().to_string_lossy();
    let name = arguments.text("--name")?.unwrap_or(&stem);
    match network.over_time(name, &options) {
        Ok(model) => {
            let (worst, states) = (trimmed(model.worst), model.states);
            complain(&format!(
                "note: {states} states; S-parameters differ by at most {:.2e}, at {worst} Hz",
                model.error
            ));
            write(arguments, &model.text)
        }
        Err(error) => Ok(fail(&error)),
    }
}

/// Writes a component into the file of `--output`, or to standard output.
pub fn write(arguments: &Arguments, text: &str) -> Outcome<Verdict> {
    match arguments.raw("--output") {
        Some(path) => save(Path::new(path), text, arguments.has("--overwrite"))?,
        None => print(text)?,
    }
    Ok(Verdict::Good)
}
