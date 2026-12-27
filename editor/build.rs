//! Puts the packages of the project into the desktop program. The browser loads
//! them from the site when a model needs them. A program for Windows also gets
//! its icon here.

use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use std::{env, fs, io};

fn main() -> io::Result<()> {
    if env::var("CARGO_CFG_TARGET_FAMILY").is_ok_and(|own| own == "wasm") {
        return Ok(());
    }
    #[cfg(windows)]
    embed_resource::compile(
        "assets/icon/icon.rc",
        embed_resource::ParamsIncludeDirs(["assets/icon"]),
    )
    .manifest_required()
    .map_err(|problem| io::Error::other(problem.to_string()))?;
    let here = PathBuf::from(env::var_os("CARGO_MANIFEST_DIR").unwrap_or_default());
    let packs = here.join("../packs").canonicalize()?;
    println!("cargo::rerun-if-changed={}", packs.display());
    let mut code = String::from("/// All packages.\npub static PACKAGES: &[Package] = &[\n");
    for place in inside(&packs)?.into_iter().filter(|own| own.is_dir()) {
        let manifest = fs::read_to_string(place.join("rustscape.toml"))?;
        let models = place.join("models");
        let mut files = String::new();
        collect(&models, &models, &mut files)?;
        let name = place.file_name().unwrap_or_default().to_string_lossy().into_owned();
        let needs = needs(&manifest);
        let _ =
            writeln!(code, "Package {{ name: {name:?}, needs: &{needs:?}, files: &[{files}] }},");
    }
    code.push_str("];\n");
    let out = PathBuf::from(env::var_os("OUT_DIR").unwrap_or_default());
    fs::write(out.join("packages.rs"), code)
}

fn inside(place: &Path) -> io::Result<Vec<PathBuf>> {
    let mut list: Vec<PathBuf> =
        fs::read_dir(place)?.map(|own| Ok(own?.path())).collect::<io::Result<_>>()?;
    list.sort();
    Ok(list)
}

/// The names in the table `dependencies` of a manifest.
fn needs(manifest: &str) -> Vec<&str> {
    let table = manifest.lines().skip_while(|line| line.trim() != "[dependencies]").skip(1);
    let table = table.take_while(|line| !line.starts_with('['));
    table.filter_map(|line| Some(line.split_once('=')?.0.trim())).collect()
}

fn collect(place: &Path, models: &Path, files: &mut String) -> io::Result<()> {
    for path in inside(place)? {
        if path.is_dir() {
            collect(&path, models, files)?;
        } else if path.extension().is_some_and(|own| own == "scape") {
            let below = path.strip_prefix(models).unwrap_or(&path);
            let parts: Vec<_> = below.iter().map(|own| own.to_string_lossy()).collect();
            let _ = writeln!(files, "({:?}, include_str!({:?})),", parts.join("/"), path.display());
        }
    }
    Ok(())
}
