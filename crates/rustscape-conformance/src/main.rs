//! Runs the conformance suite and writes the compatibility report.

use std::path::{Path, PathBuf};
use std::process::ExitCode;

use rustscape_conformance::clauses::{self, Shown};
use rustscape_conformance::engine::{RustModels, TextModels, VerilogModels};
use rustscape_conformance::report::{Report, describe};
use rustscape_conformance::suite::{Runner, load_cases, load_features, run_cases};
use rustscape_conformance::{digital, mixed};

const USAGE: &str = "usage: rustscape-conformance [SUITE_DIRECTORY] [OUTPUT_DIRECTORY]
       rustscape-conformance --table SUITE_DIRECTORY PAGE";

fn main() -> ExitCode {
    let arguments: Vec<PathBuf> = std::env::args_os().skip(1).map(PathBuf::from).collect();
    if let [flag, suite, page] = arguments.as_slice()
        && flag == Path::new("--table")
    {
        return match write_table(suite, page) {
            Ok(()) => ExitCode::SUCCESS,
            Err(problems) => complain(&problems),
        };
    }
    if arguments.len() > 2 {
        eprintln!("{USAGE}");
        return ExitCode::from(2);
    }
    let suite = arguments.first().map_or(Path::new("conformance"), PathBuf::as_path);
    let output = arguments.get(1).map_or(Path::new("target/conformance"), PathBuf::as_path);
    match run(suite, output) {
        Ok(true) => ExitCode::SUCCESS,
        Ok(false) => ExitCode::FAILURE,
        Err(problems) => complain(&problems),
    }
}

fn complain(problems: &[String]) -> ExitCode {
    for problem in problems {
        eprintln!("error: {problem}");
    }
    ExitCode::from(2)
}

/// Writes the coverage of a language into its page of the documentation:
/// `verilog-a.md`, `verilog.md` or `mixed-signal.md`.
fn write_table(suite: &Path, page: &Path) -> Result<(), Vec<String>> {
    let name = page.file_stem().and_then(std::ffi::OsStr::to_str);
    let (cases, list): (Vec<Shown>, _) = match name {
        Some("verilog") => {
            let cases = digital::load(&suite.join("digital"))?;
            (cases.iter().map(Shown::from).collect(), "verilog.toml")
        }
        Some("mixed-signal") => {
            let cases = mixed::load(&suite.join("mixed"))?;
            (cases.iter().map(Shown::from).collect(), "verilog-ams.toml")
        }
        _ => {
            let features = load_features(&suite.join("features.toml")).map_err(|e| vec![e])?;
            let cases = load_cases(&suite.join("cases"), &features)?;
            (cases.iter().map(Shown::from).collect(), "verilog-a.toml")
        }
    };
    let clauses = clauses::load(&suite.join(list)).map_err(|e| vec![e])?;
    let context = |e: &dyn std::fmt::Display| vec![format!("{}: {e}", page.display())];
    let text = std::fs::read_to_string(page).map_err(|e| context(&e))?;
    let new = clauses::placed(&text, &clauses::table(&clauses, &cases));
    let new = new.ok_or_else(|| context(&"the marks of the table are missing"))?;
    std::fs::write(page, new).map_err(|e| context(&e))?;
    let problems = clauses::problems(&clauses, &cases);
    if problems.is_empty() { Ok(()) } else { Err(problems) }
}

/// Returns whether every case that ran has passed.
fn run(suite: &Path, output: &Path) -> Result<bool, Vec<String>> {
    let runners: [&dyn Runner; 3] = [&RustModels, &TextModels, &VerilogModels];

    let features = load_features(&suite.join("features.toml")).map_err(|e| vec![e])?;
    let cases = load_cases(&suite.join("cases"), &features)?;
    let platform = format!("{}-{}", std::env::consts::OS, std::env::consts::ARCH);
    let report = Report::new(&platform, &features, run_cases(&cases, &runners));

    write(output, "report.md", &report.to_markdown())?;
    write(output, "report.json", &report.to_json().map_err(|e| vec![e])?)?;

    for case in &report.cases {
        println!("[{platform}] {}: {}", case.name, describe(&case.outcome));
    }
    let failures = report.failures().count();
    println!(
        "[{platform}] {} cases, {failures} failing, {} features tracked; report in {}",
        report.cases.len(),
        report.features.len(),
        output.display()
    );
    Ok(failures == 0)
}

fn write(directory: &Path, name: &str, text: &str) -> Result<(), Vec<String>> {
    let path = directory.join(name);
    std::fs::create_dir_all(directory)
        .and_then(|()| std::fs::write(&path, text))
        .map_err(|e| vec![format!("{}: {e}", path.display())])
}
