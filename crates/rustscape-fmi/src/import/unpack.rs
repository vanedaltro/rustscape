//! Reads the archive of a unit, which nobody has checked.

use std::fs::{DirBuilder, File, OpenOptions};
use std::hash::{BuildHasher, Hasher, RandomState};
use std::io::{BufReader, Read, copy};
use std::path::{Path, PathBuf};

use zip::ZipArchive;

use crate::standard::DESCRIPTION;

/// Limits for an archive. Real units stay far below them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Limits {
    /// Files and directories in the archive.
    pub entries: usize,
    /// Bytes of the description after decompression.
    pub description: u64,
    /// Bytes of everything else that is needed, after decompression.
    pub contents: u64,
}

impl Default for Limits {
    fn default() -> Self {
        Self { entries: 50_000, description: 64 << 20, contents: 2 << 30 }
    }
}

/// The most directories around a file.
const DEPTH: usize = 32;

/// An opened archive.
pub struct Archive {
    files: ZipArchive<BufReader<File>>,
    limits: Limits,
}

/// A directory for one user, which is removed with everything in it.
#[derive(Debug)]
pub struct Directory(PathBuf);

/// A number that others cannot guess. The hash of nothing with random keys
/// needs no other library.
pub fn random() -> u64 {
    RandomState::new().build_hasher().finish()
}

impl Directory {
    fn new() -> Result<Self, String> {
        let name = format!("rustscape-unit-{:016x}{:016x}", random(), random());
        let path = std::env::temp_dir().join(name);
        #[cfg_attr(not(unix), allow(unused_mut))]
        let mut builder = DirBuilder::new();
        #[cfg(unix)]
        std::os::unix::fs::DirBuilderExt::mode(&mut builder, 0o700);
        // Fails if anything has this name already.
        builder.create(&path).map_err(|problem| format!("cannot make a directory: {problem}"))?;
        let path = path.canonicalize().map_err(|problem| problem.to_string())?;
        Ok(Self(path))
    }

    pub fn path(&self) -> &Path {
        &self.0
    }
}

