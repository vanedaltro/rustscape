//! The model editor for a browser, from the workspace `editor`.
//!
//! The result is a folder for any static server, with the page that runs
//! models beside the editor, since both use the same engine:
//!
//! ```text
//! index.html, style.css, fonts/
//! editor/    index.html, start.js, cover.css, editor.js, editor_bg.wasm, catalogue.json, ...
//! run/       index.html, worker.js, engine.js, engine.wasm, analyses.wasm, packages/, ...
//! ```

use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use flate2::{Compression, write::GzEncoder};

use super::{
    SOURCE, TARGET, at, copy, inside, licences, packages, read, run_page, without_home, write,
};

/// Where the folder is built. Nothing in it is committed.
const PLACE: &str = "target/editor-site";
const EDITOR: &str = "editor";
/// The page in its place where it cannot be built.
const MISSING: &str = "site/plan/no-editor.html";
/// The most bytes that the program may have after compression, about a tenth
/// more than it had when this was written. A visitor has to load it.
const LARGEST: usize = 5_250_000;

/// Builds everything below `target/editor-site`.
pub fn build() -> Result<(), String> {
    let place = Path::new(PLACE);
    if place.exists() {
        std::fs::remove_dir_all(place).map_err(|problem| at(place, &problem))?;
    }
    copy(Path::new(SOURCE), place)?;
    write(&place.join("licences.txt"), licences::text()?.as_bytes())?;
    run_page(&place.join("run"), &packages()?)?;
    page(place, &tool()?)?;
    let mut sizes = Vec::new();
    collect(place, place, &mut sizes)?;
    sizes.sort();
    eprintln!("{:>10} {:>10}", "bytes", "with gzip");
    for (name, size, small) in &sizes {
        eprintln!("{size:>10} {small:>10}  {name}");
    }
    eprintln!("the editor is in {PLACE}/{EDITOR}");
    Ok(())
}

/// Adds the page to the site, or without the tool a page that says why it is
/// not there. Then the reason comes back.
pub fn add(site: &Path, tool: Result<PathBuf, String>) -> Result<Option<String>, String> {
    match tool {
        Ok(tool) => page(site, &tool).map(|()| None),
        Err(hint) => {
            let page = site.join(EDITOR).join("index.html");
            write(&page, read(Path::new(MISSING))?.as_bytes())?;
            Ok(Some(hint))
        }
    }
}

/// Writes the page of the editor, its program and the list of all components
/// into a site that has the page that runs models.
fn page(site: &Path, tool: &Path) -> Result<(), String> {
    let place = &site.join(EDITOR);
    copy(&Path::new(EDITOR).join("web"), place)?;
    let catalogue = catalogue(&site.join("run/packages"))?;
    write(&place.join("catalogue.json"), &catalogue)?;
    let module = compile()?;
    let mut command = Command::new(tool);
    command.args(["--target", "web", "--no-typescript", "--out-name", "editor"]);
    command.args(["--remove-name-section", "--remove-producers-section", "--out-dir"]);
    crate::execute(command.arg(place).arg(module), "")?;
    let program = place.join("editor_bg.wasm");
    optimise(&program)?;
    let bytes = std::fs::read(&program).map_err(|problem| at(&program, &problem))?;
    let small = compressed(&bytes).map_err(|problem| at(&program, &problem))?;
    if small > LARGEST {
        return Err(format!(
            "the editor has {small} bytes with gzip, and visitors should load {LARGEST}"
        ));
    }
    eprintln!("the editor has {} bytes, and {small} with gzip", bytes.len());
    let start = place.join("start.js");
    let text = read(&start)?;
    if !text.contains("__SIZE__") {
        return Err(at(&start, &"there is no place for the size of the program"));
    }
    write(&start, text.replace("__SIZE__", &bytes.len().to_string()).as_bytes())?;
    write(&place.join("licences.txt"), licences::editor()?.as_bytes())
}

/// What the engine says about all components. The page loads this file, since
/// the engine needs seconds for the answer in a browser.
fn catalogue(packages: &Path) -> Result<Vec<u8>, String> {
    // Optimised as for tests, it takes less than a second.
    let mut command = Command::new(env!("CARGO"));
    command.args(["run", "--locked", "--quiet", "--profile", "test"]);
    command.args(["--package", "rustscape-web", "--example", "catalogue", "--"]);
    let output = command.arg(packages).stderr(Stdio::inherit()).output();
    let output = output.map_err(|problem| format!("cannot run cargo: {problem}"))?;
    if output.status.success() && output.stdout.starts_with(b"{") {
        return Ok(output.stdout);
    }
    Err(format!("the catalogue was not written ({})", output.status))
}

