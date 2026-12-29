//! Packs the crates and uploads them in the order of their dependencies.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Duration;

use serde::Deserialize;

use super::files::{checksum, verify};
use super::{PLACE, VERSION, ask};
use crate::site::{at, read};

/// Crates that others may use; the rest says that it is internal.
const PROMISED: [&str; 10] = [
    "rustscape",
    "rustscape-analysis",
    "rustscape-cli",
    "rustscape-compile",
    "rustscape-ir",
    "rustscape-lang",
    "rustscape-lsp",
    "rustscape-results",
    "rustscape-solve",
    "rustscape-units",
];
/// crates.io lets somebody add only a few new names at once, and then one after
/// some minutes.
const PAUSE: Duration = Duration::from_secs(620);
/// How often one crate may ask for a pause.
const PAUSES: usize = 4;

#[derive(Deserialize)]
struct Metadata {
    packages: Vec<Package>,
}

#[derive(Deserialize)]
struct Package {
    name: String,
    description: Option<String>,
    manifest_path: PathBuf,
    /// Empty if the crate stays here, and nothing if it may go anywhere.
    publish: Option<Vec<String>>,
    dependencies: Vec<Dependency>,
}

#[derive(Deserialize)]
struct Dependency {
    name: String,
    path: Option<PathBuf>,
}

/// The crates to publish. Each comes after those that it needs, also for its
/// tests, because crates.io asks for them too.
fn ordered(packages: Vec<Package>) -> Result<Vec<Package>, String> {
    let mut left: BTreeMap<String, Package> = packages
        .into_iter()
        .filter(|own| own.publish.is_none())
        .map(|own| (own.name.clone(), own))
        .collect();
    let mut order: Vec<Package> = Vec::new();
    while !left.is_empty() {
        let is_ready = |own: &&Package| {
            // A crate may need itself for its tests, with a feature. Packing leaves that out.
            let mut needs =
                own.dependencies.iter().filter(|need| need.path.is_some() && need.name != own.name);
            needs.all(|need| order.iter().any(|there| there.name == need.name))
        };
        let Some(name) = left.values().find(is_ready).map(|own| own.name.clone()) else {
            let names: Vec<&str> = left.keys().map(String::as_str).collect();
            return Err(format!(
                "these crates need each other, or one that is not published: {}",
                names.join(", ")
            ));
        };
        order.extend(left.remove(&name));
    }
    Ok(order)
}

fn packages() -> Result<Vec<Package>, String> {
    let mut command = Command::new(env!("CARGO"));
    let text = ask(command.args(["metadata", "--no-deps", "--format-version", "1", "--locked"]))?;
    let all: Metadata =
        serde_json::from_str(&text).map_err(|problem| format!("cargo metadata: {problem}"))?;
    ordered(all.packages)
}

/// What a package at crates.io must have: a licence, a text of its own, and a
/// word about how far it can be relied on.
fn complete(own: &Package) -> Result<(), String> {
    let place = own.manifest_path.parent().unwrap_or(Path::new("."));
    if read(&place.join("LICENSE"))? != read(Path::new("LICENSE"))? {
        return Err(format!("{}: its LICENSE is not that of the project", own.name));
    }
    let text = read(&place.join("README.md"))?;
    let about = own.description.as_deref().unwrap_or_default();
    let is_internal = !PROMISED.contains(&own.name.as_str());
    for (part, says) in [
        ("description", about.contains("internal part of rustscape")),
        ("README.md", text.contains("internal part of [rustscape]")),
    ] {
        if says != is_internal {
            let not = if is_internal { "does not say" } else { "says" };
            return Err(format!("{}: its {part} {not} that it is internal", own.name));
        }
    }
    Ok(())
}

fn file_name(name: &str) -> String {
    format!("{name}-{VERSION}.crate")
}

/// The files of all crates that are published.
pub fn file_names() -> Result<Vec<String>, String> {
    Ok(packages()?.iter().map(|own| file_name(&own.name)).collect())
}

