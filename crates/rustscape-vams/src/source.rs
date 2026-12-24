//! Source texts and positions in them.

use std::sync::Arc;

use rustscape_ir::Origin;

/// Longest source line shown in a message.
const LINE_LENGTH: usize = 200;

/// One opened source text. A file that is included twice has two numbers, so
/// that every position also says how the text was reached.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct FileId(pub(crate) u32);

/// A range of bytes in a source text.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Span {
    /// The text.
    pub file: FileId,
    /// Offset of the first byte.
    pub start: u32,
    /// Offset after the last byte.
    pub end: u32,
}

impl Span {
    pub(crate) const fn new(file: FileId, start: u32, end: u32) -> Self {
        Self { file, start, end }
    }
}

/// A position from which a `line` directive gives other names and numbers.
#[derive(Debug, Clone)]
struct Renumbered {
    /// The first physical line concerned, counted from zero.
    line: usize,
    name: Arc<str>,
    number: u32,
}

#[derive(Debug, Clone)]
struct SourceFile {
    /// The path by which it was opened.
    name: Arc<str>,
    text: Arc<str>,
    /// Offset of the first byte of each line.
    lines: Arc<[u32]>,
    /// The directive that included it.
    included: Option<Span>,
    /// Made by the preprocessor, such as the text of `` `__LINE__ ``.
    generated: bool,
    renumbered: Vec<Renumbered>,
}

/// All texts that were read, in the order in which they were opened.
#[derive(Debug, Clone, Default)]
pub struct Sources {
    files: Vec<SourceFile>,
}

fn line_starts(text: &str) -> Arc<[u32]> {
    let ends = text.bytes().enumerate().filter(|(_, byte)| *byte == b'\n');
    std::iter::once(0).chain(ends.map(|(index, _)| to_u32(index + 1))).collect()
}

pub(crate) fn to_u32(value: usize) -> u32 {
    u32::try_from(value).unwrap_or(u32::MAX)
}

impl Sources {
    pub(crate) fn add(&mut self, name: Arc<str>, text: Arc<str>, included: Option<Span>) -> FileId {
        // The same text has the same lines.
        let known = self.files.iter().rev().take(64).find(|file| Arc::ptr_eq(&file.text, &text));
        let lines = known.map_or_else(|| line_starts(&text), |file| Arc::clone(&file.lines));
        self.push(SourceFile {
            name,
            text,
            lines,
            included,
            generated: false,
            renumbered: Vec::new(),
        })
    }

    /// Adds the text of one token that stands in no file.
    pub(crate) fn generate(&mut self, text: Arc<str>) -> Span {
        let end = to_u32(text.len());
        let file = self.push(SourceFile {
            name: "generated".into(),
            text,
            lines: [0].into(),
            included: None,
            generated: true,
            renumbered: Vec::new(),
        });
        Span::new(file, 0, end)
    }

    fn push(&mut self, file: SourceFile) -> FileId {
        self.files.push(file);
        FileId(to_u32(self.files.len() - 1))
    }

    fn file(&self, file: FileId) -> &SourceFile {
        &self.files[file.0 as usize]
    }

    /// Applies a `line` directive from the line after an offset.
    pub(crate) fn renumber(&mut self, at: Span, name: Option<Arc<str>>, number: u32) {
        let line = self.line_index(at.file, at.start) + 1;
        let file = &mut self.files[at.file.0 as usize];
        let current = file.renumbered.last().map_or(&file.name, |last| &last.name);
        let name = name.unwrap_or_else(|| Arc::clone(current));
        file.renumbered.push(Renumbered { line, name, number });
    }

    /// The number of texts.
    #[must_use]
    pub fn len(&self) -> usize {
        self.files.len()
    }