/// Finds `wasm-bindgen`, whose version has to be that of the library.
pub fn tool() -> Result<PathBuf, String> {
    let lock = read(&Path::new(EDITOR).join("Cargo.lock"))?;
    let wanted = version(&lock, "wasm-bindgen").ok_or("the editor does not use wasm-bindgen")?;
    let tool =
        std::env::var_os("WASM_BINDGEN").map_or_else(|| "wasm-bindgen".into(), PathBuf::from);
    let hint = format!(
        "wasm-bindgen {wanted} is needed: cargo install --locked wasm-bindgen-cli@{wanted}, \
         or name the program in WASM_BINDGEN"
    );
    let output = Command::new(&tool).arg("--version").output().map_err(|_| hint.clone())?;
    let said = String::from_utf8_lossy(&output.stdout);
    if said.split_whitespace().nth(1) == Some(wanted) { Ok(tool) } else { Err(hint) }
}

/// The version of a package in a lock file.
fn version<'l>(lock: &'l str, name: &str) -> Option<&'l str> {
    let (_, after) = lock.split_once(&format!("name = \"{name}\"\nversion = \""))?;
    Some(after.split_once('"')?.0)
}

fn compile() -> Result<PathBuf, String> {
    let mut command = Command::new(env!("CARGO"));
    command.args(["build", "--locked", "--manifest-path", "editor/Cargo.toml"]);
    command.args(["--profile", "web", "--target", TARGET]);
    without_home(&mut command);
    crate::execute(&mut command, "")?;
    let place =
        std::env::var_os("CARGO_TARGET_DIR").map_or_else(|| "editor/target".into(), PathBuf::from);
    Ok(place.join(TARGET).join("web/rustscape-editor.wasm"))
}

/// Makes the program smaller if `wasm-opt` is there, or named in `WASM_OPT`.
fn optimise(program: &Path) -> Result<(), String> {
    let tool = std::env::var_os("WASM_OPT").map_or_else(|| "wasm-opt".into(), PathBuf::from);
    if Command::new(&tool).arg("--version").output().is_err() {
        eprintln!("wasm-opt is not there; the editor would be smaller with it");
        return Ok(());
    }
    // It reads from the program what a browser needs to know, and may use no
    // more than that: Safari knows less than others.
    let mut command = Command::new(&tool);
    command.arg("-Oz").arg(program).arg("-o").arg(program);
    crate::execute(&mut command, "")
}

/// How many bytes a file has with gzip.
fn compressed(bytes: &[u8]) -> std::io::Result<usize> {
    let mut small = GzEncoder::new(Vec::new(), Compression::best());
    small.write_all(bytes)?;
    Ok(small.finish()?.len())
}

fn collect(
    place: &Path,
    root: &Path,
    sizes: &mut Vec<(String, usize, usize)>,
) -> Result<(), String> {
    for path in inside(place)? {
        if path.is_dir() {
            collect(&path, root, sizes)?;
            continue;
        }
        let bytes = std::fs::read(&path).map_err(|problem| at(&path, &problem))?;
        let small = compressed(&bytes).map_err(|problem| at(&path, &problem))?;
        let name = path.strip_prefix(root).unwrap_or(&path);
        let parts: Vec<_> = name.iter().map(|own| own.to_string_lossy()).collect();
        sizes.push((parts.join("/"), bytes.len(), small));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn versions_are_read_from_a_lock_file() {
        let lock = "[[package]]\nname = \"wasm-bindgen-futures\"\nversion = \"0.4.1\"\n\n\
                    [[package]]\nname = \"wasm-bindgen\"\nversion = \"0.2.3\"\nsource = \"x\"\n";
        assert_eq!(version(lock, "wasm-bindgen"), Some("0.2.3"));
        assert_eq!(version(lock, "other"), None);
    }

    #[test]
    fn without_the_tool_a_page_says_so() {
        crate::at_root();
        let site = Path::new("target/no-editor");
        let hint = add(site, Err("install it".to_owned())).unwrap();
        assert_eq!(hint.as_deref(), Some("install it"));
        let page = read(&site.join("editor/index.html")).unwrap();
        assert!(page.contains("has no model editor") && page.contains("../run/"));
    }
}
