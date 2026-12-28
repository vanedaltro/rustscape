//! Files as a commit of the user's own repository has them.
//!
//! They are read from the objects of the repository. Its files, its index and
//! its branches stay as they are, and no filter or hook runs.

use std::io::{BufRead, BufReader, Read};
use std::path::{Component, Path, PathBuf};
use std::process::{Command, Stdio};

use rustscape_ir::Diagnostic;

use crate::Outcome;
use crate::content::{MOST_BYTES, MOST_FILES};
use crate::git::{FOREIGN, LONGEST_LIST, MOST_ENTRIES, read_objects};
use crate::process::stop;

/// The files of a commit at a path.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct Revision {
    /// The full name of the commit.
    pub commit: String,
    /// The path of each file with its content, in the order of the paths. They
    /// begin below the directory that was asked for, with `/` between names. A
    /// single file has only its name.
    pub files: Vec<(String, Vec<u8>)>,
}

fn failed(path: &Path, why: impl std::fmt::Display) -> Diagnostic {
    let text = format!("cannot read the repository around `{}`: {why}", path.display());
    Diagnostic::error("cannot-fetch", text)
}

/// Git in a directory, without anything that could change the repository or ask
/// for something from elsewhere.
fn git(directory: &Path) -> Command {
    let mut command = Command::new("git");
    for name in FOREIGN {
        command.env_remove(name);
    }
    command
        .current_dir(directory)
        .env("GIT_TERMINAL_PROMPT", "0")
        .env("GIT_OPTIONAL_LOCKS", "0")
        .env("GIT_LITERAL_PATHSPECS", "1")
        // Objects that are missing here are not fetched.
        .env("GIT_NO_LAZY_FETCH", "1")
        .env("GIT_ALLOW_PROTOCOL", "none")
        .env("LC_ALL", "C")
        .arg("--no-pager")
        .stdin(Stdio::null());
    command
}

/// Runs Git and returns the line that it writes, or what it says if it fails.
fn line(directory: &Path, arguments: &[&str]) -> Outcome<Result<String, String>> {
    let done = git(directory)
        .args(arguments)
        .output()
        .map_err(|error| failed(directory, format!("cannot run `git`: {error}")))?;
    if !done.status.success() {
        return Ok(Err(String::from_utf8_lossy(&done.stderr).trim().to_owned()));
    }
    let text = String::from_utf8(done.stdout)
        .map_err(|_| failed(directory, "the name of a directory is not text"))?;
    let text = text.strip_suffix('\n').unwrap_or(&text);
    Ok(Ok(text.strip_suffix('\r').unwrap_or(text).to_owned()))
}

/// The nearest directory that exists now, and the names below it. A commit can
/// have directories that are gone.
fn existing(path: &Path) -> Outcome<(PathBuf, Vec<String>)> {
    let mut names = Vec::new();
    let mut directory = path;
    while !directory.is_dir() {
        let Some(Component::Normal(name)) = directory.components().next_back() else {
            return Err(failed(path, "there is no such directory"));
        };
        let name = name.to_str().ok_or_else(|| failed(path, "a name is not text"))?;
        names.push(name.to_owned());
        match directory.parent() {
            Some(parent) if !parent.as_os_str().is_empty() => directory = parent,
            _ => {
                directory = Path::new(".");
                break;
            }
        }
    }
    names.reverse();
    Ok((directory.to_owned(), names))
}

