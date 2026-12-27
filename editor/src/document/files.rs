//! The own files of a model, and where somebody is in it.
//!
//! The text editor shows one file at a time and has one history. So going to
//! another file is a step of that history too, and undo leads back through it.
//! [`Jump`] remembers what the text alone does not say.

use serde::{Deserialize, Serialize};

use super::{Shapes, path_of};

/// The path of a text that does not say what it defines.
const UNNAMED: &str = "model.scape";

/// A file of the model.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct File {
    /// Its path, which has the name of what is defined in it.
    pub path: String,
    pub text: String,
}

impl File {
    /// A file with the path that belongs to its text.
    pub fn new(text: impl Into<String>) -> Self {
        let text = text.into();
        Self { path: path_of(&text).unwrap_or_else(|| UNNAMED.to_owned()), text }
    }

    /// The full name of what it defines, with the folders that it is in.
    pub fn name(&self) -> String {
        name(&self.path)
    }

    /// The path that it has with another text. Its folder stays the same.
    pub fn path_with(&self, text: &str) -> Option<String> {
        let folder = self.path.rfind('/').map_or("", |at| &self.path[..=at]);
        path_of(text).map(|own| format!("{folder}{own}"))
    }
}

/// The name that a path gives to what is defined there. Folders can begin with
/// `+`, which is no part of it.
pub fn name(path: &str) -> String {
    let stem = path.strip_suffix(".scape").unwrap_or(path);
    let parts: Vec<&str> = stem.split('/').map(|own| own.trim_start_matches('+')).collect();
    parts.join(".")
}

/// A component below the one that runs.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Level {
    /// Its full name.
    pub component: String,
    /// The part of the level above through which somebody came here, if this is
    /// known.
    pub part: Option<String>,
}

/// Where somebody is, with all files.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Stand {
    /// The first one is the model that runs. There is at least one.
    pub files: Vec<File>,
    /// The one in the text editor.
    pub open: usize,
    /// The way from the model to what the diagram shows.
    pub levels: Vec<Level>,
    /// The CAD files of the model.
    pub shapes: Shapes,
}

impl Stand {
    pub fn text(&self) -> &str {
        &self.files[self.open].text
    }
}

/// The number of the file that defines a component.
pub fn defining(files: &[File], component: &str) -> Option<usize> {
    files.iter().position(|own| own.name() == component)
}

/// The number of the innermost own file on a way.
pub fn innermost(files: &[File], levels: &[Level]) -> usize {
    levels.iter().rev().find_map(|own| defining(files, &own.component)).unwrap_or(0)
}

/// Two files with the same name, of which the engine could not say which one is
/// meant.
pub fn twice(files: &[File]) -> Option<String> {
    let names: Vec<String> = files.iter().map(File::name).collect();
    let found = names.iter().enumerate().find(|(at, own)| names[..*at].contains(own));
    found.map(|own| own.1.clone())
}

/// A way from one file to another, or from one model to another.
#[derive(Debug)]
pub struct Jump {
    pub before: Stand,
    pub after: Stand,
}

/// All jumps with those that were taken back behind `done`.
#[derive(Debug, Default)]
pub struct Jumps {
    all: Vec<Jump>,
    done: usize,
}

impl Jumps {
    pub fn add(&mut self, before: Stand, after: Stand) {
        self.all.truncate(self.done);
        self.all.push(Jump { before, after });
        self.done += 1;
    }

    /// The model that is open has other CAD files now, although no text changed.
    pub fn have(&mut self, shapes: &Shapes) {
        if let Some(own) = self.done.checked_sub(1).and_then(|own| self.all.get_mut(own)) {
            own.after.shapes.clone_from(shapes);
        }
        if let Some(own) = self.all.get_mut(self.done) {
            own.before.shapes.clone_from(shapes);
        }
    }

    /// Where somebody is after undo or redo has made `new` of the text `old`, if
    /// that was a jump.
    pub fn crossed(&mut self, old: &str, new: &str) -> Option<Stand> {
        let is_way = |from: &Stand, to: &Stand| from.text() == old && to.text() == new;
        if let Some(last) = self.done.checked_sub(1)
            && is_way(&self.all[last].after, &self.all[last].before)
        {
            self.done = last;
            return Some(self.all[last].before.clone());
        }
        let next = self.all.get(self.done).filter(|own| is_way(&own.before, &own.after))?;
        self.done += 1;
        Some(next.after.clone())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn files_are_named_by_what_they_define() {
        let files = [File::new("component a\nend\n"), File::new("mechanism b\nend\n")];
        assert_eq!((&*files[1].name(), &*files[1].path), ("b", "b.scape"));
        let packed = File { path: "+shop/x.scape".to_owned(), text: String::new() };
        assert_eq!(packed.name(), "shop.x");
        assert_eq!(packed.path_with(&files[0].text).as_deref(), Some("+shop/a.scape"));
        assert_eq!(File::new("nothing").path, UNNAMED);
        let level = |name: &str| Level { component: name.to_owned(), part: None };
        assert_eq!(innermost(&files, &[level("b"), level("foundation.x")]), 1);
        assert_eq!(innermost(&files, &[level("foundation.x")]), 0);
        assert_eq!(twice(&files), None);
        assert_eq!(twice(&[files[0].clone(), files[0].clone()]).as_deref(), Some("a"));
    }

    #[test]
    fn jumps_are_crossed_in_both_directions() {
        let files = vec![File::new("component a\nend\n"), File::new("component b\nend\n")];
        let stand = |open| Stand {
            files: files.clone(),
            open,
            levels: Vec::new(),
            shapes: Shapes::default(),
        };
        let (a, b) = (&*files[0].text, &*files[1].text);
        let mut jumps = Jumps::default();
        assert_eq!(jumps.crossed(a, b), None);
        jumps.add(stand(0), stand(1));
        jumps.add(stand(1), stand(0));
        let mut cross = |old, new| jumps.crossed(old, new).map(|own| own.open);
        assert_eq!(cross(b, a), None, "this is the other way");
        assert_eq!([cross(a, b), cross(b, a)], [Some(1), Some(0)]);
        assert_eq!(cross(b, a), None);
        assert_eq!([cross(a, b), cross(b, a)], [Some(1), Some(0)]);
        jumps.crossed(a, b);
        jumps.add(stand(1), stand(0));
        assert_eq!(jumps.all.len(), 2);
    }
}
