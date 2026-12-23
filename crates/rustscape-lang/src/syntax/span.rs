//! Positions in source text.

/// A range of bytes in a source file.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct Span {
    /// Offset of the first byte.
    pub start: usize,
    /// Offset after the last byte.
    pub end: usize,
}

impl Span {
    /// Creates a span from its two ends.
    #[must_use]
    pub const fn new(start: usize, end: usize) -> Self {
        Self { start, end }
    }

    /// The smallest span that covers both.
    #[must_use]
    pub fn to(self, other: Self) -> Self {
        Self { start: self.start.min(other.start), end: self.end.max(other.end) }
    }

    /// Whether it covers no text.
    #[must_use]
    pub const fn is_empty(self) -> bool {
        self.start >= self.end
    }
}

/// Finds the line of a byte offset.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct LineIndex {
    /// Offset of the first byte of each line.
    starts: Vec<usize>,
    /// Offsets of the bytes that do not begin a visible character.
    hidden: Vec<usize>,
}

impl LineIndex {
    pub(crate) fn new(source: &str) -> Self {
        let bytes = source.as_bytes();
        let mut starts = vec![0];
        for (index, byte) in bytes.iter().enumerate() {
            // A carriage return alone also ends a line, as in the lexer.
            if *byte == b'\n' || (*byte == b'\r' && bytes.get(index + 1) != Some(&b'\n')) {
                starts.push(index + 1);
            }
        }
        let characters = source.char_indices().flat_map(|(index, character)| {
            // A byte order mark is not a visible character.
            let first = if character == '\u{feff}' { index } else { index + 1 };
            first..index + character.len_utf8()
        });
        Self { starts, hidden: characters.collect() }
    }

    /// Index of the line containing an offset, counted from zero.
    pub(crate) fn line(&self, offset: usize) -> usize {
        self.starts.partition_point(|start| *start <= offset).saturating_sub(1)
    }

    /// Offset of the first byte of the line containing an offset.
    pub(crate) fn line_start(&self, offset: usize) -> usize {
        self.starts[self.line(offset)]
    }

    /// Offset of the first byte of a line, counted from one.
    pub(crate) fn start_of(&self, line: u32) -> Option<usize> {
        self.starts.get(usize::try_from(line).ok()?.checked_sub(1)?).copied()
    }

    /// Line and column, both counted from one. Columns count characters.
    pub(crate) fn position(&self, offset: usize) -> (u32, u32) {
        let line = self.line(offset);
        let start = self.starts[line];
        let hidden_before = |end: usize| self.hidden.partition_point(|hidden| *hidden < end);
        let column = (offset - start) - (hidden_before(offset) - hidden_before(start));
        (count(line + 1), count(column + 1))
    }
}

fn count(value: usize) -> u32 {
    u32::try_from(value).unwrap_or(u32::MAX)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn counts_lines_and_characters_from_one() {
        let source = "a\r\n\u{e9}b\rc\n";
        let index = LineIndex::new(source);
        assert_eq!(index.position(0), (1, 1));
        assert_eq!(index.position(3), (2, 1));
        assert_eq!(index.position(5), (2, 2));
        assert_eq!(index.position(7), (3, 1));
        assert_eq!(index.position(source.len()), (4, 1));
    }

    #[test]
    fn ignores_a_byte_order_mark() {
        let source = "\u{feff}ab";
        assert_eq!(LineIndex::new(source).position(4), (1, 2));
    }
}
