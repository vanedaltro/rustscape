//! Where packages come from, seen from the project that uses them.

use std::path::{Path, PathBuf};

use rustscape_ir::Diagnostic;

use crate::Outcome;
use crate::manifest::Source;

/// Something on this computer or elsewhere.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum Location {
    /// A path, with `/` between its parts.
    Local(String),
    /// An address that needs the network.
    Remote(String),
}

/// Whether an address belongs to this computer, for a mirror that runs on it.
fn is_loopback(host: &str) -> bool {
    let name = host.rsplit_once(':').map_or(host, |(name, _)| name);
    matches!(name, "127.0.0.1" | "localhost")
}

impl Location {
    /// Reads a path or address. `git` allows those of Git over SSH.
    pub fn parse(text: &str, git: bool) -> Outcome<Self> {
        let wrong = |why: &str| {
            Err(Diagnostic::error("invalid-manifest", format!("the address `{text}` {why}")))
        };
        if text.is_empty() || text.starts_with('-') || text.contains(char::is_control) {
            return wrong("is not possible");
        }
        if text.contains("::") {
            return wrong("would run a program");
        }
        let Some((scheme, rest)) = text.split_once("://") else {
            // `git@example.org:group/pumps.git`
            let short = text.split_once(':').is_some_and(|(host, _)| host.contains('@'));
            if short && !text.split(':').next().is_some_and(|host| host.contains('/')) {
                let remote = Ok(Self::Remote(text.to_owned()));
                return if git { remote } else { wrong("is only for `git`") };
            }
            return Ok(Self::Local(text.replace('\\', "/")));
        };
        let host = rest.split('/').next().unwrap_or_default();
        if host.rsplit_once('@').is_some_and(|(user, _)| user.contains(':')) {
            // Do not repeat it in a message.
            let text = "an address must not contain a password";
            return Err(Diagnostic::error("invalid-manifest", text)
                .help("Git can ask its credential helper or use SSH"));
        }
        match scheme {
            "file" => {
                let path = rest.strip_prefix("localhost").unwrap_or(rest);
                if path.starts_with('/') {
                    return Ok(Self::Local(path.to_owned()));
                }
                wrong("must have a whole path, such as `file:///srv/valves`")
            }
            "https" => Ok(Self::Remote(text.to_owned())),
            "ssh" if git => Ok(Self::Remote(text.to_owned())),
            "http" if is_loopback(host) => Ok(Self::Remote(text.to_owned())),
            _ if git => wrong("must begin with `https://`, `ssh://` or `file://`, or be a path"),
            _ => wrong("must begin with `https://` or `file://`, or be a path"),
        }
    }

    fn text(&self) -> &str {
        let (Self::Local(text) | Self::Remote(text)) = self;
        text
    }
}

/// Removes `.` and `..` from a path as far as possible, without a look at the
/// files.
fn tidy(path: &str) -> String {
    let mut parts: Vec<&str> = Vec::new();
    for part in path.split('/') {
        match part {
            "" | "." => {}
            ".." if parts.last().is_some_and(|last| *last != "..") => {
                parts.pop();
            }
            _ => parts.push(part),
        }
    }
    let root = if path.starts_with('/') { "/" } else { "" };
    let text = format!("{root}{}", parts.join("/"));
    if text.is_empty() { ".".to_owned() } else { text }
}

fn is_absolute(path: &str) -> bool {
    path.starts_with('/') || Path::new(path).is_absolute()
}

/// Who asks for a package, which decides what its paths mean.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Asker {
    /// The project, or a package in a directory with this path from the project.
    Directory(String),
    /// A package from an archive or repository on this computer.
    Fetched,
    /// A package from the network.
    Remote,
}

/// A source whose paths begin at the project.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum Located {
    Path(String),
    Archive { location: Location, sha256: Option<String> },
    Git { location: Location, reference: Option<String>, directory: Option<String> },
}

