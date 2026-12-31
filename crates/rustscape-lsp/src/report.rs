//! Messages of the front ends as the protocol shows them.

use std::collections::BTreeMap;
use std::fmt::Write;

use rustscape::language::syntax::Span;
use rustscape::{Diagnostic, Origin, Severity};
use serde_json::{Value, json};

use crate::snapshot::{Snapshot, is_file, path_in};
use crate::text::Text;
use crate::uri;

/// The longest text that a message underlines, in bytes.
const LONGEST: usize = 400;

/// Turns messages into those of the protocol, by the file they are shown in.
#[derive(Debug)]
pub struct Reporter<'s> {
    files: &'s Snapshot,
    texts: BTreeMap<String, Option<Text>>,
    /// The messages for each file.
    pub found: BTreeMap<String, Vec<Value>>,
}

impl<'s> Reporter<'s> {
    /// Prepares for messages about some files.
    #[must_use]
    pub fn new(files: &'s Snapshot) -> Self {
        Self { files, texts: BTreeMap::new(), found: BTreeMap::new() }
    }

    /// Gives it the text of a file that the project does not have.
    pub fn know(&mut self, path: &str, text: Text) {
        self.texts.insert(path.to_owned(), Some(text));
    }

    fn text(&mut self, path: &str) -> Option<&Text> {
        let files = self.files;
        let entry = self.texts.entry(path.to_owned());
        entry.or_insert_with(|| files.text(path)).as_ref()
    }

    /// The range of a place, up to the end of the name, number or call there.
    fn range(&mut self, path: &str, origin: &Origin) -> Value {
        let start = json!({ "line": 0, "character": 0 });
        let nothing = json!({ "start": start, "end": start });
        let Some(text) = self.text(path) else {
            // The file cannot be read, but the message has its line.
            let Origin::Source { line, .. } = origin else { return nothing };
            let start = json!({ "line": line.saturating_sub(1), "character": 0 });
            return json!({ "start": start, "end": start });
        };
        let Some(offset) = text.at_origin(origin) else { return nothing };
        text.range(Span::new(offset, end_of(text.source(), offset)))
    }

    /// Adds a message. It is shown at its first place in a file of the user; if
    /// it has none, at the beginning of the file that was looked at.
    pub fn add(&mut self, looked_at: Option<&str>, message: &Diagnostic) {
        let places = message.labels.iter().enumerate();
        let mut places = places.filter_map(|(index, (origin, _))| Some((index, path_in(origin)?)));
        let place = places.find(|(_, path)| is_file(path) && self.text(path).is_some());
        let readable = message.labels.first().and_then(|(origin, _)| path_in(origin));
        let Some(path) = place
            .as_ref()
            .map(|(_, path)| path.clone())
            .or_else(|| looked_at.map(ToOwned::to_owned))
            .or_else(|| readable.filter(|path| is_file(path)))
        else {
            return;
        };
        let main = place.map(|(index, _)| index);
        let first = Origin::Source { file: "".into(), line: 1, column: 1 };
        self.add_at(path, main, &first, message);
    }

    /// Adds a message about a whole component. It is shown in the file of the
    /// component, at `name` if all its places are inside of parts.
    pub fn add_whole(&mut self, path: &str, name: &Origin, message: &Diagnostic) {
        let mut places = message.labels.iter();
        let main = places.position(|(origin, _)| path_in(origin).as_deref() == Some(path));
        self.add_at(path.to_owned(), main, name, message);
    }

    /// Adds a message at the place with an index, or at `other` if there is
    /// none.
    fn add_at(&mut self, path: String, main: Option<usize>, other: &Origin, message: &Diagnostic) {
        let place = main.map_or(other, |index| &message.labels[index].0);
        let range = self.range(&path, place);
        let mut related = Vec::new();
        let mut text = message.message.clone();
        for (index, (origin, label)) in message.labels.iter().enumerate() {
            let Origin::Source { line, .. } = origin else { continue };
            let Some(other) = path_in(origin) else { continue };
            if !label.is_empty() {
                let _ = match (main == Some(index), other == path) {
                    (true, _) => write!(text, "\nhere: {label}"),
                    (false, true) => write!(text, "\nline {line}: {label}"),
                    (false, false) => write!(text, "\n{other}:{line}: {label}"),
                };
            }
            if main != Some(index) {
                let label = if label.is_empty() { "also here" } else { label };
                related.push(json!({
                    "location": { "uri": uri::from_path(&other), "range": self.range(&other, origin) },
                    "message": label,
                }));
            }
        }
        if let Some(help) = &message.help {
            text = format!("{text}\nhelp: {help}");
        }
        let severity = match message.severity {
            Severity::Error => 1,
            Severity::Warning => 2,
            Severity::Note => 3,
        };
        let shown = json!({
            "range": range,
            "severity": severity,
            "code": message.code,
            "source": "rustscape",
            "message": text,
            "relatedInformation": related,
        });
        let list = self.found.entry(path).or_default();
        if !list.contains(&shown) {
            list.push(shown);
        }
    }
}

