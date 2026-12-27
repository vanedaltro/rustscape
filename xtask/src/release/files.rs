//! Checksums, the description for `LuaRocks`, and whether all parts of the
//! project fit a release.

use std::fmt::Write as _;
use std::path::Path;

use sha2::{Digest, Sha256};

use super::{PLACE, VERSION, all_files, wording};
use crate::site::{at, read, write};

const SUMS: &str = "SHA256SUMS";
const ROCKSPEC: &str = "crates/rustscape-lua/rustscape-dev-1.rockspec";
/// The notes of every release.
pub const NOTES: &str = "docs/release-notes.md";

/// The checksum of a file in the usual form.
pub fn checksum(path: &Path) -> Result<String, String> {
    let bytes = std::fs::read(path).map_err(|problem| at(path, &problem))?;
    let mut text = String::new();
    for byte in Sha256::digest(&bytes) {
        let _ = write!(text, "{byte:02x}");
    }
    Ok(text)
}

/// The names of the files below a directory with their checksums, as
/// `shasum -a 256` and `sha256sum` write them.
fn sums(place: &Path) -> Result<Vec<(String, String)>, String> {
    let mut found = Vec::new();
    for path in all_files(place)? {
        let own = path.strip_prefix(place).unwrap_or(&path);
        let name = own.iter().map(|part| part.to_string_lossy()).collect::<Vec<_>>().join("/");
        if name != SUMS {
            found.push((name, checksum(&path)?));
        }
    }
    found.sort();
    Ok(found)
}

/// Writes the checksums of all files below a directory into it.
pub fn write_checksums(place: &Path) -> Result<(), String> {
    let sums = sums(place)?;
    if sums.is_empty() {
        return Err(at(place, &"there are no files"));
    }
    let text = sums.iter().fold(String::new(), |text, (name, sum)| text + sum + "  " + name + "\n");
    eprint!("{text}");
    write(&place.join(SUMS), text.as_bytes())
}

/// Reads a list of checksums.
fn listed(text: &str) -> Vec<(String, String)> {
    let lines = text.lines().filter_map(|line| line.split_once("  "));
    let mut found: Vec<_> = lines.map(|(sum, name)| (name.to_owned(), sum.to_owned())).collect();
    found.sort();
    found
}

/// Fails if a file is not what the list of checksums says, is missing, or is
/// not in the list.
pub fn verify(place: &Path) -> Result<(), String> {
    let list = place.join(SUMS);
    let (wanted, found) = (listed(&read(&list)?), sums(place)?);
    let mut problems = Vec::new();
    for (name, sum) in &wanted {
        match found.iter().find(|own| own.0 == *name) {
            None => problems.push(format!("{name} is missing")),
            Some(own) if own.1 != *sum => problems.push(format!("{name} is another file")),
            Some(_) => {}
        }
    }
    let unknown = found.iter().filter(|own| wanted.iter().all(|other| other.0 != own.0));
    problems.extend(unknown.map(|own| format!("{} has no checksum", own.0)));
    if wanted.is_empty() {
        problems.push("it names no files".to_owned());
    }
    if !problems.is_empty() {
        return Err(at(&list, &problems.join("; ")));
    }
    eprintln!("{} files are what {} says", wanted.len(), list.display());
    Ok(())
}

/// All files of a release, each by its beginning and its end: only the builder
/// of wheels knows what is between them.
fn wanted(crates: &[String]) -> Vec<(String, String)> {
    let mut all = vec![(format!("rustscape-{VERSION}-1.rockspec"), String::new())];
    all.extend(crates.iter().map(|name| (format!("crates/{name}"), String::new())));
    for (host, editor, wheel) in [
        ("x86_64-unknown-linux-gnu", "linux-x64", "manylinux_2_28_x86_64.whl"),
        ("aarch64-unknown-linux-gnu", "linux-arm64", "manylinux_2_28_aarch64.whl"),
        ("aarch64-apple-darwin", "darwin-arm64", "_arm64.whl"),
        ("x86_64-apple-darwin", "darwin-x64", "_x86_64.whl"),
        ("x86_64-pc-windows-msvc", "win32-x64", "win_amd64.whl"),
    ] {
        let ending = if host.contains("windows") { "zip" } else { "tar.gz" };
        for part in ["", "-c", "-lua5.4", "-luajit", "-editor"] {
            // There is no model editor for Macs with Intel processors.
            if part != "-editor" || host != "x86_64-apple-darwin" {
                all.push((format!("rustscape{part}-{VERSION}-{host}.{ending}"), String::new()));
            }
        }
        all.push((format!("rustscape-{editor}-{VERSION}.vsix"), String::new()));
        let system = if host.contains("darwin") { "macosx_" } else { "" };
        all.push((format!("rustscape-{VERSION}-cp311-abi3-{system}"), wheel.to_owned()));
    }
    all
}