/// Packs all crates, and builds each from its file with the others taken from
/// their files as well. Copies the files to those of the release.
pub fn pack() -> Result<(), String> {
    let packages = packages()?;
    for own in &packages {
        complete(own)?;
    }
    let mut command = Command::new(env!("CARGO"));
    command.args(["package", "--locked"]);
    if std::env::var_os("RUSTSCAPE_UNFINISHED").is_some() {
        command.arg("--allow-dirty");
    }
    for own in &packages {
        command.args(["--package", &own.name]);
    }
    crate::execute(&mut command, "commit first, or set RUSTSCAPE_UNFINISHED for a trial")?;
    let built = std::env::var_os("CARGO_TARGET_DIR").map_or_else(|| "target".into(), PathBuf::from);
    let place = Path::new(PLACE).join("crates");
    std::fs::create_dir_all(&place).map_err(|problem| at(&place, &problem))?;
    for own in &packages {
        let name = file_name(&own.name);
        let from = built.join("package").join(&name);
        std::fs::copy(&from, place.join(&name)).map_err(|problem| at(&from, &problem))?;
    }
    eprintln!("{} crates were packed and built from their files", packages.len());
    Ok(())
}

/// What a registry has of a crate.
#[derive(Debug, Clone, PartialEq, Eq)]
enum State {
    /// Nobody has used the name.
    Free,
    /// There are only other versions.
    Others,
    /// This version is there, with this checksum.
    Published(String),
}

/// How an upload ended.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Upload {
    Done,
    /// The registry wants a pause first.
    Later,
}

/// Where crates go. The tests have one of their own.
trait Registry {
    fn state(&mut self, name: &str) -> Result<State, String>;
    /// The checksum of the file that an upload would send.
    fn packed(&mut self, name: &str) -> Result<String, String>;
    fn upload(&mut self, name: &str) -> Result<Upload, String>;
    fn wait(&mut self);
}

/// Uploads what is not there yet, in order. Stops at the first problem; the
/// next call goes on from there, because it asks what is there.
fn upload(
    registry: &mut impl Registry,
    files: &[(String, String)],
    really: bool,
) -> Result<usize, String> {
    let mut sent = 0;
    for (name, sum) in files {
        match registry.state(name)? {
            State::Published(own) if own == *sum => {
                eprintln!("{name}: there already");
                continue;
            }
            State::Published(_) => {
                return Err(format!(
                    "{name} {VERSION} is there already, but made from another file. A version \
                     cannot be replaced: find out who published it"
                ));
            }
            State::Free if !really => eprintln!("{name}: would be uploaded, as a new name"),
            State::Others if !really => {
                eprintln!(
                    "{name}: would be uploaded; the name has other versions. Are they yours?"
                );
            }
            State::Free | State::Others => {}
        }
        if !really {
            continue;
        }
        let own = registry.packed(name)?;
        if own != *sum {
            return Err(format!(
                "{name}: cargo would send a file with the checksum {own}, but {sum} was tested. \
                 Use the commit and the version of Rust of the tested files"
            ));
        }
        let mut pauses = 0;
        while registry.upload(name)? == Upload::Later {
            pauses += 1;
            if pauses > PAUSES {
                return Err(format!("{name}: the registry still wants a pause; try again later"));
            }
            eprintln!("{name}: the registry wants a pause");
            registry.wait();
        }
        eprintln!("{name}: uploaded");
        sent += 1;
    }
    Ok(sent)
}

/// crates.io.
struct CratesIo;

/// Where the index of crates.io has a crate, by the rules of cargo.
fn address(name: &str) -> String {
    let place = match name.len() {
        1 => "1".to_owned(),
        2 => "2".to_owned(),
        3 => format!("3/{}", &name[..1]),
        _ => format!("{}/{}", &name[..2], &name[2..4]),
    };
    format!("https://index.crates.io/{place}/{name}")
}

/// What the index says: a line of JSON for each version, and then the number
/// that the server answered with.
fn state(answer: &str) -> Result<State, String> {
    #[derive(Deserialize)]
    struct Line {
        vers: String,
        cksum: String,
    }
    let (text, number) = answer.trim_end().rsplit_once('\n').unwrap_or(("", answer.trim_end()));
    match number {
        "404" | "410" | "451" => return Ok(State::Free),
        "200" => {}
        own => return Err(format!("the index of crates.io answered with {own}")),
    }
    for line in text.lines().filter(|line| !line.is_empty()) {
        let line: Line = serde_json::from_str(line)
            .map_err(|problem| format!("the index of crates.io: {problem}"))?;
        if line.vers == VERSION {
            return Ok(State::Published(line.cksum));
        }
    }
    Ok(State::Others)
}

