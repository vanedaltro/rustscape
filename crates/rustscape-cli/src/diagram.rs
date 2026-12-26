//! `rustscape diagram`: draws the parts and connections of a component.

use std::path::PathBuf;

use crate::arguments::{Arguments, Command, Flag};
use crate::report::print;
use crate::run::{fail, overrides};
use crate::{Outcome, Verdict, check, refuse};

pub const COMMAND: Command = Command {
    name: "diagram",
    summary: "Draw the parts and connections of a component as SVG.",
    usage: "PATH [COMPONENT] [OPTION ...]",
    flags: &[
        Flag {
            name: "--output",
            short: Some("-o"),
            value: Some("FILE"),
            many: false,
            help: "write to a file; without it, or with `-`, the picture goes to standard output",
        },
        Flag::with(
            "--levels",
            "NUMBER",
            "how many levels of parts within parts to show (default: 1)",
        ),
        Flag::list(
            "--set",
            "NAME=VALUE",
            "change a parameter, which can decide what parts there are",
        ),
        check::LIBRARY,
        check::VERILOG,
        check::DISCIPLINE,
        check::ROBOT,
        check::MESHES,
    ],
    notes: "\
PATH and COMPONENT are as for `rustscape run`. Lines have the colour of their
domain. Parts are placed by their connections; a comment that ends in
`at(COLUMN, ROW)` after a part places it by hand, and `turn(180)` exchanges its
sides.

examples:
  rustscape diagram bench.scape -o bench.svg
  rustscape diagram models drives.winch --levels 2 > winch.svg
",
    work,
};

fn work(arguments: &Arguments) -> Outcome<Verdict> {
    let (path, component) = match arguments.free.as_slice() {
        [] => return refuse("name a model file or a directory"),
        [path] => (path, None),
        [path, component] => (path, Some(component.to_string_lossy())),
        _ => return refuse("too many arguments; there is one path and one component"),
    };
    let levels = match arguments.text("--levels")?.map(|text| (text, text.parse::<usize>())) {
        None => 1,
        Some((_, Ok(levels))) if levels > 0 => levels,
        Some((text, _)) => {
            return refuse(format!("`--levels` needs a whole number above zero, not `{text}`"));
        }
    };
    let overrides = overrides(arguments)?;
    let given: Vec<(&str, &str)> = overrides.iter().map(|(n, v)| (&**n, &**v)).collect();
    let project = check::project(arguments, &[PathBuf::from(path)])?;
    let name = match component {
        Some(name) => name.into_owned(),
        None => project.only_component()?,
    };
    let picture = match project.diagram(Some(&name), &given, levels) {
        Ok(diagram) => diagram.svg(),
        Err(error) => return Ok(fail(&error)),
    };
    match arguments.raw("--output").filter(|output| *output != "-") {
        None => print(&picture)?,
        Some(output) => {
            if let Err(problem) = std::fs::write(output, picture) {
                let shown = output.to_string_lossy();
                return refuse(format!("cannot write `{shown}`: {problem}"));
            }
        }
    }
    Ok(Verdict::Good)
}