    /// Whether nothing was read.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.files.is_empty()
    }

    /// The texts that were read from files, in the order in which they were
    /// opened.
    pub fn ids(&self) -> impl Iterator<Item = FileId> {
        let files = self.files.iter().enumerate();
        files.filter(|(_, file)| !file.generated).map(|(index, _)| FileId(to_u32(index)))
    }

    /// The path by which a text was opened.
    #[must_use]
    pub fn name(&self, file: FileId) -> &str {
        &self.file(file).name
    }

    /// The directive that included a text.
    #[must_use]
    pub fn included(&self, file: FileId) -> Option<Span> {
        self.file(file).included
    }

    /// Whether the preprocessor made the text.
    pub(crate) fn is_generated(&self, file: FileId) -> bool {
        self.file(file).generated
    }

    /// The whole text of a file.
    #[must_use]
    pub fn text_of(&self, file: FileId) -> &str {
        &self.file(file).text
    }

    /// The text of a span, or nothing if it is not one of these texts.
    #[must_use]
    pub fn text(&self, span: Span) -> &str {
        let file = self.files.get(span.file.0 as usize);
        let text = file.and_then(|file| file.text.get(span.start as usize..span.end as usize));
        text.unwrap_or_default()
    }

    /// Index of the line containing an offset, counted from zero.
    fn line_index(&self, file: FileId, offset: u32) -> usize {
        self.file(file).lines.partition_point(|start| *start <= offset).saturating_sub(1)
    }

    /// The name and line of a position, as `line` directives give them.
    pub(crate) fn line(&self, file: FileId, offset: u32) -> (Arc<str>, u32) {
        let line = self.line_index(file, offset);
        let source = self.file(file);
        match source.renumbered.iter().rfind(|other| other.line <= line) {
            Some(other) => {
                let number = other.number.saturating_add(to_u32(line - other.line));
                (Arc::clone(&other.name), number)
            }
            None => (Arc::clone(&source.name), to_u32(line + 1)),
        }
    }

    /// The file, line and column where a span begins, for use in messages.
    #[must_use]
    pub fn origin(&self, span: Span) -> Origin {
        let source = self.file(span.file);
        let (file, line) = self.line(span.file, span.start);
        let start = source.lines[self.line_index(span.file, span.start)] as usize;
        let before = source.text.get(start..span.start as usize).unwrap_or_default();
        let column = before.chars().count() - before.matches('\u{feff}').count() + 1;
        Origin::Source { file, line, column: to_u32(column) }
    }

    /// The line in which a span begins, for use in messages. Only its
    /// beginning if it is very long.
    #[must_use]
    pub fn excerpt(&self, span: Span) -> &str {
        let source = self.file(span.file);
        let start = source.lines[self.line_index(span.file, span.start)] as usize;
        let line = source.text.get(start..).unwrap_or_default().trim_start_matches('\u{feff}');
        let mut characters = line.char_indices().enumerate();
        let end = characters
            .find(|(count, (_, c))| *count == LINE_LENGTH || matches!(c, '\n' | '\r'))
            .map_or(line.len(), |(_, (end, _))| end);
        line[..end].trim_end()
    }
}

/// Reads bytes as text. Old models have accented letters of Latin-1 in their
/// comments, so what is not UTF-8 is read as that; the flag tells.
pub(crate) fn decode(bytes: Vec<u8>) -> (String, bool) {
    match String::from_utf8(bytes) {
        Ok(text) => (text, false),
        Err(error) => (error.as_bytes().iter().map(|byte| char::from(*byte)).collect(), true),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(sources: &Sources, file: FileId, offset: u32) -> String {
        sources.origin(Span::new(file, offset, offset)).to_string()
    }

    #[test]
    fn counts_lines_and_characters_from_one() {
        let mut sources = Sources::default();
        let file = sources.add("a.va".into(), "a\r\n\u{e9}b\nc".into(), None);
        assert_eq!(at(&sources, file, 0), "a.va:1:1");
        assert_eq!(at(&sources, file, 5), "a.va:2:2");
        assert_eq!(at(&sources, file, 7), "a.va:3:1");
        assert_eq!(at(&sources, file, 999), "a.va:3:1");
        assert_eq!(sources.excerpt(Span::new(file, 5, 6)), "\u{e9}b");
    }

    #[test]
    fn follows_renumbering() {
        let mut sources = Sources::default();
        let file = sources.add("a.va".into(), "x\ny\nz\nw\n".into(), None);
        sources.renumber(Span::new(file, 2, 3), Some("b.va".into()), 40);
        assert_eq!(at(&sources, file, 2), "a.va:2:1");
        assert_eq!(at(&sources, file, 4), "b.va:40:1");
        assert_eq!(at(&sources, file, 6), "b.va:41:1");
    }

    #[test]
    fn reads_latin_1_when_it_must() {
        assert_eq!(decode(b"\xe9".to_vec()), ("\u{e9}".to_owned(), true));
        assert_eq!(decode("\u{e9}".into()), ("\u{e9}".to_owned(), false));
    }
}
