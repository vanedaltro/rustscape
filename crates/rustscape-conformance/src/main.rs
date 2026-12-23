//! Runs the conformance suite and writes the compatibility report.

use std::path::{Path, PathBuf};
use std::process::ExitCode;

use rustscape_conformance::engine::{RustModels, TextModels};
use rustscape_conformance::report::{Report, describe};
use rustscape_conformance::suite::{Runner, load_cases, load_features, run_cases};

const USAGE: &str = "usage: rustscape-conformance [SUITE_DIRECTORY] [OUTPUT_DIRECTORY]";

fn main() -> ExitCode {
    let arguments: Vec<PathBuf> = std::env::args_os().skip(1).map(PathBuf::from).collect();
    if arguments.len() > 2 {
        eprintln!("{USAGE}");
        return ExitCode::from(2);
    }
    let suite = arguments.first().map_or(Path::new("conformance"), PathBuf::as_path);
    let output = arguments.get(1).map_or(Path::new("target/conformance"), PathBuf::as_path);
    match run(suite, output) {
        Ok(true) => ExitCode::SUCCESS,
        Ok(false) => ExitCode::FAILURE,
        Err(problems) => {
            for problem in problems {
                eprintln!("error: {problem}");
            }
            ExitCode::from(2)
        }
    }
}

/// Returns whether every case that ran has passed.
fn run(suite: &Path, output: &Path) -> Result<bool, Vec<String>> {
    let runners: [&dyn Runner; 2] = [&RustModels, &TextModels];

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
