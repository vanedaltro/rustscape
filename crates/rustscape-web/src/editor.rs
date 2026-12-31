//! Answers for an editor of texts and diagrams.
//!
//! An editor asks after each change, so what the packages say is read only
//! once. Every request has the whole text; nothing depends on earlier ones
//! except the time it takes. Places are counted in bytes of UTF-8.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use rustscape::Diagnostic;
use rustscape::diagram::{Action, Sheet};
use rustscape::documentation::Entry;
use rustscape::language::model::Project;
use rustscape::step::Vocabulary;
use rustscape_lsp::{Texts, place};
use serde_json::{Value, json};

use crate::engine::component_of;
use crate::reply;

/// The packages of a page: their files by name and path.
pub type Packages = BTreeMap<String, BTreeMap<String, String>>;

/// Own texts of an editor, by their paths below the root of all names.
pub type Files = BTreeMap<String, String>;

/// A text that an editor shows.
#[derive(Debug)]
pub struct Subject {
    /// Its path below the root of all names, such as `pumps/gear.scape`. A file
    /// of a package with this path gives way to it.
    pub path: String,
    pub text: String,
    /// The other files of the same model, which give way in the same manner.
    pub files: Files,
}

impl Subject {
    /// All own files, with the one that is shown.
    fn all(&self) -> Files {
        let mut all = self.files.clone();
        all.insert(self.path.clone(), self.text.clone());
        all
    }
}

/// What was read for an earlier request. Each has the own texts that are in it.
#[derive(Debug, Default)]
pub struct Editor {
    texts: Option<(Texts, Files)>,
    project: Option<(Arc<Project>, Files)>,
    /// The last diagram, if nothing changed since.
    sheet: Option<(Sheet, Files)>,
    /// The packages alone, for the catalogue.
    library: Option<Project>,
    words: Option<Arc<Vocabulary>>,
}

/// The file of a package with a path.
fn packed<'p>(packages: &'p Packages, path: &str) -> Option<&'p str> {
    packages.values().find_map(|files| files.get(path)).map(String::as_str)
}

/// The most parts that lie within each other, for own copies.
const DEPTH: usize = 64;

impl Editor {
    /// Nothing was read yet.
    pub const fn new() -> Self {
        Self { texts: None, project: None, sheet: None, library: None, words: None }
    }

    /// Forgets everything except the files, because the packages change.
    pub fn clear(&mut self) {
        *self = Self { words: self.words.take(), ..Self::new() };
    }

    /// The words for mechanisms, with the files that texts name.
    pub fn words(&mut self) -> Arc<Vocabulary> {
        let new = || Arc::new(Vocabulary::with_files(rustscape::multibody::Files::new()));
        Arc::clone(self.words.get_or_insert_with(new))
    }

    /// The help for texts, with the one that is shown.
    fn texts(&mut self, packages: &Packages, own: &Subject) -> &mut Texts {
        let words = self.words();
        let (texts, old) = self.texts.get_or_insert_with(|| {
            let mut texts = Texts::with_words(words);
            for (path, text) in packages.values().flatten() {
                texts.set(path, text);
            }
            (texts, Files::new())
        });
        let new = own.all();
        for path in old.keys().filter(|path| !new.contains_key(*path)) {
            match packed(packages, path) {
                Some(text) => drop(texts.set(path, text)),
                None => texts.remove(path),
            }
        }
        for (path, text) in &new {
            if old.get(path) != Some(text) {
                texts.set(path, text);
            }
        }
        *old = new;
        texts
    }

    /// The project with the own texts.
    fn project(&mut self, packages: &Packages, all: Files) -> Arc<Project> {
        let words = self.words();
        let old = self.project.take().filter(|(_, old)| old.keys().eq(all.keys()));
        let changed = |(mut project, old): (Arc<Project>, Files)| {
            for (path, text) in all.iter().filter(|(path, text)| old.get(*path) != Some(*text)) {
                project = Arc::new(project.with_text(path, text)?);
            }
            Some(project)
        };
        let new = old.and_then(changed).unwrap_or_else(|| Arc::new(project(packages, &all, words)));
        self.project = Some((Arc::clone(&new), all));
        new
    }

    /// Describes components of the library and the packages.
    pub fn catalogue(&mut self, packages: &Packages, from: usize, count: usize) -> Value {
        // Without the texts of the editor, which would replace files.
        let words = self.words();
        let project = self.library.get_or_insert_with(|| project(packages, &Files::new(), words));
        let names = Entry::names(project);
        let some: Vec<&str> = names.iter().skip(from).take(count).map(String::as_str).collect();
        let entries: Vec<Value> =
            Entry::describe(project, &some).iter().map(reply::entry).collect();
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
        let all = own.all();
        match self.sheet.take() {
            Some((old, files)) if old.name() == component && files == all => Ok(old),
            _ => Sheet::new(&self.project(packages, all), component),
        }
    }

    /// The units that a text gives to parameters of its parts, as in `R = {1, 'kOhm'}`,
    /// by their full names.
    #[cfg(feature = "fit")]
    pub fn units(
        &mut self,
        packages: &Packages,
        own: &Subject,
        component: &str,
    ) -> BTreeMap<String, String> {
        let Ok(sheet) = self.read(packages, own, component) else { return BTreeMap::new() };
        let all = sheet.diagram.blocks.iter().zip(&sheet.blocks);
        let all = all.flat_map(|(block, text)| {
            text.settings.iter().filter_map(|own| {
                let quoted = own.value.strip_suffix('}')?.trim_end();
                let quote = quoted.chars().next_back().filter(|own| ['\'', '"'].contains(own))?;
                let unit = quoted.strip_suffix(quote)?.rsplit_once(quote)?.1;
                Some((format!("{}.{}", block.name, own.name), unit.to_owned()))
            })
        });
        all.collect()
    }

