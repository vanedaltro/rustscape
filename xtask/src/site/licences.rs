//! The licences of what the site serves and of the programs of a release. They
//! contain the work of others, whose notices have to come with it.

use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use std::process::Command;

use serde::Deserialize;

use super::{TARGET, inside, name_of, read};

const FONTS: &str = "site/fonts";
const THREE: &str = "site/tour/three-licence.txt";
/// The standard texts for crates that name their licence but come without it.
const MIT: &str = include_str!("terms/mit.txt");
const APACHE: &str = include_str!("terms/apache-2.0.txt");
/// How the notice of such a crate begins.
const WITHOUT: &str = "These crates come without a file with their licence.";
/// A file of Accellera inside of the front end for Verilog, which begins with
/// its terms. They are the same in the others.
const STANDARD: &str = "crates/rustscape-vams/include/disciplines.vams";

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
    authors: Vec<String>,
    repository: Option<String>,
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

/// The standard text of the licence that a crate names, with its authors from
/// the manifest. The text says that it was made here. Where one can choose, it
/// is the MIT licence.
fn standard(own: &Crate) -> Result<String, String> {
    let named = own.license.as_deref().unwrap_or("nothing");
    let choice = named.split(" OR ").flat_map(|part| part.split('/'));
    let choice: Vec<&str> = choice.map(str::trim).collect();
    let (name, text) = if choice.contains(&"MIT") {
        ("MIT licence", MIT)
    } else if choice.contains(&"Apache-2.0") {
        ("Apache licence, version 2.0", APACHE)
    } else {
        return Err(format!(
            "{} {} comes without a file with its licence and names {named}; add its standard text \
             to xtask/src/site/terms",
            own.name, own.version
        ));
    };
    // Addresses for mail are not needed to name somebody.
    let authors: Vec<&str> =
        own.authors.iter().map(|own| own.split('<').next().unwrap_or(own).trim()).collect();
    let place = own.repository.as_deref().unwrap_or("https://crates.io");
    let (says, holders) = if authors.is_empty() {
        ("no authors", format!("The authors of {place}"))
    } else {
        ("these authors", authors.join(", "))
    };
    Ok(format!(
        "{WITHOUT} Their manifests name the licence `{named}` and {says}, so what follows is the \
         standard text of the {name}, put here by rustscape. Their source is at {place}.\n\n\
         Copyright (c) {holders}\n\n{}",
        text.trim_matches('\n')
    ))
}

/// The notices of all crates of others that a package contains when it is
/// compiled for a system with some `features`, each with the names of its crates.
fn notices(
    manifest: &str,
    package: &str,
    features: &str,
    target: &str,
) -> Result<Vec<(String, String)>, String> {
    let options = ["--locked", "--manifest-path", manifest];
    let own = ["tree", "--package", package, "--target", target, "--features", features];
    let tree = [&own[..], &options, &["-e", "normal,no-proc-macro", "--prefix", "none"]];
    let tree = ask(&tree.concat())?;
    // Without the features, cargo leaves out the crates that only they need.
    let of_package: Vec<String> = features
        .split([',', ' '])
        .filter(|feature| !feature.is_empty())
        .map(|feature| format!("{package}/{feature}"))
        .collect();
    let of_package = of_package.join(",");
    let own = ["metadata", "--format-version", "1", "--filter-platform", target];
    let own = [&own[..], &["--features", &of_package], &options].concat();
    let known = ask(&own)?;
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
            texts.entry(standard(own)?).or_default().push(format!("{name} {version}"));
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
                 pages use the fonts and three.js, whose licences follow.\n";
    // All engines together.
    let parts =
        notices("Cargo.toml", "rustscape-web", "analyses,fit,radio,tests,water,why", TARGET)?;
    if let Some((names, _)) = parts.iter().find(|own| own.1.starts_with(WITHOUT)) {
        return Err(format!("{names}: in the engine but without a file with a licence"));
    }
    let mut all = whole(begin, &parts, true)?;
    let terms = read(Path::new(THREE))?;
    let _ = write!(all, "\n{}\nthree.js\n\n{}\n", "=".repeat(72), terms.trim());
    Ok(all)
}

/// The licences of the model editor as one text.
pub fn editor() -> Result<String, String> {
    let begin = "Licences of the model editor\n\nThe editor is part of rustscape, whose licence comes \
                 first. It also contains the crates and the fonts that follow. The engine that it \
                 uses has a list of its own, licences.txt of the site.\n";
    whole(begin, &notices("editor/Cargo.toml", "rustscape-editor", "", TARGET)?, true)
}

