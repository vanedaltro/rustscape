//! The licences of what the site serves. Visitors receive a compiled engine
//! that contains the work of others, whose notices have to come with it.

use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use std::process::Command;

use serde::Deserialize;

use super::{TARGET, inside, name_of, read};

const FONTS: &str = "site/fonts";

#[derive(Deserialize)]
struct Metadata {
    packages: Vec<Crate>,
}

#[derive(Deserialize)]
struct Crate {
    name: String,
    version: String,
    manifest_path: PathBuf,
    license: Option<String>,
}

/// What cargo answers.
fn ask(arguments: &[&str]) -> Result<String, String> {
    let output = Command::new(env!("CARGO"))
        .args(arguments)
        .output()
        .map_err(|problem| format!("cannot run cargo: {problem}"))?;
    if !output.status.success() {
        let said = String::from_utf8_lossy(&output.stderr);
        return Err(format!("cargo {}: {}", arguments.join(" "), said.trim()));
    }
    String::from_utf8(output.stdout).map_err(|problem| format!("cargo: {problem}"))
}

/// The names and versions in the output of `cargo tree`, without the crates of
/// this repository, which have a path.
fn foreign(tree: &str) -> Vec<(&str, &str)> {
    let mut found: Vec<(&str, &str)> = tree
        .lines()
        .filter(|line| !line.contains(" (/") && !line.contains(":\\"))
        .filter_map(|line| {
            let mut words = line.split_whitespace();
            Some((words.next()?, words.next()?.strip_prefix('v')?))
        })
        .collect();
    found.sort_unstable();
    found.dedup();
    found
}

/// The files that have the terms of a crate. Where one can choose, those of the
/// Apache licence are left out: the others are shorter and ask for less.
fn chosen(names: &[String]) -> Vec<&String> {
    let starts = ["LICENSE", "LICENCE", "COPYING", "COPYRIGHT", "NOTICE", "UNLICENSE"];
    let own = |name: &&String| starts.iter().any(|own| name.to_uppercase().starts_with(own));
    let all: Vec<&String> = names.iter().filter(own).collect();
    let apache = |name: &&String| name.to_uppercase().contains("APACHE");
    let others: Vec<&String> = all.iter().copied().filter(|name| !apache(name)).collect();
    if others.iter().any(|name| !name.to_uppercase().starts_with("NOTICE")) { others } else { all }
}

/// The notices of all crates of others that a package contains when it is
/// compiled for a system, each with the names of its crates.
fn notices(manifest: &str, package: &str, target: &str) -> Result<Vec<(String, String)>, String> {
    let options = ["--locked", "--manifest-path", manifest];
    let own = ["tree", "--package", package, "--target", target];
    let tree = [&own[..], &options, &["-e", "normal,no-proc-macro", "--prefix", "none"]];
    let tree = ask(&tree.concat())?;
    let own = ["metadata", "--format-version", "1", "--filter-platform", target];
    let known = ask(&[&own[..], &options].concat())?;
    let known: Metadata =
        serde_json::from_str(&known).map_err(|problem| format!("cargo metadata: {problem}"))?;
    // Many crates share the same text.
    let mut texts: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for (name, version) in foreign(&tree) {
        let own = known.packages.iter().find(|own| own.name == name && own.version == version);
        let own = own.ok_or_else(|| format!("cargo does not know {name}"))?;
        let place = own.manifest_path.parent().unwrap_or(Path::new("."));
        let names: Vec<String> = inside(place)?.iter().map(|path| name_of(path)).collect();
        let files = chosen(&names);
        if files.is_empty() {
            let terms = own.license.as_deref().ok_or_else(|| {
                format!("{name} {version} is in the program but says nothing about its licence")
            })?;
            let terms = format!("These crates have no file with a licence, but name it: {terms}");
            texts.entry(terms).or_default().push(format!("{name} {version}"));
        }
        for file in files {
            let terms = read(&place.join(file))?.replace("\r\n", "\n").trim().to_owned();
            texts.entry(terms).or_default().push(format!("{name} {version}"));
        }
    }
    let mut parts: Vec<(String, String)> =
        texts.into_iter().map(|(terms, names)| (names.join(", "), terms)).collect();
    parts.sort();
    Ok(parts)
}

