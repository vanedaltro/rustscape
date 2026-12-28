//! The text of a table: how its bytes become characters, lines and fields.

use std::borrow::Cow;

use super::{Read, broken};

/// The most columns of a table.
pub(super) const MOST_COLUMNS: usize = 10_000;

/// What the bytes from 0x80 to 0x9f mean in Windows-1252.
const WINDOWS: [char; 32] = [
    '€', '\u{81}', '‚', 'ƒ', '„', '…', '†', '‡', 'ˆ', '‰', 'Š', '‹', 'Œ', '\u{8d}', 'Ž', '\u{8f}',
    '\u{90}', '\u{2018}', '\u{2019}', '\u{201c}', '\u{201d}', '•', '–', '—', '\u{2dc}', '™', 'š',
    '›', 'œ', '\u{9d}', 'ž', 'Ÿ',
];

/// Files of other kinds, by their first bytes.
const OTHERS: [(&[u8], &str); 4] = [
    (b"PK\x03\x04", "a spreadsheet such as `.xlsx` or an archive"),
    (b"\xd0\xcf\x11\xe0", "a spreadsheet such as `.xls`"),
    (b"\x1f\x8b", "a compressed file"),
    (b"PAR1", "a Parquet file"),
];

/// The characters of a file, and how they were written.
pub(super) fn decode(bytes: &[u8]) -> Read<(Cow<'_, str>, &'static str)> {
    if let Some((_, what)) = OTHERS.iter().find(|(begin, _)| bytes.starts_with(begin)) {
        return Err(broken(format!("this is {what} and no text"))
            .help("save the table as text, such as CSV"));
    }
    let wide = |rest: &[u8], unit: fn([u8; 2]) -> u16, name| {
        let (pairs, odd) = rest.as_chunks::<2>();
        let text = String::from_utf16(&pairs.iter().map(|pair| unit(*pair)).collect::<Vec<_>>());
        match text {
            Ok(text) if odd.is_empty() => Ok((Cow::Owned(text), name)),
            _ => Err(broken(format!("the text is damaged: it says that it is {name}, but is not"))),
        }
    };
    let (text, name) = if let Some(rest) = bytes.strip_prefix(b"\xff\xfe") {
        wide(rest, u16::from_le_bytes, "UTF-16")?
    } else if let Some(rest) = bytes.strip_prefix(b"\xfe\xff") {
        wide(rest, u16::from_be_bytes, "UTF-16")?
    } else {
        let bytes = bytes.strip_prefix(b"\xef\xbb\xbf").unwrap_or(bytes);
        if let Ok(text) = std::str::from_utf8(bytes) {
            (Cow::Borrowed(text), "UTF-8")
        } else {
            let letter = |byte: &u8| match byte {
                0x80..=0x9f => WINDOWS[usize::from(byte - 0x80)],
                _ => char::from(*byte),
            };
            (Cow::Owned(bytes.iter().map(letter).collect()), "Windows-1252")
        }
    };
    if let Some(place) = text.find('\0') {
        let line = lines_before(&text[..place]) + 1;
        return Err(broken(format!("this is no text: line {line} has a zero byte"))
            .help("save the table as text in UTF-8"));
    }
    if text.trim().is_empty() {
        return Err(broken("the file is empty"));
    }
    Ok((text, name))
}

/// How many lines end in a text.
pub(super) fn lines_before(text: &str) -> usize {
    let bytes = text.as_bytes();
    let ends = |k: &usize| match bytes[*k] {
        b'\n' => true,
        b'\r' => bytes.get(k + 1) != Some(&b'\n'),
        _ => false,
    };
    (0..bytes.len()).filter(ends).count()
}

/// One field of a line, without quotes and spaces around it.
#[derive(Debug, Clone, PartialEq)]
pub(super) struct Field<'t> {
    pub text: Cow<'t, str>,
    /// Where it begins in the text.
    pub at: usize,
}

