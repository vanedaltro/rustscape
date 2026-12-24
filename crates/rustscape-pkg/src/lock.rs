//! The file with the chosen versions.

use std::collections::{BTreeMap, BTreeSet};

use rustscape_ir::Diagnostic;
use semver::Version;
use serde::{Deserialize, Serialize};

use crate::manifest::{check_name, place};
use crate::source::{Located, Location};
use crate::{LOCK, Outcome};

/// The version of the format.
const FORMAT: u32 = 1;

const HEAD: &str = "\
# The packages that this project uses. `rustscape package` writes this file.
# Keep it with the project, so that everybody gets the same packages.
";

/// A chosen package.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Locked {
    pub version: Version,
    pub source: Located,
    /// The commit of a package from Git.
    pub commit: Option<String>,
    pub checksum: String,
    pub needs: Vec<String>,
}

/// All chosen packages by name.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct Lock(pub BTreeMap<String, Locked>);

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Raw {
    format: u32,
    #[serde(default, rename = "package")]
    packages: Vec<RawLocked>,
}

#[derive(Serialize, Deserialize, Default)]
#[serde(deny_unknown_fields)]
struct RawLocked {
    name: String,
    version: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    path: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    archive: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    sha256: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    git: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    rev: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    directory: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    commit: Option<String>,
    checksum: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    dependencies: Vec<String>,
}

fn wrong(message: impl Into<String>) -> Diagnostic {
    Diagnostic::error("invalid-lock", message)
        .help(format!("restore `{LOCK}`, or delete it and run `rustscape package install`"))
}

impl RawLocked {
    fn new(name: &str, locked: &Locked) -> Self {
        let text = |location: &Location| {
            let (Location::Local(text) | Location::Remote(text)) = location;
            Some(text.clone())
        };
        let own = Self {
            name: name.to_owned(),
            version: locked.version.to_string(),
            commit: locked.commit.clone(),
            checksum: locked.checksum.clone(),
            dependencies: locked.needs.clone(),
            ..Self::default()
        };
        match &locked.source {
            Located::Path(path) => Self { path: Some(path.clone()), ..own },
            Located::Archive { location, sha256 } => {
                Self { archive: text(location), sha256: sha256.clone(), ..own }
            }
            Located::Git { location, reference, directory } => Self {
                git: text(location),
                rev: reference.clone(),
                directory: directory.clone(),
                ..own
            },
        }
    }

    fn read(self) -> Outcome<(String, Locked)> {
        let name = self.name;
        let odd = |what: &str| wrong(format!("`{LOCK}` has {what} for `{name}`"));
        // It becomes part of a path.
        check_name(&name).map_err(|_| odd("a wrong name"))?;
        let version = Version::parse(&self.version).map_err(|_| odd("no valid version"))?;
        let digits = |text: &str| text.bytes().all(|b| b.is_ascii_hexdigit());
        let checksum = self.checksum.strip_prefix("sha256:");
        if !checksum.is_some_and(|text| text.len() == 64 && digits(text)) {
            return Err(odd("no valid checksum"));
        }
        if self.commit.as_ref().is_some_and(|text| text.len() < 40 || !digits(text)) {
            return Err(odd("no valid commit"));
        }
        let place =
            |text: &str, git| Location::parse(text, git).map_err(|_| odd("a wrong address"));
        let source = match (self.path, self.archive, self.git) {
            (Some(path), None, None) => Located::Path(path),
            (None, Some(archive), None) => {
                Located::Archive { location: place(&archive, false)?, sha256: self.sha256 }
            }
            (None, None, Some(git)) if self.commit.is_some() => Located::Git {
                location: place(&git, true)?,
                reference: self.rev,
                directory: self.directory,
            },
            _ => return Err(odd("no source")),
        };
        let own = Locked {
            version,
            source,
            commit: self.commit,
            checksum: self.checksum,
            needs: self.dependencies,
        };
        Ok((name, own))
    }
}

impl Lock {
    pub fn parse(text: &str) -> Outcome<Self> {
        let raw: Raw = toml::from_str(text).map_err(|error| {
            let offset = error.span().map_or(0, |span| span.start);
            wrong(format!("`{LOCK}` cannot be read: {}", error.message()))
                .at(&place(LOCK, text, offset), "here")
        })?;
        if raw.format != FORMAT {
            let text = format!("`{LOCK}` has the format {}, not {FORMAT}", raw.format);
            return Err(wrong(text).help("use a version of rustscape that knows it"));
        }
        let mut packages = BTreeMap::new();
        for package in raw.packages {
            let (name, locked) = package.read()?;
            let twice = format!("`{LOCK}` has `{name}` twice");
            if packages.insert(name, locked).is_some() {
                return Err(wrong(twice));
            }
        }
        Ok(Self(packages))
    }

    pub fn text(&self) -> Outcome<String> {
        let packages = self.0.iter().map(|(name, own)| RawLocked::new(name, own)).collect();
        let raw = Raw { format: FORMAT, packages };
        let text = toml::to_string(&raw).map_err(|error| wrong(error.to_string()))?;
        Ok(format!("{HEAD}{text}"))
    }

    /// The packages that can be reached from some names, or `None` if one of
    /// them is missing.
    pub fn reached<'a>(&self, from: impl Iterator<Item = &'a String>) -> Option<Self> {
        let mut pending: Vec<&String> = from.collect();
        let mut seen = BTreeSet::new();
        while let Some(name) = pending.pop() {
            if seen.insert(name.clone()) {
                pending.extend(&self.0.get(name)?.needs);
            }
        }
        let own = self.0.iter().filter(|(name, _)| seen.contains(*name));
        Some(Self(own.map(|(name, locked)| (name.clone(), locked.clone())).collect()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_lock_file_is_read_as_it_was_written() {
        let checksum = format!("sha256:{}", "0f".repeat(32));
        let locked = |source, commit: Option<String>, needs: &[&str]| Locked {
            version: Version::new(1, 2, 0),
            source,
            commit,
            checksum: checksum.clone(),
            needs: needs.iter().map(|&name| name.to_owned()).collect(),
        };
        let git = Located::Git {
            location: Location::Remote("https://example.org/seals".into()),
            reference: Some("main".into()),
            directory: Some("lib/seals".into()),
        };
        let archive =
            Located::Archive { location: Location::Local("a.tar.gz".into()), sha256: None };
        let lock = Lock(BTreeMap::from([
            ("valves".into(), locked(Located::Path("../valves".into()), None, &["seals"])),
            ("seals".into(), locked(git, Some("ab".repeat(20)), &[])),
            ("pipes".into(), locked(archive, None, &[])),
        ]));
        let text = lock.text().unwrap();
        assert_eq!(Lock::parse(&text).unwrap(), lock, "{text}");
        let names = ["valves".to_owned()];
        let reached = lock.reached(names.iter()).unwrap();
        assert_eq!(reached.0.keys().collect::<Vec<_>>(), ["seals", "valves"]);
        assert!(lock.reached(["none".to_owned()].iter()).is_none());

        for (from, to) in [
            ("format = 1", "format = 2"),
            ("sha256:0f", "sha256:0"),
            ("commit = \"ab", "commit = \"--"),
            ("path = ", "pth = "),
            ("https:", "http:"),
            ("name = \"seals", "name = \"../seals"),
        ] {
            let error = Lock::parse(&text.replace(from, to)).unwrap_err();
            assert_eq!(error.code.as_deref(), Some("invalid-lock"), "{from}");
        }
    }
}
