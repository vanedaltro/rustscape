//! The files of the library.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use rustscape::language::syntax::ast::{Definition, File};
use rustscape::language::syntax::{Parse, Profile, parse};

use crate::part::{Part, is_hidden};

pub fn read(path: &Path) -> Result<String, String> {
    let text = std::fs::read_to_string(path);
    // Git may have changed the line ends on Windows.
    text.map(|text| text.replace("\r\n", "\n"))
        .map_err(|error| format!("cannot read {}: {error}", path.display()))
}

/// All files below a directory with an extension, sorted.
pub fn files(directory: &Path, extension: &str) -> Result<Vec<PathBuf>, String> {
    let mut found = Vec::new();
    let mut pending = vec![directory.to_owned()];
    while let Some(directory) = pending.pop() {
        if !directory.is_dir() {
            continue;
        }
        let failed = |error| format!("cannot read {}: {error}", directory.display());
        for entry in std::fs::read_dir(&directory).map_err(failed)? {
            let path = entry.map_err(failed)?.path();
            if path.is_dir() {
                pending.push(path);
            } else if path.extension().is_some_and(|found| found == extension) {
                found.push(path);
            }
        }
    }
    found.sort();
    Ok(found)
}

/// The names in a path below a directory, without the extension of the file.
pub fn names(root: &Path, path: &Path) -> Vec<String> {
    let path = path.strip_prefix(root).unwrap_or(path).with_extension("");
    path.iter().map(|name| name.to_string_lossy().into_owned()).collect()
}

/// Parses a file, or says what is wrong with it.
pub fn parsed(path: &Path) -> Result<(Parse, File), String> {
    let parse = parse(&path.to_string_lossy(), &read(path)?, Profile::Native);
    if let Some(error) = parse.diagnostics().first() {
        return Err(error.to_string());
    }
    let file = parse.ast();
    Ok((parse, file))
}

/// Every definition in the library by its full name.
pub struct Library(BTreeMap<String, (Parse, File)>);

impl Library {
    pub fn read(root: &Path) -> Result<Self, String> {
        let mut found = BTreeMap::new();
        for path in files(&root.join("foundation"), "scape")? {
            found.insert(names(root, &path).join("."), parsed(&path)?);
        }
        Ok(Self(found))
    }

    pub fn get(&self, name: &str) -> Option<&(Parse, File)> {
        self.0.get(name)
    }

    /// Whether there is something with this name.
    pub fn contains(&self, name: &str) -> bool {
        self.0.contains_key(name)
    }

    /// The names of the components and domains that others may use.
    pub fn public(&self) -> impl Iterator<Item = &str> {
        let public = |(_, file): &&(Parse, File)| match &file.definition {
            Some(Definition::Component(component)) => !is_hidden(&component.attributes),
            Some(Definition::Domain(_)) => true,
            // Functions and lists of choices are explained where they are used.
            _ => false,
        };
        self.0.iter().filter(move |(_, file)| public(file)).map(|(name, _)| name.as_str())
    }

    pub fn part(&self, name: &str) -> Result<Part, String> {
        Part::new(self, name)
    }
}
