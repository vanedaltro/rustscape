//! Texts and places in them.
//!
//! The protocol counts lines from zero and characters in units of UTF-16; the
//! front ends use offsets in bytes, and lines and characters from one.

use std::sync::Arc;

use rustscape::Origin;
use rustscape::language::syntax::Span;
use serde_json::{Value, json};

/// A text with its lines.
#[derive(Debug, Clone)]
pub struct Text {
    source: Arc<str>,
    /// Offset of the first byte of each line.
    lines: Vec<usize>,
}

impl Text {
    /// Finds the lines of a text.
    pub fn new(source: impl Into<Arc<str>>) -> Self {
        let source = source.into();
        let bytes = source.as_bytes();
        let ends = bytes.iter().enumerate().filter(|(index, byte)| {
            **byte == b'\n' || **byte == b'\r' && bytes.get(index + 1) != Some(&b'\n')
        });
        let lines = std::iter::once(0).chain(ends.map(|(index, _)| index + 1)).collect();
        Self { source, lines }
    }

    /// A stored text. Editors do not show a byte order mark at its beginning and
    /// do not count it either, while a text from an editor is taken as it is.
    pub fn stored(source: impl Into<Arc<str>>) -> Self {
        let mut text = Self::new(source);
        if text.source.starts_with('\u{feff}') {
            text.lines[0] = '\u{feff}'.len_utf8();
        }
        text
    }

    /// The text itself.
    #[must_use]
    pub fn source(&self) -> &str {
        &self.source
    }

    /// A line without its end, counted from zero.
    fn line(&self, line: usize) -> &str {
        let Some(start) = self.lines.get(line) else { return "" };
        let end = self.lines.get(line + 1).copied().unwrap_or(self.source.len());
        self.source[*start..end].trim_end_matches(['\n', '\r'])
    }

    /// The position in the protocol of an offset.
    #[must_use]
    pub fn position(&self, offset: usize) -> Value {
        let mut offset = offset.clamp(self.lines[0], self.source.len());
        while !self.source.is_char_boundary(offset) {
            offset -= 1;
        }
        let line = self.lines.partition_point(|start| *start <= offset) - 1;
        let character = self.source[self.lines[line]..offset].encode_utf16().count();
        json!({ "line": line, "character": character })
    }

    /// The range in the protocol of a span.
    #[must_use]
    pub fn range(&self, span: Span) -> Value {
        json!({ "start": self.position(span.start), "end": self.position(span.end) })
    }

    /// The offset of a position in the protocol. What lies beyond the end of a
    /// line or of the text is its end.
    #[must_use]
    pub fn offset(&self, position: &Value) -> Option<usize> {
        let part = |name: &str| usize::try_from(position.get(name)?.as_u64()?).ok();
        let (line, character) = (part("line")?, part("character")?);
        let Some(start) = self.lines.get(line) else { return Some(self.source.len()) };
        Some(start + advance(self.line(line), character, char::len_utf16))
    }

    /// The span of a range in the protocol.
    #[must_use]
    pub fn span(&self, range: &Value) -> Option<Span> {
        let (start, end) = (self.offset(range.get("start")?)?, self.offset(range.get("end")?)?);
        Some(Span::new(start.min(end), start.max(end)))
    }

    /// The offset of a place that a message names.
    #[must_use]
    pub fn at(&self, line: u32, column: u32) -> usize {
        let line = (line as usize).saturating_sub(1);
        let Some(start) = self.lines.get(line) else { return self.source.len() };
        let mark = if *start == 0 && self.source.starts_with('\u{feff}') { 3 } else { 0 };
        let text = &self.line(line)[mark..];
        start + mark + advance(text, (column as usize).saturating_sub(1), |_| 1)
    }

    /// The offset of a place of a message, if it is in a file.
    #[must_use]
    pub fn at_origin(&self, origin: &Origin) -> Option<usize> {
        match origin {
            Origin::Source { line, column, .. } => Some(self.at(*line, *column)),
            Origin::Generated { .. } => None,
        }
    }

    /// The text with one part exchanged.
    #[must_use]
    pub fn replaced(&self, span: Span, new: &str) -> Self {
        let source = &self.source;
        Self::new([&source[..span.start], new, &source[span.end..]].concat())
    }
}

/// The number of bytes that `count` units of a text take.
fn advance(text: &str, count: usize, size: impl Fn(char) -> usize) -> usize {
    let mut units = 0;
    for (index, character) in text.char_indices() {
        units += size(character);
        if units > count {
            return index;
        }
    }
    text.len()
}

/// The smallest change that turns one text into another: a span and what comes
/// in its place. `None` if they are equal.
#[must_use]
pub fn difference<'n>(old: &str, new: &'n str) -> Option<(Span, &'n str)> {
    if old == new {
        return None;
    }
    let pairs = old.char_indices().zip(new.chars());
    let start = pairs.take_while(|((_, a), b)| a == b).map(|((i, a), _)| i + a.len_utf8()).last();
    let start = start.unwrap_or(0);
    let pairs = old[start..].chars().rev().zip(new[start..].chars().rev());
    let end: usize = pairs.take_while(|(a, b)| a == b).map(|(a, _)| a.len_utf8()).sum();
    Some((Span::new(start, old.len() - end), &new[start..new.len() - end]))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn counts_as_the_protocol_does() {
        // One character of two units, one of two bytes.
        let text = Text::new("a\r\n\u{1f600}\u{e9}b\rc");
        let after = "a\r\n\u{1f600}\u{e9}".len();
        assert_eq!(text.position(after), json!({ "line": 1, "character": 3 }));
        assert_eq!(text.offset(&json!({ "line": 1, "character": 3 })), Some(after));
        assert_eq!(text.at(2, 3), after);
        assert_eq!(text.position(text.source().len()), json!({ "line": 2, "character": 1 }));
    }

    #[test]
    fn limits_positions_to_the_text() {
        let text = Text::new("ab\ncd");
        assert_eq!(text.offset(&json!({ "line": 0, "character": 99 })), Some(2));
        assert_eq!(text.offset(&json!({ "line": 9, "character": 0 })), Some(5));
        assert_eq!(text.offset(&json!({ "line": -1, "character": 0 })), None);
        assert_eq!(text.at(0, 0), 0);
        assert_eq!(text.at(9, 9), 5);
    }

    #[test]
    fn skips_a_byte_order_mark_in_messages_only() {
        let text = Text::new("\u{feff}ab");
        assert_eq!(text.at(1, 2), 4);
        assert_eq!(text.position(4), json!({ "line": 0, "character": 2 }));
    }

    #[test]
    fn does_not_count_the_byte_order_mark_of_a_stored_text() {
        let text = Text::stored("\u{feff}ab\nc");
        let place = json!({ "line": 0, "character": 1 });
        assert_eq!((text.at(1, 2), text.offset(&place)), (4, Some(4)));
        assert_eq!(text.position(4), place);
        assert_eq!(text.position(0), json!({ "line": 0, "character": 0 }));
        assert_eq!(text.position(6), json!({ "line": 1, "character": 0 }));
    }

    #[test]
    fn finds_the_smallest_change() {
        assert_eq!(difference("same", "same"), None);
        for (old, new) in
            [("abc", "axc"), ("aa", "aaa"), ("", "x"), ("\u{e9}a", "\u{e8}a"), ("xyx", "x")]
        {
            let (span, text) = difference(old, new).unwrap();
            assert_eq!(Text::new(old).replaced(span, text).source(), new);
        }
        assert_eq!(difference("abc", "axc"), Some((Span::new(1, 2), "x")));
    }
}
