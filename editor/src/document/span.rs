//! Places in a text, in bytes.

use std::ops::Range;

use crate::engine::{Edit, Place};

/// The difference of two texts: one piece that came in the place of another.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Step {
    start: usize,
    old_end: usize,
    new_end: usize,
}

impl Step {
    /// Finds the shortest such piece.
    pub fn between(old: &str, new: &str) -> Self {
        let mut start = old.bytes().zip(new.bytes()).take_while(|(a, b)| a == b).count();
        while !old.is_char_boundary(start) {
            start -= 1;
        }
        let rest = old.bytes().skip(start).rev().zip(new.bytes().skip(start).rev());
        let mut tail = rest.take_while(|(a, b)| a == b).count();
        while !old.is_char_boundary(old.len() - tail) {
            tail -= 1;
        }
        Self { start, old_end: old.len() - tail, new_end: new.len() - tail }
    }

    /// The step as an edit of the old text, if it changes something.
    pub fn edit(&self, new: &str) -> Option<Edit> {
        let text = new[self.start..self.new_end].to_owned();
        let is_change = self.old_end > self.start || !text.is_empty();
        is_change.then_some(Edit { start: self.start, end: self.old_end, text })
    }

    /// Where a place of the old text is in the new one. There is none if
    /// something was changed inside it.
    pub fn moved(&self, (start, end): (usize, usize)) -> Option<(usize, usize)> {
        if end <= self.start {
            Some((start, end))
        } else if start >= self.old_end {
            let shift = |at: usize| at - self.old_end + self.new_end;
            Some((shift(start), shift(end)))
        } else {
            None
        }
    }
}

/// The word at a place of the compiler, or one letter where there is none.
pub fn word(text: &str, place: &Place) -> Option<(usize, usize)> {
    let position = place.position();
    let lines = text.split_inclusive('\n').scan(0, |next, line| {
        let start = *next;
        *next += line.len();
        Some((start, line))
    });
    let (start, line) = lines.take(position.line as usize + 1).last()?;
    let line = line.trim_end_matches(['\n', '\r']);
    let column =
        line.char_indices().nth(position.character as usize).map_or(line.len(), |own| own.0);
    let is_word = |own: char| own.is_alphanumeric() || own == '_';
    let rest = &line[column..];
    let length = rest.find(|own| !is_word(own)).unwrap_or(rest.len());
    let length = if length == 0 { rest.chars().next().map_or(0, char::len_utf8) } else { length };
    Some((start + column, start + column + length))
}

/// The part of a place that can be underlined: something in its first line, or
/// before it if there is nothing.
pub fn seen(text: &str, range: Range<usize>) -> Range<usize> {
    let floor = |at: usize| text.floor_char_boundary(at);
    let (start, end) = (floor(range.start), floor(range.end));
    let line = text[start..].find(['\n', '\r']).map_or(text.len(), |own| start + own);
    let end = end.min(line);
    if end > start {
        return start..end;
    }
    let next = text[start..line].chars().next();
    let before = text[..start].chars().next_back().filter(|own| !matches!(own, '\n' | '\r'));
    match (next, before) {
        (Some(own), _) => start..start + own.len_utf8(),
        (None, Some(own)) => start - own.len_utf8()..start,
        (None, None) => start..start,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn places_move_with_the_text() {
        let old = "a = é;\nb = 2;\n";
        let step = Step::between(old, "a = èx;\nb = 2;\n");
        assert_eq!(step, Step { start: 4, old_end: 6, new_end: 7 });
        assert_eq!(step.moved((0, 1)), Some((0, 1)));
        assert_eq!(step.moved((4, 6)), None);
        let b = old.find('b').unwrap();
        assert_eq!(step.moved((b, b + 1)), Some((b + 1, b + 2)));
        assert_eq!(Step::between("aa", "aaa"), Step { start: 2, old_end: 2, new_end: 3 });
        assert_eq!(Step::between("aaa", "a"), Step { start: 1, old_end: 3, new_end: 1 });
        assert_eq!(Step::between("é", "è"), Step { start: 0, old_end: 2, new_end: 2 });
        // An empty text has an end like any other.
        assert_eq!(Step::between("", "b").moved((0, 0)), Some((0, 0)));
    }

    #[test]
    fn places_of_the_compiler_become_words() {
        let text = "é bc\r\n  x_1 == ü";
        let at = |line, column| {
            let (start, end) = word(text, &Place { line, column, ..Place::default() })?;
            text.get(start..end)
        };
        assert_eq!((at(1, 3), at(2, 3), at(2, 7)), (Some("bc"), Some("x_1"), Some("=")));
        assert_eq!((at(2, 10), at(2, 99)), (Some("ü"), Some("")));
    }

    #[test]
    fn something_is_underlined_wherever_a_message_is() {
        let text = "ab é\n\nc";
        let seen = |start, end| &text[seen(text, start..end)];
        assert_eq!((seen(3, 5), seen(3, 8)), ("é", "é"));
        // At the end of a line, and with an end inside of a letter.
        assert_eq!((seen(5, 5), seen(3, 4)), ("é", "é"));
        assert_eq!((seen(6, 6), seen(8, 8), seen(99, 99)), ("", "c", "c"));
    }
}
