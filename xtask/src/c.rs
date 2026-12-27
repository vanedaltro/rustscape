//! Installs the C and C++ interface and tests it from outside.
//!
//! The tests use only what was installed, as other projects do. They need
//! `CMake`, a C and a C++ compiler and, except on Windows, `pkg-config` and `make`.

use std::env::consts::EXE_SUFFIX;
use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::process::Command;

use super::{cargo, execute, scenario};

type Outcome<T> = Result<T, String>;

const CRATE: &str = "crates/rustscape-capi";
const TEMPLATES: &str = "crates/rustscape-capi/package";
/// The same as `RUSTSCAPE_ABI_MAJOR`, which is in the names of the library.
const MAJOR: &str = "1";
/// Where the tests put everything.
const OUTPUT: &str = "target/c";

/// Builds the library and copies everything that programs need below a prefix.
pub fn install(prefix: &str) -> Outcome<()> {
    let prefix = absolute(prefix)?;
    let system = build()?;
    let built = std::env::var_os("CARGO_TARGET_DIR").map_or_else(|| "target".into(), PathBuf::from);
    let built = built.join("release");
    let library = prefix.join("lib");
    for name in ["rustscape.h", "rustscape.hpp"] {
        copy(&Path::new(CRATE).join("include").join(name), &prefix.join("include").join(name))?;
    }
    copy(Path::new("LICENSE"), &prefix.join("share/doc/rustscape/LICENSE"))?;
    let names = Names::here();
    copy(&built.join(names.fixed), &library.join(names.fixed))?;
    if cfg!(windows) {
        copy(&built.join(names.built), &prefix.join("bin").join(names.built))?;
        copy(&built.join(names.link), &library.join(names.link))?;
    } else {
        copy(&built.join(names.built), &library.join(&names.shared))?;
        link(&names.shared, &library.join(names.built))?;
    }
    let fill = |name: &str, place: &str| {
        let text = read(&Path::new(TEMPLATES).join(name))?;
        write(&library.join(place), &replace(&text, &names, &system))
    };
    fill("rustscape-config.cmake", "cmake/rustscape/rustscape-config.cmake")?;
    fill("rustscape-config-version.cmake", "cmake/rustscape/rustscape-config-version.cmake")?;
    fill("rustscape.pc", "pkgconfig/rustscape.pc")?;
    eprintln!("installed into {}", prefix.display());
    Ok(())
}

/// Names of the files on this system.
struct Names {
    /// As Cargo calls the shared library.
    built: &'static str,
    /// As programs look for it when they start.
    shared: String,
    /// What the linker reads instead of it, on Windows.
    link: &'static str,
    /// The static library.
    fixed: &'static str,
}

impl Names {
    fn here() -> Self {
        let (built, shared, link, fixed) = if cfg!(target_env = "msvc") {
            let name = "rustscape_c.dll";
            (name, name.to_owned(), "rustscape_c.dll.lib", "rustscape_c.lib")
        } else if cfg!(windows) {
            let name = "rustscape_c.dll";
            (name, name.to_owned(), "librustscape_c.dll.a", "librustscape_c.a")
        } else if cfg!(target_vendor = "apple") {
            (
                "librustscape_c.dylib",
                format!("librustscape_c.{MAJOR}.dylib"),
                "",
                "librustscape_c.a",
            )
        } else {
            ("librustscape_c.so", format!("librustscape_c.so.{MAJOR}"), "", "librustscape_c.a")
        };
        Self { built, shared, link, fixed }
    }
}

/// Compiles the library. Returns what a program needs of the system if it
/// contains the static library, one argument of the linker in each entry.
fn build() -> Outcome<Vec<String>> {
    let mut command = Command::new(env!("CARGO"));
    crate::site::without_home(&mut command);
    let output = command
        .args(["rustc", "--release", "--locked", "--package", "rustscape-capi", "--lib"])
        .args(["--", "--print", "native-static-libs"])
        // Colours would become part of the names of libraries.
        .env("CARGO_TERM_COLOR", "never")
        .stderr(std::process::Stdio::piped())
        .output()
        .map_err(|error| format!("cannot run `cargo`: {error}"))?;
    let messages = String::from_utf8_lossy(&output.stderr);
    if !output.status.success() {
        return Err(format!("the library was not built:\n{messages}"));
    }
    let list = messages
        .lines()
        .find_map(|line| line.split_once("native-static-libs:"))
        .ok_or("the compiler did not name the system libraries")?;
    Ok(system_libraries(list.1))
}