impl Located {
    /// Finds what `source` in the manifest of `asker` means. Packages that were
    /// fetched have no neighbours, so they can only name addresses. Those from
    /// the network cannot make this computer read its own files.
    pub fn new(name: &str, source: &Source, asker: &Asker) -> Outcome<Self> {
        let place = |text: &str, git: bool| -> Outcome<Location> {
            let location = Location::parse(text, git)?;
            let Location::Local(path) = &location else { return Ok(location) };
            match asker {
                Asker::Directory(own) if !is_absolute(path) => {
                    Ok(Location::Local(tidy(&format!("{own}/{path}"))))
                }
                Asker::Directory(_) => Ok(Location::Local(tidy(path))),
                Asker::Fetched if text.contains("://") => Ok(Location::Local(tidy(path))),
                Asker::Fetched | Asker::Remote => {
                    let text = format!("a fetched package asks for `{name}` at the path `{path}`");
                    Err(Diagnostic::error("invalid-manifest", text)
                        .help("packages in archives and repositories can name only addresses"))
                }
            }
        };
        Ok(match source {
            Source::Path(path) => Self::Path(place(path, false)?.text().to_owned()),
            Source::Archive { location, sha256 } => {
                Self::Archive { location: place(location, false)?, sha256: sha256.clone() }
            }
            Source::Git { location, reference, directory } => Self::Git {
                location: place(location, true)?,
                reference: reference.clone(),
                directory: directory.clone(),
            },
        })
    }

    /// What the dependencies of a package from here are seen from.
    pub fn asker(&self) -> Asker {
        match self {
            Self::Path(path) => Asker::Directory(path.clone()),
            Self::Archive { location: Location::Local(_), .. }
            | Self::Git { location: Location::Local(_), .. } => Asker::Fetched,
            _ => Asker::Remote,
        }
    }
}

impl std::fmt::Display for Located {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Path(path) => write!(f, "path {path}"),
            Self::Archive { location, .. } => write!(f, "archive {}", location.text()),
            Self::Git { location, reference, directory } => {
                write!(f, "git {}", location.text())?;
                if let Some(reference) = reference {
                    write!(f, " at {reference}")?;
                }
                directory.as_ref().map_or(Ok(()), |directory| write!(f, " in {directory}"))
            }
        }
    }
}

/// A path from the project as one that can be opened.
pub(crate) fn below(root: &Path, path: &str) -> PathBuf {
    if is_absolute(path) { PathBuf::from(path) } else { root.join(path) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn addresses_of_files_have_whole_paths() {
        for text in ["file:///srv/a", "file://localhost/srv/a"] {
            assert_eq!(Location::parse(text, true).unwrap(), Location::Local("/srv/a".into()));
        }
        for text in ["file://srv/a", "file://-a", "file://../a", "file://localhost"] {
            assert!(Location::parse(text, true).is_err(), "{text}");
        }
    }

    #[test]
    fn paths_are_seen_from_the_project() {
        let own = Asker::Directory("../valves".to_owned());
        let path = |text: &str| Located::new("a", &Source::Path(text.into()), &own);
        assert_eq!(path("../seals").unwrap(), Located::Path("../seals".into()));
        assert_eq!(path("parts/./seals").unwrap(), Located::Path("../valves/parts/seals".into()));
        assert_eq!(path("/lib/../seals").unwrap(), Located::Path("/seals".into()));
        for asker in [Asker::Fetched, Asker::Remote] {
            let error = Located::new("a", &Source::Path("../x".into()), &asker).unwrap_err();
            assert_eq!(error.code.as_deref(), Some("invalid-manifest"));
        }
        let file =
            Source::Git { location: "file:///srv/a".into(), reference: None, directory: None };
        assert!(Located::new("a", &file, &Asker::Fetched).is_ok());
        assert!(Located::new("a", &file, &Asker::Remote).is_err());
    }
}
