//! Finding model files.

use std::ffi::{OsStr, OsString};
use std::path::{Path, PathBuf};

use rustscape::language::syntax::Profile;

use crate::{Outcome, refuse};

/// The paths of a command, or the current directory. Each must exist, and a
/// file must be a model file.
pub fn roots(given: &[OsString]) -> Outcome<Vec<PathBuf>> {
    if given.is_empty() {
        return Ok(vec![PathBuf::from(".")]);
    }
    given.iter().map(root).collect()
}

pub fn root(path: impl Into<PathBuf>) -> Outcome<PathBuf> {
    let path = path.into();
    let shown = path.display();
    match std::fs::metadata(&path) {
        Err(problem) => refuse(format!("cannot open `{shown}`: {problem}")),
        Ok(about) if !about.is_dir() && Profile::of_file(&path).is_none() => {
            refuse(format!("`{shown}` is not a model file; they end in `.scape` or `.ssc`"))
        }
        Ok(_) => Ok(path),
    }
}

/// The path of a file in Verilog-A, or `None` if it does not end like one. Such
/// a file is a program of its own, which includes what else it needs.
pub fn verilog(path: &OsStr) -> Option<Outcome<PathBuf>> {
    let path = PathBuf::from(path);
    path.extension().filter(|ending| *ending == "va")?;
    Some(match std::fs::File::open(&path) {
        Ok(_) => Ok(path),
        Err(problem) => refuse(format!("cannot open `{}`: {problem}", path.display())),
    })
}

/// The model files among some paths, in the order of their names. Files in
/// directories count if they end in `.scape` or `.ssc`; the many `.m` files
/// that belong to other tools do not.
pub fn collect(roots: &[PathBuf]) -> Outcome<Vec<PathBuf>> {
    let mut files = Vec::new();
    for root in roots {
        if root.is_dir() {
            directory(root, &mut files)?;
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

fn directory(path: &Path, files: &mut Vec<PathBuf>) -> Outcome<()> {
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
            directory(&path, files)?;
        } else if path.is_file() && path.extension().is_some_and(|e| e == "scape" || e == "ssc") {
            files.push(path);
        }
    }
    Ok(())
}