/// The licences of the site as one text.
pub fn text() -> Result<String, String> {
    let begin = "Licences of what this site serves\n\nThe pages, the engine and the models are part of \
                 rustscape, whose licence comes first. The engine also contains the crates and the \
                 page uses the fonts that follow.\n";
    let parts = notices("Cargo.toml", "rustscape-web", TARGET)?;
    if let Some((names, _)) =
        parts.iter().find(|own| own.1.starts_with("These crates have no file"))
    {
        return Err(format!("{names}: in the engine but without a file with a licence"));
    }
    whole(begin, &parts)
}

/// The licences of the model editor as one text.
pub fn editor() -> Result<String, String> {
    let begin = "Licences of the model editor\n\nThe editor is part of rustscape, whose licence comes \
                 first. It also contains the crates and the fonts that follow. The engine that it \
                 uses has a list of its own, licences.txt of the site.\n";
    whole(begin, &notices("editor/Cargo.toml", "rustscape-editor", TARGET)?)
}

/// The licences of the editor for the desktop, on the system `target`.
pub fn program(target: &str) -> Result<String, String> {
    let begin = "Licences of the model editor for the desktop\n\nThe editor is part of rustscape, whose \
                 licence comes first. It also contains the crates and the fonts that follow. None of \
                 the crates was changed. The source of each one, also of those under the Mozilla Public \
                 License 2.0, is at https://crates.io/crates/NAME/VERSION.\n";
    whole(begin, &notices("editor/Cargo.toml", "rustscape-editor", target)?)
}

fn whole(begin: &str, parts: &[(String, String)]) -> Result<String, String> {
    let own = read(Path::new("LICENSE"))?.trim().to_owned();
    let mut all = begin.to_owned();
    let mut add = |name: &str, terms: &str| {
        let _ = write!(all, "\n{}\n{name}\n\n{terms}\n", "=".repeat(72));
    };
    add("rustscape", &own);
    // It comes with the compiler and is no crate that cargo names.
    let standard = own.lines().map(|line| {
        if line.starts_with("Copyright") {
            "Copyright (c) The Rust Project Contributors"
        } else {
            line
        }
    });
    add("The standard library of Rust", &standard.collect::<Vec<_>>().join("\n"));
    for (names, terms) in parts {
        add(names, terms);
    }
    for path in inside(Path::new(FONTS))? {
        if path.extension().is_some_and(|own| own == "txt") {
            add(&format!("fonts/{}", name_of(&path)), read(&path)?.trim());
        }
    }
    Ok(all)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn crates_of_others_are_found_once() {
        let tree = "web v0.0.0 (/a/web)\nlibm v0.2.16\nserde v1.0.2\nlibm v0.2.16 (*)\n\
                    toml v1.2.3+spec-1.1.0\nown v0.0.0 (C:\\own)\n";
        let own = [("libm", "0.2.16"), ("serde", "1.0.2"), ("toml", "1.2.3+spec-1.1.0")];
        assert_eq!(foreign(tree), own);
    }

    #[test]
    fn one_of_several_licences_is_chosen() {
        let own = |names: &[&str]| {
            let names: Vec<String> = names.iter().map(|&own| own.to_owned()).collect();
            chosen(&names).into_iter().cloned().collect::<Vec<_>>()
        };
        assert_eq!(own(&["LICENSE-APACHE", "LICENSE-MIT", "src"]), ["LICENSE-MIT"]);
        assert_eq!(own(&["LICENSE-APACHE", "NOTICE"]), ["LICENSE-APACHE", "NOTICE"]);
        assert_eq!(own(&["Licence.txt", "README.md"]), ["Licence.txt"]);
        assert_eq!(own(&["README.md"]), [""; 0]);
    }

    #[test]
    fn notices_of_the_engine_and_the_fonts_are_there() {
        crate::at_root();
        let text = text().unwrap();
        for part in [
            "The rustscape contributors",
            "The Rust Project Contributors",
            "\nlibm ",
            "fonts/archivo-licence.txt",
            "SIL OPEN FONT LICENSE",
        ] {
            assert!(text.contains(part), "{part}");
        }
        // Two of the crates ask for this sentence with a compiled program.
        assert!(text.contains("Redistributions in binary form"));
    }
}