/// Fails if a release would lack a file, or have one that nobody expects.
pub fn complete(place: &Path) -> Result<(), String> {
    let found: Vec<String> = sums(place)?.into_iter().map(|own| own.0).collect();
    let problems = differences(&found, &wanted(&super::crates::file_names()?));
    if !problems.is_empty() {
        return Err(at(place, &problems.join("; ")));
    }
    eprintln!("all {} files are there", found.len());
    Ok(())
}

fn differences(found: &[String], wanted: &[(String, String)]) -> Vec<String> {
    let fits = |name: &String, (begin, end): &(String, String)| {
        if end.is_empty() { name == begin } else { name.starts_with(begin) && name.ends_with(end) }
    };
    let missing = wanted.iter().filter(|own| !found.iter().any(|name| fits(name, own)));
    let unknown = found.iter().filter(|name| !wanted.iter().any(|own| fits(name, own)));
    let missing = missing.map(|(begin, end)| {
        let gap = if end.is_empty() { "" } else { "*" };
        format!("{begin}{gap}{end} is missing")
    });
    missing.chain(unknown.map(|name| format!("nobody expects {name}"))).collect()
}

/// Writes the description of the package for `LuaRocks`, which builds it from the
/// tag of the release.
pub fn rockspec() -> Result<(), String> {
    let text = release_rockspec(&read(Path::new(ROCKSPEC))?)?;
    let path = Path::new(PLACE).join(format!("rustscape-{VERSION}-1.rockspec"));
    write(&path, text.as_bytes())?;
    eprintln!("wrote {}", path.display());
    Ok(())
}

fn release_rockspec(text: &str) -> Result<String, String> {
    let mut text = text.replace("\r\n", "\n");
    for (before, after) in [
        ("version = \"dev-1\"\n", format!("version = \"{VERSION}-1\"\n")),
        ("    branch = \"main\",\n", format!("    tag = \"v{VERSION}\",\n")),
    ] {
        if text.matches(before).count() != 1 {
            return Err(format!("{ROCKSPEC}: `{}` must be there once", before.trim()));
        }
        text = text.replace(before, &after);
    }
    Ok(text)
}

/// A value such as `version = "0.1.0"` or `"version": "0.1.0"` in a file.
fn version_in(path: &str, before: &str) -> Result<String, String> {
    let text = read(Path::new(path))?;
    let own = text.lines().find_map(|line| line.trim_start().strip_prefix(before));
    let own = own.and_then(|own| own.split('"').next()).map(str::to_owned);
    own.ok_or_else(|| format!("{path}: there is no {before}"))
}

