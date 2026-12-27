//! Programs and libraries for people without a compiler.

use std::path::{Path, PathBuf};
use std::process::Command;

use super::{PLACE, VERSION};
use crate::{c, editor, fmu, site};

/// Where the contents of the archives are put together.
const PARTS: &str = "target/release-parts";

/// An empty folder with the name that people see when they unpack it.
fn folder(name: &str) -> Result<PathBuf, String> {
    let folder = Path::new(PARTS).join(name);
    if folder.exists() {
        std::fs::remove_dir_all(&folder).map_err(|problem| site::at(&folder, &problem))?;
    }
    std::fs::create_dir_all(&folder).map_err(|problem| site::at(&folder, &problem))?;
    Ok(folder)
}

/// Fails if a file below a folder names the home directory of who built it, which
/// compilers and linkers like to write into programs.
fn tells_nothing(folder: &Path, home: &Path) -> Result<(), String> {
    // A short one, such as `/root`, tells nothing and can be there by chance.
    if home.components().count() <= 2 {
        return Ok(());
    }
    let home = home.to_string_lossy();
    for path in super::all_files(folder)? {
        let bytes = std::fs::read(&path).map_err(|problem| site::at(&path, &problem))?;
        if bytes.windows(home.len()).any(|own| own == home.as_bytes()) {
            return Err(site::at(&path, &"it names your home directory"));
        }
    }
    Ok(())
}

/// Packs a folder: as ZIP for Windows, which opens it without a program, and
/// else as an archive that keeps links and the right to run a program.
pub fn archive(folder: &Path) -> Result<(), String> {
    tells_nothing(folder, &std::env::home_dir().unwrap_or_default())?;
    std::fs::create_dir_all(PLACE).map_err(|problem| site::at(Path::new(PLACE), &problem))?;
    let name = folder.file_name().unwrap_or_default().to_string_lossy();
    let ending = if cfg!(windows) { "zip" } else { "tar.gz" };
    let file = Path::new(PLACE).join(format!("{name}.{ending}"));
    let mut tar = if cfg!(windows) {
        // The one of the system writes ZIP. There can be another one in the path.
        let system = std::env::var_os("SystemRoot").unwrap_or_else(|| "C:\\Windows".into());
        let mut tar = Command::new(Path::new(&system).join("System32").join("tar.exe"));
        tar.args(["-a", "-c", "-f"]);
        tar
    } else {
        let mut tar = Command::new("tar");
        // Else macOS adds files of its own for each file.
        tar.env("COPYFILE_DISABLE", "1").arg("-czf");
        tar
    };
    tar.arg(&file).arg("-C").arg(folder.parent().unwrap_or(Path::new("."))).arg(&*name);
    crate::execute(&mut tar, "")?;
    let size = std::fs::metadata(&file).map_err(|problem| site::at(&file, &problem))?.len();
    eprintln!("{} has {size} bytes", file.display());
    Ok(())
}

fn copy(from: &Path, to: &Path) -> Result<(), String> {
    if let Some(place) = to.parent() {
        std::fs::create_dir_all(place).map_err(|problem| site::at(place, &problem))?;
    }
    std::fs::copy(from, to).map(|_| ()).map_err(|problem| site::at(from, &problem))
}

/// Builds programs and returns their folder.
fn build(packages: &[&str]) -> Result<PathBuf, String> {
    let mut command = Command::new(env!("CARGO"));
    command.args(["build", "--release", "--locked"]);
    for package in packages {
        command.args(["--package", package]);
    }
    site::for_strangers(&mut command);
    crate::execute(command.env("CARGO_PROFILE_RELEASE_STRIP", "symbols"), "")?;
    let target = std::env::var_os("CARGO_TARGET_DIR");
    Ok(target.map_or_else(|| "target".into(), PathBuf::from).join("release"))
}

/// The command line and the language server, with the library that goes into
/// exported units.
pub fn tools() -> Result<(), String> {
    let host = editor::host()?;
    let built = build(&["rustscape-cli", "rustscape-lsp"])?;
    let folder = folder(&format!("rustscape-{VERSION}-{host}"))?;
    for name in ["rustscape", "rustscape-lsp"] {
        let name = format!("{name}{}", std::env::consts::EXE_SUFFIX);
        copy(&built.join(&name), &folder.join("bin").join(&name))?;
    }
    fmu::install(&folder.to_string_lossy())?;
    let packages = [("rustscape-cli", ""), ("rustscape-lsp", ""), ("rustscape-fmu", "")];
    let what = "the command line and the language server";
    site::write(
        &folder.join("licences.txt"),
        site::tool_licences(what, &packages, &host)?.as_bytes(),
    )?;
    copy(Path::new("LICENSE"), &folder.join("LICENSE"))?;
    copy(Path::new("docs/examples/motor.scape"), &folder.join("examples/motor.scape"))?;
    archive(&folder)
}

