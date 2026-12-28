//! Finding model files.

use std::ffi::OsString;
use std::path::{Path, PathBuf};

use rustscape::packages::Project as Packages;
use rustscape::session::{Netlist, Project, is_package};

use crate::{Outcome, refuse};

/// The paths of a command, or the current directory. Each must be something that
/// a project in Scape can have.
pub fn roots(given: &[OsString]) -> Outcome<Vec<PathBuf>> {
    let paths: Vec<PathBuf> = match given {
        [] => vec![PathBuf::from(".")],
        _ => given.iter().map(PathBuf::from).collect(),
    };
    for path in &paths {
        if is_verilog(path) {
            let shown = path.display();
            return refuse(format!("`{shown}` is not a model file in Scape, but in Verilog"));
        }
        refuse_compiled(path)?;
        Project::open(path)?;
    }
    Ok(paths)
}

/// Refuses a library of compiled models among the files of a command, where a
/// pattern such as `*` can have put it. Only an option of its own loads one.
pub fn refuse_compiled(path: &Path) -> Outcome<()> {
    if path.extension().is_some_and(|ending| ending.eq_ignore_ascii_case("osdi")) {
        let shown = path.display();
        return refuse(format!(
            "`{shown}` is a library of compiled models and no model file; it is native code, which \
             only `--osdi {shown}` loads"
        ));
    }
    Ok(())
}

/// The directory of the models if a path is a package, or else the path.
pub fn models(path: &Path) -> Outcome<PathBuf> {
    if !is_package(path) {
        return Ok(path.to_owned());
    }
    let package = Packages::open(path).map_err(rustscape::session::Error::from)?;
    Ok(package.models())
}

/// Whether a file is a program in Verilog-A, digital Verilog or both, which
/// includes what it needs.
pub fn is_verilog(path: &Path) -> bool {
    path.extension().is_some_and(|ending| ending == "va") || is_digital(path) || is_mixed(path)
}

/// Whether a file is a program in Verilog-AMS with a digital and an analog part.
pub fn is_mixed(path: &Path) -> bool {
    path.extension().is_some_and(|ending| ending == "vams")
}

/// Whether a file is a program in digital Verilog.
pub fn is_digital(path: &Path) -> bool {
    path.extension().is_some_and(|ending| ending == "v")
}

/// The model files among some paths, in the order of their names. Files in
/// directories count if they end in `.scape` or `.ssc`; the many `.m` files
/// that belong to other tools do not.
pub fn collect(roots: &[PathBuf]) -> Outcome<Vec<PathBuf>> {
    let mut files = Vec::new();
    for root in roots {
        if root.is_dir() {
            directory(root, &is_scape, &mut files)?;
        } else {
            files.push(root.clone());
        }
    }
    // One file can be reached in several ways, such as `.` and `./gear.scape`.
    let mut seen = std::collections::BTreeSet::new();
    files.retain(|file| seen.insert(file.canonicalize().unwrap_or_else(|_| file.clone())));
    if files.is_empty() {
        let names: Vec<String> = roots.iter().map(|root| format!("`{}`", root.display())).collect();
        return refuse(format!("there are no model files in {}", names.join(", ")));
    }
    Ok(files)
}

/// Whether a file is a model in Scape, by its ending.
pub fn is_scape(path: &Path) -> bool {
    path.extension().is_some_and(|ending| ending == "scape" || ending == "ssc")
}

/// The SPICE netlists in directories, whose subcircuits models can use.
pub fn netlists(roots: &[PathBuf]) -> Outcome<Vec<PathBuf>> {
    let mut files = Vec::new();
    for root in roots.iter().filter(|root| root.is_dir()) {
        directory(root, &|path| Netlist::is_netlist(path), &mut files)?;
    }
    Ok(files)
}

fn directory(path: &Path, wanted: &dyn Fn(&Path) -> bool, files: &mut Vec<PathBuf>) -> Outcome<()> {
    let entries = std::fs::read_dir(path).and_then(Iterator::collect::<Result<Vec<_>, _>>);
    let mut entries = match entries {
        Ok(entries) => entries,
        Err(problem) => return refuse(format!("cannot open `{}`: {problem}", path.display())),
    };
    entries.sort_by_key(std::fs::DirEntry::file_name);
    for entry in entries {
        if entry.file_name().to_string_lossy().starts_with('.') {
            continue;
        }
        let path = entry.path();
        // Links to directories could lead in circles.
        if entry.file_type().is_ok_and(|kind| kind.is_dir()) {
            directory(&path, wanted, files)?;
        } else if path.is_file() && wanted(&path) {
            files.push(path);
        }
    }
    Ok(())
}