/// Fails if a part has another version than the workspace, or if a release
/// with this tag is not ready.
pub fn check(tag: Option<&str>) -> Result<(), String> {
    let mut problems = Vec::new();
    for (path, before) in [
        ("editor/Cargo.toml", "version = \""),
        ("editors/vscode/package.json", "\"version\": \""),
        ("editors/vscode/package-lock.json", "\"version\": \""),
    ] {
        let own = version_in(path, before)?;
        if own != VERSION {
            problems.push(format!("{path} has version {own}, and the workspace {VERSION}"));
        }
    }
    let manifest = read(Path::new("Cargo.toml"))?;
    for line in manifest.lines().filter(|line| line.contains("path = \"crates/")) {
        if !line.contains(&format!("version = \"{VERSION}\"")) {
            problems.push(format!("Cargo.toml: `{line}` needs version {VERSION}"));
        }
    }
    release_rockspec(&read(Path::new(ROCKSPEC))?)?;
    let notes = read(Path::new(NOTES))?;
    if !notes.lines().any(|line| line.starts_with(&format!("## {VERSION}"))) {
        problems.push(format!("{NOTES} says nothing about {VERSION}"));
    }
    if let Some(tag) = tag {
        if tag != format!("v{VERSION}") {
            problems.push(format!("the tag is {tag}, and the version {VERSION}"));
        }
        if !wording::is_released()? {
            problems
                .push("the texts are those before the release: release wording DATE".to_owned());
        }
        let last = read(Path::new("docs/api/release.txt"))?;
        if last.trim() != VERSION {
            problems.push(format!(
                "the stored interface is that of {}: run `cargo xtask api release`",
                last.trim()
            ));
        }
    }
    if !problems.is_empty() {
        return Err(problems.join("\n"));
    }
    eprintln!("all parts have version {VERSION}");
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn changed_missing_and_unknown_files_are_found() {
        let place = std::env::temp_dir().join(format!("rustscape-sums-{}", std::process::id()));
        let file = |name: &str, text: &str| write(&place.join(name), text.as_bytes()).unwrap();
        file("a.txt", "abc");
        file("crates/b.crate", "b");
        write_checksums(&place).unwrap();
        let text = read(&place.join(SUMS)).unwrap();
        // The value of the standard for this text.
        let known = "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad  a.txt\n";
        assert!(text.starts_with(known), "{text}");
        assert!(text.contains("  crates/b.crate\n"), "{text}");
        assert_eq!(verify(&place), Ok(()));

        file("a.txt", "abd");
        file("c.txt", "c");
        std::fs::remove_file(place.join("crates/b.crate")).unwrap();
        let said = verify(&place).unwrap_err();
        std::fs::remove_dir_all(&place).unwrap();
        for part in ["a.txt is another", "crates/b.crate is missing", "c.txt has no checksum"] {
            assert!(said.contains(part), "{said}");
        }
    }

    #[test]
    fn a_missing_file_of_a_release_is_named() {
        let wanted = wanted(&["rustscape-0.crate".to_owned()]);
        // Two for all systems, and seven for each but one.
        assert_eq!(wanted.len(), 2 + 5 * 7 - 1);
        let name = |(begin, end): &(String, String)| {
            if end.is_empty() { begin.clone() } else { format!("{begin}11_0{end}") }
        };
        let mut all: Vec<String> = wanted.iter().map(name).collect();
        assert_eq!(differences(&all, &wanted), [""; 0]);
        all.retain(|name| name != "crates/rustscape-0.crate");
        all.push("core.dump".to_owned());
        let said = differences(&all, &wanted);
        assert_eq!(said, ["crates/rustscape-0.crate is missing", "nobody expects core.dump"]);
    }

    #[test]
    fn all_parts_have_one_version() {
        crate::at_root();
        check(None).unwrap();
        assert!(check(Some("v9.9.9")).unwrap_err().contains("the tag is v9.9.9"));
    }

    #[test]
    fn the_guide_names_the_files_that_the_workflow_makes() {
        crate::at_root();
        let workflow = read(Path::new(".github/workflows/release.yml")).unwrap();
        let after = workflow.split("takes this one.").nth(1).unwrap();
        let name = after.split("name: ").nth(1).and_then(|own| own.lines().next()).unwrap();
        let guide = read(Path::new("docs/releasing.md")).unwrap();
        assert!(guide.contains(&format!("The artifact `{name}`")), "{name}");
        let publish = read(Path::new(".github/workflows/publish.yml")).unwrap();
        let fetched = publish.matches("uses: actions/download-artifact").count();
        assert_eq!(publish.matches(&format!("name: {name}\n")).count(), fetched);
    }

    #[test]
    fn the_rockspec_of_a_release_uses_its_tag() {
        crate::at_root();
        let text = release_rockspec(&read(Path::new(ROCKSPEC)).unwrap()).unwrap();
        assert!(text.contains(&format!("tag = \"v{VERSION}\"")) && !text.contains("branch"));
        assert!(release_rockspec("version = \"dev-1\"\n").is_err());
    }
}
