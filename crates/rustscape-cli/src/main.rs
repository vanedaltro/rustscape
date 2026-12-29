//! The `rustscape` command: checks, runs and formats models.
//!
//! `docs/command-line.md` describes it for users. Each command has a module
//! with a table of its options, from which `arguments` makes the help.

mod arguments;
mod cad;
mod check;
mod diagram;
mod diff;
mod digital;
mod doc;
mod explain;
mod export;
mod faults;
mod files;
mod fit;
mod fmt;
mod generate;
mod line;
mod mixed;
mod moor;
mod netlist;
mod networks;
mod optimise;
mod osdi;
mod package;
mod periodic;
mod quantity;
mod radio;
mod realtime;
mod report;
mod run;
mod site;
mod test;
mod touchstone;
mod unit;
mod watch;
mod waves;
mod why;

use std::ffi::OsString;
use std::process::ExitCode;

use arguments::{Command, Request};
use rustscape::fmi::import::{HOST_ARGUMENT, host};

/// How a command ended, without a mistake in its use.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Verdict {
    /// Everything is fine.
    Good,
    /// The models have errors, a run failed, no design keeps the limits, or files
    /// need formatting.
    Bad,
    /// No test failed, but one could not run.
    Broken,
}

/// Why a command could not do its work: wrong arguments, a missing file, or an
/// output that cannot be written.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Refusal(String);

type Outcome<T> = Result<T, Refusal>;

fn refuse<T>(reason: impl Into<String>) -> Outcome<T> {
    Err(Refusal(reason.into()))
}

/// What the engine says about a wrong path or option.
impl From<rustscape::session::Error> for Refusal {
    fn from(error: rustscape::session::Error) -> Self {
        let help = error.help().map_or_else(String::new, |help| format!("; {help}"));
        Self(format!("{}{help}", error.message()))
    }
}

/// Stack for the work, the same on every system.
const STACK: usize = 64 << 20;

const COMMANDS: [&Command; 25] = [
    &check::COMMAND,
    &run::COMMAND,
    &test::COMMAND,
    &faults::COMMAND,
    &optimise::COMMAND,
    &fit::COMMAND,
    &explain::COMMAND,
    &why::COMMAND,
    &radio::COMMAND,
    &periodic::COMMAND,
    &touchstone::COMMAND,
    &line::COMMAND,
    &realtime::COMMAND,
    &generate::COMMAND,
    &export::COMMAND,
    &unit::COMMAND,
    &cad::COMMAND,
    &waves::COMMAND,
    &site::COMMAND,
    &osdi::COMMAND,
    &fmt::COMMAND,
    &package::COMMAND,
    &doc::COMMAND,
    &diagram::COMMAND,
    &diff::COMMAND,
];

fn main() -> ExitCode {
    // Another rustscape wants a simulation unit in a process of its own.
    if std::env::args_os().nth(1).is_some_and(|first| first == HOST_ARGUMENT) {
        return host();
    }
    let work = || {
        let arguments: Vec<OsString> = std::env::args_os().skip(1).collect();
        start(&arguments)
    };
    let thread = std::thread::Builder::new().stack_size(STACK).spawn(work);
    match thread.map(std::thread::JoinHandle::join) {
        Ok(Ok(code)) => ExitCode::from(code),
        // The panic has been described already.
        Ok(Err(_)) => ExitCode::from(101),
        Err(_) => ExitCode::from(work()),
    }
}

/// Runs a command and returns the exit code.
fn start(arguments: &[OsString]) -> u8 {
    let (command, result) = dispatch(arguments);
    match result {
        Ok(Verdict::Good) => 0,
        Ok(Verdict::Bad) => 1,
        Ok(Verdict::Broken) => 3,
        Err(Refusal(reason)) => {
            let name = command.map_or_else(String::new, |command| format!(" {}", command.name));
            report::complain(&format!("error: {reason}\nsee `rustscape{name} --help`"));
            2
        }
    }
}

fn dispatch(arguments: &[OsString]) -> (Option<&'static Command>, Outcome<Verdict>) {
    let Some((first, rest)) = arguments.split_first() else {
        return (None, refuse("say what to do, such as `rustscape run model.scape`"));
    };
    let first = first.to_string_lossy();
    if let Some(command) = COMMANDS.into_iter().find(|command| command.name == first) {
        let result = arguments::parse(command, rest).and_then(|request| match request {
            Request::Help => show(&command.help()),
            Request::Version => show(&version()),
            Request::Work(arguments) => (command.work)(&arguments),
        });
        return (Some(command), result);
    }
    let result = match (&*first, rest) {
        ("--version" | "-V", []) => show(&version()),
        ("--help" | "-h" | "help", []) => show(&arguments::overview(&COMMANDS)),
        ("help", [name]) => match COMMANDS.into_iter().find(|command| *command.name == **name) {
            Some(command) => show(&command.help()),
            None => refuse(format!("there is no command `{}`", name.to_string_lossy())),
        },
        ("--version" | "-V" | "--help" | "-h" | "help", _) => refuse("too many arguments"),
        _ => {
            let kind = if first.starts_with('-') { "option" } else { "command" };
            let names = COMMANDS.map(|command| format!("`{}`", command.name)).join(", ");
            refuse(format!("there is no {kind} `{first}`; the commands are {names}"))
        }
    };
    (None, result)
}

fn version() -> String {
    format!("rustscape {}\n", env!("CARGO_PKG_VERSION"))
}

fn show(text: &str) -> Outcome<Verdict> {
    report::print(text)?;
    Ok(Verdict::Good)
}