/// How an upload ended, by what cargo said.
fn ended(name: &str, went_well: bool, said: &str) -> Result<Upload, String> {
    if went_well {
        Ok(Upload::Done)
    } else if said.contains("status 429") || said.contains("Too Many Requests") {
        // The number alone is not enough: a crate can have 429 KiB.
        Ok(Upload::Later)
    } else {
        Err(format!("{name} was not uploaded. The same command goes on from here"))
    }
}

impl Registry for CratesIo {
    fn state(&mut self, name: &str) -> Result<State, String> {
        let mut command = Command::new("curl");
        command.args(["--silent", "--show-error", "--proto", "=https", "--max-time", "60"]);
        command.args(["--write-out", "\\n%{http_code}", &address(name)]);
        state(&ask(&mut command)?)
    }

    fn packed(&mut self, name: &str) -> Result<String, String> {
        let mut command = Command::new(env!("CARGO"));
        command.args(["package", "--quiet", "--locked", "--no-verify", "--package", name]);
        crate::execute(&mut command, "")?;
        let built =
            std::env::var_os("CARGO_TARGET_DIR").map_or_else(|| "target".into(), PathBuf::from);
        checksum(&built.join("package").join(file_name(name)))
    }

    fn upload(&mut self, name: &str) -> Result<Upload, String> {
        // The files were built before, and cargo waits until the index has it.
        let mut command = Command::new(env!("CARGO"));
        command.args(["publish", "--locked", "--no-verify", "--package", name]);
        let output = command.output().map_err(|problem| format!("cannot run cargo: {problem}"))?;
        let said = String::from_utf8_lossy(&output.stderr);
        eprint!("{said}");
        ended(name, output.status.success(), &said)
    }

    fn wait(&mut self) {
        std::thread::sleep(PAUSE);
    }
}

