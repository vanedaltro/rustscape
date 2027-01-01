//! Development checks. Run `cargo xtask check` before opening a pull request.

mod api;
mod battery;
mod c;
mod cycle;
mod declaration;
mod editor;
mod fluids;
mod fmu;
mod gases;
mod header;
mod packs;
mod propulsion;
mod provenance;
mod release;
mod scenario;
mod site;

use std::path::Path;
use std::process::{Command, ExitCode};

/// A named check. Continuous integration runs the same ones.
struct Gate {
    name: &'static str,
    summary: &'static str,
    run: fn() -> Result<(), String>,
}

const GATES: [Gate; 16] = [
    Gate { name: "fmt", summary: "formatting", run: fmt },
    Gate { name: "clippy", summary: "lints, with warnings as errors", run: clippy },
    Gate { name: "doc", summary: "documentation, with warnings as errors", run: doc },
    Gate { name: "test", summary: "unit and integration tests", run: test },
    Gate { name: "conformance", summary: "reference cases", run: conformance },
    Gate { name: "generated-code", summary: "C code against the engine", run: generated_code },
    Gate { name: "fluids", summary: "property tables of two-phase fluids", run: fluids::check },
    Gate { name: "gases", summary: "property tables of gases", run: || gases::run(false) },
    Gate { name: "library", summary: "reference pages of the library", run: || library("check") },
    Gate { name: "packs", summary: "model packages in `packs`", run: packs::check },
    Gate { name: "api", summary: "public interface against the last release", run: api::check },
    Gate {
        name: "editor",
        summary: "lints, tests and page of the model editor",
        run: editor::check,
    },
    Gate { name: "header", summary: "header of the C interface", run: header::check },
    Gate { name: "provenance", summary: "files that may not be included", run: provenance::check },
    Gate { name: "deny", summary: "dependency licences and advisories", run: deny },
    Gate { name: "openspec", summary: "specification files", run: openspec },
];

fn main() -> ExitCode {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
    if let Err(error) = std::env::set_current_dir(&root) {
        eprintln!("error: {}: {error}", root.display());
        return ExitCode::FAILURE;
    }
    let arguments: Vec<String> = std::env::args().skip(1).collect();
    let names: Vec<&str> = arguments.iter().map(String::as_str).collect();
    match names.as_slice() {
        ["check"] => run(&GATES.iter().collect::<Vec<_>>()),
        ["declaration"] => finish("declaration", declaration::check()),
        ["gases", "update"] => finish("gases", gases::run(true)),
        ["library", "update"] => finish("library", library("update")),
        ["packs", "update"] => finish("packs", packs::update()),
        ["c", "install", prefix] => finish("c", c::install(prefix)),
        ["c", "test"] => finish("c", c::test(None)),
        ["c", "test", packed] => finish("c", c::test(Some(packed))),
        ["editor", "program"] => finish("editor", editor::pack()),
        ["editor", "try"] => finish("editor", editor::try_out()),
        ["fmu", "install", prefix] => finish("fmu", fmu::install(prefix)),
        ["header", "update"] => finish("header", header::update()),
        ["api", "release"] => finish("api", api::release().and_then(|()| header::release())),
        ["release", arguments @ ..] => finish("release", release::run(arguments)),
        ["scenario", files @ ..] => finish("scenario", scenario::compare(files)),
        ["site"] => finish("site", site::build(false)),
        ["site", "whole"] => finish("site", site::build(true)),
        ["site", "editor"] => finish("site", site::editor()),
        ["site", "compare"] => finish("site", site::compare()),
        ["battery-data", directory] => finish("battery-data", battery::update(directory)),
        ["drive-cycle", directory] => finish("drive-cycle", cycle::update(directory)),
        ["propulsion-data", directory] => finish("propulsion-data", propulsion::update(directory)),
        ["fluids", "update"] => finish("fluids", fluids::update()),
        [name] if GATES.iter().any(|gate| gate.name == *name) => {
            run(&GATES.iter().filter(|gate| gate.name == *name).collect::<Vec<_>>())
        }
        _ => {
            eprintln!("usage: cargo xtask <command>\n\n  check           run every gate below");
            for gate in &GATES {
                eprintln!("  {:<15} {}", gate.name, gate.summary);
            }
            eprintln!("  declaration     pull request text in PR_BODY (used by CI)");
            eprintln!("  api release     make the present interface that of a release");
            eprintln!("  c install DIR   build and install the C and C++ interface");
            eprintln!("  c test          install it below target/c and test it with CMake");
            eprintln!("  c test DIR      test an unpacked library of a release the same way");
            eprintln!("  battery-data DIR  fetch measured discharges for the battery pack");
            eprintln!("  drive-cycle DIR  fetch the urban drive cycle for the vehicle pack");
            eprintln!(
                "  propulsion-data DIR  fetch measurements of a cell and of propellers for its pack"
            );
            eprintln!(
                "  editor program  build the model editor for this system into target/editor-program"
            );
            eprintln!("  editor try      let that program open, run and save a model");
            eprintln!("  fluids update   compute the property tables of two-phase fluids again");
            eprintln!("  gases update    compute the property tables of gases again");
            eprintln!("  fmu install DIR build and install the runtime of exported FMI units");
            eprintln!("  header update   write the header of the C interface again");
            eprintln!("  library update  write the reference pages again");
            eprintln!(
                "  packs update    format the model packages and write their reference pages"
            );
            eprintln!(
                "  release         make and check the files of a release; lists its commands"
            );
            eprintln!("  scenario [FILE ...]  compare what several languages computed");
            eprintln!(
                "  site            build the pages, the documentation and the gallery into target/site"
            );
            eprintln!(
                "  site editor     build the model editor for the browser into target/editor-site"
            );
            eprintln!(
                "  site whole      build the pages, and fail if the model editor cannot be built"
            );
            eprintln!("  site compare    also compare their engine with the command line");
            ExitCode::from(2)
        }
    }
}

