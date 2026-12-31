//! The own files of a model, and where somebody is in it.
//!
//! The text editor shows one file at a time and has one history. So going to
//! another file is a step of that history too, and undo leads back through it.
//! [`Jump`] remembers what the text alone does not say.

use serde::{Deserialize, Serialize};

use super::{Shapes, end, path_of};

/// The path of a text that does not say what it defines.
const UNNAMED: &str = "model.scape";

/// How the names of files with tests end.
pub const TESTS: &str = ".test.toml";

/// Whether a file has curves that tests compare with: those of `motor.test.toml` are in
/// the folder `motor.test`. Other tables are measurements.
pub fn is_stored(path: &str) -> bool {
    end(path) == "csv" && tests_of(path).is_some()
}

/// The path of the file with the tests that a stored curve belongs to.
fn tests_of(path: &str) -> Option<String> {
    let (folder, _) = path.rsplit_once('/')?;
    (end(folder) == "test").then(|| format!("{folder}.toml"))
}

/// Gives a file of a list this content, or takes it away. A stored curve comes only into
/// lists that have its tests.
fn put(files: &mut Vec<File>, open: &mut usize, path: &str, text: Option<&str>) {
    match (files.iter().position(|own| own.path == path), text) {
        (Some(at), Some(text)) => text.clone_into(&mut files[at].text),
        (Some(at), None) if at != *open => {
            files.remove(at);
            *open -= usize::from(at < *open);
        }
        (None, Some(text))
            if tests_of(path).is_some_and(|own| files.iter().any(|file| file.path == own)) =>
        {
            files.push(File { path: path.to_owned(), text: text.to_owned() });
        }
        _ => {}
    }
}

/// A file of the model, or one with tests of it.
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

    /// Whether the engine reads it as a part of the model. The others have tests.
    pub fn is_model(&self) -> bool {
        end(&self.path) == "scape"
    }

    /// Whether it says what is tested.
    pub fn has_tests(&self) -> bool {
        self.path.ends_with(TESTS)
    }

    /// The path that it has with another text. Its folder stays the same, and that of a
    /// file that is no model does not depend on its text.
    pub fn path_with(&self, text: &str) -> Option<String> {
        if !self.is_model() {
            return None;
        }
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
    /// See [`put`].
    pub fn put(&mut self, path: &str, text: Option<&str>) {
        put(&mut self.files, &mut self.open, path, text);
    }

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
    /// Whether it leads to another model.
    pub leaves: bool,
}

/// All jumps with those that were taken back behind `done`.
#[derive(Debug, Default)]
pub struct Jumps {
    all: Vec<Jump>,
    done: usize,
}

impl Jumps {
    pub fn add(&mut self, before: Stand, after: Stand, leaves: bool) {
        self.all.truncate(self.done);
        self.all.push(Jump { before, after, leaves });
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

    /// A file of the model that is open has another content now, or none, and no step of
    /// undo brings the old one back by the way.
    pub fn put(&mut self, path: &str, text: Option<&str>) {
        let (done, next) = self.all.split_at_mut(self.done);
        for own in done.iter_mut().rev() {
            own.after.put(path, text);
            if own.leaves {
                break;
            }
            own.before.put(path, text);
        }
        for own in next {
            own.before.put(path, text);
            if own.leaves {
                break;
            }
            own.after.put(path, text);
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
    fn stored_curves_stay_with_undo_until_another_model() {
        let file = |path: &str| File { path: path.to_owned(), text: path.to_owned() };
        let (tests, curve) = (file("tests/a.test.toml"), "tests/a.test/x.csv");
        assert!(
            tests.has_tests()
                && !tests.is_model()
                && tests.path_with("component b\nend\n").is_none()
        );
        assert!(is_stored(curve) && !is_stored("a.csv") && !is_stored("tests/a.csv"));
        let stand = |files: &[File], open| Stand {
            files: files.to_vec(),
            open,
            levels: Vec::new(),
            shapes: Shapes::default(),
        };
        let own = [file("a.scape"), tests];
        let mut jumps = Jumps::default();
        jumps.add(stand(&[file("old.scape"), file("tests/a.test.toml")], 0), stand(&own, 0), true);
        jumps.add(stand(&own, 0), stand(&own, 1), false);
        jumps.put(curve, Some("1"));
        let count = |jumps: &Jumps| -> Vec<usize> {
            jumps
                .all
                .iter()
                .flat_map(|own| [own.before.files.len(), own.after.files.len()])
                .collect()
        };
        assert_eq!(count(&jumps), [2, 3, 3, 3]);
        jumps.put(curve, None);
        assert_eq!(count(&jumps), [2, 2, 2, 2]);
        let mut open = 1;
        let mut files = vec![file(curve), file("tests/a.test.toml")];
        put(&mut files, &mut open, curve, None);
        assert_eq!((files.len(), open), (1, 0));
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
        jumps.add(stand(0), stand(1), false);
        jumps.add(stand(1), stand(0), false);
        let mut cross = |old, new| jumps.crossed(old, new).map(|own| own.open);
        assert_eq!(cross(b, a), None, "this is the other way");
        assert_eq!([cross(a, b), cross(b, a)], [Some(1), Some(0)]);
        assert_eq!(cross(b, a), None);
        assert_eq!([cross(a, b), cross(b, a)], [Some(1), Some(0)]);
        jumps.crossed(a, b);
        jumps.add(stand(1), stand(0), false);
        assert_eq!(jumps.all.len(), 2);
    }
}