/// A line of a table, which can have further lines within quotes.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct Record {
    /// The number of its first line, counted from one.
    pub line: usize,
    /// Where it begins and ends in the text.
    pub begin: usize,
    pub end: usize,
    /// Whether nothing comes after it, not even the end of a line.
    pub is_cut: bool,
    /// Whether it is a comment or has nothing in it.
    pub is_idle: bool,
    /// Whether a quote is never closed, or something follows a closed one.
    pub is_damaged: bool,
}

/// Goes through the lines of a text.
#[derive(Debug, Clone)]
pub(super) struct Records<'t> {
    text: &'t str,
    separator: char,
    at: usize,
    line: usize,
}

/// What begins a comment.
const COMMENTS: [&str; 3] = ["#", "%", "//"];

/// The text of a comment, or nothing if a line is none.
pub(super) fn comment(line: &str) -> Option<&str> {
    let line = line.trim_start();
    // A missing value can be written like this too.
    if line.starts_with("#N/A") {
        return None;
    }
    let mark = COMMENTS.iter().find(|mark| line.starts_with(**mark))?;
    Some(line.trim_start_matches(*mark).trim())
}

impl<'t> Records<'t> {
    pub fn new(text: &'t str, separator: char) -> Self {
        Self { text, separator, at: 0, line: 1 }
    }

    /// The end of the line around a place, and where the next one begins.
    fn line_end(&self, from: usize) -> (usize, usize) {
        let bytes = self.text.as_bytes();
        match bytes[from..].iter().position(|byte| matches!(byte, b'\n' | b'\r')) {
            None => (bytes.len(), bytes.len()),
            Some(length) => {
                let end = from + length;
                let both = bytes[end] == b'\r' && bytes.get(end + 1) == Some(&b'\n');
                (end, end + if both { 2 } else { 1 })
            }
        }
    }

    /// Reads the next line into `fields`.
    pub fn next(&mut self, fields: &mut Vec<Field<'t>>) -> Read<Option<Record>> {
        fields.clear();
        if self.at >= self.text.len() {
            return Ok(None);
        }
        let (begin, line) = (self.at, self.line);
        let (mut end, mut after) = self.line_end(begin);
        self.line += 1;
        let own = &self.text[begin..end];
        let mut record =
            Record { line, begin, end, is_cut: end == after, is_idle: true, is_damaged: false };
        if own.trim().is_empty() || comment(own).is_some() {
            self.at = after;
            return Ok(Some(record));
        }
        record.is_idle = false;
        let is_space = self.separator == ' ';
        let mut at = begin;
        loop {
            // Spaces around a field, but not a tab that separates.
            let skipped = |c: char| c != self.separator && matches!(c, ' ' | '\t' | '\u{a0}');
            let skipped = |c: char| if is_space { matches!(c, ' ' | '\t') } else { skipped(c) };
            at = end - self.text[at..end].trim_start_matches(skipped).len();
            if is_space && at == end && !fields.is_empty() {
                break;
            }
            if fields.len() == MOST_COLUMNS {
                let text = format!("line {line} has more than {MOST_COLUMNS} columns");
                return Err(broken(text));
            }
            let start = at;
            if self.text[at..end].starts_with('"') {
                let mut content = String::new();
                at += 1;
                loop {
                    let Some(length) = self.text[at..end].find('"') else {
                        // The line goes on after its end.
                        content.push_str(&self.text[at..end]);
                        if after >= self.text.len() {
                            record.is_damaged = true;
                            at = end;
                            break;
                        }
                        content.push('\n');
                        at = after;
                        (end, after) = self.line_end(at);
                        self.line += 1;
                        continue;
                    };
                    content.push_str(&self.text[at..at + length]);
                    at += length + 1;
                    if !self.text[at..end].starts_with('"') {
                        break;
                    }
                    content.push('"');
                    at += 1;
                }
                let rest = &self.text[at..end];
                let length = rest.find(self.is_separator()).unwrap_or(rest.len());
                record.is_damaged |= !rest[..length].trim().is_empty();
                at += length;
                fields.push(Field { text: Cow::Owned(content.trim().to_owned()), at: start });
            } else {
                let rest = &self.text[at..end];
                let length = rest.find(self.is_separator()).unwrap_or(rest.len());
                fields.push(Field { text: Cow::Borrowed(rest[..length].trim()), at: start });
                at += length;
            }
            let Some(next) = self.text[at..end].chars().next() else { break };
            at += next.len_utf8();
        }
        self.at = after;
        (record.end, record.is_cut) = (end, end == after);
        Ok(Some(record))
    }

