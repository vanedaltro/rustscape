//! Packages in Git repositories.
//!
//! The program `git` fetches a repository into a store of the project. Files
//! are then read from its objects one by one: nothing is checked out, so no
//! hook, filter or submodule of the package can act.

use std::io::{BufRead, BufReader, Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use rustscape_ir::Diagnostic;
use semver::Version;

use crate::Outcome;
use crate::archive::allowed;
use crate::content::{Content, MOST_BYTES, MOST_FILES, digest};
use crate::process::stop;
use crate::source::{Location, below};

/// Settings of a caller that would lead Git to another repository.
pub(crate) const FOREIGN: [&str; 7] = [
    "GIT_DIR",
    "GIT_WORK_TREE",
    "GIT_INDEX_FILE",
    "GIT_OBJECT_DIRECTORY",
    "GIT_ALTERNATE_OBJECT_DIRECTORIES",
    "GIT_COMMON_DIR",
    "GIT_NAMESPACE",
];

/// The settings of every store. Nothing else may be in one: a project from
/// somebody else could come with a store whose settings start programs.
const SETTINGS: &str = "[core]\n\trepositoryformatversion = 0\n\tbare = true\n";

/// Files of a repository that lead to other settings or start programs.
const STRANGE: [&str; 3] = ["hooks", "commondir", "config.worktree"];

/// The most files and directories in a commit, also those that are left out.
pub(crate) const MOST_ENTRIES: usize = 200_000;

/// The most bytes in the list of them.
pub(crate) const LONGEST_LIST: u64 = 256 << 20;

/// A repository on this computer that holds what was fetched.
#[derive(Debug, Clone)]
pub(crate) struct Repository {
    store: PathBuf,
    address: String,
    /// Whether it needs the network.
    pub remote: bool,
}

fn failed(address: &str, why: impl std::fmt::Display) -> Diagnostic {
    Diagnostic::error("cannot-fetch", format!("cannot read the repository `{address}`: {why}"))
}

impl Repository {
    /// The store for a location, which may not exist yet.
    pub fn new(root: &Path, stores: &Path, location: &Location) -> Self {
        let (address, remote) = match location {
            Location::Local(path) => {
                let path = below(root, path);
                let path = std::path::absolute(&path).unwrap_or(path);
                (path.display().to_string(), false)
            }
            Location::Remote(address) => (address.clone(), true),
        };
        let store = stores.join(&digest(address.as_bytes())[..16]);
        Self { store, address, remote }
    }

    /// Removes a store that is not as [`fetch`](Self::fetch) made it. This must
    /// come before anything else.
    pub fn check(&self) -> Outcome<()> {
        let Ok(about) = self.store.symlink_metadata() else { return Ok(()) };
        let settings = std::fs::read(self.store.join("config"));
        let strange = STRANGE.iter().any(|name| self.store.join(name).symlink_metadata().is_ok());
        if about.is_dir() && !strange && settings.is_ok_and(|own| own == SETTINGS.as_bytes()) {
            return Ok(());
        }
        // This does not follow links.
        let removed = if about.is_dir() {
            std::fs::remove_dir_all(&self.store)
        } else {
            std::fs::remove_file(&self.store)
        };
        removed.map_err(|error| failed(&self.address, error))
    }

    fn command(&self, network: bool) -> Command {
        let mut command = Command::new("git");
        for name in FOREIGN {
            command.env_remove(name);
        }
        // `Location` allows plain HTTP only from this computer.
        let kinds = match (network, self.address.starts_with("http://")) {
            (false, _) => "file",
            (true, false) => "file:https:ssh",
            (true, true) => "http",
        };
        command
            .env("GIT_TERMINAL_PROMPT", "0")
            .env("GIT_ALLOW_PROTOCOL", kinds)
            .env("LC_ALL", "C")
            .args(["-c", "gc.auto=0", "-c", "maintenance.auto=false"])
            .args(["-c", "fetch.recurseSubmodules=false", "--git-dir"])
            .arg(&self.store)
            .stdin(Stdio::null());
        command
    }

    /// Runs Git and returns what it writes.
    fn run(&self, network: bool, arguments: &[&str]) -> Outcome<Vec<u8>> {
        let done = self
            .command(network)
            .args(arguments)
            .output()
            .map_err(|error| failed(&self.address, format!("cannot run `git`: {error}")))?;
        if done.status.success() {
            return Ok(done.stdout);
        }
        let why = String::from_utf8_lossy(&done.stderr);
        Err(failed(&self.address, why.trim()))
    }

    /// Brings all branches and tags into the store.
    pub fn fetch(&self, network: bool) -> Outcome<()> {
        if self.remote {
            allowed(network, &self.address)?;
        }
        if !self.store.join("HEAD").is_file() {
            let made = self.store.parent().map_or(Ok(()), std::fs::create_dir_all);
            made.map_err(|error| failed(&self.address, error))?;
            // Without a template there are no hooks.
            self.run(false, &["init", "--quiet", "--bare", "--template=", "--object-format=sha1"])?;
            std::fs::write(self.store.join("config"), SETTINGS)
                .map_err(|error| failed(&self.address, error))?;
        }
        let own = network && self.remote;
        self.run(
            own,
            &[
                "fetch",
                "--quiet",
                "--force",
                "--prune",
                "--no-tags",
                "--no-write-fetch-head",
                "--",
                &self.address,
                "+refs/tags/*:refs/tags/*",
                "+refs/heads/*:refs/heads/*",
            ],
        )?;
        Ok(())
    }

    /// The versions among the tags, such as `v1.2.0` or `pumps-1.2.0`, with
    /// their tags.
    pub fn versions(&self, name: &str) -> Outcome<Vec<(Version, String)>> {
        let list =
            self.run(false, &["for-each-ref", "--format=%(refname:strip=2)", "refs/tags"])?;
        let list = String::from_utf8_lossy(&list);
        let mut found: Vec<(Version, String)> = Vec::new();
        for tag in list.lines() {
            let own = tag.strip_prefix(name).and_then(|rest| rest.strip_prefix('-'));
            let text = own.unwrap_or(tag);
            let text = text.strip_prefix('v').unwrap_or(text);
            if let Ok(version) = Version::parse(text)
                && !found.iter().any(|(other, _)| *other == version)
            {
                found.push((version, tag.to_owned()));
            }
        }
        found.sort();
        Ok(found)
    }

    /// The commit behind a tag, branch or beginning of a commit.
    pub fn commit(&self, reference: &str) -> Outcome<String> {
        for full in [
            format!("refs/tags/{reference}^{{commit}}"),
            format!("refs/heads/{reference}^{{commit}}"),
            format!("{reference}^{{commit}}"),
        ] {
            if let Ok(text) = self.run(false, &["rev-parse", "--verify", "--quiet", &full]) {
                return Ok(String::from_utf8_lossy(&text).trim().to_owned());
            }
        }
        Err(failed(&self.address, format!("it has no commit `{reference}`")))
    }

    /// Whether the store has a commit already.
    pub fn has(&self, commit: &str) -> bool {
        let name = format!("{commit}^{{commit}}");
        self.store.is_dir() && self.run(false, &["cat-file", "-e", &name]).is_ok()
    }

    /// The files of a commit, or of a directory in it.
    pub fn read(&self, commit: &str, directory: Option<&str>) -> Outcome<Content> {
        let place = directory.map_or_else(
            || format!("{commit}^{{tree}}"),
            |directory| format!("{commit}:{directory}"),
        );
        let mut content = Content::default();
        for (path, bytes) in self.objects(self.list(&place)?)? {
            content.add(&path, bytes)?;
        }
        content.checked()
    }

    /// The objects of the files in a directory, with their paths.
    fn list(&self, place: &str) -> Outcome<Vec<(String, String)>> {
        // A few objects can stand for billions of files and directories, so Git
        // lists both and is stopped when there are too many.
        let mut child = self
            .command(false)
            .args(["ls-tree", "-r", "-t", "-z", "-l", "--full-tree", place])
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .map_err(|error| failed(&self.address, error))?;
        let output = child.stdout.take();
        let read = output.map_or_else(
            || Err(failed(&self.address, "`git` has no output")),
            |output| self.entries(BufReader::new(output.take(LONGEST_LIST))),
        );
        if read.is_err() {
            stop(&mut child);
        }
        let done = child.wait_with_output().map_err(|error| failed(&self.address, error))?;
        let wanted = read?;
        if !done.status.success() {
            let why = String::from_utf8_lossy(&done.stderr);
            return Err(failed(&self.address, why.trim()));
        }
        Ok(wanted)
    }

    /// Reads the list of a directory, and refuses what no package can have.
    fn entries(&self, list: impl BufRead) -> Outcome<Vec<(String, String)>> {
        let refuse = |text: String| Err(Diagnostic::error("refused-content", text));
        let mut wanted: Vec<(String, String)> = Vec::new();
        let (content, mut total) = (Content::default(), 0_u64);
        for (count, line) in list.split(0).enumerate() {
            let line = line.map_err(|error| failed(&self.address, error))?;
            if count >= MOST_ENTRIES || wanted.len() > MOST_FILES {
                return refuse(format!("a package can have at most {MOST_FILES} files"));
            }
            let odd = || Diagnostic::error("refused-content", "a name in a repository is not text");
            let line = std::str::from_utf8(&line).map_err(|_| odd())?;
            let (about, path) = line.split_once('\t').ok_or_else(odd)?;
            let about: Vec<&str> = about.split_ascii_whitespace().collect();
            let [mode, kind, object, size] = about[..] else { return Err(odd()) };
            let size = size.parse::<u64>().unwrap_or(0);
            if !content.admits(path, size)? || kind == "tree" {
                continue;
            }
            if kind != "blob" || !mode.starts_with("100") {
                let text = format!("`{path}` is a link or another repository");
                return Err(Diagnostic::error("refused-content", text)
                    .help("packages can have only files and directories"));
            }
            total += size;
            if total > MOST_BYTES {
                let most = MOST_BYTES >> 20;
                return refuse(format!("a package can have at most {most} MiB in its files"));
            }
            wanted.push((object.to_owned(), path.to_owned()));
        }
        Ok(wanted)
    }

    /// Reads objects, each for a path.
    fn objects(&self, wanted: Vec<(String, String)>) -> Outcome<Vec<(String, Vec<u8>)>> {
        read_objects(self.command(false), wanted).map_err(|error| failed(&self.address, error))
    }
}

/// Reads objects, each for a path, with a command that knows the repository.
pub(crate) fn read_objects(
    mut command: Command,
    wanted: Vec<(String, String)>,
) -> std::io::Result<Vec<(String, Vec<u8>)>> {
    let mut child = command
        .args(["cat-file", "--batch"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()?;
    let (input, output) = (child.stdin.take(), child.stdout.take());
    let names: String = wanted.iter().flat_map(|(object, _)| [object, "\n"]).collect();
    // Git answers while it reads, so both must happen at the same time.
    let ask = std::thread::spawn(move || {
        input.map_or(Ok(()), |mut input| input.write_all(names.as_bytes()))
    });
    let read = || -> std::io::Result<Vec<(String, Vec<u8>)>> {
        let mut output = BufReader::new(output.ok_or(std::io::ErrorKind::BrokenPipe)?);
        let mut found = Vec::new();
        for (_, path) in wanted {
            let mut line = String::new();
            output.read_line(&mut line)?;
            let size = line.split_ascii_whitespace().nth(2).and_then(|s| s.parse().ok());
            let size: usize = size.ok_or(std::io::ErrorKind::InvalidData)?;
            let mut bytes = vec![0; size];
            output.read_exact(&mut bytes)?;
            output.read_exact(&mut [0])?;
            found.push((path, bytes));
        }
        Ok(found)
    };
    let found = read();
    let _ = ask.join();
    if found.is_err() {
        stop(&mut child);
    }
    child.wait()?;
    found
}
