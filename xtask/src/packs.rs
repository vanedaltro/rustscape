//! The model packages in `packs`.

use std::fs;
use std::path::{Path, PathBuf};

/// Where the packages lie.
const PACKS: &str = "packs";

/// Where each package has a test program with the name `pack_` and its own.
const TESTS: &str = "crates/rustscape/tests";

/// Installs what a package needs, looks for mistakes in its models, their
/// format and its reference pages, runs its examples, and then its tests.
pub fn check() -> Result<(), String> {
    each(|pack| {
        packages(pack, &["install", "--locked"])?;
        let place = pack.to_string_lossy();
        rustscape(&["check", &place])?;
        rustscape(&["fmt", "--check", &place])?;
        rustscape(&["doc", &place, "--check"])?;
        let program = format!("pack_{}", name(pack));
        if !Path::new(TESTS).join(&program).is_dir() {
            return Err(format!("{TESTS}/{program} is missing; every package needs tests"));
        }
        crate::cargo(&["test", "--quiet", "--locked", "--package", "rustscape", "--test", &program])
    })
}

/// Writes all models in the standard format, the reference pages and the lock
/// files again.
pub fn update() -> Result<(), String> {
    each(|pack| {
        // The packages that this one needs may have changed since it was locked.
        packages(pack, &["update"])?;
        let place = pack.to_string_lossy();
        rustscape(&["fmt", &place])?;
        rustscape(&["doc", &place])
    })?;
    // They may also have been written after this one.
    each(|pack| packages(pack, &["update"]))
}

/// Goes on after a package that fails, so one run shows all problems.
fn each(task: impl Fn(&Path) -> Result<(), String>) -> Result<(), String> {
    let mut failed = Vec::new();
    for pack in packs(Path::new(PACKS))? {
        eprintln!("--> {}", pack.display());
        if let Err(message) = task(&pack) {
            eprintln!("{}: {message}", pack.display());
            failed.push(name(&pack));
        }
    }
    if failed.is_empty() { Ok(()) } else { Err(format!("failed for {}", failed.join(", "))) }
}

/// All directories, in the order of their names. Files that a system put there,
/// such as `.DS_Store`, are no packages.
fn packs(place: &Path) -> Result<Vec<PathBuf>, String> {
    let error = |error| format!("{}: {error}", place.display());
    let mut packs = Vec::new();
    for entry in fs::read_dir(place).map_err(error)? {
        let path = entry.map_err(error)?.path();
        if path.is_dir() {
            packs.push(path);
        }
    }
    packs.sort();
    if packs.is_empty() { Err(format!("{} is empty", place.display())) } else { Ok(packs) }
}

/// Runs a command of `rustscape package` for a package that needs others, which
/// therefore has a lock file. Its sources are in this repository, so nothing is
/// fetched.
fn packages(pack: &Path, command: &[&str]) -> Result<(), String> {
    if !pack.join("rustscape.lock").is_file() {
        return Ok(());
    }
    let place = pack.to_string_lossy();
    rustscape(&[&["package"], command, &["--offline", "--project", &place]].concat())
}

fn name(pack: &Path) -> String {
    pack.file_name().unwrap_or_default().to_string_lossy().into_owned()
}

fn rustscape(arguments: &[&str]) -> Result<(), String> {
    // The examples take many minutes without the optimisation that tests have.
    let program =
        ["run", "--quiet", "--locked", "--profile", "test", "--package", "rustscape-cli", "--"];
    crate::cargo(&[&program[..], arguments].concat())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_directories_in_order() {
        let place = std::env::temp_dir().join(format!("rustscape-packs-{}", std::process::id()));
        fs::create_dir_all(place.join("b")).unwrap();
        fs::create_dir_all(place.join("a")).unwrap();
        fs::write(place.join(".DS_Store"), "").unwrap();
        let names: Vec<String> = packs(&place).unwrap().iter().map(|pack| name(pack)).collect();
        fs::remove_dir_all(&place).unwrap();
        assert_eq!(names, ["a", "b"]);
        assert!(packs(&place).is_err());
    }
}