/// The licences of the editor for the desktop, on the system `target`.
pub fn program(target: &str) -> Result<String, String> {
    let begin = "Licences of the model editor for the desktop\n\nThe editor is part of rustscape, whose \
                 licence comes first. It also contains the crates and the fonts that follow. None of \
                 the crates was changed. The source of each one, also of those under the Mozilla Public \
                 License 2.0, is at https://crates.io/crates/NAME/VERSION.\n";
    whole(begin, &notices("editor/Cargo.toml", "rustscape-editor", "", target)?, true)
}

/// The licences of packages of the main workspace, such as the command line and
/// the language server, on the system `target`. `what` names them together, and
/// each has a list of features, which can be empty.
pub fn tools(what: &str, packages: &[(&str, &str)], target: &str) -> Result<String, String> {
    let begin = format!(
        "Licences of {what}\n\nThis is part of rustscape, whose licence comes first. It also \
         contains the crates that follow. None of them was changed. The source of each one is at \
         https://crates.io/crates/NAME/VERSION.\n"
    );
    let mut texts: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for (package, features) in packages {
        for (names, terms) in notices("Cargo.toml", package, features, target)? {
            let all = texts.entry(terms).or_default();
            all.extend(names.split(", ").map(str::to_owned));
            all.sort();
            all.dedup();
        }
    }
    let mut parts: Vec<(String, String)> =
        texts.into_iter().map(|(terms, names)| (names.join(", "), terms)).collect();
    parts.sort();
    whole(&begin, &parts, false)
}

/// The terms at the beginning of a definition file of the Verilog-AMS standard.
fn definitions() -> Result<String, String> {
    let text = read(Path::new(STANDARD))?;
    let lines = text.lines().map_while(|line| line.strip_prefix("//")).map(str::trim);
    Ok(lines.collect::<Vec<_>>().join("\n").trim().to_owned())
}

fn whole(begin: &str, parts: &[(String, String)], fonts: bool) -> Result<String, String> {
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
    add("The standard definition files of Verilog-AMS, unchanged", &definitions()?);
    for (names, terms) in parts {
        add(names, terms);
    }
    if !fonts {
        return Ok(all);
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

    fn without_file(license: &str, authors: &[&str]) -> Result<String, String> {
        standard(&Crate {
            name: "own".to_owned(),
            version: "1.0.0".to_owned(),
            manifest_path: PathBuf::new(),
            license: Some(license.to_owned()),
            authors: authors.iter().map(|&own| own.to_owned()).collect(),
            repository: Some("https://example.org/own".to_owned()),
        })
    }

    #[test]
    fn a_crate_without_a_file_gets_the_standard_text_with_its_authors() {
        let mit = without_file("Zlib OR Apache-2.0 OR MIT", &["A. One <a@example.org>", "B. Two"]);
        let mit = mit.unwrap();
        assert!(mit.contains("Copyright (c) A. One, B. Two\n\nPermission is hereby"), "{mit}");
        assert!(mit.contains("put here by rustscape") && !mit.contains('@'), "{mit}");
        assert!(without_file("MIT/Apache-2.0", &[]).unwrap().contains("Permission is hereby"));
        let apache = without_file("Apache-2.0", &[]).unwrap();
        assert!(apache.contains("name the licence `Apache-2.0` and no authors"), "{apache}");
        assert!(apache.contains("(c) The authors of https://example.org/own"), "{apache}");
        assert!(apache.contains("END OF TERMS AND CONDITIONS"));
        // Such a crate needs all of them, or a text that is not here.
        for license in ["MIT AND BSD-3-Clause", "(MIT OR Apache-2.0) AND Zlib", "MPL-2.0"] {
            assert!(without_file(license, &[]).is_err(), "{license}");
        }
    }

    #[test]
    fn notices_of_tools_have_the_terms_of_every_part() {
        crate::at_root();
        let packages = [("rustscape-cli", ""), ("rustscape-lsp", "")];
        let text = tools("the tools", &packages, "x86_64-unknown-linux-gnu").unwrap();
        for part in ["\nflatbuffers ", "Verbatim copies of", "Redistributions in binary form"] {
            assert!(text.contains(part), "{part}");
        }
        assert!(!text.contains("fonts/"));
        let lua = [("rustscape-lua", "lua54")];
        assert!(tools("it", &lua, "x86_64-unknown-linux-gnu").unwrap().contains("\nmlua "));
    }

    #[test]
    fn notices_of_the_engine_and_the_fonts_are_there() {
        crate::at_root();
        let text = text().unwrap();
        for part in [
            "The rustscape contributors",
            "The Rust Project Contributors",
            "\nlibm ",
            "ohmic-engine ",
            "fonts/archivo-licence.txt",
            "SIL OPEN FONT LICENSE",
            "three.js authors",
        ] {
            assert!(text.contains(part), "{part}");
        }
        // Two of the crates ask for this sentence with a compiled program.
        assert!(text.contains("Redistributions in binary form"));
    }
}
