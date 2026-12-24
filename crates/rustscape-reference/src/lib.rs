//! Reference pages of the built-in library.
//!
//! Every page is made from the library itself: the descriptions, assumptions
//! and equations in the comments of a component, its ports and parameters with
//! those it inherits, and an example that uses it. What a public component
//! lacks is reported, so that no part of the library stays unexplained.
//!
//! The source has three places below the library directory: `foundation` with
//! the components, `examples` with whole models, and `about` with an
//! introduction for each page.

mod examples;
mod library;
mod page;
mod part;

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

pub use examples::{Example, Expectation};
use library::{Library, read};

/// The directory of the pages, below that of the repository.
pub const PAGES: &str = "docs/library";

/// The directory of the library, below that of the repository.
pub const LIBRARY: &str = "crates/rustscape-lang/library";

/// The pages and what the library lacks.
#[derive(Debug, Clone, Default)]
pub struct Reference {
    /// The text of each page by its file name.
    pub pages: BTreeMap<String, String>,
    /// What is missing, as one line for each part of the library.
    pub missing: Vec<String>,
}

/// Makes the pages for a library.
///
/// # Errors
///
/// Says which file cannot be read or has syntax errors.
pub fn reference(library: &Path) -> Result<Reference, String> {
    let parts = Library::read(library)?;
    let examples = examples(library)?;
    let mut reference = Reference::default();
    let mut areas: BTreeMap<String, Vec<part::Part>> = BTreeMap::new();
    for name in parts.public() {
        let part = parts.part(name)?;
        areas.entry(part.area().to_owned()).or_default().push(part);
    }
    let mut index = Vec::new();
    for (area, parts) in &areas {
        let about = library.join("about").join(format!("{area}.md"));
        let about = if about.is_file() {
            read(&about)?
        } else {
            reference.missing.push(format!("{area}: no introduction in about/{area}.md"));
            format!("# {area}\n")
        };
        for part in parts {
            let mut missing = part.missing.clone();
            if part.is_component() && page::example_of(part, &examples).is_none() {
                missing.push("no example".to_owned());
            }
            if !missing.is_empty() {
                reference.missing.push(format!("{}: {}", part.name, missing.join(", ")));
            }
        }
        index.push(page::Entry { area, about: about.clone(), parts });
        reference.pages.insert(format!("{area}.md"), page::write(&about, parts, &examples));
    }
    reference.pages.insert("README.md".to_owned(), page::contents(&index));
    Ok(reference)
}

/// All examples of a library, in the order of their paths.
///
/// # Errors
///
/// Says which file cannot be read or is not an example.
pub fn examples(library: &Path) -> Result<Vec<Example>, String> {
    let names = Library::read(library)?;
    let root = library.join("examples");
    let mut examples = Vec::new();
    for path in library::files(&root, "scape")? {
        examples.push(Example::read(&root, &path, &names)?);
    }
    Ok(examples)
}

/// Compares the pages in a repository with its library. Returns one line for
/// everything that is missing or out of date.
///
/// # Errors
///
/// Says which file cannot be read or has syntax errors.
pub fn check(repository: &Path) -> Result<Vec<String>, String> {
    let reference = reference(&repository.join(LIBRARY))?;
    let directory = repository.join(PAGES);
    let mut problems = reference.missing;
    for (name, text) in &reference.pages {
        let path = directory.join(name);
        let same = path.is_file() && read(&path)? == *text;
        if !same {
            problems.push(format!("{PAGES}/{name} is out of date"));
        }
    }
    for path in left_over(&directory, &reference.pages)? {
        problems.push(format!("{} belongs to no part of the library", path.display()));
    }
    Ok(problems)
}

fn left_over(directory: &Path, pages: &BTreeMap<String, String>) -> Result<Vec<PathBuf>, String> {
    let mut found = library::files(directory, "md")?;
    found.retain(|path| {
        let name = path.strip_prefix(directory).ok().and_then(Path::to_str);
        name.is_none_or(|name| !pages.contains_key(name))
    });
    Ok(found)
}

/// Writes the pages of a repository. Returns what the library lacks.
///
/// # Errors
///
/// Says which file cannot be read or written.
pub fn update(repository: &Path) -> Result<Vec<String>, String> {
    let reference = reference(&repository.join(LIBRARY))?;
    let directory = repository.join(PAGES);
    let failed = |path: &Path, error| format!("cannot write {}: {error}", path.display());
    std::fs::create_dir_all(&directory).map_err(|error| failed(&directory, error))?;
    for (name, text) in &reference.pages {
        let path = directory.join(name);
        std::fs::write(&path, text).map_err(|error| failed(&path, error))?;
    }
    Ok(reference.missing)
}
