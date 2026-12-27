//! Files that a program has in memory.

use std::collections::BTreeMap;
use std::fmt;
use std::path::{Component, Path, PathBuf};
use std::sync::Arc;

use rustscape_ir::Diagnostic;

use super::files::{LARGEST, check_name, unreadable};

/// Files with their content, which texts name in place of files on a disk. A
/// page in a browser has no others.
///
/// Paths are written with `/` from the folder in which the project is.
#[derive(Clone, Default, PartialEq, Eq)]
pub struct Files(BTreeMap<String, Arc<[u8]>>);

impl fmt::Debug for Files {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_map().entries(self.0.iter().map(|(path, bytes)| (path, bytes.len()))).finish()
    }
}

impl Files {
    /// No files.
    #[must_use]
    pub const fn new() -> Self {
        Self(BTreeMap::new())
    }

    /// Adds a file, in place of an earlier one with this path.
    pub fn insert(&mut self, path: &str, bytes: impl Into<Arc<[u8]>>) {
        self.0.insert(path.to_owned(), bytes.into());
    }

    /// Takes a file out, and says whether it was there.
    pub fn remove(&mut self, path: &str) -> bool {
        self.0.remove(path).is_some()
    }

    /// The files with their paths, in alphabetical order.
    pub fn iter(&self) -> impl Iterator<Item = (&str, &Arc<[u8]>)> {
        self.0.iter().map(|(path, bytes)| (path.as_str(), bytes))
    }

    /// The content of a file.
    ///
    /// # Errors
    ///
    /// Fails if it is not there or has more than 100 MiB.
    pub fn read(&self, path: &Path) -> Result<Arc<[u8]>, Diagnostic> {
        let found = name(path).and_then(|path| self.0.get(&path));
        let found = found.ok_or_else(|| self.missing(path))?;
        if found.len() as u64 > LARGEST {
            return Err(unreadable(path, "it has more than 100 MiB"));
        }
        Ok(Arc::clone(found))
    }

    fn missing(&self, path: &Path) -> Diagnostic {
        let wanted = name(path).unwrap_or_else(|| path.display().to_string());
        let text = format!("the project has no file `{wanted}`");
        let near = self.0.keys().find(|own| {
            let last = |own: &str| own.rsplit('/').next().unwrap_or(own).to_lowercase();
            last(own) == last(&wanted)
        });
        let help = match near {
            Some(near) => format!("there is `{near}`; write its path just so"),
            None => "add the file to the project".into(),
        };
        Diagnostic::error("unreadable-file", text).help(help)
    }

    /// The path of a file that another one names, relative to `from`. As on a
    /// disk, it must be in a folder.
    pub(crate) fn within(folder: &Path, from: &Path, name: &str) -> Result<PathBuf, Diagnostic> {
        check_name(name)?;
        let outside = || {
            let text = format!(
                "the file `{name}` is not read, because it is not in the folder `{}`",
                folder.display()
            );
            Diagnostic::error("unreadable-file", text)
        };
        let folder = plain(folder).ok_or_else(outside)?;
        let path = plain(&from.join(name)).ok_or_else(outside)?;
        if path.starts_with(&folder) { Ok(path) } else { Err(outside()) }
    }
}

/// A path without `.` and `..`, if it does not leave the project.
fn plain(path: &Path) -> Option<PathBuf> {
    let mut own = PathBuf::new();
    for part in path.components() {
        match part {
            Component::CurDir => {}
            Component::ParentDir => {
                if !own.pop() {
                    return None;
                }
            }
            part => own.push(part),
        }
    }
    Some(own)
}

/// The path as texts write it. Windows puts other lines between its folders.
fn name(path: &Path) -> Option<String> {
    let path = path.to_str()?;
    Some(if cfg!(windows) { path.replace('\\', "/") } else { path.to_owned() })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_name_stays_in_the_folder_of_the_text() {
        let within = |folder: &str, from: &str, name: &str| {
            Files::within(Path::new(folder), Path::new(from), name)
        };
        assert_eq!(within(".", ".", "a.stl").unwrap(), Path::new("a.stl"));
        assert_eq!(within("robot", "robot", "./cad/a.stl").unwrap(), Path::new("robot/cad/a.stl"));
        assert_eq!(within("robot", "robot/cad", "../a.bin").unwrap(), Path::new("robot/a.bin"));
        for name in ["../a.stl", "cad/../../a.stl", "../robots/a.stl", "../../a.stl"] {
            let error = within("robot", "robot", name).unwrap_err();
            assert!(error.message.contains("not in the folder"), "{error}");
        }
        for name in ["", "/a.stl", "a\\b.stl", "https://a.example/a.stl", "a\0"] {
            assert!(within(".", ".", name).is_err(), "{name:?}");
        }
    }

    #[test]
    fn a_missing_file_is_told_with_a_similar_one() {
        let mut files = Files::new();
        files.insert("cad/Arm.STL", *b"solid");
        assert_eq!(&*files.read(Path::new("cad/Arm.STL")).unwrap(), b"solid");
        let error = files.read(Path::new("arm.stl")).unwrap_err();
        assert!(error.to_string().contains("no file `arm.stl`"), "{error}");
        assert!(error.help.as_ref().unwrap().contains("`cad/Arm.STL`"), "{error:?}");
        assert!(files.remove("cad/Arm.STL") && !files.remove("cad/Arm.STL"));
        assert!(files.read(Path::new("arm.stl")).unwrap_err().help.unwrap().contains("add"));
    }
}
