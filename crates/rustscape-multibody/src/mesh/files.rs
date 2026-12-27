//! Opening files that others name.

use std::fs::File;
use std::io::Read;
use std::path::{Component, Path, PathBuf};

use rustscape_ir::Diagnostic;

/// The most bytes of one file.
pub(super) const LARGEST: u64 = 100 << 20;

pub(super) fn unreadable(path: &Path, why: impl std::fmt::Display) -> Diagnostic {
    let text = format!("cannot read `{}`: {why}", path.display());
    Diagnostic::error("unreadable-file", text)
}

/// The content of a file that has an end.
pub(super) fn read(path: &Path) -> Result<Vec<u8>, Diagnostic> {
    // Opening a pipe could wait for ever.
    let is_file = path.metadata().map_err(|error| unreadable(path, error))?.is_file();
    if !is_file {
        return Err(unreadable(path, "it is no file"));
    }
    let mut bytes = Vec::new();
    let read = File::open(path).and_then(|file| file.take(LARGEST + 1).read_to_end(&mut bytes));
    let size = read.map_err(|error| unreadable(path, error))?;
    if size as u64 > LARGEST {
        return Err(unreadable(path, "it has more than 100 MiB"));
    }
    Ok(bytes)
}

fn refused(name: &str, why: &str) -> Diagnostic {
    let text = format!("the file `{name}` is not read, because {why}");
    Diagnostic::error("unreadable-file", text)
}

/// Whether a name can be the path of a file from the folder of another.
pub(super) fn check_name(name: &str) -> Result<(), Diagnostic> {
    if name.contains("://") || name.contains('\0') || name.contains('\\') {
        return Err(refused(name, "this is no relative path with `/`"));
    }
    let is_plain = |part: Component| {
        matches!(part, Component::Normal(_) | Component::CurDir | Component::ParentDir)
    };
    if name.is_empty() || !Path::new(name).components().all(is_plain) {
        return Err(refused(name, "its path must be relative"));
    }
    Ok(())
}

/// The path of a file that another file names, relative to `from`. It must be
/// in a folder, also after all links have been followed.
pub(crate) fn within(folder: &Path, from: &Path, name: &str) -> Result<PathBuf, Diagnostic> {
    check_name(name)?;
    let own = Path::new(name);
    let refused = |why: &str| Err(refused(name, why));
    let path = from.join(own);
    let outside = format!("it is not in the folder `{}`", folder.display());
    // First without looking for the file, so that messages do not tell which
    // files exist elsewhere.
    let mut depth = 0_usize;
    // Both can be written in different ways.
    let real = folder.canonicalize().map_err(|error| unreadable(folder, error))?;
    let start = from.canonicalize().unwrap_or_else(|_| from.to_owned());
    let inner = start.strip_prefix(&real).unwrap_or(Path::new("")).join(own);
    for part in inner.components() {
        match part {
            Component::Normal(_) => depth += 1,
            Component::ParentDir if depth == 0 => return refused(&outside),
            Component::ParentDir => depth -= 1,
            _ => {}
        }
    }
    let file = path.canonicalize().map_err(|error| unreadable(&path, error))?;
    if !file.starts_with(&real) {
        return refused(&outside);
    }
    Ok(file)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A model can name its folder in another way than a path without links.
    #[test]
    fn folders_can_be_written_in_two_ways() {
        let root = std::env::temp_dir().join(format!("rustscape-within-{}", std::process::id()));
        for folder in ["inside", "beside"] {
            std::fs::create_dir_all(root.join(folder)).unwrap();
        }
        std::fs::write(root.join("beside/b.bin"), "b").unwrap();
        let folder = root.join("inside/..");
        let from = root.join("inside").canonicalize().unwrap();
        let found = within(&folder, &from, "../beside/b.bin");
        let outside = within(&folder, &from, "../../b.bin").unwrap_err();
        std::fs::remove_dir_all(&root).unwrap();
        assert!(found.unwrap().ends_with("beside/b.bin"));
        assert!(outside.message.contains("not in the folder"), "{outside}");
    }
}
