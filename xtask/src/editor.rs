//! The model editor in the workspace `editor`: its checks, and its program for
//! the desktop. The page is built by [`crate::site`].

use std::path::{Path, PathBuf};
use std::process::Command;

use crate::site;

const MANIFEST: &str = "editor/Cargo.toml";
const NAME: &str = "rustscape-editor";
const ICONS: &str = "editor/assets/icon";
/// Where the program is packed. Nothing in it is committed.
const PLACE: &str = "target/editor-program";
/// The model of a trial, and a value that follows from it: the speed of the
/// motor after half a second, from the closed form.
const MODEL: &str = "docs/examples/motor.scape";
const SPEED: (&str, f64) = ("rotor.w", 235.294);
/// With this variable a tool that is not there is a failure.
const REQUIRE: &str = "RUSTSCAPE_REQUIRE_EDITOR";

/// Lints, tests and builds the editor. Without a tool or a library that not
/// everybody has, a part is left out and named.
pub fn check() -> Result<(), String> {
    let mut left = Vec::new();
    match libraries() {
        Ok(()) => {
            lint(&["--all-targets"])?;
            crate::cargo(&["test", "--manifest-path", MANIFEST, "--locked", "--no-fail-fast"])?;
        }
        Err(why) => left.push(format!("the program was not checked: {why}")),
    }
    if has_target() {
        lint(&["--target", site::TARGET])?;
        match site::editor_tool() {
            Ok(_) => site::editor()?,
            Err(why) => left.push(format!("the page was not built: {why}")),
        }
    } else {
        let target = site::TARGET;
        left.push(format!("the page was not checked: rustup target add {target}"));
    }
    if left.is_empty() {
        return Ok(());
    }
    let left = left.join("\n");
    if std::env::var_os(REQUIRE).is_some() {
        return Err(left);
    }
    eprintln!("note: {left}");
    Ok(())
}

fn lint(more: &[&str]) -> Result<(), String> {
    let own = ["clippy", "--manifest-path", MANIFEST, "--locked"];
    crate::cargo(&[&own, more, &["--", "-D", "warnings"]].concat())
}

/// Whether the compiler has the library for browsers.
fn has_target() -> bool {
    let own = ["--print", "target-libdir", "--target", site::TARGET];
    let output = Command::new("rustc").args(own).output();
    output.is_ok_and(|own| Path::new(String::from_utf8_lossy(&own.stdout).trim()).is_dir())
}

/// Looks for the libraries of the system that the window needs on Linux.
fn libraries() -> Result<(), String> {
    if !cfg!(target_os = "linux") {
        return Ok(());
    }
    let names = ["fontconfig", "freetype2", "xcb", "xkbcommon", "xkbcommon-x11"];
    let there = Command::new("pkg-config").arg("--exists").args(names).status();
    if there.is_ok_and(|own| own.success()) {
        return Ok(());
    }
    Err("it needs pkg-config and the development files of Fontconfig, FreeType, XCB and \
         xkbcommon with X11; docs/model-editor.md names the packages"
        .to_owned())
}

/// The name of this system for the compiler, such as `aarch64-apple-darwin`.
fn host() -> Result<String, String> {
    let output = Command::new("rustc").arg("-vV").output();
    let output = output.map_err(|problem| format!("cannot run `rustc`: {problem}"))?;
    let text = String::from_utf8_lossy(&output.stdout);
    let host = text.lines().find_map(|line| line.strip_prefix("host: "));
    host.map(str::to_owned).ok_or_else(|| "rustc does not name this system".to_owned())
}

/// The folder with the program for this system.
fn folder(host: &str) -> PathBuf {
    Path::new(PLACE).join(format!("{NAME}-{host}"))
}

/// The program in its folder.
fn program(folder: &Path) -> PathBuf {
    let name = format!("{NAME}{}", std::env::consts::EXE_SUFFIX);
    if cfg!(target_os = "macos") {
        folder.join(format!("{NAME}.app/Contents/MacOS")).join(name)
    } else {
        folder.join(name)
    }
}

/// Builds the program for this system with its icon and licences.
pub fn pack() -> Result<(), String> {
    libraries()?;
    let host = host()?;
    let mut command = Command::new(env!("CARGO"));
    command.args(["build", "--locked", "--release", "--manifest-path", MANIFEST]);
    site::without_home(&mut command);
    crate::execute(&mut command, "")?;
    let target =
        std::env::var_os("CARGO_TARGET_DIR").map_or_else(|| "editor/target".into(), PathBuf::from);
    let built = target.join("release").join(format!("{NAME}{}", std::env::consts::EXE_SUFFIX));

    let folder = folder(&host);
    if folder.exists() {
        std::fs::remove_dir_all(&folder).map_err(|problem| site::at(&folder, &problem))?;
    }
    let own = program(&folder);
    copy(&built, &own)?;
    site::write(&folder.join("licences.txt"), site::program_licences(&host)?.as_bytes())?;
    let icons = Path::new(ICONS);
    if cfg!(target_os = "macos") {
        let bundle = folder.join(format!("{NAME}.app"));
        copy(&icons.join("icon.icns"), &bundle.join("Contents/Resources/icon.icns"))?;
        let version = version(&site::read(Path::new(MANIFEST))?)?;
        site::write(&bundle.join("Contents/Info.plist"), plist(&version).as_bytes())?;
        // Without a certificate. A Mac runs no program for its processor that
        // is not signed at all.
        let mut sign = Command::new("codesign");
        crate::execute(sign.args(["--force", "--sign", "-"]).arg(&bundle), "")?;
    } else if cfg!(target_os = "linux") {
        copy(&icons.join("icon.svg"), &folder.join(format!("{NAME}.svg")))?;
        site::write(&folder.join(format!("{NAME}.desktop")), DESKTOP.as_bytes())?;
    }
    // The program for Windows has its icon inside. An archive keeps the right to
    // run a program, which Windows does not know.
    if !cfg!(windows) {
        let name = folder.file_name().unwrap_or_default();
        let mut tar = Command::new("tar");
        // Else macOS adds files of its own for each file.
        tar.env("COPYFILE_DISABLE", "1");
        tar.arg("-czf").arg(folder.with_extension("tar.gz")).args(["-C", PLACE]).arg(name);
        crate::execute(&mut tar, "")?;
    }
    let size = std::fs::metadata(&own).map_err(|problem| site::at(&own, &problem))?.len();
    eprintln!("the program is in {}, with {size} bytes", folder.display());
    Ok(())
}

