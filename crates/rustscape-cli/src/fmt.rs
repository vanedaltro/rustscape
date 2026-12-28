//! `rustscape fmt`: writes files in the standard style.

use std::fs::OpenOptions;
use std::io::Write;
use std::path::Path;

use rustscape::Diagnostic;
use rustscape::language::syntax::{FormatError, Profile, decode, format, parse};
use rustscape::session::readable;

use crate::arguments::{Arguments, Command, Flag};
use crate::report::{complain, print};
use crate::{Outcome, Refusal, Verdict, files};

pub const COMMAND: Command = Command {
    name: "fmt",
    summary: "Write model files in the standard style.",
    usage: "[PATH ...] [--check]",
    flags: &[Flag::switch(
        "--check",
        "change nothing; list the files that are not in the standard style",
    )],
    notes: "\
Each PATH is a model file or a directory. Without a path, it is the current
directory. In directories, only `.scape` and `.ssc` files are formatted; an `.m`
file with an enumeration has to be named itself.

Only white space changes, never the meaning or a comment. A file with syntax
errors stays as it is, and the exit code is 1. A file is replaced in one step, so
an interruption cannot damage it. The names of the files that are changed, or
that would be with `--check`, go to standard output.
",
    work,
};

fn work(arguments: &Arguments) -> Outcome<Verdict> {
    let only_check = arguments.has("--check");
    let paths = files::collect(&files::roots(&arguments.free)?)?;
    let (mut changed, mut verdict, mut refused) = (Vec::new(), Verdict::Good, Vec::new());
    for path in &paths {
        let shown = path.display().to_string();
        let bytes = match std::fs::read(path) {
            Ok(bytes) => bytes,
            Err(problem) => {
                refused.push(format!("cannot read `{shown}`: {problem}"));
                continue;
            }
        };
        match formatted(&shown, &bytes, path) {
            Err(problems) => {
                for problem in &problems {
                    complain(&(readable(problem) + "\n"));
                }
                verdict = Verdict::Bad;
            }
            Ok(text) if text.as_bytes() == bytes => {}
            Ok(_) if only_check => {
                verdict = Verdict::Bad;
                changed.push(shown + "\n");
            }
            Ok(text) => match replace(path, &text) {
                Ok(()) => changed.push(shown + "\n"),
                Err(problem) => refused.push(format!("cannot write `{shown}`: {problem}")),
            },
        }
    }
    print(&changed.concat())?;
    if refused.is_empty() { Ok(verdict) } else { Err(Refusal(refused.join("\nerror: "))) }
}

/// The text of a file in the standard style.
pub fn formatted(name: &str, bytes: &[u8], path: &Path) -> Result<String, Vec<Diagnostic>> {
    let text = decode(name, bytes).map_err(|problem| vec![problem])?;
    let profile = Profile::of_file(path).unwrap_or(Profile::Native);
    format(&parse(name, text, profile)).map_err(|problem| match problem {
        FormatError::Syntax(errors) => errors,
        FormatError::Changed => {
            vec![Diagnostic::error("internal", format!("`{name}`: {problem}"))]
        }
    })
}

/// Replaces the contents of a file in one step: a complete new file takes its
/// place. A link stays a link.
pub fn replace(path: &Path, text: &str) -> std::io::Result<()> {
    let path = std::fs::canonicalize(path)?;
    let permissions = std::fs::metadata(&path)?.permissions();
    if permissions.readonly() {
        return Err(std::io::Error::other("the file is read-only"));
    }
    let name = path.file_name().unwrap_or_default().to_string_lossy();
    let new = path.with_file_name(format!(".{name}.{}.tmp", std::process::id()));
    let mut file = OpenOptions::new().write(true).create_new(true).open(&new)?;
    let written = file
        .write_all(text.as_bytes())
        .and_then(|()| file.set_permissions(permissions))
        .and_then(|()| file.sync_all());
    drop(file);
    let result = written.and_then(|()| std::fs::rename(&new, &path));
    if result.is_err() {
        // The first problem is the one that matters.
        let _ = std::fs::remove_file(&new);
    }
    result
}