/// Goes to the root of the repository, where paths in this program begin.
#[cfg(test)]
fn at_root() {
    std::env::set_current_dir(Path::new(env!("CARGO_MANIFEST_DIR")).join("..")).unwrap();
}

/// Runs every gate even after a failure, so one run shows all problems.
fn run(gates: &[&Gate]) -> ExitCode {
    let mut failed = Vec::new();
    for gate in gates {
        eprintln!("==> {}", gate.name);
        if let Err(message) = (gate.run)() {
            eprintln!("{}: {message}", gate.name);
            failed.push(gate.name);
        }
    }
    if failed.is_empty() {
        eprintln!("all checks passed");
        ExitCode::SUCCESS
    } else {
        eprintln!("failed: {}", failed.join(", "));
        ExitCode::FAILURE
    }
}

fn finish(name: &str, result: Result<(), String>) -> ExitCode {
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(message) => {
            eprintln!("{name}: {message}");
            ExitCode::FAILURE
        }
    }
}

/// Formatting, also of the model editor, which has a workspace of its own.
fn fmt() -> Result<(), String> {
    cargo(&["fmt", "--all", "--check"])?;
    cargo(&["fmt", "--manifest-path", "editor/Cargo.toml", "--check"])
}

fn clippy() -> Result<(), String> {
    cargo(&["clippy", "--workspace", "--all-targets", "--locked", "--", "-D", "warnings"])
}

fn doc() -> Result<(), String> {
    let mut command = Command::new(env!("CARGO"));
    command
        .args(["doc", "--workspace", "--no-deps", "--document-private-items", "--locked"])
        .env("RUSTDOCFLAGS", "-D warnings");
    execute(&mut command, "")
}

fn test() -> Result<(), String> {
    cargo(&["test", "--workspace", "--locked", "--no-fail-fast"])
}

fn conformance() -> Result<(), String> {
    cargo(&["run", "--quiet", "--locked", "--package", "rustscape-conformance"])
}

/// With the functions of the engine, because those of the system can have
/// other last digits, which grow in stiff models.
fn generated_code() -> Result<(), String> {
    cargo(&["build", "--quiet", "--locked", "--package", "rustscape-functions"])?;
    let target = std::env::var_os("CARGO_TARGET_DIR").unwrap_or_else(|| "target".into());
    let library = Path::new(&target).join("debug/librustscape_functions.a");
    let package = ["run", "--quiet", "--locked", "--package", "rustscape-conformance"];
    let mut command = Command::new(env!("CARGO"));
    command.args(package).args(["--bin", "generated-code"]);
    execute(command.env("RUSTSCAPE_C_FUNCTIONS", library), "")
}

fn library(task: &str) -> Result<(), String> {
    cargo(&["run", "--quiet", "--locked", "--package", "rustscape-reference", "--", task])
}

fn deny() -> Result<(), String> {
    // The model editor has a list of its own.
    for manifest in ["Cargo.toml", "editor/Cargo.toml"] {
        execute(
            Command::new("cargo-deny").args(["--manifest-path", manifest, "--locked", "check"]),
            "install it with `cargo install --locked cargo-deny`",
        )?;
    }
    Ok(())
}

fn openspec() -> Result<(), String> {
    let program = if cfg!(windows) { "openspec.cmd" } else { "openspec" };
    execute(
        Command::new(program)
            .args(["validate", "--all", "--strict"])
            .env("OPENSPEC_TELEMETRY", "0"),
        "install it with `npm install -g @fission-ai/openspec@2.0.0`",
    )
}

fn cargo(arguments: &[&str]) -> Result<(), String> {
    execute(Command::new(env!("CARGO")).args(arguments), "")
}

fn execute(command: &mut Command, hint: &str) -> Result<(), String> {
    let program = command.get_program().to_string_lossy().into_owned();
    match command.status() {
        Ok(status) if status.success() => Ok(()),
        Ok(status) => Err(format!("`{program}` failed ({status})")),
        Err(error) if hint.is_empty() => Err(format!("cannot run `{program}`: {error}")),
        Err(error) => Err(format!("cannot run `{program}`: {error}; {hint}")),
    }
}
