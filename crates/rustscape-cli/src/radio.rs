//! `rustscape radio`: S-parameters, stability and noise between the ports of a model.

use std::collections::BTreeMap;

use rustscape::rf::Beyond;
use rustscape::session::{Analysis, RadioFile, RadioNetwork, RadioOptions, quantity};

use crate::arguments::{Arguments, Command, Flag};
use crate::networks::{self, FREQUENCIES, SHOWING};
use crate::quantity::number;
use crate::run::{compiled, fail, tell};
use crate::{Outcome, Verdict, check, osdi, refuse, unit};

pub const COMMAND: Command = Command {
    name: "radio",
    summary: "Compute S-parameters, stability and noise figures of a circuit with ports.",
    usage: "PATH [COMPONENT] [OPTION ...]",
    flags: &[
        FREQUENCIES[0],
        FREQUENCIES[1],
        FREQUENCIES[2],
        FREQUENCIES[3],
        FREQUENCIES[4],
        FREQUENCIES[5],
        Flag::list(
            "--file",
            "PART=FILE",
            "let a part such as `rf.two_port` do what a Touchstone file says",
        ),
        Flag::list(
            "--hold",
            "PART",
            "beyond the frequencies of the file of this part, take the values at its ends",
        ),
        Flag::switch("--noise", "compute noise too"),
        Flag::list(
            "--temperature",
            "[PART=]KELVIN",
            "of parts with losses, or of one of them, as in `350 K` or `filter=77 K`\n\
             (default: 290 K)",
        ),
        Flag::switch("--group-delay", "compute the delay of groups of waves too"),
        SHOWING[0],
        SHOWING[1],
        SHOWING[2],
        SHOWING[3],
        SHOWING[4],
        SHOWING[5],
        SHOWING[6],
        SHOWING[7],
        Flag::list("--set", "NAME=VALUE", "change a parameter, as for `rustscape run`"),
        Flag::with("--rtol", "NUMBER", "for the operating point, as for `rustscape run`"),
        Flag::with("--atol", "NUMBER", "for the operating point, as for `rustscape run`"),
        check::LIBRARY,
        check::VERILOG,
        check::DISCIPLINE,
        unit::FLAGS[0],
        unit::FLAGS[1],
        unit::FLAGS[2],
        unit::FLAGS[3],
        unit::FLAGS[4],
        osdi::FLAGS[0],
        osdi::FLAGS[1],
        check::DIALECT,
        check::ROBOT,
        check::MESHES,
    ],
    notes: "\
The ports are components `rf.port` of the package `rf`, or others with the parameters
`port_number` and `R`. The circuit first comes to rest, and the answer is about small
changes from there.

Without `--output`, a table shows the S-parameters in decibels, for two ports also the
factors K and mu, the largest gain with both ports matched (MAG), which exists only if
mu is above 1, and |S21/S12| (MSG). CSV and JSON have complex numbers.

Between the frequencies of a file, values lie on straight lines; beyond them the
command fails unless `--hold` names the part.

docs/radio.md explains all of it.

examples:
  rustscape radio matching.scape --library packs/rf/models --at \"100 MHz\"
  rustscape radio amplifier.scape --from 1GHz --to 6GHz --noise -o amplifier.s2p
  rustscape radio receiver.scape --file \"filter=filter.s2p\" --like filter.s2p
",
    work,
};

/// The text before and after the first `=`.
fn pair<'t>(name: &str, text: &'t str) -> Outcome<(&'t str, &'t str)> {
    match text.split_once('=') {
        Some((part, value)) if !part.trim().is_empty() && !value.trim().is_empty() => {
            Ok((part.trim(), value.trim()))
        }
        _ => refuse(format!("`{name}` needs PART=VALUE, not `{text}`")),
    }
}

fn options(arguments: &Arguments) -> Outcome<Result<RadioOptions, rustscape::session::Error>> {
    let mut own = RadioOptions {
        noise: arguments.has("--noise"),
        group_delay: arguments.has("--group-delay"),
        ..RadioOptions::default()
    };
    for text in arguments.texts("--file")? {
        let (part, path) = pair("--file", text)?;
        if own.files.iter().any(|own| own.component == part) {
            return refuse(format!("`{part}` has two files"));
        }
        match RadioNetwork::open(path) {
            Ok(network) => {
                tell(network.warnings());
                own.files.push(RadioFile::new(part, network.touchstone().clone()));
            }
            // A file that is not there is a wrong argument.
            Err(error) if error.code() == "unreadable" => return Err(error.into()),
            Err(error) => return Ok(Err(error)),
        }
    }
    for part in arguments.texts("--hold")? {
        match own.files.iter_mut().find(|own| own.component == part) {
            Some(file) => file.beyond = Beyond::Hold,
            None => return refuse(format!("`--hold {part}` names no part with a `--file`")),
        }
    }
    let mut parts = BTreeMap::new();
    for text in arguments.texts("--temperature")? {
        if !text.contains('=') {
            own.temperature = quantity(text, "K")?;
            continue;
        }
        let (part, value) = pair("--temperature", text)?;
        let value = quantity(value, "K")?;
        match own.files.iter_mut().find(|own| own.component == part) {
            Some(file) => file.temperature = Some(value),
            None => {
                parts.insert(part.to_owned(), value);
            }
        }
    }
    if arguments.has("--temperature") && !own.noise {
        return refuse("`--temperature` has a meaning only with `--noise`");
    }
    own.temperatures = parts;
    Ok(Ok(own))
}

fn work(arguments: &Arguments) -> Outcome<Verdict> {
    let Some(frequencies) = networks::frequencies(arguments)? else {
        return refuse("say at which frequencies, as in `--from 1GHz --to 6GHz`");
    };
    let wishes = networks::wishes(arguments)?;
    let mut run = rustscape::session::Options::default();
    run.rtol = number(arguments, "--rtol")?.unwrap_or(run.rtol);
    run.atol = number(arguments, "--atol")?.unwrap_or(run.atol);
    let options = match options(arguments)? {
        Ok(options) => options,
        Err(error) => return Ok(fail(&error)),
    };
    let Some(model) = compiled(arguments, Vec::new())? else { return Ok(Verdict::Bad) };
    let kind = if options.noise { Analysis::Noise } else { Analysis::Frequency };
    let network = model.simulate(&run).and_then(|run| {
        run.operating_point_for(kind)?.simulation.radio_network(&frequencies, &options)
    });
    match network {
        Ok(network) => networks::finish(network, &wishes, options.group_delay),
        Err(error) => Ok(fail(&error)),
    }
}