/// The name of a system in the marketplace of Visual Studio Code.
fn system(host: &str) -> Option<&'static str> {
    Some(match host {
        "aarch64-apple-darwin" => "darwin-arm64",
        "x86_64-apple-darwin" => "darwin-x64",
        "aarch64-unknown-linux-gnu" => "linux-arm64",
        "x86_64-unknown-linux-gnu" => "linux-x64",
        "x86_64-pc-windows-msvc" => "win32-x64",
        _ => return None,
    })
}

/// The extension for Visual Studio Code with the language server. That comes
/// from the folder of an unpacked archive of [`tools`], or is built.
pub fn extension(folder: Option<&str>) -> Result<(), String> {
    let host = editor::host()?;
    let system = system(&host).ok_or_else(|| format!("the editor does not know {host}"))?;
    let name = format!("rustscape-lsp{}", std::env::consts::EXE_SUFFIX);
    let server = if let Some(folder) = folder {
        Path::new(folder).join("bin").join(&name)
    } else {
        build(&["rustscape-lsp"])?.join(&name)
    };
    let place = Path::new("editors/vscode");
    let own = place.join("bin");
    // What lies there goes into the package.
    if own.exists() {
        std::fs::remove_dir_all(&own).map_err(|problem| site::at(&own, &problem))?;
    }
    copy(&server, &own.join(&name))?;
    tells_nothing(&own, &std::env::home_dir().unwrap_or_default())?;
    let text = site::tool_licences("the language server", &[("rustscape-lsp", "")], &host)?;
    site::write(&own.join("licences.txt"), text.as_bytes())?;
    std::fs::create_dir_all(PLACE).map_err(|problem| site::at(Path::new(PLACE), &problem))?;
    let file =
        std::path::absolute(PLACE).map_err(|problem| site::at(Path::new(PLACE), &problem))?;
    let file = file.join(format!("rustscape-{system}-{VERSION}.vsix"));
    let npm = if cfg!(windows) { "npm.cmd" } else { "npm" };
    let mut fetch = Command::new(npm);
    fetch.args(["ci", "--ignore-scripts", "--no-audit", "--no-fund"]);
    crate::execute(fetch.current_dir(place), "it comes with Node.js")?;
    let mut pack = Command::new(npm);
    pack.args(["run", "package", "--", "--target", system, "--out"]).arg(&file);
    crate::execute(pack.current_dir(place), "")
}

/// The library for C and C++.
pub fn library() -> Result<(), String> {
    let host = editor::host()?;
    let folder = folder(&format!("rustscape-c-{VERSION}-{host}"))?;
    c::install(&folder.to_string_lossy())?;
    let text = site::tool_licences("the C and C++ library", &[("rustscape-capi", "")], &host)?;
    site::write(&folder.join("share/doc/rustscape/licences.txt"), text.as_bytes())?;
    archive(&folder)
}

/// The module for the Lua that `interpreter` names.
pub fn lua(interpreter: &str) -> Result<(), String> {
    let host = editor::host()?;
    let mut ask = Command::new(interpreter);
    let version = super::ask(ask.args(["-e", "print(rawget(_G, 'jit') and 'jit' or _VERSION)"]))?;
    let (feature, name) = match version.trim() {
        "jit" => ("luajit", "luajit"),
        "Lua 5.4" => ("lua54", "lua5.4"),
        own => return Err(format!("rustscape needs Lua 5.4 or LuaJIT; this is {own}")),
    };
    let folder = folder(&format!("rustscape-{name}-{VERSION}-{host}"))?;
    let mut build = Command::new(interpreter);
    build.arg("crates/rustscape-lua/build.lua").arg(&folder);
    site::for_strangers(&mut build);
    crate::execute(build.env("CARGO_PROFILE_RELEASE_STRIP", "symbols"), "")?;
    let text = site::tool_licences("the module for Lua", &[("rustscape-lua", feature)], &host)?;
    site::write(&folder.join("licences.txt"), text.as_bytes())?;
    copy(Path::new("LICENSE"), &folder.join("LICENSE"))?;
    archive(&folder)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_file_with_the_home_directory_is_not_packed() {
        let place = std::env::temp_dir().join(format!("rustscape-home-{}", std::process::id()));
        let home = Path::new("/home/somebody");
        site::write(&place.join("lib/a.so"), b"\0~/work/a.rs\0").unwrap();
        let clean = tells_nothing(&place, home);
        site::write(&place.join("lib/b.so"), b"\0/home/somebody/work/b.rs\0").unwrap();
        let told = tells_nothing(&place, home).unwrap_err();
        let short = tells_nothing(&place, Path::new("/home"));
        std::fs::remove_dir_all(&place).unwrap();
        assert_eq!((clean, short), (Ok(()), Ok(())));
        assert!(told.contains("b.so") && told.contains("home directory"), "{told}");
    }
}