    fn is_separator(&self) -> impl Fn(char) -> bool + use<> {
        let own = self.separator;
        move |c| c == own || own == ' ' && c == '\t'
    }
}

#[cfg(test)]
mod tests {
    use super::{Records, decode, lines_before};

    fn all(text: &str, separator: char) -> Vec<(usize, Vec<String>, bool)> {
        let mut records = Records::new(text, separator);
        let mut fields = Vec::new();
        let mut found = Vec::new();
        while let Some(own) = records.next(&mut fields).unwrap() {
            if !own.is_idle {
                let texts = fields.iter().map(|own| own.text.to_string()).collect();
                found.push((own.line, texts, own.is_damaged));
            }
        }
        found
    }

    fn texts(list: &[&str]) -> Vec<String> {
        list.iter().map(ToString::to_string).collect()
    }

    #[test]
    fn lines_end_like_on_every_system() {
        for end in ["\n", "\r\n", "\r"] {
            let text = ["a,b", "", "# no", " 1 ,\t2", "3,"].join(end);
            let expected = [
                (1, texts(&["a", "b"]), false),
                (4, texts(&["1", "2"]), false),
                (5, texts(&["3", ""]), false),
            ];
            assert_eq!(all(&text, ','), expected, "{end:?}");
        }
        assert_eq!(lines_before("a\r\nb\rc\n"), 3);
    }

    #[test]
    fn quotes_hold_separators_and_ends_of_lines() {
        let text = "\"a, \"\"b\"\"\" , \"c\nd\"\n1,\"2\"\n";
        let expected = [(1, texts(&["a, \"b\"", "c\nd"]), false), (3, texts(&["1", "2"]), false)];
        assert_eq!(all(text, ','), expected);
        assert_eq!(all("1,\"2\n3,4", ','), [(1, texts(&["1", "2\n3,4"]), true)]);
        assert!(all("1,\"2\"x,3", ',')[0].2);
        // An inch is no quote.
        assert_eq!(all("5\",6", ','), [(1, texts(&["5\"", "6"]), false)]);
    }

    #[test]
    fn spaces_separate_together() {
        assert_eq!(all("  1   2\t 3  ", ' '), [(1, texts(&["1", "2", "3"]), false)]);
        assert_eq!(all("1\t\t3", '\t'), [(1, texts(&["1", "", "3"]), false)]);
    }

    #[test]
    fn characters_are_read_in_every_usual_form() {
        let wide = |begin: [u8; 2], unit: fn(u16) -> [u8; 2]| {
            let text = "T;1 °".encode_utf16().flat_map(unit);
            begin.into_iter().chain(text).collect::<Vec<u8>>()
        };
        for (bytes, name) in [
            ("T;1 °".as_bytes().to_vec(), "UTF-8"),
            ("\u{feff}T;1 °".as_bytes().to_vec(), "UTF-8"),
            (b"T;1 \xb0".to_vec(), "Windows-1252"),
            (wide([0xff, 0xfe], u16::to_le_bytes), "UTF-16"),
            (wide([0xfe, 0xff], u16::to_be_bytes), "UTF-16"),
        ] {
            let (text, found) = decode(&bytes).unwrap();
            assert_eq!((&*text, found), ("T;1 °", name));
        }
        for (bytes, part) in [
            (&b"PK\x03\x04rest"[..], "spreadsheet"),
            (b"t,x\n1,\x002", "line 2 has a zero byte"),
            (b"\xff\xfet", "damaged"),
            (b" \n\n", "empty"),
            (b"", "empty"),
        ] {
            let message = decode(bytes).unwrap_err().message;
            assert!(message.contains(part), "{message}");
        }
    }
}
