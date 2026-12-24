//! The files of a package.
//!
//! Content from a directory, an archive or a repository has the same form and
//! therefore the same checksum. Names that could lead out of the package or
//! that some systems cannot store are refused, and so are links. Hidden files
//! belong to tools and are left out.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;
use std::io::Read;
use std::path::Path;

use rustscape_ir::Diagnostic;
use sha2::{Digest, Sha256};

use crate::{LOCK, MANIFEST, Outcome};

/// The most files in a package.
pub(crate) const MOST_FILES: usize = 20_000;

/// The most bytes in the files of a package.
pub(crate) const MOST_BYTES: u64 = 256 << 20;

/// The deepest directory.
const DEEPEST: usize = 32;

/// The longest path and the longest name in it, in bytes. Usual systems cannot
/// store longer names.
const LONGEST_PATH: usize = 1024;
const LONGEST_NAME: usize = 255;

/// Names that Windows keeps for devices, besides `COM1` to `LPT9`.
const DEVICES: [&str; 4] = ["con", "prn", "aux", "nul"];

/// Endings of files with native code.
const NATIVE: [&str; 14] = [
    "so",
    "dylib",
    "dll",
    "a",
    "lib",
    "o",
    "obj",
    "exe",
    "wasm",
    "node",
    "pyd",
    "mexa64",
    "mexw64",
    "mexmaca64",
];

/// How files with native code begin.
const MAGIC: [&[u8]; 9] = [
    b"\x7fELF",
    b"MZ",
    b"!<arch>\n",
    b"\0asm",
    b"\xfe\xed\xfa\xce",
    b"\xfe\xed\xfa\xcf",
    b"\xce\xfa\xed\xfe",
    b"\xcf\xfa\xed\xfe",
    b"\xca\xfe\xba\xbe",
];

/// Files by their path, with `/` between its parts.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct Content {
    files: BTreeMap<String, Vec<u8>>,
    bytes: u64,
}

fn refuse(message: impl Into<String>) -> Diagnostic {
    Diagnostic::error("refused-content", message)
}

/// SHA-256 as hexadecimal digits.
pub(crate) fn digest(bytes: &[u8]) -> String {
    hexadecimal(&Sha256::digest(bytes))
}

fn hexadecimal(bytes: &[u8]) -> String {
    bytes.iter().fold(String::new(), |mut text, byte| {
        let _ = write!(text, "{byte:02x}");
        text
    })
}

/// Whether Windows keeps a name in small letters for a device.
fn is_device(name: &str) -> bool {
    let number = name.strip_prefix("com").or_else(|| name.strip_prefix("lpt"));
    DEVICES.contains(&name) || number.is_some_and(|n| matches!(n.as_bytes(), [b'1'..=b'9']))
}

/// The parts of a path in a package, or none for one that is left out.
fn parts(path: &str) -> Outcome<Option<Vec<&str>>> {
    if path.len() > LONGEST_PATH || path.split('/').any(|part| part.len() > LONGEST_NAME) {
        let start: String = path.chars().take(60).collect();
        let text = format!("the name of a file is too long: `{}...`", start.escape_debug());
        return Err(refuse(text).help(format!(
            "names can have {LONGEST_NAME} bytes, and with their directories {LONGEST_PATH}"
        )));
    }
    let shown = path.escape_debug();
    if path.starts_with('/') || path.contains(['\\', ':']) || path.contains(char::is_control) {
        return Err(refuse(format!("a file in a package cannot have the name `{shown}`")));
    }
    let parts: Vec<&str> = path.split('/').filter(|part| !matches!(*part, "" | ".")).collect();
    for part in &parts {
        let stem = part.split('.').next().unwrap_or_default().to_ascii_lowercase();
        let odd = part.contains(['*', '?', '"', '<', '>', '|'])
            || part.ends_with([' ', '.'])
            || is_device(&stem);
        if *part == ".." || odd && !part.starts_with('.') {
            return Err(refuse(format!("a file in a package cannot have the name `{shown}`")));
        }
    }
    if parts.len() > DEEPEST {
        return Err(refuse(format!("`{shown}` lies too deep; {DEEPEST} directories are allowed")));
    }
    let hidden = parts.iter().any(|part| part.starts_with('.'));
    Ok((!hidden && !parts.is_empty()).then_some(parts))
}

