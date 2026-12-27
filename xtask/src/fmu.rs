//! Builds the runtime library of exported FMI units.

use std::path::{Path, PathBuf};
use std::process::Command;

use super::execute;

/// Apart from other builds, which use other flags.
const OUTPUT: &str = "target/fmu";

/// Builds the library and copies it to `lib` below a prefix, where a program in
/// `bin` finds it.
///
/// It goes into units that people pass on, so it must not tell where it was
/// built. Compilers would put the paths of source files into it.
pub fn install(prefix: &str) -> Result<(), String> {
    let root = std::env::current_dir().map_err(|error| error.to_string())?;
    let mut places = Vec::new();
    #[allow(deprecated, reason = "right again since Rust 1.85")]
    if let Some(home) = std::env::home_dir() {
        let cargo =
            std::env::var_os("CARGO_HOME").map_or_else(|| home.join(".cargo"), PathBuf::from);
        // The last one that fits counts.
        places.extend([(home, "/home"), (cargo, "/cargo")]);
    }
    let real = root.canonicalize().map_err(|error| error.to_string())?;
    places.extend([(root, "/rustscape"), (real, "/rustscape")]);
    let mut flags: Vec<String> = places
        .iter()
        .map(|(from, to)| format!("--remap-path-prefix={}={to}", from.display()))
        .collect();
    if cfg!(target_env = "msvc") {
        // Else a unit needs a library that is not on every computer.
        flags.push("-Ctarget-feature=+crt-static".to_owned());
    }
    let mut build = Command::new(env!("CARGO"));
    build
        .args(["build", "--release", "--locked", "--package", "rustscape-fmu"])
        .args(["--target-dir", OUTPUT])
        .env("CARGO_ENCODED_RUSTFLAGS", flags.join("\x1f"))
        .env("CARGO_PROFILE_RELEASE_STRIP", "symbols");
    execute(&mut build, "")?;
    let name =
        format!("{}rustscape_fmu{}", std::env::consts::DLL_PREFIX, std::env::consts::DLL_SUFFIX);
    let directory = Path::new(prefix).join("lib");
    let to = directory.join(&name);
    std::fs::create_dir_all(&directory)
        .and_then(|()| std::fs::copy(Path::new(OUTPUT).join("release").join(&name), &to))
        .map_err(|error| format!("{}: {error}", to.display()))?;
    let host = crate::editor::host()?;
    let text = crate::site::tool_licences(
        "the library inside of exported units",
        &[("rustscape-fmu", "")],
        &host,
    )?;
    crate::site::write(&to.with_extension("licences.txt"), text.as_bytes())?;
    eprintln!("installed {}", to.display());
    Ok(())
}
