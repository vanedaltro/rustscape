//! `rustscape package`: installs the packages that a project uses.

use std::fmt::Write;
use std::path::PathBuf;

use rustscape::session::{
    Change, Install, InstallReport, Package, Project, Update, find_package, install_packages,
    installed_packages,
};

use crate::arguments::{Arguments, Command, Flag};
use crate::report::{complain, print};
use crate::run::fail;
use crate::{Outcome, Verdict, refuse};

pub const COMMAND: Command = Command {
    name: "package",
    summary: "Install and list the model packages that a project uses.",
    usage: "install|update|list [NAME ...] [OPTION ...]",
    flags: &[
        Flag::with(
            "--project",
            "DIRECTORY",
            "the project; without it, the nearest directory with `rustscape.toml` around\n\
             the current one",
        ),
        Flag::switch("--offline", "do not use the network, even if a package is missing"),
        Flag::switch(
            "--locked",
            "with `install`, fail if `rustscape.lock` does not suit `rustscape.toml`,\n\
             instead of changing it",
        ),
    ],
    notes: "\
`rustscape.toml` names the packages of a project. `install` fetches them in the
versions of `rustscape.lock`, and chooses versions for those that are not in it.
`update` chooses the newest versions that fit, for all packages or those with a
NAME. `list` shows what is installed, after a look at the checksums.

Packages come from directories, archives and Git repositories. Archives from the
web need the program `curl`, repositories the program `git`. This is the only
command that uses the network. Nothing in a package is run, and native code in
it is not loaded.

docs/packages.md describes the files.

examples:
  rustscape package install
  rustscape package update pumps --project bench
",
    work,
};

fn work(arguments: &Arguments) -> Outcome<Verdict> {
    let Some((action, names)) = arguments.free.split_first() else {
        return refuse("say what to do: `install`, `update` or `list`");
    };
    let names: Vec<String> = names.iter().map(|name| name.to_string_lossy().into_owned()).collect();
    let action = action.to_string_lossy();
    if action != "update" && !names.is_empty() {
        return refuse(format!("`{action}` takes no names; it is about all packages"));
    }
    if action != "install" && arguments.has("--locked") {
        return refuse("`--locked` has a meaning only with `install`");
    }
    let root = root(arguments)?;
    let update = match &*action {
        "install" => Update::Keep,
        "update" if names.is_empty() => Update::All,
        "update" => Update::Names(names),
        "list" => return list(root),
        other => {
            return refuse(format!("there is no `{other}`; use `install`, `update` or `list`"));
        }
    };
    let options =
        Install { network: !arguments.has("--offline"), update, locked: arguments.has("--locked") };
    match install_packages(root, &options) {
        Ok(report) => show(&report),
        Err(error) => Ok(fail(&error)),
    }
}

/// The directory of the project.
fn root(arguments: &Arguments) -> Outcome<PathBuf> {
    if let Some(given) = arguments.raw("--project") {
        return Ok(PathBuf::from(given));
    }
    find_package(".").map_or_else(
        || refuse("there is no `rustscape.toml` here or above; name the project with `--project`"),
        Ok,
    )
}

fn show(report: &InstallReport) -> Outcome<Verdict> {
    let mut text = String::new();
    for (package, change) in report.packages.iter().zip(&report.changes) {
        let change = match change {
            Change::New => "new".to_owned(),
            Change::From(version) => format!("before: {version}"),
            Change::Content => "other content".to_owned(),
            _ => "unchanged".to_owned(),
        };
        let _ = writeln!(
            text,
            "{} {} ({change}) from {}",
            package.name, package.version, package.source
        );
    }
    for name in &report.removed {
        let _ = writeln!(text, "{name} is not used any more");
    }
    if report.packages.is_empty() {
        text += "this project needs no packages\n";
    }
    print(&text)?;
    warn_of_native(&report.packages);
    Ok(Verdict::Good)
}

fn list(root: PathBuf) -> Outcome<Verdict> {
    let packages = match installed_packages(root) {
        Ok(packages) => packages,
        Err(error) => return Ok(fail(&error)),
    };
    let line = |own: &Package| {
        let needs = match own.needs.as_slice() {
            [] => String::new(),
            needs => format!(", needs {}", needs.join(", ")),
        };
        format!("{} {} from {}{needs}\n", own.name, own.version, own.source)
    };
    print(&packages.iter().map(line).collect::<String>())?;
    warn_of_native(&packages);
    Ok(Verdict::Good)
}

/// Says which packages have native code, which is never loaded.
fn warn_of_native(packages: &[Package]) {
    for package in packages.iter().filter(|package| !package.native.is_empty()) {
        complain(&format!(
            "note: `{}` contains native code, which was not loaded: {}",
            package.name,
            package.native.join(", ")
        ));
    }
}

/// Adds the packages that some paths can use because they lie in a package.
pub fn add(project: &mut Project, paths: &[PathBuf]) -> Outcome<()> {
    let mut known = Vec::new();
    for path in paths.iter().filter(|path| !crate::files::is_verilog(path)) {
        let Some(root) = find_package(path) else { continue };
        let whole = root.canonicalize().unwrap_or(root);
        if !known.contains(&whole) {
            project.add_packages_around(path)?;
            known.push(whole);
        }
    }
    Ok(())
}
