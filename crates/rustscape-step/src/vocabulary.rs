//! Lets texts name parts of STEP files.

use std::collections::BTreeMap;
use std::fmt;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError};

use rustscape_ir::{Assembly, Description, Diagnostic, Mechanics, Word};
use rustscape_multibody::{Drawn, Files, Mechanism, Solids};

use crate::text::{Mark, same_shape, shape};
use crate::{Limits, Model};

/// How many files are kept in memory.
const KEPT: usize = 4;

/// How many names a message lists.
const SHOWN: usize = 20;

/// The words for mechanisms, with bodies whose shape and mass come from a part
/// of a STEP file, as in `mesh('gearbox.step#lever', density = {7850,
/// 'kg/m^3'})`.
///
/// It keeps the last few files, so that a file that did not change is not
/// computed again when a text is.
#[derive(Default)]
pub struct Vocabulary {
    known: Mutex<Vec<Known>>,
    /// The files that count in place of those on the disk, if there are any.
    files: Mutex<Option<Arc<Files>>>,
}

struct Known {
    path: PathBuf,
    /// The content, which decides whether the file is still the same.
    bytes: Arc<[u8]>,
    model: Arc<Model>,
}

impl fmt::Debug for Vocabulary {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Vocabulary").finish_non_exhaustive()
    }
}

impl Mechanics for Vocabulary {
    fn words(&self) -> &[Word] {
        rustscape_multibody::Vocabulary.words()
    }

    fn assemble(&self, description: &Description) -> Result<Box<dyn Assembly>, Vec<Diagnostic>> {
        Ok(Box::new(Mechanism::described_with(description, self)?.assemble()?))
    }
}

impl Solids for Vocabulary {
    fn solid(&self, path: &Path, part: Option<&str>) -> Result<Drawn, Diagnostic> {
        let model = self.model(path)?;
        let part = &model.parts()[model.find(part)?];
        Ok(Drawn { mesh: part.mesh(None)?, mass: part.mass_properties(1.0) })
    }

    fn files(&self) -> Option<Arc<Files>> {
        self.files.lock().unwrap_or_else(PoisonError::into_inner).clone()
    }

    fn doubt(&self, path: &Path, part: Option<&str>, comment: &str) -> Option<Diagnostic> {
        let name = part?;
        let Some((Ok(Mark::Body { shape: Some(then), .. }), _)) = Mark::find(comment) else {
            return None;
        };
        let model = self.model(path).ok()?;
        let found = model.find(part).ok()?;
        // A name alone means the same part after every export.
        if clean(model.parts()[found].name()) == clean(name) {
            return None;
        }
        let is_it = |place: usize| {
            let own = model.parts()[place].mass_properties(1.0);
            own.is_ok_and(|own| same_shape(&shape(&own), &then))
        };
        if is_it(found) {
            return None;
        }
        let text = format!(
            "`{name}` has another shape than when this text was made; the number may mean another \
             part now"
        );
        let references = model.references();
        let same = references.iter().enumerate().filter(|own| own.1.is_some());
        let same: Vec<String> = same
            .filter(|own| is_it(own.0))
            .take(3)
            .filter_map(|(_, own)| Some(format!("`{}`", own.as_deref()?)))
            .collect();
        let help = "bring the text up to date with the file";
        let help = if same.is_empty() {
            help.to_owned()
        } else {
            format!("{help}; the old shape has {}", same.join(", "))
        };
        Some(Diagnostic::warning("other-part", text).help(help))
    }
}

impl Vocabulary {
    /// The words for texts that name only these files, and never one on the
    /// disk. That is for programs without a disk, such as a page in a browser,
    /// and for texts that must not read one.
    ///
    /// ```
    /// use rustscape_multibody::Files;
    /// use rustscape_step::Vocabulary;
    ///
    /// let mut files = Files::new();
    /// files.insert("cylinder.step", *include_bytes!("../tests/files/cylinder.step"));
    /// let words = Vocabulary::with_files(files);
    /// # let _ = words;
    /// ```
    #[must_use]
    pub fn with_files(files: Files) -> Self {
        let own = Self::default();
        own.set_files(files);
        own
    }

    /// Takes other files in place of those before. Models that were compiled
    /// keep what they have.
    pub fn set_files(&self, files: Files) {
        *self.files.lock().unwrap_or_else(PoisonError::into_inner) = Some(Arc::new(files));
    }