/// The end of what begins at an offset: a number, a text in quotes, something
/// in brackets, or a name with everything that belongs to it, such as
/// `part.x(2)`. At least one character, unless the line ends.
pub fn end_of(text: &str, offset: usize) -> usize {
    let rest = &text[offset..];
    let mut line = rest.find(['\n', '\r']).unwrap_or(rest.len()).min(LONGEST);
    while !rest.is_char_boundary(line) {
        line -= 1;
    }
    let bytes = &rest.as_bytes()[..line];
    let is_word = |byte: u8| byte.is_ascii_alphanumeric() || b"_$`".contains(&byte);
    let mut end = 0;
    let mut first = true;
    while end < bytes.len() {
        let byte = bytes[end];
        let next = bytes.get(end + 1).copied().unwrap_or(b' ');
        end += match byte {
            byte if is_word(byte) => 1,
            // The point in a number or before a name.
            b'.' if is_word(next) => 1,
            b'\\' if first => bytes[end..].iter().take_while(|byte| **byte != b' ').count(),
            b'(' | b'[' | b'{' if first || byte != b'{' => match brackets(&bytes[end..]) {
                0 if first => 1,
                0 => break,
                length => length,
            },
            b'\'' | b'"' if first => quoted(&bytes[end..]),
            _ => break,
        };
        first = false;
        if matches!(bytes[0], b'(' | b'[' | b'{' | b'\'' | b'"') {
            break;
        }
    }
    if end == 0 {
        end = rest[..line].chars().next().map_or(0, char::len_utf8);
    }
    while !rest.is_char_boundary(end) {
        end += 1;
    }
    offset + end
}

/// The length of a text in quotes, or of the rest of the line.
fn quoted(bytes: &[u8]) -> usize {
    let mut others = bytes.iter().skip(1);
    others.position(|byte| *byte == bytes[0]).map_or(bytes.len(), |end| end + 2)
}

/// The length of something in brackets, or zero if it does not end in the line.
fn brackets(bytes: &[u8]) -> usize {
    let mut depth = 0_usize;
    for (index, byte) in bytes.iter().enumerate() {
        match byte {
            b'(' | b'[' | b'{' => depth += 1,
            b')' | b']' | b'}' => {
                depth = depth.saturating_sub(1);
                if depth == 0 {
                    return index + 1;
                }
            }
            _ => {}
        }
    }
    0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn underlines_what_begins_at_a_place() {
        for (text, expected) in [
            ("abc + d", "abc"),
            ("part.x(2) + 1", "part.x(2)"),
            ("f(a, g(b)) * 2", "f(a, g(b))"),
            ("f(a,", "f"),
            ("[1, 2", "["),
            ("1.5e3*x", "1.5e3"),
            ("{2, 'V'} + 1", "{2, 'V'}"),
            ("'text' x", "'text'"),
            ("\\a.b c", "\\a.b"),
            ("+ a", "+"),
            ("\u{e9}x", "\u{e9}"),
            ("a\u{e9}", "a"),
            ("\nabc", ""),
            ("", ""),
        ] {
            assert_eq!(&text[..end_of(text, 0)], expected);
        }
    }

    #[test]
    fn ends_long_places_between_characters() {
        // The longest place would end within a character of three bytes.
        for start in ["", "'", "(", "\\", "a", "+"] {
            let text = start.to_owned() + &"\u{20ac}".repeat(LONGEST);
            let end = end_of(&text, 0);
            assert!(text.is_char_boundary(end) && (1..=LONGEST + 2).contains(&end), "{start}{end}");
        }
    }
}
