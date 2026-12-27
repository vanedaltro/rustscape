//! The help of the server for programs that have texts of their own and no
//! files, such as an editor in a page.

use std::ops::Range;
use std::sync::Arc;

use rustscape::language::model::Shape;
use rustscape::language::syntax::Span;
use rustscape::multibody::Files;
use rustscape::step::Vocabulary;
use rustscape::{Diagnostic, Severity};
use serde_json::Value;

use crate::complete::complete;
use crate::hover::hover;
use crate::jobs::{LARGEST, whole};
use crate::project::unbalanced;
use crate::report::end_of;
use crate::snapshot::{Snapshot, path_in};
use crate::text::Text;

/// Texts of model files with everything that the server knows about them.
///
/// Nothing here reads files, starts threads or waits. A path gives a text its
/// name, as below the root of a project: `pumps/gear.scape` defines
/// `pumps.gear`. Places are counted in bytes.
#[derive(Debug, Clone)]
pub struct Texts {
    files: Snapshot,
}

impl Default for Texts {
    fn default() -> Self {
        Self::new()
    }
}

impl Texts {
    /// Only the built-in library.
    #[must_use]
    pub fn new() -> Self {
        Self::with_words(Arc::new(Vocabulary::with_files(Files::new())))
    }

    /// The same with the words for mechanisms, which know the STEP files and
    /// meshes that texts name.
    ///
    /// What was found in a text stays until the text changes. So begin anew when
    /// the files are others.
    #[must_use]
    pub fn with_words(words: Arc<Vocabulary>) -> Self {
        let mut files = Snapshot::default();
        files.files.set_mechanics(words);
        Self { files }
    }

    /// Adds a text or changes it. The result is `false` if the path is not that
    /// of a model file.
    pub fn set(&mut self, path: &str, text: &str) -> bool {
        self.files.files.set(path, text)
    }

    /// Removes a text.
    pub fn remove(&mut self, path: &str) {
        self.files.files.remove(path);
    }

    /// Looks for all mistakes in a text. A component that can run by itself is
    /// also solved for its start, as in the server. The other texts are read as
    /// far as this one needs them.
    ///
    /// The list has what is wrong here first, by its places.
    pub fn check(&mut self, path: &str) -> Vec<Diagnostic> {
        if self.files.files.file(path).is_none() {
            return Vec::new();
        }
        if self.files.files.result(path).is_none()
            && let Some(check) = self.files.files.check(path)
        {
            self.files.files.accept(check.run());
        }
        let files = &self.files.files;
        let found = files.found().into_iter();
        let mut list: Vec<Diagnostic> = found
            .filter(|(looked_at, _)| *looked_at == Some(path))
            .map(|(_, message)| message)
            .collect();
        if files.result(path).is_some_and(|own| own.shape() == Shape::Complete) {
            for message in whole(&files.modeller(path, LARGEST)) {
                if !list.contains(&message) {
                    list.push(message);
                }
            }
        }
        list.extend(unbalanced(files, path));
        // Hints about other texts are for their authors.
        let text = files.file(path).map_or("", |file| file.parse().tree().source());
        let place = |message: &Diagnostic| place(path, text, message).map(|own| own.start);
        list.retain(|message| message.severity == Severity::Error || place(message).is_some());
        list.sort_by_key(|message| place(message).unwrap_or(usize::MAX));
        list
    }

    /// What can be written at a place, as the items of a completion in the
    /// language server protocol, without places to fill in. The result begins
    /// with the place of the word that they replace.
    #[must_use]
    pub fn complete(&self, path: &str, offset: usize) -> (Range<usize>, Vec<Value>) {
        let Some((text, offset)) = self.at(path, offset) else { return (0..0, Vec::new()) };
        let is_word = |c: char| c.is_ascii_alphanumeric() || c == '_';
        let start = text[..offset].trim_end_matches(is_word).len();
        (start..offset, complete(&self.files, path, offset, false))
    }

    /// Describes the name or unit at a place in Markdown.
    #[must_use]
    pub fn describe(&self, path: &str, offset: usize) -> Option<(Range<usize>, String)> {
        let (_, offset) = self.at(path, offset)?;
        let (Span { start, end, .. }, text) = hover(&self.files, path, offset)?;
        Some((start..end, text))
    }

    /// A text, and a place in it that is not within a character.
    fn at(&self, path: &str, offset: usize) -> Option<(String, usize)> {
        let text = self.files.text(path)?.source().to_owned();
        let mut offset = offset.min(text.len());
        while !text.is_char_boundary(offset) {
            offset -= 1;
        }
        Some((text, offset))
    }
}

/// The first place of a message in the text with a path, up to the end of the
/// name, number or call there.
#[must_use]
pub fn place(path: &str, text: &str, message: &Diagnostic) -> Option<Range<usize>> {
    let mut origins = message.labels.iter().map(|(origin, _)| origin);
    let origin = origins.find(|origin| path_in(origin).as_deref() == Some(path))?;
    let start = Text::new(text).at_origin(origin)?;
    Some(start..end_of(text, start))
}

#[cfg(test)]
mod tests {
    use super::*;

    const TEXT: &str = "component lamp\n    % A lamp\n    components\n        \
                        wire = foundation.electrical.elements.resistor(R = {1, 'Ohm'});\n    end\n    \
                        connections\n        connect(wire.p, *);\n    end\nend\n";

    fn lamp(text: &str) -> Texts {
        let mut texts = Texts::new();
        assert!(texts.set("lamp.scape", text));
        texts
    }

    #[test]
    fn helps_with_a_text_without_a_file() {
        let texts = lamp(TEXT);
        let after = |text: &str| TEXT.find(text).unwrap() + text.len();
        let (span, items) = texts.complete("lamp.scape", after("elements.res"));
        assert_eq!(&TEXT[span], "res");
        assert!(items.iter().any(|item| item["label"] == "resistor"), "{items:?}");
        let (span, shown) = texts.describe("lamp.scape", after("elements.res")).unwrap();
        assert_eq!(&TEXT[span], "resistor");
        assert!(shown.contains("from the built-in library"), "{shown}");
        let (_, shown) = texts.describe("lamp.scape", after("component la")).unwrap();
        assert!(!shown.contains("library"), "{shown}");
        assert_eq!(texts.describe("lamp.scape", TEXT.len() + 9), None);
        assert_eq!(texts.complete("other.scape", 3), (0..0, Vec::new()));
        assert!(!Texts::new().set("lamp.txt", TEXT));
    }

    #[test]
    fn finds_all_mistakes_with_their_places() {
        assert_eq!(lamp(TEXT).check("other.scape"), []);
        let text = TEXT.replace("{1, 'Ohm'});", "{1, 'V'});\n        x = nothing.here;");
        let mut texts = lamp(&text);
        let found = texts.check("lamp.scape");
        assert_eq!(found.len(), 2, "{found:?}");
        for message in &found {
            let place = place("lamp.scape", &text, message).unwrap();
            assert!(place.end > place.start && place.end <= text.len());
        }
        // The same mistake in a part that another text defines.
        let mut texts = Texts::new();
        texts.set("shop/lamp.scape", &text);
        texts.set("room.scape", "component room\n components\n  l = shop.lamp;\n end\nend\n");
        assert_ne!(texts.check("room.scape"), []);
        texts.set("shop/lamp.scape", TEXT);
        let found = texts.check("room.scape");
        assert!(found.iter().all(|own| own.severity != Severity::Error), "{found:?}");
        assert_ne!(lamp("component lamp\n components\n  x = ;\n").check("lamp.scape"), []);
    }
}