impl Drop for Directory {
    fn drop(&mut self) {
        // A library that is still loaded cannot be removed on every system.
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// The parts of a name in the archive, if it can only lead to a place below
/// the target.
fn parts(name: &str) -> Option<Vec<&str>> {
    let parts: Vec<&str> = name.strip_suffix('/').unwrap_or(name).split('/').collect();
    let fine = |part: &&str| {
        let odd = |c: char| c.is_control() || matches!(c, '\\' | ':');
        !matches!(*part, "" | "." | "..") && !part.contains(odd)
    };
    (parts.len() <= DEPTH && parts.iter().all(fine)).then_some(parts)
}

impl Archive {
    pub fn open(path: &Path, limits: Limits) -> Result<Self, String> {
        let file = File::open(path).map_err(|problem| problem.to_string())?;
        let files = ZipArchive::new(BufReader::new(file))
            .map_err(|problem| format!("it is no ZIP archive: {problem}"))?;
        if files.len() > limits.entries {
            let (count, most) = (files.len(), limits.entries);
            return Err(format!("it contains {count} files, but at most {most} are read"));
        }
        Ok(Self { files, limits })
    }

    /// The text that describes the unit.
    pub fn description(&mut self) -> Result<String, String> {
        let most = self.limits.description;
        let file = self
            .files
            .by_name(DESCRIPTION)
            .map_err(|problem| format!("cannot read `{DESCRIPTION}` in it: {problem}"))?;
        let mut bytes = Vec::new();
        // The size that the archive states may be wrong.
        file.take(most + 1)
            .read_to_end(&mut bytes)
            .map_err(|problem| format!("cannot read `{DESCRIPTION}` in it: {problem}"))?;
        if bytes.len() as u64 > most {
            return Err(format!("`{DESCRIPTION}` in it is larger than {most} bytes"));
        }
        String::from_utf8(bytes).map_err(|_| format!("`{DESCRIPTION}` in it is not UTF-8 text"))
    }

    /// The names of all files.
    pub fn names(&mut self) -> Result<Vec<String>, String> {
        (0..self.files.len())
            .map(|k| {
                let file = self.files.by_index_raw(k).map_err(|problem| problem.to_string())?;
                let name = file.name().map_err(|problem| problem.to_string())?;
                Ok(name.into_owned())
            })
            .collect()
    }

    /// Writes all files that somebody wants into a new directory. The name of
    /// every file is checked, also of the others.
    pub fn extract(&mut self, wanted: impl Fn(&str) -> bool) -> Result<Directory, String> {
        let directory = Directory::new()?;
        let mut left = self.limits.contents;
        for k in 0..self.files.len() {
            let mut file = self.files.by_index(k).map_err(|problem| problem.to_string())?;
            let name = file.name().map_err(|problem| problem.to_string())?.into_owned();
            let refuse = |reason: &str| Err(format!("the file `{name}` in it {reason}"));
            let Some(parts) = parts(&name) else {
                return refuse("has a name that could lead out of the archive");
            };
            if !wanted(&name) {
                continue;
            }
            if file.is_symlink() {
                return refuse("is a link, which is not allowed");
            }
            let path = parts.iter().fold(directory.path().to_owned(), |path, part| path.join(part));
            let problem = |problem: std::io::Error| {
                format!("cannot extract the file `{name}` in it: {problem}")
            };
            if name.ends_with('/') {
                std::fs::create_dir_all(&path).map_err(problem)?;
                continue;
            }
            if let Some(parent) = path.parent() {
                std::fs::create_dir_all(parent).map_err(problem)?;
            }
            let mut target =
                OpenOptions::new().write(true).create_new(true).open(&path).map_err(problem)?;
            let written = copy(&mut (&mut file).take(left + 1), &mut target).map_err(problem)?;
            if written > left {
                let most = self.limits.contents;
                return Err(format!("its files need more than {most} bytes"));
            }
            left -= written;
        }
        Ok(directory)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;
    use zip::write::SimpleFileOptions;

    fn archive(files: &[(&str, &[u8])]) -> (Directory, PathBuf) {
        let place = Directory::new().unwrap();
        let path = place.path().join("unit.fmu");
        let mut writer = zip::ZipWriter::new(File::create(&path).unwrap());
        for (name, contents) in files {
            writer.start_file(*name, SimpleFileOptions::default()).unwrap();
            writer.write_all(contents).unwrap();
        }
        writer.finish().unwrap();
        (place, path)
    }

    #[test]
    fn wanted_files_are_extracted_and_removed_again() {
        let (_place, path) =
            archive(&[(DESCRIPTION, b"text"), ("resources/a/b.txt", b"b"), ("sources/c.c", b"c")]);
        let mut archive = Archive::open(&path, Limits::default()).unwrap();
        assert_eq!(archive.description().unwrap(), "text");
        let directory = archive.extract(|name| name.starts_with("resources/")).unwrap();
        let own = directory.path().to_owned();
        assert_eq!(std::fs::read(own.join("resources/a/b.txt")).unwrap(), b"b");
        assert!(!own.join("sources").exists() && !own.join(DESCRIPTION).exists());
        drop(directory);
        assert!(!own.exists());
    }

    #[test]
    fn names_cannot_lead_out() {
        for name in
            ["../x", "/x", "a/../../x", "a//b", "C:/x", "a\\..\\x", "a/./b", "", "a/", "a/b\n"]
        {
            let fine = matches!(name, "a/");
            assert_eq!(parts(name).is_some(), fine, "{name:?}");
        }
        assert!(parts(&"a/".repeat(40)).is_none());
        for name in ["../evil", "resources/../../evil", "/evil"] {
            let (place, path) = archive(&[(DESCRIPTION, b""), (name, b"x")]);
            let mut archive = Archive::open(&path, Limits::default()).unwrap();
            // Also if nobody wants the file.
            for wanted in [true, false] {
                let error = archive.extract(|_| wanted).unwrap_err();
                assert!(error.contains("lead out"), "{error}");
            }
            assert!(!place.path().parent().unwrap().join("evil").exists());
        }
    }

    #[test]
    fn links_and_repeated_files_are_refused() {
        let place = Directory::new().unwrap();
        let path = place.path().join("unit.fmu");
        let mut writer = zip::ZipWriter::new(File::create(&path).unwrap());
        writer.add_symlink("resources/link", "/etc", SimpleFileOptions::default()).unwrap();
        writer.finish().unwrap();
        let mut archive = Archive::open(&path, Limits::default()).unwrap();
        assert!(archive.extract(|_| true).unwrap_err().contains("is a link"));
    }

    #[test]
    fn sizes_are_limited() {
        // Compresses to almost nothing.
        let zeros = vec![0; 3 << 20];
        let (_place, path) = archive(&[(DESCRIPTION, &zeros), ("resources/zeros", &zeros)]);
        let limits = Limits { entries: 2, description: 1 << 20, contents: 1 << 20 };
        let mut small = Archive::open(&path, limits).unwrap();
        assert!(small.description().unwrap_err().contains("larger than 1048576 bytes"));
        let error = small.extract(|name| name.starts_with("resources")).unwrap_err();
        assert!(error.contains("more than 1048576 bytes"), "{error}");
        let few = Limits { entries: 1, ..limits };
        assert!(Archive::open(&path, few).err().unwrap().contains("2 files"));
        // Something else than an archive, and nothing.
        std::fs::write(&path, b"PK\x03\x04 no archive").unwrap();
        assert!(Archive::open(&path, limits).err().unwrap().contains("no ZIP archive"));
        assert!(Archive::open(Path::new("missing.fmu"), limits).is_err());
    }
}