impl Content {
    /// Whether a file with this path and size would be part of the content.
    /// Fails if it is not allowed or the content becomes too large.
    pub fn admits(&self, path: &str, size: u64) -> Outcome<bool> {
        let Some(parts) = parts(path)? else { return Ok(false) };
        if parts == [LOCK] {
            // The choices of a package for its own development.
            return Ok(false);
        }
        if self.files.len() >= MOST_FILES {
            return Err(refuse(format!("a package can have at most {MOST_FILES} files")));
        }
        if self.bytes.saturating_add(size) > MOST_BYTES {
            let most = MOST_BYTES >> 20;
            return Err(refuse(format!("a package can have at most {most} MiB in its files")));
        }
        Ok(true)
    }

    /// Adds a file, unless it is hidden.
    pub fn add(&mut self, path: &str, bytes: Vec<u8>) -> Outcome<()> {
        let size = u64::try_from(bytes.len()).unwrap_or(u64::MAX);
        if !self.admits(path, size)? {
            return Ok(());
        }
        let name = parts(path)?.unwrap_or_default().join("/");
        self.bytes += size;
        if self.files.insert(name, bytes).is_some() {
            let shown = path.escape_debug();
            return Err(refuse(format!("the file `{shown}` occurs twice in a package")));
        }
        Ok(())
    }

    /// Checks what only the whole can tell: two names that are one on systems
    /// that ignore the case of letters, and a file that is a directory too.
    pub fn checked(self) -> Outcome<Self> {
        let mut seen: BTreeMap<String, (&str, bool)> = BTreeMap::new();
        for path in self.files.keys() {
            for (end, _) in path.match_indices('/').chain([(path.len(), "")]) {
                let own = &path[..end];
                let is_file = end == path.len();
                let same = seen.insert(own.to_lowercase(), (own, is_file));
                if same.is_some_and(|(other, was_file)| other != own || is_file || was_file) {
                    let text = format!("the name `{own}` occurs twice in a package");
                    return Err(refuse(text).help("capital and small letters count as the same"));
                }
            }
        }
        Ok(self)
    }

    /// Reads a directory.
    pub fn read_directory(root: &Path) -> Outcome<Self> {
        let mut content = Self::default();
        let mut pending = vec![String::new()];
        while let Some(directory) = pending.pop() {
            let path = root.join(&directory);
            let failed = |problem: std::io::Error| {
                Diagnostic::error(
                    "unreadable",
                    format!("cannot read `{}`: {problem}", path.display()),
                )
            };
            for entry in std::fs::read_dir(&path).map_err(failed)? {
                let entry = entry.map_err(failed)?;
                let name = entry.file_name();
                let Some(name) = name.to_str() else {
                    let shown = entry.path().display().to_string();
                    return Err(refuse(format!("the name `{shown}` is not valid text")));
                };
                if name.starts_with('.') {
                    continue;
                }
                let inner =
                    if directory.is_empty() { name.into() } else { format!("{directory}/{name}") };
                let kind = entry.file_type().map_err(failed)?;
                if kind.is_dir() {
                    parts(&inner)?;
                    pending.push(inner);
                } else if kind.is_file() {
                    let size = entry.metadata().map_err(failed)?.len();
                    if content.admits(&inner, size)? {
                        content.add(&inner, std::fs::read(entry.path()).map_err(failed)?)?;
                    }
                } else {
                    return Err(refuse(format!("`{inner}` is a link, which packages cannot have")));
                }
            }
        }
        content.checked()
    }