/// Removes repetitions and joins `-framework` with its name.
fn system_libraries(list: &str) -> Vec<String> {
    let mut found: Vec<String> = Vec::new();
    let mut words = list.split_whitespace();
    while let Some(word) = words.next() {
        let entry = match word {
            "-framework" => format!("-framework {}", words.next().unwrap_or_default()),
            _ => word.to_owned(),
        };
        if !found.contains(&entry) {
            found.push(entry);
        }
    }
    found
}

/// Fills a template.
fn replace(template: &str, names: &Names, system: &[String]) -> String {
    // MSVC writes options of its linker with a slash.
    let (options, libraries): (Vec<&str>, Vec<&str>) =
        system.iter().map(String::as_str).partition(|own| own.starts_with('/'));
    let text = template
        .replace("@VERSION@", env!("CARGO_PKG_VERSION"))
        .replace("@POINTER@", &size_of::<usize>().to_string())
        .replace("@SHARED@", &names.shared)
        .replace("@IMPORT@", names.link)
        .replace("@STATIC@", names.fixed)
        .replace("@SYSTEM_LIST@", &libraries.join(";"))
        .replace("@SYSTEM_OPTIONS@", &options.join(";"))
        .replace("@SYSTEM@", &system.join(" "));
    debug_assert!(!text.replace("@rpath/", "").contains('@'), "a name is missing");
    text
}

/// Installs into the output directory, or takes the folder of an unpacked
/// library, and tests everything there.
pub fn test(packed: Option<&str>) -> Outcome<()> {
    let output = absolute(OUTPUT)?;
    let prefix = output.join("prefix");
    if output.exists() {
        std::fs::remove_dir_all(&output)
            .map_err(|error| format!("{}: {error}", output.display()))?;
    }
    let prefix = match packed {
        Some(packed) => absolute(packed)?,
        None => prefix,
    };
    if packed.is_none() {
        install(&prefix.to_string_lossy())?;
    }
    let world = World { path: path(&prefix)?, prefix, output };
    let examples = examples(&world.output.join("docs"))?;
    world.programs("build", false)?;
    for (name, expected) in &examples {
        world.example(name, expected)?;
    }
    world.scenario()?;
    // The sanitizers of MSVC do not cover undefined behaviour and need files of
    // the compiler at run time.
    if !cfg!(windows) {
        world.programs("sanitized", true)?;
    }
    world.sample()
}

/// The path of programs, with the library for Windows.
fn path(prefix: &Path) -> Outcome<OsString> {
    let old = std::env::var_os("PATH").unwrap_or_default();
    let all = std::iter::once(prefix.join("bin")).chain(std::env::split_paths(&old));
    std::env::join_paths(all).map_err(|error| error.to_string())
}

/// Where the tests find things.
struct World {
    prefix: PathBuf,
    output: PathBuf,
    path: OsString,
}

impl World {
    fn command(&self, program: impl AsRef<std::ffi::OsStr>) -> Command {
        let mut command = Command::new(program);
        command.env("PATH", &self.path);
        command
    }

    /// Configures and builds a project with `CMake`.
    fn cmake(&self, source: &str, build: &Path, extra: &[String]) -> Outcome<()> {
        let hint = "install CMake and a C++ compiler";
        let mut configure = self.command("cmake");
        configure.arg("-S").arg(source).arg("-B").arg(build);
        configure.arg(format!("-DCMAKE_PREFIX_PATH={}", slashes(&self.prefix)));
        configure.arg("-DCMAKE_BUILD_TYPE=RelWithDebInfo").args(extra);
        execute(&mut configure, hint)?;
        let mut compile = self.command("cmake");
        compile.arg("--build").arg(build).args(["--config", "RelWithDebInfo", "--parallel", "3"]);
        execute(&mut compile, hint)
    }