/// Lets the packed program open a model, run it and save a copy.
pub fn try_out() -> Result<(), String> {
    let program = program(&folder(&host()?));
    let copy = Path::new(PLACE).join("copy.scape");
    if copy.exists() {
        std::fs::remove_file(&copy).map_err(|problem| site::at(&copy, &problem))?;
    }
    let output = Command::new(&program).arg("--trial").arg(MODEL).arg(&copy).output();
    let output = output.map_err(|problem| site::at(&program, &problem))?;
    let said = String::from_utf8_lossy(&output.stdout);
    eprint!("{said}{}", String::from_utf8_lossy(&output.stderr));
    if !output.status.success() {
        return Err(format!("the program failed ({})", output.status));
    }
    let (name, wanted) = SPEED;
    let speed = value(&said, name).ok_or_else(|| format!("there is no value of {name}"))?;
    if (speed - wanted).abs() > 1e-3 * wanted {
        return Err(format!("{name} is {speed}, and should be {wanted}"));
    }
    if site::read(&copy)? != site::read(Path::new(MODEL))? {
        return Err(site::at(&copy, &"the copy has another text"));
    }
    Ok(())
}

/// The value in a line such as `rotor.w = 235.294 rad/s`.
fn value(said: &str, name: &str) -> Option<f64> {
    let line = said.lines().find_map(|line| line.strip_prefix(name)?.strip_prefix(" = "))?;
    line.split(' ').next()?.parse().ok()
}

fn copy(from: &Path, to: &Path) -> Result<(), String> {
    if let Some(place) = to.parent() {
        std::fs::create_dir_all(place).map_err(|problem| site::at(place, &problem))?;
    }
    std::fs::copy(from, to).map(|_| ()).map_err(|problem| site::at(from, &problem))
}

/// The version of the package in its manifest.
fn version(manifest: &str) -> Result<String, String> {
    let line = manifest.lines().find_map(|line| line.strip_prefix("version = \""));
    let own = line.and_then(|own| own.strip_suffix('"'));
    own.map(str::to_owned).ok_or_else(|| format!("{MANIFEST} has no version"))
}

const DESKTOP: &str = "[Desktop Entry]
Type=Application
Name=rustscape editor
Comment=Edit and run physical models as text and as block diagrams
Exec=rustscape-editor
Icon=rustscape-editor
Terminal=false
Categories=Science;Engineering;Education;
";

/// What macOS wants to know about the program.
fn plist(version: &str) -> String {
    let own = [
        ("CFBundleName", "rustscape editor"),
        ("CFBundleDisplayName", "rustscape editor"),
        ("CFBundleIdentifier", "io.github.vanedaltro.rustscape.editor"),
        ("CFBundleExecutable", NAME),
        ("CFBundleIconFile", "icon"),
        ("CFBundlePackageType", "APPL"),
        ("CFBundleShortVersionString", version),
        ("CFBundleVersion", version),
        ("LSApplicationCategoryType", "public.app-category.education"),
    ];
    let own: String = own
        .iter()
        .map(|(key, value)| format!("<key>{key}</key><string>{value}</string>\n"))
        .collect();
    format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n\
         <!DOCTYPE plist PUBLIC \"-//Apple//DTD PLIST 1.0//EN\" \
         \"http://www.apple.com/DTDs/PropertyList-1.0.dtd\">\n\
         <plist version=\"1.0\"><dict>\n{own}<key>NSHighResolutionCapable</key><true/>\n\
         </dict></plist>\n"
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn values_of_a_trial_are_read() {
        let said = "Ended at 0.5 s\nrotor.w2 = 1 rad/s\nrotor.w = 235.294118 rad/s\n";
        assert_eq!(value(said, "rotor.w"), Some(235.294_118));
        assert_eq!(value(said, "rotor"), None);
        assert_eq!(value("rotor.w = none rad/s", "rotor.w"), None);
    }

    #[test]
    fn the_program_has_the_version_of_its_package() {
        crate::at_root();
        let version = version(&site::read(Path::new(MANIFEST)).unwrap()).unwrap();
        assert!(plist(&version).contains(&format!("<string>{version}</string>")));
    }
}
