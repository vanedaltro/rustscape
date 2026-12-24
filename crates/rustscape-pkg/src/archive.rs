//! Packages in tar archives, on this computer or behind an address.

use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use flate2::read::GzDecoder;
use rustscape_ir::Diagnostic;
use semver::Version;

use crate::Outcome;
use crate::content::{Content, digest};
use crate::source::{Location, below};

/// The largest archive.
const MOST: u64 = 128 << 20;

/// Endings of archives, the longest first.
const ENDINGS: [&str; 3] = [".tar.gz", ".tgz", ".tar"];

fn failed(what: &str, why: impl std::fmt::Display) -> Diagnostic {
    Diagnostic::error("cannot-fetch", format!("cannot read `{what}`: {why}"))
}

/// Refuses to use the network unless that was asked for.
pub(crate) fn allowed(network: bool, address: &str) -> Outcome<()> {
    if network {
        return Ok(());
    }
    let text = format!("`{address}` can only be fetched with the network, which is not allowed");
    Err(Diagnostic::error("needs-network", text)
        .help("run `rustscape package install` without `--offline`"))
}

/// Reads at most `most` bytes, or fails.
fn limited(what: &str, reader: impl Read, most: u64) -> Outcome<Vec<u8>> {
    let mut bytes = Vec::new();
    reader.take(most + 1).read_to_end(&mut bytes).map_err(|error| failed(what, error))?;
    if bytes.len() as u64 > most {
        return Err(failed(what, format!("it has more than {} MiB", most >> 20)));
    }
    Ok(bytes)
}

/// Fetches an address with `curl`, which every usual system has. It reads no
/// settings of the user, and sends nothing but the request.
fn download(address: &str) -> Outcome<Vec<u8>> {
    // `Location` allows plain HTTP only from this computer.
    let kinds = if address.starts_with("http://") { "=http" } else { "=https" };
    let mut child = Command::new("curl")
        .args(["--disable", "--fail", "--silent", "--show-error", "--location", "--globoff"])
        .args(["--proto", kinds, "--proto-redir", kinds, "--max-redirs", "5"])
        .args(["--connect-timeout", "30", "--max-time", "900", "--user-agent", "rustscape"])
        .args(["--url", address])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|error| failed(address, format!("cannot run `curl`: {error}")))?;
    let read = child.stdout.take().map_or_else(
        || Err(failed(address, "`curl` has no output")),
        |output| limited(address, output, MOST),
    );
    if read.is_err() {
        let _ = child.kill();
    }
    let done = child.wait_with_output().map_err(|error| failed(address, error))?;
    let bytes = read?;
    if !done.status.success() {
        let why = String::from_utf8_lossy(&done.stderr);
        return Err(failed(address, why.trim()));
    }
    Ok(bytes)
}

/// The version in the name of an archive such as `pumps-1.2.0.tar.gz`.
fn version_in(name: &str, file: &str) -> Option<Version> {
    let stem = ENDINGS.iter().find_map(|ending| file.strip_suffix(ending))?;
    Version::parse(stem.strip_prefix(name)?.strip_prefix('-')?).ok()
}

/// The archives of a package in a directory with several.
fn listed(name: &str, directory: &Path) -> Outcome<Vec<(Version, PathBuf)>> {
    let shown = directory.display().to_string();
    let entries = std::fs::read_dir(directory).map_err(|error| failed(&shown, error))?;
    let mut found = Vec::new();
    for entry in entries {
        let path = entry.map_err(|error| failed(&shown, error))?.path();
        let file = path.file_name().and_then(|file| file.to_str());
        if let Some(version) = file.and_then(|file| version_in(name, file)) {
            found.push((version, path));
        }
    }
    found.sort();
    Ok(found)
}

/// The versions in a directory with archives, or `None` for a single archive,
/// whose version only its content tells.
pub(crate) fn versions(
    root: &Path,
    name: &str,
    location: &Location,
) -> Outcome<Option<Vec<Version>>> {
    let Location::Local(path) = location else { return Ok(None) };
    let path = below(root, path);
    if !path.is_dir() {
        return Ok(None);
    }
    Ok(Some(listed(name, &path)?.into_iter().map(|(version, _)| version).collect()))
}

/// Reads an archive; `version` chooses one of a directory. The checksum of the
/// file, if there is one, is compared before the archive is opened.
pub(crate) fn read(
    root: &Path,
    name: &str,
    (location, sha256): (&Location, Option<&str>),
    version: Option<&Version>,
    network: bool,
) -> Outcome<Content> {
    let bytes = match location {
        Location::Remote(address) => {
            allowed(network, address)?;
            download(address)?
        }
        Location::Local(path) => {
            let mut path = below(root, path);
            if path.is_dir() {
                let mut all = listed(name, &path)?;
                all.retain(|(own, _)| version.is_none_or(|version| own == version));
                let shown = path.display().to_string();
                let wanted = version.map_or_else(String::new, |version| format!(" {version}"));
                path = all
                    .pop()
                    .ok_or_else(|| failed(&shown, format!("it has no `{name}`{wanted}")))?
                    .1;
            }
            let shown = path.display().to_string();
            let file = std::fs::File::open(&path).map_err(|error| failed(&shown, error))?;
            limited(&shown, file, MOST)?
        }
    };
    if let Some(wanted) = sha256 {
        let found = digest(&bytes);
        if found != wanted {
            let text = format!("the archive of `{name}` is not the one that the manifest names");
            return Err(Diagnostic::error("changed-content", text).help(format!(
                "its SHA-256 is {found} instead of {wanted}; do not use it unless you know why"
            )));
        }
    }
    if bytes.starts_with(&[0x1f, 0x8b]) {
        Content::read_tar(name, GzDecoder::new(&bytes[..]))
    } else {
        Content::read_tar(name, &bytes[..])
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_of_archives_have_versions() {
        let version = |file| version_in("pumps", file).map(|version| version.to_string());
        assert_eq!(version("pumps-1.2.0.tar.gz").as_deref(), Some("1.2.0"));
        assert_eq!(version("pumps-2.0.0-beta.1.tgz").as_deref(), Some("2.0.0-beta.1"));
        for other in ["pumps.tar.gz", "pumps-1.2.tar", "pumps_x-1.0.0.tar", "pumps-1.0.0.zip"] {
            assert_eq!(version(other), None, "{other}");
        }
    }

    /// Serves one request on this computer.
    fn serve(answer: &'static [u8]) -> String {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let address = format!("http://{}/pumps.tar.gz", listener.local_addr().unwrap());
        std::thread::spawn(move || {
            use std::io::Write;
            let (mut stream, _) = listener.accept().unwrap();
            let mut request = [0; 4096];
            let _ = stream.read(&mut request);
            let _ = stream.write_all(answer);
        });
        address
    }

    #[test]
    fn an_address_is_fetched_and_errors_are_told() {
        let good = serve(b"HTTP/1.0 200 OK\r\nContent-Length: 5\r\n\r\nhello");
        assert_eq!(download(&good).unwrap(), b"hello");
        let bad = download(&serve(b"HTTP/1.0 404 Not Found\r\nContent-Length: 0\r\n\r\n"));
        let bad = bad.unwrap_err();
        assert!(
            bad.code.as_deref() == Some("cannot-fetch") && bad.message.contains("404"),
            "{bad}"
        );
        // Nobody listens if the network is not allowed.
        let location = Location::Remote("https://example.org/a.tar.gz".into());
        let error = read(Path::new("."), "a", (&location, None), None, false).unwrap_err();
        assert_eq!(error.code.as_deref(), Some("needs-network"));
    }
}
