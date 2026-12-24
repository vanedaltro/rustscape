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
use crate::content::{Content, MOST_BYTES, digest};
use crate::source::{Location, below};

/// Settings of a caller that would lead Git to another repository.
const FOREIGN: [&str; 7] = [
    "GIT_DIR",
    "GIT_WORK_TREE",
    "GIT_INDEX_FILE",
    "GIT_OBJECT_DIRECTORY",
    "GIT_ALTERNATE_OBJECT_DIRECTORIES",
    "GIT_COMMON_DIR",
    "GIT_NAMESPACE",
];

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

    fn command(&self, network: bool) -> Command {
        let mut command = Command::new("git");
        for name in FOREIGN {
            command.env_remove(name);
        }
        command
            .env("GIT_TERMINAL_PROMPT", "0")
            .env("GIT_ALLOW_PROTOCOL", if network { "file:https:ssh" } else { "file" })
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
            self.run(false, &["init", "--quiet", "--bare", "--template="])?;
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
        let list = self.run(false, &["ls-tree", "-r", "-z", "-l", "--full-tree", &place])?;
        let mut wanted: Vec<(String, String)> = Vec::new();
        let (mut content, mut total) = (Content::default(), 0_u64);
        for line in list.split(|byte| *byte == 0).filter(|line| !line.is_empty()) {
            let odd = || Diagnostic::error("refused-content", "a name in a repository is not text");
            let line = std::str::from_utf8(line).map_err(|_| odd())?;
            let (about, path) = line.split_once('\t').ok_or_else(odd)?;
            let about: Vec<&str> = about.split_ascii_whitespace().collect();
            let [mode, kind, object, size] = about[..] else { return Err(odd()) };
            let size = size.parse::<u64>().unwrap_or(0);
            if !content.admits(path, size)? {
                continue;
            }
            if kind != "blob" || !mode.starts_with("100") {
                let text = format!("`{path}` is a link or another repository");
                return Err(Diagnostic::error("refused-content", text)
                    .help("packages can have only files and directories"));
            }
            total += size;
            wanted.push((object.to_owned(), path.to_owned()));
        }
        if total > MOST_BYTES {
            let text = format!("a package can have at most {} MiB in its files", MOST_BYTES >> 20);
            return Err(Diagnostic::error("refused-content", text));
        }
        for (path, bytes) in self.objects(wanted)? {
            content.add(&path, bytes)?;
        }
        content.checked()
    }

    /// Reads objects, each for a path.
    fn objects(&self, wanted: Vec<(String, String)>) -> Outcome<Vec<(String, Vec<u8>)>> {
        let bad = |error: std::io::Error| failed(&self.address, error);
        let mut child = self
            .command(false)
            .args(["cat-file", "--batch"])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .map_err(bad)?;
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
            let _ = child.kill();
        }
        child.wait().map_err(bad)?;
        found.map_err(bad)
    }
}
