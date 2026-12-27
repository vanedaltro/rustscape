//! The files of a release: programs, libraries and crates with their licences
//! and checksums. `docs/releasing.md` has the order of the steps.
//!
//! Everything here only makes and checks files, except for
//! [`crates::publish`] with a confirmation.

pub mod crates;
pub mod files;
pub mod programs;
pub mod wording;

pub use programs::archive;

use std::path::Path;
use std::process::Command;

use crate::site;

/// Where all files of a release are collected. Nothing in it is committed.
pub const PLACE: &str = "target/release-files";
/// The version of the workspace, which every part of a release has.
pub const VERSION: &str = env!("CARGO_PKG_VERSION");

const USAGE: &str = "usage: cargo xtask release <command>

  crates            pack all crates and build each from its packed file
  programs          build the command line and the language server with licences
  library           the same for the C and C++ library
  lua INTERPRETER   the same for the module of this Lua 5.4 or LuaJIT
  extension [DIR]   pack the extension for Visual Studio Code, with the language
                    server from an unpacked archive of `programs` or a new one
  licences PACKAGE TARGET FILE  write the licences of what a package contains;
                    the target `host` is this system
  rockspec          write the description for LuaRocks
  checksums [DIR]   write SHA256SUMS for all files of a directory
  verify [DIR]      compare the files with SHA256SUMS
  complete [DIR]    fail if a file for some system is missing
  check [TAG]       see whether all parts have the same version, and with a tag
                    whether everything is ready for this release
  wording [DATE]    show what the texts say from the day of the release on, and
                    with a date such as 2027-01-31 change them
  publish [DIR]     say which crates would go to crates.io, in which order
  publish DIR --confirm VERSION  upload them. This cannot be undone";

/// Runs one of the commands.
pub fn run(arguments: &[&str]) -> Result<(), String> {
    match arguments {
        ["crates"] => crates::pack(),
        ["programs"] => programs::tools(),
        ["library"] => programs::library(),
        ["lua", interpreter] => programs::lua(interpreter),
        ["extension"] => programs::extension(None),
        ["extension", folder] => programs::extension(Some(folder)),
        ["licences", package, target, file] => {
            let host = crate::editor::host()?;
            let target = if *target == "host" { &host } else { *target };
            let text = site::tool_licences(package, &[(package, "")], target)?;
            site::write(Path::new(file), text.as_bytes())
        }
        ["rockspec"] => files::rockspec(),
        ["checksums"] => files::write_checksums(Path::new(PLACE)),
        ["checksums", place] => files::write_checksums(Path::new(place)),
        ["verify"] => files::verify(Path::new(PLACE)),
        ["verify", place] => files::verify(Path::new(place)),
        ["complete"] => files::complete(Path::new(PLACE)),
        ["complete", place] => files::complete(Path::new(place)),
        ["check"] => files::check(None),
        ["check", tag] => files::check(Some(tag)),
        ["wording"] => wording::show(),
        ["wording", date] => wording::change(date),
        ["publish"] => crates::publish(Path::new(PLACE), None),
        ["publish", place] => crates::publish(Path::new(place), None),
        ["publish", place, "--confirm", version] => {
            crates::publish(Path::new(place), Some(version))
        }
        _ => Err(USAGE.to_owned()),
    }
}

/// What a program writes to its standard output.
fn ask(command: &mut Command) -> Result<String, String> {
    let program = command.get_program().to_string_lossy().into_owned();
    let output = command.output().map_err(|error| format!("cannot run `{program}`: {error}"))?;
    if !output.status.success() {
        let said = String::from_utf8_lossy(&output.stderr);
        return Err(format!("`{program}` failed ({}): {}", output.status, said.trim()));
    }
    String::from_utf8(output.stdout).map_err(|error| format!("`{program}`: {error}"))
}

/// The files of a directory and all below it.
fn all_files(place: &Path) -> Result<Vec<std::path::PathBuf>, String> {
    let mut found = Vec::new();
    for path in site::inside(place)? {
        if path.is_dir() {
            found.extend(all_files(&path)?);
        } else {
            found.push(path);
        }
    }
    Ok(found)
}