    /// The diagram of a component, by its name or of the text itself.
    pub fn sheet(&mut self, packages: &Packages, own: &Subject, component: &str) -> Value {
        match self.read(packages, own, component) {
            Ok(sheet) => {
                let answer = answer(&sheet, own);
                self.sheet = Some((sheet, own.all()));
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
                self.sheet = Some((sheet, own.all()));
                return not_done(own, &refusals);
            }
        };
        let answer = json!({
            "ok": true,
            "edits": change.edits,
            "undo": change.undo,
            "names": change.names,
            "sheet": answer(&change.sheet, own)
        });
        // Most often, the next request is about the new text.
        let mut all = own.all();
        all.insert(own.path.clone(), change.sheet.text().to_owned());
        self.sheet = Some((change.sheet, all));
        answer
    }

    /// Copies the component of a part into a file of its own, and makes the part
    /// one of the copy. `way` leads from the text to the part: a part of the
    /// text, a part in the component of that one, and so on. All of them get a
    /// copy, since only an own component can contain another one than before.
    pub fn own(
        &mut self,
        packages: &Packages,
        own: &Subject,
        component: &str,
        way: &[String],
    ) -> Value {
        match self.copies(packages, own, component, way) {
            Ok(files) => json!({"ok": true, "files": files}),
            Err(messages) => not_done(own, &messages),
        }
    }

    /// The texts that differ after making own copies, with their paths. The
    /// last one is the copy of the innermost component.
    fn copies(
        &mut self,
        packages: &Packages,
        own: &Subject,
        component: &str,
        way: &[String],
    ) -> Result<Vec<(String, String)>, Vec<Diagnostic>> {
        let refuse = |text: String| Err(vec![Diagnostic::error("not-changeable", text)]);
        if way.is_empty() || way.len() > DEPTH {
            return refuse("there is no part to copy".to_owned());
        }
        let mut all = own.all();
        let mut done: Vec<(String, String)> = Vec::new();
        let (mut path, mut component) = (own.path.clone(), component.to_owned());
        for name in way {
            let old = self.project(packages, all.clone());
            let sheet = Sheet::new(&old, &component)?;
            let Some(block) = sheet.diagram.blocks.iter().find(|own| own.name == *name) else {
                return refuse(format!("there is no part `{name}`"));
            };
            // An own component can be changed where it is.
            let file = |file: &String| component_of(file) == block.component;
            if let Some(file) = all.keys().find(|own| file(own)) {
                (path, component) = (file.clone(), block.component.clone());
                continue;
            }
            let Some((copy, text)) = copied(&old, &block.component) else {
                return refuse(format!("`{}` has no text that can be copied", block.component));
            };
            all.insert(format!("{copy}.scape"), text);
            let project = self.project(packages, all.clone());
            let action = Action::Replace { block: name.clone(), component: copy.clone() };
            let change = Sheet::new(&project, &component)?.change(&action)?;
            let text = change.sheet.text().to_owned();
            all.insert(path.clone(), text);
            if !done.iter().any(|own| own.0 == path) {
                done.push((path, String::new()));
            }
            path = format!("{copy}.scape");
            done.push((path.clone(), String::new()));
            component = copy;
        }
        if done.is_empty() {
            return refuse("this is your own component already".to_owned());
        }
        for (path, text) in &mut done {
            text.clone_from(&all[path]);
        }
        Ok(done)
    }
}

/// The text of a component under a new name that nothing has.
fn copied(project: &Project, component: &str) -> Option<(String, String)> {
    let listing = project.listing(component)?;
    let name = listing.file.definition.as_ref()?.name();
    let base = format!("my_{}", name.text);
    let numbered = (2..).map(|number| format!("{base}_{number}"));
    let is_free = |name: &String| {
        let below = format!("{name}.");
        project.listings().all(|own| own.name != *name && !own.name.starts_with(&below))
    };
    let copy = std::iter::once(base.clone()).chain(numbered).find(is_free)?;
    let source = listing.parse.tree().source();
    let (before, after) = (&source[..name.span.start], &source[name.span.end..]);
    let text = format!("{before}{copy}{after}");
    Some((copy, text))
}

/// A diagram, with what is known about own components in it. The catalogue has
/// all the others.
fn answer(sheet: &Sheet, own: &Subject) -> Value {
    let mut value = reply::sheet(sheet, sheet.path() == own.path);
    let names: BTreeSet<String> = own.files.keys().map(|own| component_of(own)).collect();
    let used: BTreeSet<&str> =
        sheet.diagram.blocks.iter().map(|own| own.component.as_str()).collect();
    let some: Vec<&str> =
        names.iter().map(String::as_str).filter(|own| used.contains(own)).collect();
    if !some.is_empty() {
        let entries = Entry::describe(sheet.project(), &some);
        value["own"] = entries.iter().map(reply::entry).collect();
    }
    value
}

/// An answer that says why there is no diagram or no change.
fn not_done(own: &Subject, messages: &[Diagnostic]) -> Value {
    let place = |message: &_| place(&own.path, &own.text, message);
    json!({"ok": false, "messages": reply::placed(messages, place)})
}

/// The packages, with own texts in the place of files with their paths.
fn project(packages: &Packages, own: &Files, words: Arc<Vocabulary>) -> Project {
    let new = Project::new().mechanics(words);
    let others = packages.values().flatten().filter(|(path, _)| !own.contains_key(*path));
    others.chain(own).fold(new, |new, (path, text)| new.source(path, text))
}