    /// Reads a tar archive. The package may lie in a single directory of it.
    pub fn read_tar(name: &str, reader: impl Read) -> Outcome<Self> {
        let failed = |problem: std::io::Error| {
            Diagnostic::error(
                "cannot-fetch",
                format!("the archive of `{name}` is damaged: {problem}"),
            )
        };
        // Directories, ends of blocks and hidden files count too.
        let limit = MOST_BYTES + 2048 * MOST_FILES as u64;
        let mut archive = tar::Archive::new(reader.take(limit));
        let mut content = Self::default();
        for (count, entry) in archive.entries().map_err(failed)?.enumerate() {
            if count > 2 * MOST_FILES {
                return Err(refuse(format!("a package can have at most {MOST_FILES} files")));
            }
            let mut entry = entry.map_err(failed)?;
            let path = entry.path_bytes().into_owned();
            let Ok(path) = String::from_utf8(path) else {
                return Err(refuse(format!("a name in the archive of `{name}` is not valid text")));
            };
            let kind = entry.header().entry_type();
            if kind.is_dir() || kind.is_pax_global_extensions() {
                continue;
            }
            if !kind.is_file() {
                let shown = path.escape_debug();
                let text = format!("`{shown}` in the archive of `{name}` is a link or device");
                return Err(refuse(text).help("packages can have only files and directories"));
            }
            if content.admits(&path, entry.size())? {
                let mut bytes = Vec::new();
                entry.read_to_end(&mut bytes).map_err(failed)?;
                if bytes.len() as u64 != entry.size() {
                    return Err(failed(std::io::ErrorKind::UnexpectedEof.into()));
                }
                content.add(&path, bytes)?;
            }
        }
        // What follows the last file has the checksum of a compressed archive.
        std::io::copy(&mut archive.into_inner(), &mut std::io::sink()).map_err(failed)?;
        content.without_wrapper().checked()
    }

    /// The content of the only directory, if there is nothing else and it has
    /// the manifest.
    fn without_wrapper(self) -> Self {
        let tops: BTreeSet<&str> =
            self.files.keys().filter_map(|path| path.split('/').next()).collect();
        let [top] = tops.into_iter().collect::<Vec<_>>()[..] else { return self };
        let top = format!("{top}/");
        if !self.files.contains_key(&format!("{top}{MANIFEST}")) {
            return self;
        }
        let strip = |(path, bytes): (String, Vec<u8>)| {
            path.strip_prefix(&top).map(|path| (path.to_owned(), bytes))
        };
        let lock = |(path, _): &(String, Vec<u8>)| path != LOCK;
        Self { files: self.files.into_iter().filter_map(strip).filter(lock).collect(), ..self }
    }

    pub fn get(&self, path: &str) -> Option<&[u8]> {
        self.files.get(path).map(Vec::as_slice)
    }

    /// The number of bytes in all files.
    pub fn size(&self) -> u64 {
        self.bytes
    }

    pub fn paths(&self) -> impl Iterator<Item = &str> {
        self.files.keys().map(String::as_str)
    }

    /// Depends on every name and every byte.
    pub fn checksum(&self) -> String {
        let mut hash = Sha256::new();
        hash.update(b"rustscape package 1\n");
        for (path, bytes) in &self.files {
            for part in [path.as_bytes(), bytes] {
                hash.update((part.len() as u64).to_le_bytes());
                hash.update(part);
            }
        }
        format!("sha256:{}", hexadecimal(&hash.finalize()))
    }

    /// The files with native code, by their names or by how they begin.
    pub fn native(&self) -> Vec<String> {
        let is_native = |(path, bytes): &(&String, &Vec<u8>)| {
            let ending = Path::new(path).extension().and_then(|ending| ending.to_str());
            // Such as `libvalve.so.1.2`.
            let versioned = path.rsplit('/').next().is_some_and(|name| name.contains(".so."));
            versioned
                || ending.is_some_and(|e| NATIVE.contains(&&*e.to_ascii_lowercase()))
                || MAGIC.iter().any(|magic| bytes.starts_with(magic))
        };
        self.files.iter().filter(is_native).map(|(path, _)| path.clone()).collect()
    }

