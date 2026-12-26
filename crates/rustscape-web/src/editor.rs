//! Answers for an editor of texts and diagrams.
//!
//! An editor asks after each change, so what the packages say is read only
//! once. Every request has the whole text; nothing depends on earlier ones
//! except the time it takes. Places are counted in bytes of UTF-8.

use std::collections::BTreeMap;
use std::sync::Arc;

use rustscape::Diagnostic;
use rustscape::diagram::{Action, Sheet};
use rustscape::documentation::Entry;
use rustscape::language::model::Project;
use rustscape::step::Vocabulary;
use rustscape_lsp::{Texts, place};
use serde_json::{Value, json};

use crate::reply;

/// The packages of a page: their files by name and path.
pub type Packages = BTreeMap<String, BTreeMap<String, String>>;

/// A text that an editor shows.
#[derive(Debug)]
pub struct Subject {
    /// Its path below the root of all names, such as `pumps/gear.scape`. A file
    /// of a package with this path gives way to it.
    pub path: String,
    pub text: String,
}

/// What was read for an earlier request.
#[derive(Debug, Default)]
pub struct Editor {
    texts: Option<Texts>,
    project: Option<Arc<Project>>,
    /// The path of the text that is in both.
    path: Option<String>,
    /// The last diagram, if nothing changed since.
    sheet: Option<Sheet>,
}

/// The file of a package with a path.
fn packed<'p>(packages: &'p Packages, path: &str) -> Option<&'p str> {
    packages.values().find_map(|files| files.get(path)).map(String::as_str)
}

impl Editor {
    /// Nothing was read yet.
    pub const fn new() -> Self {
        Self { texts: None, project: None, path: None, sheet: None }
    }

    /// Forgets everything, because the packages change.
    pub fn clear(&mut self) {
        *self = Self::new();
    }

    /// Forgets the last diagram if it belongs to another text than this one,
    /// which stands in its project in the place of a file.
    fn turn_to(&mut self, own: &Subject) {
        if self.path.as_ref() != Some(&own.path) {
            self.sheet = None;
        }
    }

    /// The help for texts, with the one that is shown.
    fn texts(&mut self, packages: &Packages, own: &Subject) -> &mut Texts {
        self.turn_to(own);
        let texts = self.texts.get_or_insert_with(|| {
            let mut texts = Texts::new();
            for (path, text) in packages.values().flatten() {
                texts.set(path, text);
            }
            texts
        });
        if let Some(old) = self.path.as_ref().filter(|old| **old != own.path) {
            match packed(packages, old) {
                Some(text) => drop(texts.set(old, text)),
                None => texts.remove(old),
            }
            // It belongs to the old path.
            self.project = None;
        }
        self.path = Some(own.path.clone());
        texts.set(&own.path, &own.text);
        texts
    }

    /// The project with the text that is shown.
    fn project(&mut self, packages: &Packages, own: &Subject) -> Arc<Project> {
        let same = self.path.as_ref() == Some(&own.path);
        let old = self.project.take().filter(|_| same);
        if !same && self.texts.is_some() {
            self.texts(packages, own);
        }
        self.path = Some(own.path.clone());
        let new = old.and_then(|old| Some(Arc::new(old.with_text(&own.path, &own.text)?)));
        let new = new.unwrap_or_else(|| Arc::new(project(packages, Some(own))));
        self.project = Some(Arc::clone(&new));
        new
    }

    /// Describes components of the library and the packages.
    pub fn catalogue(packages: &Packages, from: usize, count: usize) -> Value {
        // Without the text of the editor, which would replace a file.
        let project = project(packages, None);
        let names = Entry::names(&project);
        let some: Vec<&str> = names.iter().skip(from).take(count).map(String::as_str).collect();
        let entries: Vec<Value> =
            Entry::describe(&project, &some).iter().map(reply::entry).collect();
        json!({"ok": true, "total": names.len(), "components": entries})
    }

    /// Everything that is wrong with a text.
    pub fn messages(&mut self, packages: &Packages, own: &Subject) -> Value {
        let found = self.texts(packages, own).check(&own.path);
        json!({"ok": true, "messages": reply::placed(&found, |message| {
            place(&own.path, &own.text, message)
        })})
    }

    /// What can be written at a place.
    pub fn complete(&mut self, packages: &Packages, own: &Subject, at: usize) -> Value {
        let (word, items) = self.texts(packages, own).complete(&own.path, at);
        json!({"ok": true, "span": [word.start, word.end], "items": items})
    }

    /// What the name at a place is.
    pub fn describe(&mut self, packages: &Packages, own: &Subject, at: usize) -> Value {
        match self.texts(packages, own).describe(&own.path, at) {
            Some((span, text)) => json!({"ok": true, "span": [span.start, span.end], "text": text}),
            None => json!({"ok": true, "span": null, "text": null}),
        }
    }

    /// The last diagram if it is still right, or a new one.
    fn read(
        &mut self,
        packages: &Packages,
        own: &Subject,
        component: &str,
    ) -> Result<Sheet, Vec<Diagnostic>> {
        self.turn_to(own);
        let old = self.sheet.take().filter(|old| {
            let text = old.project().listings().find(|file| file.path == own.path);
            let text = text.map(|file| file.parse.tree().source());
            old.name() == component && text == Some(&own.text)
        });
        match old {
            Some(old) => Ok(old),
            None => Sheet::new(&self.project(packages, own), component),
        }
    }

    /// The diagram of a component, by its name or of the text itself.
    pub fn sheet(&mut self, packages: &Packages, own: &Subject, component: &str) -> Value {
        match self.read(packages, own, component) {
            Ok(sheet) => {
                let answer = reply::sheet(&sheet, sheet.path() == own.path);
                self.sheet = Some(sheet);
                json!({"ok": true, "sheet": answer})
            }
            Err(messages) => not_done(own, &messages),
        }
    }

    /// Changes the diagram of the text. Messages have places as for `sheet`.
    pub fn change(
        &mut self,
        packages: &Packages,
        own: &Subject,
        component: &str,
        action: &Action,
    ) -> Value {
        let sheet = match self.read(packages, own, component) {
            Ok(sheet) => sheet,
            Err(messages) => return not_done(own, &messages),
        };
        let change = match sheet.change(action) {
            Ok(change) => change,
            Err(refusals) => {
                self.sheet = Some(sheet);
                return not_done(own, &refusals);
            }
        };
        let answer = json!({
            "ok": true,
            "edits": change.edits,
            "undo": change.undo,
            "names": change.names,
            "sheet": reply::sheet(&change.sheet, true)
        });
        // Most often, the next request is about the new text.
        self.sheet = Some(change.sheet);
        answer
    }
}

/// An answer that says why there is no diagram or no change.
fn not_done(own: &Subject, messages: &[Diagnostic]) -> Value {
    let place = |message: &_| place(&own.path, &own.text, message);
    json!({"ok": false, "messages": reply::placed(messages, place)})
}

/// The packages, with a text in the place of the file with its path.
fn project(packages: &Packages, own: Option<&Subject>) -> Project {
    let new = Project::new().mechanics(Arc::new(Vocabulary::default()));
    let others = packages.values().flatten();
    let others = others.filter(|(path, _)| own.is_none_or(|own| own.path != **path));
    let new = others.fold(new, |new, (path, text)| new.source(path, text));
    match own {
        Some(own) => new.source(&own.path, &own.text),
        None => new,
    }
}
