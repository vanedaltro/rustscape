//! The program that an editor starts.

use std::ffi::OsString;
use std::io::{self, Write};
use std::path::PathBuf;
use std::process::ExitCode;

const HELP: &str = "\
Language server for Scape and Verilog-A

Editors start this program and talk to it through its standard input and
output. Its options are:

  --osdi FILE  use the compiled compact models in this library, whose code then
               runs with your rights; needs a complete path, and can be given
               several times
  --help       print this text
  --version    print the version
";

/// What the arguments ask for.
enum Request {
    /// Talk to an editor, with these libraries of compiled models.
    Serve(Vec<PathBuf>),
    Print(String),
    Refuse(String),
}

fn read(mut arguments: impl Iterator<Item = OsString>) -> Request {
    let mut libraries = Vec::new();
    while let Some(argument) = arguments.next() {
        match argument.to_str() {
            // Many editors add this, which is what happens anyway.
            Some("--stdio") => {}
            Some("--osdi") => match arguments.next() {
                Some(path) => libraries.push(path.into()),
                None => return Request::Refuse("`--osdi` needs a file".to_owned()),
            },
            Some("--help" | "-h") => return Request::Print(HELP.to_owned()),
            Some("--version" | "-V") => {
                return Request::Print(format!("rustscape-lsp {}\n", env!("CARGO_PKG_VERSION")));
            }
            _ => {
                let shown = argument.to_string_lossy();
                return Request::Refuse(format!("there is no option `{shown}`"));
            }
        }
    }
    Request::Serve(libraries)
}

fn main() -> ExitCode {
    let libraries = match read(std::env::args_os().skip(1)) {
        Request::Serve(libraries) => libraries,
        Request::Print(text) => {
            return if io::stdout().write_all(text.as_bytes()).is_ok() {
                ExitCode::SUCCESS
            } else {
                ExitCode::FAILURE
            };
        }
        Request::Refuse(problem) => {
            drop(writeln!(io::stderr(), "error: {problem}\n\n{HELP}"));
            return ExitCode::from(2);
        }
    };
    match rustscape_lsp::serve(io::stdin(), &mut io::stdout(), &libraries) {
        Ok(true) => ExitCode::SUCCESS,
        Ok(false) => ExitCode::FAILURE,
        Err(problem) => {
            drop(writeln!(io::stderr(), "error: {problem}"));
            ExitCode::FAILURE
        }
    }
}