    /// Writes the files below a new directory. None of them can be run.
    pub fn write(&self, root: &Path) -> std::io::Result<()> {
        std::fs::create_dir_all(root)?;
        for (path, bytes) in &self.files {
            let path = root.join(path);
            path.parent().map_or(Ok(()), std::fs::create_dir_all)?;
            std::fs::write(path, bytes)?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dangerous_names_are_refused() {
        for path in [
            "/etc/passwd",
            "../x",
            "a/../../x",
            "a\\b",
            "C:x",
            "a\nb",
            "nul",
            "a/AUX.scape",
            "a/COM1.txt",
            "lpt9",
            "a?",
            "a./b",
            "a/b ",
        ] {
            let error = Content::default().add(path, Vec::new()).unwrap_err();
            assert_eq!(error.code.as_deref(), Some("refused-content"), "{path:?}");
        }
        for fine in ["com", "com0", "com10", "a/lpt1x"] {
            assert!(Content::default().add(fine, Vec::new()).is_ok(), "{fine}");
        }
        for long in ["ä".repeat(128), "a/".repeat(20) + &"abcdefghi/".repeat(100_000)] {
            let error = Content::default().add(&long, Vec::new()).unwrap_err();
            assert!(error.message.contains("too long"), "{error}");
            assert!(error.message.len() < 300, "{}", error.message.len());
        }
        let deep = "a/".repeat(40) + "b";
        assert!(Content::default().add(&deep, Vec::new()).is_err());
        for hidden in [".git/config", "a/.b", LOCK] {
            let mut content = Content::default();
            content.add(hidden, vec![1]).unwrap();
            assert_eq!(content, Content::default(), "{hidden}");
        }
    }

    #[test]
    fn names_that_differ_in_case_only_are_refused() {
        let content = |paths: &[&str]| {
            let mut content = Content::default();
            for path in paths {
                content.add(path, Vec::new()).unwrap();
            }
            content.checked()
        };
        assert!(content(&["a/b", "a/c", "b/a"]).is_ok());
        for paths in [["a/B", "a/b"], ["A/b", "a/c"], ["a", "a/b"], ["A", "a/b"]] {
            assert!(content(&paths).is_err(), "{paths:?}");
        }
    }

    #[test]
    fn a_checksum_notices_every_change() {
        let content = |files: &[(&str, &str)]| {
            let mut content = Content::default();
            for (path, text) in files {
                content.add(path, text.as_bytes().to_vec()).unwrap();
            }
            content.checksum()
        };
        let own = content(&[("a", "bc"), ("d", "")]);
        assert_eq!(own, content(&[("d", ""), ("./a", "bc")]));
        for other in [
            content(&[("a", "bd"), ("d", "")]),
            content(&[("ab", "c"), ("d", "")]),
            content(&[("a", "bc")]),
            content(&[("a", ""), ("d", "bc")]),
        ] {
            assert_ne!(own, other);
        }
        // The published value for "abc" in FIPS 180-2.
        let abc = "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad";
        assert_eq!(digest(b"abc"), abc);
    }

    #[test]
    fn native_code_is_found_by_name_and_by_content() {
        let mut content = Content::default();
        for (path, bytes) in [
            ("lib/valve.dll", &b"x"[..]),
            ("lib/libvalve.so.1.2", b"x"),
            ("data/table.bin", b"\x7fELF\x02"),
            ("models/a/lib.scape", b"component lib\nend\n"),
        ] {
            content.add(path, bytes.to_vec()).unwrap();
        }
        assert_eq!(content.native(), ["data/table.bin", "lib/libvalve.so.1.2", "lib/valve.dll"]);
    }
}