    /// The content of a file, in memory or on the disk.
    fn content(&self, path: &Path) -> Result<Arc<[u8]>, Diagnostic> {
        if let Some(files) = self.files() {
            return files.read(path);
        }
        // Opening a pipe could wait for ever.
        if !path.is_file() {
            let text = format!("cannot read `{}`: it is no file", path.display());
            return Err(Diagnostic::error("unreadable-file", text));
        }
        Ok(crate::model::content(path, Limits::default().bytes)?.into())
    }

    fn model(&self, path: &Path) -> Result<Arc<Model>, Diagnostic> {
        let bytes = self.content(path)?;
        let mut known = self.known.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(at) = known.iter().position(|own| own.path == path) {
            let own = known.remove(at);
            if Arc::ptr_eq(&own.bytes, &bytes) || *own.bytes == *bytes {
                let model = Arc::clone(&own.model);
                known.push(own);
                return Ok(model);
            }
        }
        let model = Arc::new(Model::read(&path.display().to_string(), &bytes)?);
        if known.len() == KEPT {
            known.remove(0);
        }
        known.push(Known { path: path.into(), bytes, model: Arc::clone(&model) });
        Ok(model)
    }
}

/// A name as one line without space around it.
pub(crate) fn clean(name: &str) -> String {
    name.replace(char::is_control, " ").trim().to_owned()
}

impl Model {
    /// The parts that have solids, by their names as references have them.
    fn named(&self) -> BTreeMap<String, Vec<usize>> {
        let mut found: BTreeMap<String, Vec<usize>> = BTreeMap::new();
        for (k, part) in self.parts().iter().enumerate().filter(|own| !own.1.solids().is_empty()) {
            found.entry(clean(part.name())).or_default().push(k);
        }
        found
    }

    /// The place in the list of parts of the one that a text calls
    /// `file.step#name`. Where several parts have one name, `name#2` is the
    /// second of them, and `#7` is the seventh of all. Only parts with solids
    /// count. Without a name it is the only one.
    ///
    /// # Errors
    ///
    /// Fails if there is no such part, or more than one.
    pub fn find(&self, name: Option<&str>) -> Result<usize, Diagnostic> {
        let named = self.named();
        let listed = || {
            let mut own: Vec<String> =
                named.keys().take(SHOWN).map(|own| format!("`{own}`")).collect();
            if named.len() > SHOWN {
                own.push("...".into());
            }
            format!("the parts are {}", own.join(", "))
        };
        let count = named.values().map(Vec::len).sum::<usize>();
        let several =
            |text: String, help: String| Err(Diagnostic::error("ambiguous-part", text).help(help));
        let Some(name) = name.map(clean) else {
            if count != 1 {
                let text = format!("the file has {count} parts, and none is named");
                return several(text, format!("write `file.step#name`; {}", listed()));
            }
            return Ok(named.values().flatten().next().copied().unwrap_or(0));
        };
        match named.get(&name).map(Vec::as_slice) {
            Some([own]) => return Ok(*own),
            Some(all) => {
                let text = format!("the file has {} parts with the name `{name}`", all.len());
                return several(text, format!("write `{name}#1` for the first of them"));
            }
            None => {}
        }
        let numbered = name.rsplit_once('#').and_then(|(name, number)| {
            let place = number.parse::<usize>().ok()?.checked_sub(1)?;
            if name.is_empty() {
                let mut all: Vec<usize> = named.values().flatten().copied().collect();
                all.sort_unstable();
                return all.get(place).copied();
            }
            named.get(name)?.get(place).copied()
        });
        numbered.ok_or_else(|| {
            let text = format!("the file has no part `{name}` with a solid");
            Diagnostic::error("unknown-part", text).help(listed())
        })
    }

    /// How texts name each part, as [`find`](Self::find) takes it. Parts
    /// without a solid cannot be named, and hardly ever others that share an odd
    /// name.
    #[must_use]
    pub fn references(&self) -> Vec<Option<String>> {
        let named = self.named();
        let mut found = vec![None; self.parts().len()];
        let mut all: Vec<usize> = named.values().flatten().copied().collect();
        all.sort_unstable();
        for (name, places) in &named {
            for (k, place) in places.iter().enumerate() {
                let own = if places.len() == 1 && !name.is_empty() {
                    name.clone()
                } else {
                    format!("{name}#{}", k + 1)
                };
                // Another part may be called just so.
                let taken = places.len() > 1 && named.contains_key(&own) || name.is_empty();
                let overall = all.partition_point(|own| own < place) + 1;
                let own = if taken { format!("#{overall}") } else { own };
                found[*place] = (!taken || !named.contains_key(&own)).then_some(own);
            }
        }
        found
    }
}
