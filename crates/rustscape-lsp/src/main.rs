//! The program that an editor starts.

use std::io::{self, BufReader, Write};
use std::process::ExitCode;

const HELP: &str = "\
Language server for Scape and Verilog-A

Editors start this program and talk to it through its standard input and
output. It has no options for people except:

  --help     print this text
  --version  print the version
";

fn main() -> ExitCode {
    let mut arguments = std::env::args_os().skip(1);
    // Many editors add `--stdio`, which is what happens anyway.
    let argument = arguments.find(|argument| argument != "--stdio");
    if let Some(argument) = argument {
        let text = match argument.to_str() {
            Some("--help" | "-h") => HELP.to_owned(),
            Some("--version" | "-V") => format!("rustscape-lsp {}\n", env!("CARGO_PKG_VERSION")),
            _ => {
                let shown = argument.to_string_lossy();
                drop(writeln!(io::stderr(), "error: there is no option `{shown}`\n\n{HELP}"));
                return ExitCode::from(2);
            }
        };
        return if io::stdout().write_all(text.as_bytes()).is_ok() {
            ExitCode::SUCCESS
        } else {
            ExitCode::FAILURE
        };
    }
    match rustscape_lsp::serve(BufReader::new(io::stdin()), &mut io::stdout()) {
        Ok(true) => ExitCode::SUCCESS,
        Ok(false) => ExitCode::FAILURE,
        Err(problem) => {
            drop(writeln!(io::stderr(), "error: {problem}"));
            ExitCode::FAILURE
        }
    }
}
