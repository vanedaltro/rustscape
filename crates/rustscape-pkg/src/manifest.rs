//! The file that describes a package.

use std::collections::BTreeMap;

use rustscape_ir::{Diagnostic, Origin};
use semver::{Version, VersionReq};
use serde::Deserialize;

use crate::source::Location;
use crate::{MANIFEST, Outcome};

/// Namespaces that belong to the built-in library.
const RESERVED: [&str; 2] = ["foundation", "simscape"];

/// What a package says about itself.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct Manifest {
    /// The name, which is also the namespace of its models.
    pub name: String,
    /// The version.
    pub version: Version,
    /// What it is for, in one line.
    pub description: Option<String>,
    /// The licence, such as `MIT`.
    pub license: Option<String>,
    /// The directory with the models, `models` if nothing else is said.
    pub models: String,
    /// The directory with examples, `examples` if nothing else is said.
    pub examples: String,
    /// The directory with pages of text, `docs` if nothing else is said.
    pub guides: String,
    /// The packages that it needs, by name.
    pub dependencies: BTreeMap<String, Dependency>,
}

/// A package that another one needs.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct Dependency {
    /// Which versions fit.
    pub version: VersionReq,
    /// Where they are.
    pub source: Source,
}

/// Where the versions of a package are.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub enum Source {
    /// A directory, which is used where it is.
    Path(String),
    /// A tar archive, a directory with archives of several versions, or an
    /// address on the web.
    Archive {
        /// The file, directory or address.
        location: String,
        /// The SHA-256 of the archive file in hexadecimal digits, if it is known.
        sha256: Option<String>,
    },
    /// A Git repository, whose tags such as `v1.2.0` are the versions.
    Git {
        /// The directory or address.
        location: String,
        /// A branch, tag or commit to use instead of the tags with versions.
        reference: Option<String>,
        /// The directory of the package in the repository, if it is not the
        /// whole.
        directory: Option<String>,
    },
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Raw {
    package: RawPackage,
    #[serde(default)]
    dependencies: BTreeMap<String, RawDependency>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawPackage {
    name: String,
    version: Version,
    description: Option<String>,
    license: Option<String>,
    models: Option<String>,
    examples: Option<String>,
    docs: Option<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawDependency {
    version: VersionReq,
    path: Option<String>,
    archive: Option<String>,
    sha256: Option<String>,
    git: Option<String>,
    rev: Option<String>,
    directory: Option<String>,
}

fn wrong(message: impl Into<String>) -> Diagnostic {
    Diagnostic::error("invalid-manifest", message)
}

/// A place in a file, from the number of bytes before it.
pub(crate) fn place(file: &str, text: &str, offset: usize) -> Origin {
    let before = text.get(..offset).unwrap_or(text);
    let line = before.matches('\n').count() + 1;
    let column = before.rsplit('\n').next().map_or(0, |last| last.chars().count()) + 1;
    let number = |value: usize| u32::try_from(value).unwrap_or(u32::MAX);
    Origin::Source { file: file.into(), line: number(line), column: number(column) }
}

/// Checks the name of a package.
pub(crate) fn check_name(name: &str) -> Outcome<()> {
    let mut letters = name.chars();
    let fits = letters.next().is_some_and(|first| first.is_ascii_lowercase())
        && letters.all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_')
        && name.len() <= 64;
    if !fits {
        let help = "a name has small letters, digits and `_`, begins with a letter and has at most \
                    64 characters";
        return Err(wrong(format!("`{name}` cannot be the name of a package")).help(help));
    }
    if RESERVED.contains(&name) {
        return Err(wrong(format!("the name `{name}` belongs to the built-in library")));
    }
    Ok(())
}

/// A directory within a package, without `.` and `..`.
fn inner(what: &str, path: &str) -> Outcome<String> {
    let parts: Vec<&str> = path.split('/').filter(|part| !matches!(*part, "" | ".")).collect();
    let fits = !path.starts_with('/')
        && !path.contains(['\\', ':'])
        && !parts.iter().any(|part| *part == ".." || part.starts_with('.'));
    if fits {
        return Ok(parts.join("/"));
    }
    Err(wrong(format!("`{what} = \"{path}\"` must be a directory within the package")))
}

fn dependency(name: &str, raw: RawDependency) -> Outcome<Dependency> {
    let RawDependency { version, path, archive, sha256, git, rev, directory } = raw;
    let stray = |field: &str, kind: &str| {
        Err(wrong(format!("`{field}` of `{name}` has a meaning only together with `{kind}`")))
    };
    if git.is_none() && rev.is_some() {
        return stray("rev", "git");
    }
    if git.is_none() && directory.is_some() {
        return stray("directory", "git");
    }
    if archive.is_none() && sha256.is_some() {
        return stray("sha256", "archive");
    }
    let source = match (path, archive, git) {
        (Some(path), None, None) => Source::Path(path),
        (None, Some(location), None) => {
            let digits =
                |text: &String| text.len() == 64 && text.bytes().all(|b| b.is_ascii_hexdigit());
            if sha256.as_ref().is_some_and(|text| !digits(text)) {
                return Err(wrong(format!("`sha256` of `{name}` must have 64 hexadecimal digits")));
            }
            Source::Archive { location, sha256: sha256.map(|text| text.to_ascii_lowercase()) }
        }
        (None, None, Some(location)) => {
            let odd = |text: &String| {
                text.is_empty() || text.starts_with('-') || text.contains(char::is_control)
            };
            if rev.as_ref().is_some_and(odd) {
                return Err(wrong(format!("`rev` of `{name}` cannot be the name of a commit")));
            }
            let directory = directory.map(|path| inner("directory", &path)).transpose()?;
            Source::Git { location, reference: rev, directory: directory.filter(|d| !d.is_empty()) }
        }
        _ => {
            let text = format!("`{name}` needs exactly one of `path`, `archive` and `git`");
            return Err(wrong(text).help("such as `{ version = \"1.2\", path = \"../valves\" }`"));
        }
    };
    let (Source::Path(location) | Source::Archive { location, .. } | Source::Git { location, .. }) =
        &source;
    Location::parse(location, matches!(source, Source::Git { .. }))?;
    if matches!(&source, Source::Path(path) if path.contains("://")) {
        return Err(wrong(format!("`path` of `{name}` must be a directory, not an address")));
    }
    Ok(Dependency { version, source })
}

impl Manifest {
    /// Reads the text of a manifest. `file` is its name in messages.
    ///
    /// # Errors
    ///
    /// Fails if it is not TOML, something is missing or unknown, or a name,
    /// version or address is not possible.
    pub fn parse(file: &str, text: &str) -> Outcome<Self> {
        let raw: Raw = toml::from_str(text).map_err(|error| {
            let offset = error.span().map_or(0, |span| span.start);
            wrong(format!("this manifest cannot be read: {}", error.message()))
                .at(&place(file, text, offset), "here")
        })?;
        let whole = |error: Diagnostic| error.at(&place(file, text, 0), "in this file");
        Self::check(raw).map_err(whole)
    }

    fn check(Raw { package, dependencies }: Raw) -> Outcome<Self> {
        check_name(&package.name)?;
        let directory = |what: &str, own: Option<String>, usual: &str| {
            inner(what, own.as_deref().unwrap_or(usual))
        };
        let mut needed = BTreeMap::new();
        for (name, raw) in dependencies {
            check_name(&name)?;
            if name == package.name {
                return Err(wrong(format!("`{name}` cannot depend on itself")));
            }
            let own = dependency(&name, raw)?;
            needed.insert(name, own);
        }
        Ok(Self {
            name: package.name,
            version: package.version,
            description: package.description,
            license: package.license,
            models: directory("models", package.models, "models")?,
            examples: directory("examples", package.examples, "examples")?,
            guides: directory("docs", package.docs, "docs")?,
            dependencies: needed,
        })
    }

    /// Reads the manifest among the files of a package that must have a name.
    pub(crate) fn of_package(name: &str, bytes: Option<&[u8]>) -> Outcome<Self> {
        let file = format!("{name}/{MANIFEST}");
        let bytes = bytes.ok_or_else(|| {
            wrong(format!("the content of `{name}` has no `{MANIFEST}`"))
                .help("a package has this file at its top")
        })?;
        let text =
            std::str::from_utf8(bytes).map_err(|_| wrong(format!("`{file}` is not UTF-8 text")))?;
        let manifest = Self::parse(&file, text)?;
        if manifest.name != name {
            let text = format!("the package found for `{name}` calls itself `{}`", manifest.name);
            return Err(wrong(text).help("depend on it by its own name"));
        }
        Ok(manifest)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const HEAD: &str = "[package]\nname = \"bench\"\nversion = \"1.0.0\"\n";

    fn parse(rest: &str) -> Outcome<Manifest> {
        Manifest::parse("rustscape.toml", &format!("{HEAD}{rest}"))
    }

    #[test]
    fn everything_is_read() {
        let text = "description = \"A bench\"\nmodels = \"./src/\"\n[dependencies]\n\
                    valves = { version = \"1.2\", path = \"../valves\" }\n\
                    gears = { version = \">=1, <3\", archive = \"https://example.org/g.tar.gz\" }\n\
                    pipes = { version = \"*\", git = \"git@example.org:pipes.git\", rev = \"main\" }\n";
        let manifest = parse(text).unwrap();
        assert_eq!((&*manifest.models, &*manifest.examples), ("src", "examples"));
        let valves = &manifest.dependencies["valves"];
        assert!(valves.version.matches(&Version::new(1, 9, 0)));
        assert!(!valves.version.matches(&Version::new(2, 0, 0)));
        let pipes = &manifest.dependencies["pipes"].source;
        assert!(matches!(pipes, Source::Git { reference: Some(rev), .. } if rev == "main"));
    }

    #[test]
    fn mistakes_are_refused_with_their_place() {
        for (text, wanted) in [
            ("modles = \"x\"\n", "unknown field `modles`"),
            ("models = \"../x\"\n", "must be a directory within the package"),
            ("[dependencies]\na = \"1\"\n", "invalid type"),
            ("[dependencies]\na = { version = \"1\" }\n", "exactly one of"),
            ("[dependencies]\na = { version = \"one\", path = \"a\" }\n", "cannot be read"),
            ("[dependencies]\na = { version = \"1\", path = \"a\", git = \"b\" }\n", "exactly one"),
            (
                "[dependencies]\na = { version = \"1\", path = \"a\", rev = \"b\" }\n",
                "only together",
            ),
            ("[dependencies]\nA = { version = \"1\", path = \"a\" }\n", "cannot be the name"),
            ("[dependencies]\nbench = { version = \"1\", path = \"a\" }\n", "depend on itself"),
            ("[dependencies]\nfoundation = { version = \"1\", path = \"a\" }\n", "built-in"),
            ("[dependencies]\na = { version = \"1\", git = \"a\", rev = \"-x\" }\n", "`rev`"),
            ("[dependencies]\na = { version = \"1\", git = \"--upload-pack=x\" }\n", "address"),
            ("[dependencies]\na = { version = \"1\", git = \"ext::sh\" }\n", "address"),
            ("[dependencies]\na = { version = \"1\", git = \"http://example.org/a\" }\n", "https"),
            (
                "[dependencies]\na = { version = \"1\", git = \"https://me:pw@example.org/a\" }\n",
                "password",
            ),
            ("[dependencies]\na = { version = \"1\", archive = \"a\", sha256 = \"12\" }\n", "64"),
        ] {
            let error = parse(text).unwrap_err();
            assert_eq!(error.code.as_deref(), Some("invalid-manifest"), "{text}");
            assert!(error.message.contains(wanted), "{text}: {}", error.message);
            assert!(!error.labels.is_empty(), "{text}");
        }
        let error = parse("[dependencies]\na = { version = \"one\", path = \"a\" }\n").unwrap_err();
        assert!(error.to_string().contains("rustscape.toml:5:17"), "{error}");
    }
}
