//! `rustscape generate`: writes C source for steps with a fixed cost.

use std::path::Path;
use std::sync::Arc;

use rustscape::codegen_c::{Code, Number, Options, generate_model};
use rustscape::compiler::{self, compile};
use rustscape::realtime::{Initial, Method, Settings};

use crate::arguments::{Arguments, Command, Flag};
use crate::quantity::{number, time};
use crate::report::print;
use crate::run::{Context, only_component, overrides};
use crate::{Outcome, Verdict, check, files, refuse};

pub const COMMAND: Command = Command {
    name: "generate",
    summary: "Write C source for steps with a fixed cost.",
    usage: "PATH [COMPONENT] --step TIME [OPTION ...]",
    flags: &[
        Flag::with("--step", "TIME", "length of each step, as in `50 us` (required)"),
        Flag {
            short: Some("-o"),
            ..Flag::with("--output", "DIRECTORY", "where to write the files (default: here)")
        },
        Flag::with(
            "--number",
            "TYPE",
            "`double` (default) or `single`, for processors that calculate only with\n\
             32-bit numbers in hardware, such as the ESP32",
        ),
        Flag::with(
            "--name",
            "NAME",
            "name of the files and start of every name in them (default: from the\n\
             component)",
        ),
        Flag::list(
            "--tunable",
            "NAME",
            "a parameter that the program can change while it runs, as in `motor.R`",
        ),
        Flag::with("--method", "NAME", "`backward-euler` (default) or `trapezoidal`"),
        Flag::with("--newton", "NUMBER", "Newton iterations (default: 3)"),
        Flag::with("--conditions", "NUMBER", "iterations over conditions (default: 3)"),
        Flag::with("--events", "NUMBER", "events in a step (default: 3)"),
        Flag::with("--impulses", "NUMBER", "iterations for impulses (default: 2)"),
        Flag::with(
            "--tolerance",
            "NUMBER",
            "a larger relative change in the last iteration sets a flag (default: 1e-6,\n\
             and at least 1e-4 for `--number single`)",
        ),
        Flag::list("--set", "NAME=VALUE", "change a parameter, as for `rustscape run`"),
        check::LIBRARY,
    ],
    notes: "\
Writes NAME.c and NAME.h, which replace files of the same name. They are C99, need
only the mathematics library, and allocate nothing. The header explains their use.
`rustscape realtime` recommends the step and the numbers of iterations.

The exit code is 1 if the model cannot run at a fixed cost. All reasons are listed.

examples:
  rustscape generate motor.scape --step \"50 us\" -o build
  rustscape generate models pumps.gear --step \"1 ms\" --number single --tunable load.R
",
    work,
};

fn work(arguments: &Arguments) -> Outcome<Verdict> {
    let (path, component) = match arguments.free.as_slice() {
        [] => return refuse("name a model file or a directory"),
        [path] => (path, None),
        [path, component] => (path, Some(component)),
        _ => return refuse("too many arguments; there is one path and one component"),
    };
    let overrides = overrides(arguments)?;
    let settings = settings(arguments)?;
    let options = options(arguments)?;
    let path = files::root(path)?;
    let project = check::project(arguments, std::slice::from_ref(&path))?;
    let name = match component {
        Some(name) => name.to_string_lossy().into_owned(),
        None => only_component(&path)?,
    };
    let context = Context { project: &project, overrides: &overrides };
    let given: Vec<(&str, &str)> = overrides.iter().map(|(n, v)| (&**n, &**v)).collect();
    let model = match project.model(&name, &given) {
        Ok(model) => model,
        Err(errors) => return Ok(context.fail(&errors)),
    };
    context.tell(&model.warnings);
    let adjustable = arguments.texts("--tunable")?.into_iter().map(str::to_owned).collect();
    let code = compile(&model, &compiler::Options { adjustable, ..compiler::Options::default() })
        .and_then(|compiled| {
            generate_model(&Arc::new(compiled), &settings, &Initial::default(), &options)
        });
    match code {
        Ok(code) => store(Path::new(arguments.raw("--output").unwrap_or(".".as_ref())), &code)?,
        Err(errors) => return Ok(context.fail(&errors)),
    }
    Ok(Verdict::Good)
}

fn store(directory: &Path, code: &Code) -> Outcome<()> {
    if let Err(error) = std::fs::create_dir_all(directory) {
        return refuse(format!("cannot create `{}`: {error}", directory.display()));
    }
    for (ending, text) in [("h", &code.header), ("c", &code.source)] {
        let path = directory.join(format!("{}.{ending}", code.name));
        if let Err(error) = std::fs::write(&path, text) {
            return refuse(format!("cannot write `{}`: {error}", path.display()));
        }
        print(&format!("{}\n", path.display()))?;
    }
    Ok(())
}

fn settings(arguments: &Arguments) -> Outcome<Settings> {
    let Some(step) = time(arguments, "--step")? else {
        return refuse(
            "say how long a step is, as in `--step \"50 us\"`; `rustscape realtime` recommends one",
        );
    };
    let mut settings = Settings::new(step);
    settings.method = match arguments.text("--method")? {
        None | Some("backward-euler") => Method::BackwardEuler,
        Some("trapezoidal") => Method::Trapezoidal,
        Some(other) => {
            return refuse(format!(
                "there is no method `{other}` with a fixed cost; there are `backward-euler` and \
                 `trapezoidal`"
            ));
        }
    };
    for (name, iterations) in [
        ("--newton", &mut settings.newton_iterations),
        ("--conditions", &mut settings.mode_iterations),
        ("--events", &mut settings.event_iterations),
        ("--impulses", &mut settings.impulse_iterations),
    ] {
        let Some(text) = arguments.text(name)? else { continue };
        *iterations = match text.trim().parse() {
            Ok(number @ 1..=1000) => number,
            _ => {
                let text = format!("`{name}` needs a whole number from 1 to 1000, not `{text}`");
                return refuse(text);
            }
        };
    }
    settings.tolerance = number(arguments, "--tolerance")?.unwrap_or(settings.tolerance);
    Ok(settings)
}

fn options(arguments: &Arguments) -> Outcome<Options> {
    let number = match arguments.text("--number")? {
        None | Some("double") => Number::Double,
        Some("single") => Number::Single,
        Some(other) => {
            return refuse(format!("`--number` needs `double` or `single`, not `{other}`"));
        }
    };
    let name = arguments.text("--name")?.map(str::to_owned);
    // Comments name files as seen from here, and not where that is.
    let root = std::env::current_dir().ok();
    let root = root.map(|path| path.to_string_lossy().into_owned());
    Ok(Options { number, name, root, ..Options::default() })
}
