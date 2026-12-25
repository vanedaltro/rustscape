//! Opening files that others name.

use std::fs::File;
use std::io::Read;
use std::path::{Component, Path, PathBuf};

use rustscape_ir::Diagnostic;

/// The most bytes of one file.
pub(super) const LARGEST: u64 = 100 << 20;

fn unreadable(path: &Path, why: impl std::fmt::Display) -> Diagnostic {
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

/// The path of a file that another file names, relative to `from`. It must be
/// in a folder, also after all links have been followed.
pub(crate) fn within(folder: &Path, from: &Path, name: &str) -> Result<PathBuf, Diagnostic> {
    let own = Path::new(name);
    let refused = |why: &str| {
        let text = format!("the file `{name}` is not read, because {why}");
        Err(Diagnostic::error("unreadable-file", text))
    };
    if name.contains("://") || name.contains('\0') || name.contains('\\') {
        return refused("this is no relative path with `/`");
    }
    let is_plain = |part: Component| {
        matches!(part, Component::Normal(_) | Component::CurDir | Component::ParentDir)
    };
    if name.is_empty() || !own.components().all(is_plain) {
        return refused("its path must be relative");
    }
    let path = from.join(own);
    let outside = format!("it is not in the folder `{}`", folder.display());
    // First without looking at the disk, so that messages do not tell which
    // files exist elsewhere.
    let mut depth = 0_usize;
    let inner = from.strip_prefix(folder).unwrap_or(Path::new("")).join(own);
    for part in inner.components() {
        match part {
            Component::Normal(_) => depth += 1,
            Component::ParentDir if depth == 0 => return refused(&outside),
            Component::ParentDir => depth -= 1,
            _ => {}
        }
    }
    let real = folder.canonicalize().map_err(|error| unreadable(folder, error))?;
    let file = path.canonicalize().map_err(|error| unreadable(&path, error))?;
    if !file.starts_with(&real) {
        return refused(&outside);
    }
    Ok(file)
}