    /// Builds the test programs and runs them.
    fn programs(&self, name: &str, sanitize: bool) -> Outcome<()> {
        let build = self.output.join(name);
        let mut extra = vec![format!("-DEXAMPLES={}", slashes(&self.output.join("docs")))];
        if sanitize {
            extra.push("-DSANITIZE=ON".to_owned());
        }
        self.cmake("bindings/c/tests", &build, &extra)?;
        let mut run = self.command("ctest");
        run.arg("--test-dir").arg(&build);
        run.args(["--output-on-failure", "--no-tests=error", "-C", "RelWithDebInfo"]);
        execute(&mut run, "")
    }

    /// Runs a program of the documentation and compares what it writes.
    fn example(&self, name: &str, expected: &str) -> Outcome<()> {
        let program = self.output.join("build").join(format!("{name}{EXE_SUFFIX}"));
        // Those of the front page say that they run at the root.
        let directory = if name.starts_with("docs_readme") { "." } else { "docs" };
        let output = self
            .command(&program)
            .current_dir(directory)
            .output()
            .map_err(|error| format!("{}: {error}", program.display()))?;
        let found = String::from_utf8_lossy(&output.stdout).replace("\r\n", "\n");
        if output.status.success() && found == expected {
            return Ok(());
        }
        Err(format!(
            "the program {name} of the documentation ended with {} and wrote\n{found}{}\
             instead of\n{expected}",
            output.status,
            String::from_utf8_lossy(&output.stderr)
        ))
    }

    /// Computes the scenario of all languages and compares it with Rust.
    fn scenario(&self) -> Outcome<()> {
        let mut files = vec!["target/scenario/rust.txt".to_owned()];
        cargo(
            &["run", "--quiet", "--locked", "--package", "rustscape", "--example", "scenario"]
                .into_iter()
                .chain(["--", &files[0]])
                .collect::<Vec<_>>(),
        )?;
        for language in ["c", "cpp"] {
            let file = format!("target/scenario/{language}.txt");
            let program = format!("scenario_{language}{EXE_SUFFIX}");
            let program = self.output.join("build").join(program);
            execute(self.command(program).arg("bindings/scenario").arg(&file), "")?;
            files.push(file);
        }
        scenario::compare(&files.iter().map(String::as_str).collect::<Vec<_>>())
    }

    /// Builds the project of `bindings/c/sample` as somebody else would.
    fn sample(&self) -> Outcome<()> {
        let build = self.output.join("sample-cmake");
        self.cmake("bindings/c/sample", &build, &[])?;
        for name in ["heater", "heater_static", "heater_cpp"] {
            execute(&mut self.command(build.join(format!("{name}{EXE_SUFFIX}"))), "")?;
        }
        if cfg!(windows) {
            return Ok(());
        }
        let build = self.output.join("sample-make");
        let mut make = self.command("make");
        make.args(["-C", "bindings/c/sample", "check"])
            .arg(format!("BUILD={}", build.display()))
            .env("PKG_CONFIG_PATH", self.prefix.join("lib/pkgconfig"));
        execute(&mut make, "install `make` and `pkg-config`")
    }
}

/// Writes the programs in the documentation of both languages to files. Returns
/// their names with the output that the page shows after each.
fn examples(directory: &Path) -> Outcome<Vec<(String, String)>> {
    let mut found = Vec::new();
    for (page, prefix, language) in [
        ("docs/bindings/c.md", "docs", "c"),
        ("docs/bindings/cpp.md", "docs", "cpp"),
        ("docs/cad.md", "docs_cad", "c"),
        ("docs/cad.md", "docs_cad", "cpp"),
        ("README.md", "docs_readme", "c"),
        ("README.md", "docs_readme", "cpp"),
    ] {
        let text = read(Path::new(page))?;
        let programs = programs(&text, language).map_err(|error| format!("{page}: {error}"))?;
        for (index, (program, expected)) in programs.into_iter().enumerate() {
            let name = format!("{prefix}_{language}_{index}");
            write(&directory.join(format!("{name}.{language}")), &program)?;
            found.push((name, expected));
        }
    }
    Ok(found)
}