/// Says what would be uploaded, or uploads it if somebody confirms the
/// version. `place` has the tested files with their checksums.
pub fn publish(place: &Path, confirmed: Option<&str>) -> Result<(), String> {
    if let Some(version) = confirmed
        && version != VERSION
    {
        return Err(format!("you confirmed {version}, but this is {VERSION}"));
    }
    let packages = packages()?;
    verify(place)?;
    if confirmed.is_some() {
        super::files::check(Some(&format!("v{VERSION}")))?;
    }
    let files: Vec<(String, String)> = packages
        .iter()
        .map(|own| {
            let path = place.join("crates").join(file_name(&own.name));
            Ok((own.name.clone(), checksum(&path)?))
        })
        .collect::<Result<_, String>>()?;
    let sent = upload(&mut CratesIo, &files, confirmed.is_some())?;
    if confirmed.is_some() {
        eprintln!("{sent} crates were uploaded; all {} are there", files.len());
    } else {
        eprintln!("this was a trial: nothing was uploaded");
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A registry that keeps what it gets, and fails where a test wants it.
    #[derive(Default)]
    struct Shelf {
        there: Vec<(String, String)>,
        fails_at: Option<&'static str>,
        busy: usize,
        waits: usize,
        changed: Option<&'static str>,
    }

    fn sum(name: &str) -> String {
        format!("sum of {name}")
    }

    impl Registry for Shelf {
        fn state(&mut self, name: &str) -> Result<State, String> {
            let own = self.there.iter().find(|own| own.0 == name);
            Ok(own.map_or(State::Free, |own| State::Published(own.1.clone())))
        }

        fn packed(&mut self, name: &str) -> Result<String, String> {
            Ok(if self.changed == Some(name) { "another".to_owned() } else { sum(name) })
        }

        fn upload(&mut self, name: &str) -> Result<Upload, String> {
            if self.fails_at == Some(name) {
                return Err("no network".to_owned());
            }
            if self.busy > 0 {
                self.busy -= 1;
                return Ok(Upload::Later);
            }
            self.there.push((name.to_owned(), sum(name)));
            Ok(Upload::Done)
        }

        fn wait(&mut self) {
            self.waits += 1;
        }
    }

    fn files() -> Vec<(String, String)> {
        ["a", "b", "c"].map(|name| (name.to_owned(), sum(name))).to_vec()
    }

    #[test]
    fn a_trial_uploads_nothing() {
        let mut shelf = Shelf::default();
        assert_eq!(upload(&mut shelf, &files(), false), Ok(0));
        assert_eq!(shelf.there.len(), 0);
    }

    #[test]
    fn an_upload_goes_on_where_it_stopped() {
        let mut shelf = Shelf { fails_at: Some("b"), ..Shelf::default() };
        assert!(upload(&mut shelf, &files(), true).is_err());
        assert_eq!(shelf.there.len(), 1);
        shelf.fails_at = None;
        assert_eq!(upload(&mut shelf, &files(), true), Ok(2));
        assert_eq!(shelf.there, files());
        assert_eq!(upload(&mut shelf, &files(), true), Ok(0));
    }

    #[test]
    fn only_the_tested_file_is_uploaded() {
        let mut shelf = Shelf { changed: Some("b"), ..Shelf::default() };
        assert!(upload(&mut shelf, &files(), true).unwrap_err().contains("was tested"));
        assert_eq!(shelf.there.len(), 1);
        // Somebody else was faster, or it was another commit.
        let mut shelf = Shelf::default();
        shelf.there.push(("a".to_owned(), "another".to_owned()));
        assert!(upload(&mut shelf, &files(), true).unwrap_err().contains("another file"));
        assert_eq!(shelf.there.len(), 1);
    }

    #[test]
    fn pauses_are_kept_and_have_an_end() {
        let mut shelf = Shelf { busy: 2, ..Shelf::default() };
        assert_eq!(upload(&mut shelf, &files(), true), Ok(3));
        assert_eq!(shelf.waits, 2);
        let mut shelf = Shelf { busy: 100, ..Shelf::default() };
        assert!(upload(&mut shelf, &files(), true).unwrap_err().contains("later"));
        assert_eq!(shelf.waits, PAUSES);
    }

    #[test]
    fn only_the_answer_of_the_registry_asks_for_a_pause() {
        let size = "    Packaged 52 files, 429.1KiB (98.0KiB compressed)\n";
        let busy = format!(
            "{size}error: failed to publish\n  the remote server responded with an error (status \
             429 Too Many Requests): You have published too many new crates"
        );
        assert_eq!(ended("a", false, &busy), Ok(Upload::Later));
        let refused = format!("{size}error: failed to publish\n  (status 403 Forbidden)");
        assert!(ended("a", false, &refused).is_err());
        assert_eq!(ended("a", true, size), Ok(Upload::Done));
    }

    #[test]
    fn answers_of_the_index_are_understood() {
        assert_eq!(state("NoSuchKey\n404"), Ok(State::Free));
        assert!(state("\n503").is_err());
        let line = |version: &str| {
            format!("{{\"name\":\"a\",\"vers\":\"{version}\",\"deps\":[],\"cksum\":\"12ab\"}}\n")
        };
        assert_eq!(state(&format!("{}200", line("9.9.9"))), Ok(State::Others));
        let own = format!("{}{}\n200", line("9.9.9"), line(VERSION));
        assert_eq!(state(&own), Ok(State::Published("12ab".to_owned())));
        assert_eq!(address("rustscape"), "https://index.crates.io/ru/st/rustscape");
    }

    #[test]
    fn every_crate_is_complete_and_after_those_it_needs() {
        crate::at_root();
        let order = packages().unwrap();
        for own in &order {
            complete(own).unwrap();
        }
        let place = |name: &str| order.iter().position(|own| own.name == name).unwrap();
        assert!(place("rustscape-units") < place("rustscape-ir"));
        // Only the tests of the language need the solver.
        assert!(place("rustscape-solve") < place("rustscape-lang"));
        assert!(place("rustscape") < place("rustscape-cli"));
    }
}