/// Reads the files at a path as they were in a commit, a tag or a branch, or
/// any other name that Git knows, such as `HEAD~2`. `wanted` chooses them by their
/// paths, as [`Revision::files`] has them. There are none if the commit has
/// nothing at this path. Links and submodules are left out.
///
/// ```no_run
/// let found = rustscape_pkg::read_revision("models", "main", |path| path.ends_with(".scape"))?;
/// for (path, content) in &found.files {
///     println!("{path}: {} bytes", content.len());
/// }
/// # Ok::<(), rustscape_ir::Diagnostic>(())
/// ```
///
/// # Errors
///
/// Fails if the path is in no repository, the repository does not know the
/// revision, or there are too many files.
pub fn read_revision(
    path: impl AsRef<Path>,
    revision: &str,
    wanted: impl Fn(&str) -> bool,
) -> Outcome<Revision> {
    let path = path.as_ref();
    let unknown = |why: &str| {
        let text = format!("there is no commit `{}`{why}", revision.escape_debug());
        Diagnostic::error("unknown-revision", text)
            .help("name a commit, a branch or a tag, such as `HEAD~1` or `main`")
    };
    // Git would take it for an option, or end it early.
    if revision.is_empty() || revision.starts_with('-') || revision.contains(char::is_control) {
        return Err(unknown(""));
    }
    let (directory, names) = existing(path)?;
    let prefix =
        line(&directory, &["rev-parse", "--show-prefix"])?.map_err(|why| failed(path, why))?;
    let full = format!("{revision}^{{commit}}");
    let commit =
        line(&directory, &["rev-parse", "--verify", "--quiet", "--end-of-options", &full])?
            .map_err(|_| unknown(&format!(" in the repository around `{}`", path.display())))?;
    if commit.len() < 40 || !commit.bytes().all(|byte| byte.is_ascii_hexdigit()) {
        return Err(unknown(""));
    }
    let place = format!("{prefix}{}", names.join("/"));
    let place = place.trim_end_matches('/');
    let objects = list(&directory, &commit, place, &wanted).map_err(|why| failed(path, why))?;
    let mut files = read_objects(git(&directory), objects).map_err(|error| failed(path, error))?;
    files.sort();
    Ok(Revision { commit, files })
}

/// The objects of the wanted files at a place, with their paths.
fn list(
    directory: &Path,
    commit: &str,
    place: &str,
    wanted: &impl Fn(&str) -> bool,
) -> Result<Vec<(String, String)>, String> {
    let mut command = git(directory);
    command.args(["ls-tree", "-r", "-z", "-l", "--full-tree", commit]);
    if !place.is_empty() {
        command.args(["--", place]);
    }
    let mut child = command
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|error| error.to_string())?;
    let output = child.stdout.take().ok_or("`git` has no output")?;
    let read = entries(BufReader::new(output.take(LONGEST_LIST)), place, wanted);
    if read.is_err() {
        stop(&mut child);
    }
    let done = child.wait_with_output().map_err(|error| error.to_string())?;
    let found = read?;
    if !done.status.success() {
        return Err(String::from_utf8_lossy(&done.stderr).trim().to_owned());
    }
    Ok(found)
}

fn entries(
    list: impl BufRead,
    place: &str,
    wanted: &impl Fn(&str) -> bool,
) -> Result<Vec<(String, String)>, String> {
    let (mut found, mut total) = (Vec::new(), 0_u64);
    for (count, line) in list.split(0).enumerate() {
        let line = line.map_err(|error| error.to_string())?;
        if count >= MOST_ENTRIES || found.len() >= MOST_FILES {
            return Err(format!("there are more than {MOST_FILES} files"));
        }
        // A file whose name is not text cannot define a name.
        let Ok(line) = std::str::from_utf8(&line) else { continue };
        let (about, path) = line.split_once('\t').ok_or("`git` answers in another way")?;
        let about: Vec<&str> = about.split_ascii_whitespace().collect();
        let [mode, "blob", object, size] = about[..] else { continue };
        let below = path.strip_prefix(place).and_then(|own| own.strip_prefix('/'));
        let name = match below {
            _ if place.is_empty() => path,
            Some(below) => below,
            None if path == place => path.rsplit('/').next().unwrap_or(path),
            None => continue,
        };
        // Other modes are links.
        if !mode.starts_with("100") || !wanted(name) {
            continue;
        }
        total = total.saturating_add(size.parse().unwrap_or(0));
        if total > MOST_BYTES {
            return Err(format!("the files have more than {} MiB", MOST_BYTES >> 20));
        }
        found.push((object.to_owned(), name.to_owned()));
    }
    Ok(found)
}