/// Finds complete programs. Each must be followed by a block with its output.
fn programs(page: &str, language: &str) -> Outcome<Vec<(String, String)>> {
    let page = page.replace("\r\n", "\n");
    let mut blocks = page.split("\n```").skip(1).step_by(2).map(|block| {
        let (kind, text) = block.split_once('\n').unwrap_or((block, ""));
        (kind.to_owned(), format!("{text}\n"))
    });
    let mut found = Vec::new();
    while let Some((kind, text)) = blocks.next() {
        if kind != language || !text.contains("int main(") {
            continue;
        }
        match blocks.next() {
            Some((kind, output)) if kind == "text" => found.push((text, output)),
            _ => return Err(format!("a program in {language} is not followed by its output")),
        }
    }
    if found.is_empty() { Err(format!("there is no program in {language}")) } else { Ok(found) }
}

/// A path as `CMake` writes it.
fn slashes(path: &Path) -> String {
    let text = path.display().to_string();
    if cfg!(windows) { text.replace('\\', "/") } else { text }
}

fn absolute(path: &str) -> Outcome<PathBuf> {
    std::path::absolute(path).map_err(|error| format!("{path}: {error}"))
}

fn read(path: &Path) -> Outcome<String> {
    std::fs::read_to_string(path).map_err(|error| format!("{}: {error}", path.display()))
}

fn make_room(path: &Path) -> Outcome<()> {
    let directory = path.parent().unwrap_or(path);
    std::fs::create_dir_all(directory)
        .map_err(|error| format!("{}: {error}", directory.display()))?;
    // Programs that run with an old library keep it if the file is a new one.
    if path.symlink_metadata().is_ok() {
        std::fs::remove_file(path).map_err(|error| format!("{}: {error}", path.display()))?;
    }
    Ok(())
}

fn write(path: &Path, text: &str) -> Outcome<()> {
    make_room(path)?;
    std::fs::write(path, text).map_err(|error| format!("{}: {error}", path.display()))
}

fn copy(from: &Path, to: &Path) -> Outcome<()> {
    make_room(to)?;
    std::fs::copy(from, to)
        .map(|_| ())
        .map_err(|error| format!("{} to {}: {error}", from.display(), to.display()))
}

#[cfg(unix)]
fn link(target: &str, place: &Path) -> Outcome<()> {
    make_room(place)?;
    std::os::unix::fs::symlink(target, place)
        .map_err(|error| format!("{}: {error}", place.display()))
}

#[cfg(not(unix))]
fn link(_: &str, _: &Path) -> Outcome<()> {
    Err("this system has no links for libraries".to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn repeated_system_libraries_are_named_once() {
        let found = system_libraries(" -lc -lm -framework CoreFoundation -lm /defaultlib:msvcrt");
        assert_eq!(found, ["-lc", "-lm", "-framework CoreFoundation", "/defaultlib:msvcrt"]);
        let names = Names::here();
        let text = replace("@VERSION@|@SYSTEM_LIST@|@SYSTEM_OPTIONS@|@SYSTEM@", &names, &found);
        let expected = "|-lc;-lm;-framework CoreFoundation|/defaultlib:msvcrt|\
                        -lc -lm -framework CoreFoundation /defaultlib:msvcrt";
        assert_eq!(text, format!("{}{expected}", env!("CARGO_PKG_VERSION")));
    }

    #[test]
    fn programs_need_their_output() {
        let page = "a\n```c\nint x;\n```\nb\n```c\nint main(void) {}\n```\nc\n```text\nyes\n```\n";
        let found = programs(page, "c").unwrap();
        assert_eq!(found, [("int main(void) {}\n".to_owned(), "yes\n".to_owned())]);
        assert!(programs(page, "cpp").is_err());
        assert!(programs("\n```c\nint main(void) {}\n```\n", "c").is_err());
    }

    #[test]
    fn the_name_has_the_major_number_of_the_interface() {
        let source = include_str!("../../crates/rustscape-capi/src/version.rs");
        assert!(source.contains(&format!("RUSTSCAPE_ABI_MAJOR: u32 = {MAJOR};")));
    }
}
