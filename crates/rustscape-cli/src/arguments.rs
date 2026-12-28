//! Reads arguments and writes help, both from one table for each command.
//!
//! The needs are few: options with and without values, and paths that may not
//! be valid text. So this stays shorter than the use of a library would be.

use std::ffi::{OsStr, OsString};
use std::fmt::Write;

use crate::{Outcome, Verdict, refuse};

/// One option of a command.
#[derive(Debug, Clone, Copy)]
pub struct Flag {
    /// With its dashes, such as `--set`.
    pub name: &'static str,
    /// A short form, such as `-o`.
    pub short: Option<&'static str>,
    /// What follows it, for the help; `None` for a switch.
    pub value: Option<&'static str>,
    /// Whether it can be given several times.
    pub many: bool,
    pub help: &'static str,
}

impl Flag {
    /// An option without a value.
    pub const fn switch(name: &'static str, help: &'static str) -> Self {
        Self { name, short: None, value: None, many: false, help }
    }

    /// An option with a value.
    pub const fn with(name: &'static str, value: &'static str, help: &'static str) -> Self {
        Self { name, short: None, value: Some(value), many: false, help }
    }

    /// An option with a value that can be given several times.
    pub const fn list(name: &'static str, value: &'static str, help: &'static str) -> Self {
        Self { name, short: None, value: Some(value), many: true, help }
    }
}

/// A command, such as `run`.
#[derive(Debug)]
pub struct Command {
    pub name: &'static str,
    /// One line about what it does.
    pub summary: &'static str,
    /// What follows its name.
    pub usage: &'static str,
    pub flags: &'static [Flag],
    /// Explanations and examples after the list of options.
    pub notes: &'static str,
    pub work: fn(&Arguments) -> Outcome<Verdict>,
}

/// What a user asks a command for.
#[derive(Debug)]
pub enum Request {
    Help,
    Version,
    Work(Arguments),
}

/// The arguments of a command.
#[derive(Debug, Default)]
pub struct Arguments {
    /// Options by name, in the order given.
    given: Vec<(&'static str, OsString)>,
    /// The others.
    pub free: Vec<OsString>,
}

impl Arguments {
    /// Whether an option was given.
    pub fn has(&self, name: &str) -> bool {
        self.given.iter().any(|(other, _)| *other == name)
    }

    /// The value of an option as it was given.
    pub fn raw(&self, name: &str) -> Option<&OsStr> {
        self.given.iter().find(|(other, _)| *other == name).map(|(_, value)| value.as_os_str())
    }

    /// The value of an option as text.
    pub fn text(&self, name: &str) -> Outcome<Option<&str>> {
        Ok(self.texts(name)?.first().copied())
    }

    /// The values of an option that can be given several times.
    pub fn texts(&self, name: &str) -> Outcome<Vec<&str>> {
        let values = self.given.iter().filter(|(other, _)| *other == name);
        values
            .map(|(_, value)| match value.to_str() {
                Some(text) => Ok(text),
                None => refuse(format!("the value of `{name}` is not valid text")),
            })
            .collect()
    }
}

/// Reads what follows the name of a command.
pub fn parse(command: &Command, arguments: &[OsString]) -> Outcome<Request> {
    let mut found = Arguments::default();
    let mut rest = arguments.iter();
    while let Some(argument) = rest.next() {
        let text = argument.to_string_lossy();
        if text == "--" {
            found.free.extend(rest.cloned());
            break;
        }
        if !text.starts_with('-') || text == "-" {
            found.free.push(argument.clone());
            continue;
        }
        let (name, attached) = match text.split_once('=') {
            Some((name, value)) if name.starts_with("--") => (name, Some(value)),
            _ => (&*text, None),
        };
        match name {
            "--help" | "-h" => return Ok(Request::Help),
            "--version" | "-V" => return Ok(Request::Version),
            _ => {}
        }
        let flag = command.flags.iter().find(|flag| flag.name == name || flag.short == Some(name));
        let Some(flag) = flag else {
            let names: Vec<&str> = command.flags.iter().map(|flag| flag.name).collect();
            return refuse(format!("there is no option `{name}`; there are {}", names.join(", ")));
        };
        if !flag.many && found.has(flag.name) {
            return refuse(format!("`{}` is given twice", flag.name));
        }
        let value = match (flag.value, attached) {
            (None, None) => OsString::new(),
            (None, Some(_)) => return refuse(format!("`{}` takes no value", flag.name)),
            (Some(_), Some(value)) if argument.to_str().is_some() => value.into(),
            (Some(_), Some(_)) => {
                let text = format!("write the value of `{}` as an argument of its own", flag.name);
                return refuse(text);
            }
            (Some(what), None) => match rest.next() {
                Some(value) => value.clone(),
                None => return refuse(format!("`{}` needs a value: {what}", flag.name)),
            },
        };
        found.given.push((flag.name, value));
    }
    Ok(Request::Work(found))
}

impl Command {
    /// The text for `--help`.
    pub fn help(&self) -> String {
        let mut text =
            format!("{}\n\nusage: rustscape {} {}\n", self.summary, self.name, self.usage);
        text.push_str("\noptions:\n");
        let own = self.flags.iter().map(|flag| {
            let short = flag.short.map_or_else(String::new, |short| format!("{short}, "));
            let value = flag.value.map_or_else(String::new, |value| format!(" {value}"));
            (format!("{short}{}{value}", flag.name), flag.help)
        });
        let common = [
            ("-h, --help".to_owned(), "show this text"),
            ("-V, --version".to_owned(), "show the version"),
        ];
        for (title, help) in own.chain(common) {
            let _ = writeln!(text, "  {title}");
            for line in help.lines() {
                let _ = writeln!(text, "      {line}");
            }
        }
        let _ = write!(text, "\n{}", self.notes);
        text
    }
}

/// The text for `rustscape --help`.
pub fn overview(commands: &[&Command]) -> String {
    let mut text = "Checks, runs and formats physical models written in Scape.\n\n\
                    usage: rustscape COMMAND ...\n\ncommands:\n"
        .to_owned();
    for command in commands {
        let _ = writeln!(text, "  {:<10}{}", command.name, command.summary);
    }
    text.push_str(
        "\noptions:\n  -h, --help     show this text\n  -V, --version  show the version\n\n\
         `rustscape COMMAND --help` describes a command. Only `rustscape package` uses the\n\
         network, to fetch packages.\n\n",
    );
    text.push_str(EXIT_CODES);
    text
}

/// The same for all commands.
pub const EXIT_CODES: &str = "\
exit codes:
  0  success
  1  the models have errors, the run failed, a test failed, `optimise` found no design
     that keeps the limits, `fit` found no minimum, or `fmt` found something to do or refuse
  2  wrong arguments, a missing file, or an output that cannot be written
  3  no test failed, but one could not run
";
