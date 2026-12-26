//! The records of an exchange file, as ISO 10303-21 describes them.
//!
//! Nothing here knows what a record means. The reader has no recursion, takes
//! no size from the file, and keeps a small, fixed number of bytes for each
//! value.

use std::borrow::Cow;
use std::fmt;

use rustscape_ir::Diagnostic;

/// The most levels of parentheses. Tables of points need three.
const DEPTH: usize = 32;

/// The most values in a file, each of which takes 24 bytes.
const VALUES: usize = 20_000_000;

/// A part of the text or of the list of values.
type Span = (u32, u32);

#[derive(Debug, Clone, Copy)]
enum Value {
    /// `$`, or `*` for a value that follows from others.
    Absent,
    Integer(i64),
    Real(f64),
    Text(Span),
    /// A word between points, such as `.T.`.
    Word(Span),
    Reference(u64),
    List(Span),
    /// A value whose type has a name, such as `LENGTH_MEASURE(1.)`.
    Typed(u32),
}

/// One `NAME(values)`. Most records have one, some have several.
#[derive(Debug, Clone, Copy)]
struct Section {
    name: Span,
    values: Span,
}

#[derive(Debug, Clone, Copy)]
struct Entry {
    number: u64,
    sections: Span,
}

/// All records of a file, by their numbers.
pub(crate) struct Records<'a> {
    text: &'a [u8],
    values: Vec<Value>,
    sections: Vec<Section>,
    entries: Vec<Entry>,
    /// The first word of the schema, such as `AUTOMOTIVE_DESIGN`.
    pub schema: String,
}

/// The error for a file that does not follow the rules.
pub(crate) fn invalid(why: impl fmt::Display) -> Diagnostic {
    Diagnostic::error("invalid-step", why.to_string())
}

struct Reader<'a> {
    text: &'a [u8],
    at: usize,
    values: Vec<Value>,
    /// Values whose list is not complete.
    open: Vec<Value>,
}

/// A position in a file, which has less than 4 GB.
fn small(at: usize) -> u32 {
    u32::try_from(at).unwrap_or(u32::MAX)
}

fn wide(at: u32) -> usize {
    at as usize
}

fn cut<T>(all: &[T], (from, to): Span) -> &[T] {
    all.get(wide(from)..wide(to)).unwrap_or_default()
}

impl Reader<'_> {
    fn wrong(&self, why: impl fmt::Display) -> Diagnostic {
        let before = &self.text[..self.at.min(self.text.len())];
        #[allow(clippy::naive_bytecount)]
        let line = 1 + before.iter().filter(|byte| **byte == b'\n').count();
        invalid(format!("line {line}: {why}"))
    }

    fn peek(&self) -> Option<u8> {
        self.text.get(self.at).copied()
    }

    /// Goes to the next byte that is neither space nor comment.
    fn skip(&mut self) -> Result<Option<u8>, Diagnostic> {
        loop {
            match self.peek() {
                Some(byte) if byte <= b' ' => self.at += 1,
                Some(b'/') if self.text.get(self.at + 1) == Some(&b'*') => {
                    let rest = &self.text[self.at + 2..];
                    let end = rest.windows(2).position(|pair| pair == b"*/");
                    let end = end.ok_or_else(|| self.wrong("a comment does not end"))?;
                    self.at += end + 4;
                }
                other => return Ok(other),
            }
        }
    }

    fn expect(&mut self, byte: u8) -> Result<(), Diagnostic> {
        match self.skip()? {
            Some(found) if found == byte => {
                self.at += 1;
                Ok(())
            }
            None => Err(self.wrong("the file ends too early")),
            Some(found) => Err(self.wrong(format!(
                "`{}` should be here, not `{}`",
                char::from(byte),
                char::from(found).escape_default()
            ))),
        }
    }

    fn word(&mut self) -> Span {
        let from = self.at;
        let fits = |byte: u8| byte.is_ascii_alphanumeric() || matches!(byte, b'_' | b'-' | b'!');
        while self.peek().is_some_and(fits) {
            self.at += 1;
        }
        (small(from), small(self.at))
    }

    /// Goes behind the text whose first quotation mark was read.
    fn quoted(&mut self) -> Result<Span, Diagnostic> {
        let from = self.at;
        loop {
            let rest = &self.text[self.at..];
            let Some(end) = rest.iter().position(|byte| *byte == b'\'') else {
                return Err(self.wrong("a text does not end"));
            };
            self.at += end + 1;
            if self.peek() == Some(b'\'') {
                self.at += 1;
            } else {
                return Ok((small(from), small(self.at - 1)));
            }
        }
    }

    fn number(&mut self) -> Result<Value, Diagnostic> {
        let from = self.at;
        while self.peek().is_some_and(|b| b.is_ascii_digit() || b"+-.eE".contains(&b)) {
            self.at += 1;
        }
        let text = std::str::from_utf8(&self.text[from..self.at]).unwrap_or_default();
        if let Ok(whole) = text.parse::<i64>() {
            return Ok(Value::Integer(whole));
        }
        match text.parse::<f64>() {
            Ok(number) if number.is_finite() => Ok(Value::Real(number)),
            _ => Err(self.wrong(format!("`{text}` is not a number"))),
        }
    }

    fn reference(&mut self) -> Result<u64, Diagnostic> {
        self.at += 1;
        let from = self.at;
        while self.peek().is_some_and(|b| b.is_ascii_digit()) {
            self.at += 1;
        }
        let digits = std::str::from_utf8(&self.text[from..self.at]).unwrap_or_default();
        digits.parse().map_err(|_| self.wrong("`#` should be followed by a number"))
    }

    /// Reads values between parentheses, the first of which is next.
    fn list(&mut self) -> Result<Span, Diagnostic> {
        self.expect(b'(')?;
        // Where each list began, and whether it is the value of a type.
        let mut starts: Vec<(usize, bool)> = vec![(self.open.len(), false)];
        // Whether a value has to follow, may follow, or may not.
        let (mut value_next, mut may_close) = (true, true);
        loop {
            let Some(byte) = self.skip()? else {
                return Err(self.wrong("the file ends too early"));
            };
            if byte == b')' && may_close {
                self.at += 1;
                let (start, typed) = starts.pop().unwrap_or_default();
                let from = small(self.values.len());
                if self.values.len() + self.open.len() > VALUES {
                    let text = format!("the file has more than {VALUES} values");
                    return Err(Diagnostic::error("step-limit", text));
                }
                self.values.extend(self.open.drain(start..));
                let span = (from, small(self.values.len()));
                if starts.is_empty() {
                    return Ok(span);
                }
                if !typed {
                    self.open.push(Value::List(span));
                } else if span.1 == span.0 + 1 {
                    self.open.push(Value::Typed(span.0));
                } else {
                    return Err(self.wrong("a value with a type should be a single one"));
                }
                (value_next, may_close) = (false, true);
                continue;
            }
            if byte == b',' && !value_next {
                self.at += 1;
                (value_next, may_close) = (true, false);
                continue;
            }
            if !value_next {
                return Err(self.wrong("`,` or `)` is missing"));
            }
            let mut inner = false;
            let value = match byte {
                b'(' => {
                    self.at += 1;
                    starts.push((self.open.len(), false));
                    inner = true;
                    Value::Absent
                }
                b'$' | b'*' => {
                    self.at += 1;
                    Value::Absent
                }
                b'\'' => {
                    self.at += 1;
                    Value::Text(self.quoted()?)
                }
                b'"' => {
                    self.at += 1;
                    let rest = &self.text[self.at..];
                    let end = rest.iter().position(|byte| *byte == b'"');
                    self.at += end.ok_or_else(|| self.wrong("binary data do not end"))? + 1;
                    Value::Absent
                }
                b'#' => Value::Reference(self.reference()?),
                b'.' => {
                    self.at += 1;
                    let word = self.word();
                    if self.peek() != Some(b'.') {
                        return Err(self.wrong("a word between points does not end"));
                    }
                    self.at += 1;
                    Value::Word(word)
                }
                b'+' | b'-' | b'0'..=b'9' => self.number()?,
                b'A'..=b'Z' | b'a'..=b'z' | b'!' => {
                    self.word();
                    self.expect(b'(')?;
                    starts.push((self.open.len(), true));
                    inner = true;
                    Value::Absent
                }
                other => {
                    let shown = char::from(other).escape_default();
                    return Err(self.wrong(format!("`{shown}` begins no value")));
                }
            };
            if inner {
                if starts.len() > DEPTH {
                    let text = format!("more than {DEPTH} lists are inside each other");
                    return Err(Diagnostic { code: Some("step-limit".into()), ..self.wrong(text) });
                }
                (value_next, may_close) = (true, true);
            } else {
                self.open.push(value);
                (value_next, may_close) = (false, true);
            }
        }
    }

    /// Goes behind the next semicolon that is not in a text.
    fn leave(&mut self) -> Result<(), Diagnostic> {
        loop {
            match self.skip()? {
                None => return Err(self.wrong("the file ends too early")),
                Some(b'\'') => {
                    self.at += 1;
                    self.quoted()?;
                }
                Some(b';') => {
                    self.at += 1;
                    return Ok(());
                }
                Some(_) => self.at += 1,
            }
        }
    }
}

impl<'a> Records<'a> {
    pub fn read(text: &'a [u8]) -> Result<Self, Diagnostic> {
        let text = text.strip_prefix(b"\xef\xbb\xbf").unwrap_or(text);
        let mut reader = Reader { text, at: 0, values: Vec::new(), open: Vec::new() };
        reader.skip()?;
        let first = reader.word();
        if cut(text, first) != b"ISO-10303-21" {
            let help = "export the part as STEP (AP203, AP214 or AP242) as plain text, not packed";
            return Err(
                invalid("this is no STEP file: it does not begin with `ISO-10303-21`").help(help)
            );
        }
        reader.expect(b';')?;
        let mut sections: Vec<Section> = Vec::new();
        let mut entries: Vec<Entry> = Vec::new();
        let mut schema = String::new();
        let (mut data, mut any) = (false, false);
        loop {
            match reader.skip()? {
                None => return Err(reader.wrong("the file ends too early")),
                Some(b'#') if data => {
                    let number = reader.reference()?;
                    reader.expect(b'=')?;
                    let from = small(sections.len());
                    if reader.skip()? == Some(b'(') {
                        reader.at += 1;
                        while reader.skip()? != Some(b')') {
                            sections.push(Self::section(&mut reader)?);
                        }
                        reader.at += 1;
                    } else {
                        sections.push(Self::section(&mut reader)?);
                    }
                    reader.expect(b';')?;
                    entries.push(Entry { number, sections: (from, small(sections.len())) });
                }
                Some(b'A'..=b'Z' | b'a'..=b'z') => {
                    let word = reader.word();
                    match cut(text, word) {
                        b"DATA" => {
                            (data, any) = (true, true);
                            reader.leave()?;
                        }
                        b"ENDSEC" => {
                            data = false;
                            reader.expect(b';')?;
                        }
                        b"END-ISO-10303-21" => break,
                        b"FILE_SCHEMA" if !any => {
                            let list = reader.list()?;
                            reader.expect(b';')?;
                            let mut found = cut(&reader.values, list);
                            while let Some(Value::List(inner)) = found.first() {
                                found = cut(&reader.values, *inner);
                            }
                            if let Some(Value::Text(name)) = found.first() {
                                let name = decoded(cut(text, *name));
                                name.split([' ', '{'])
                                    .next()
                                    .unwrap_or_default()
                                    .clone_into(&mut schema);
                            }
                        }
                        _ if data => return Err(reader.wrong("a record should begin with `#`")),
                        _ => reader.leave()?,
                    }
                }
                // Other sections, such as anchors and signatures.
                Some(_) if !data => reader.leave()?,
                Some(_) => return Err(reader.wrong("a record should begin with `#`")),
            }
        }
        if !any {
            return Err(invalid("the file has no data"));
        }
        entries.sort_by_key(|entry| entry.number);
        if let Some(pair) = entries.windows(2).find(|pair| pair[0].number == pair[1].number) {
            return Err(invalid(format!("#{} is there twice", pair[0].number)));
        }
        Ok(Self { text, values: reader.values, sections, entries, schema })
    }

    fn section(reader: &mut Reader<'a>) -> Result<Section, Diagnostic> {
        reader.skip()?;
        let name = reader.word();
        if name.0 == name.1 {
            return Err(reader.wrong("the name of a record is missing"));
        }
        Ok(Section { name, values: reader.list()? })
    }

    pub fn get(&self, number: u64) -> Result<Record<'_>, Diagnostic> {
        let place = self.entries.binary_search_by_key(&number, |entry| entry.number);
        let place = place.map_err(|_| invalid(format!("#{number} is used but missing")))?;
        Ok(Record { file: self, entry: self.entries[place] })
    }

    /// All records by their numbers.
    pub fn all(&self) -> impl Iterator<Item = Record<'_>> {
        self.entries.iter().map(|entry| Record { file: self, entry: *entry })
    }
}

/// One record.
#[derive(Clone, Copy)]
pub(crate) struct Record<'a> {
    file: &'a Records<'a>,
    entry: Entry,
}

impl<'a> Record<'a> {
    pub fn number(&self) -> u64 {
        self.entry.number
    }

    fn sections(&self) -> &'a [Section] {
        cut(&self.file.sections, self.entry.sections)
    }

    /// Its name; the first of several.
    pub fn name(&self) -> &'a str {
        self.sections().first().map_or("", |own| self.file.name(own.name))
    }

    /// Its names, for messages.
    pub fn names(&self) -> String {
        let names: Vec<&str> = self.sections().iter().map(|own| self.file.name(own.name)).collect();
        names.join("+")
    }

    /// Whether it has this name, perhaps beside others.
    pub fn is(&self, name: &str) -> bool {
        self.part(name).is_some()
    }

    /// The values that belong to one of its names.
    pub fn part(&self, name: &str) -> Option<Values<'a>> {
        let own = self.sections().iter().find(|own| self.file.name(own.name) == name)?;
        Some(self.values(own))
    }

    /// The values of the first name.
    pub fn only(&self) -> Values<'a> {
        let empty = Values { file: self.file, number: self.number(), all: &[] };
        self.sections().first().map_or(empty, |own| self.values(own))
    }

    fn values(&self, own: &Section) -> Values<'a> {
        let values = cut(&self.file.values, own.values);
        Values { file: self.file, number: self.number(), all: values }
    }

    /// The numbers of all records that it names, at any depth of its lists.
    pub fn references(&self) -> Vec<u64> {
        let mut found = Vec::new();
        for own in self.sections() {
            // The lists of a record follow each other and end before its own.
            let mut open = vec![own.values];
            while let Some(span) = open.pop() {
                for value in cut(&self.file.values, span) {
                    match value {
                        Value::Reference(number) => found.push(*number),
                        Value::List(inner) => open.push(*inner),
                        Value::Typed(at) => open.push((*at, at + 1)),
                        _ => {}
                    }
                }
            }
        }
        found
    }
}

impl Records<'_> {
    fn name(&self, span: Span) -> &str {
        std::str::from_utf8(cut(self.text, span)).unwrap_or("")
    }
}

/// Values of a record or a list in it.
#[derive(Clone, Copy)]
pub(crate) struct Values<'a> {
    file: &'a Records<'a>,
    number: u64,
    all: &'a [Value],
}

impl<'a> Values<'a> {
    pub fn len(&self) -> usize {
        self.all.len()
    }

    fn wrong(&self, place: usize, what: &str) -> Diagnostic {
        let name = self.file.get(self.number).map_or_default(|own| own.names());
        invalid(format!("#{} ({name}): value {} should be {what}", self.number, place + 1))
    }

    /// The value without the name of its type.
    fn value(&self, place: usize) -> Option<Value> {
        let mut value = *self.all.get(place)?;
        while let Value::Typed(at) = value {
            value = *self.file.values.get(wide(at))?;
        }
        Some(value)
    }

    pub fn real(&self, place: usize) -> Result<f64, Diagnostic> {
        match self.value(place) {
            Some(Value::Real(number)) => Ok(number),
            // Nobody writes lengths with more than 15 digits without a point.
            #[allow(clippy::cast_precision_loss)]
            Some(Value::Integer(number)) => Ok(number as f64),
            _ => Err(self.wrong(place, "a number")),
        }
    }

    pub fn whole(&self, place: usize) -> Result<usize, Diagnostic> {
        let found = match self.value(place) {
            Some(Value::Integer(number)) => usize::try_from(number).ok(),
            _ => None,
        };
        found.ok_or_else(|| self.wrong(place, "a whole number"))
    }

    pub fn reference(&self, place: usize) -> Result<u64, Diagnostic> {
        match self.value(place) {
            Some(Value::Reference(number)) => Ok(number),
            _ => Err(self.wrong(place, "a reference")),
        }
    }

    /// The record that a value names.
    pub fn record(&self, place: usize) -> Result<Record<'a>, Diagnostic> {
        self.file.get(self.reference(place)?)
    }

    /// The same, or nothing if the value is absent.
    pub fn maybe(&self, place: usize) -> Result<Option<Record<'a>>, Diagnostic> {
        match self.value(place) {
            Some(Value::Reference(number)) => self.file.get(number).map(Some),
            Some(Value::Absent) | None => Ok(None),
            _ => Err(self.wrong(place, "a reference")),
        }
    }

    pub fn list(&self, place: usize) -> Result<Self, Diagnostic> {
        match self.value(place) {
            Some(Value::List(span)) => Ok(Self { all: cut(&self.file.values, span), ..*self }),
            _ => Err(self.wrong(place, "a list")),
        }
    }

    /// The records in a list of references.
    pub fn records(&self, place: usize) -> Result<Vec<Record<'a>>, Diagnostic> {
        let list = self.list(place)?;
        (0..list.len()).map(|k| list.record(k)).collect()
    }

    pub fn reals(&self, place: usize) -> Result<Vec<f64>, Diagnostic> {
        let list = self.list(place)?;
        (0..list.len()).map(|k| list.real(k)).collect()
    }

    pub fn wholes(&self, place: usize) -> Result<Vec<usize>, Diagnostic> {
        let list = self.list(place)?;
        (0..list.len()).map(|k| list.whole(k)).collect()
    }

    /// `.T.` or `.F.`.
    pub fn flag(&self, place: usize) -> Result<bool, Diagnostic> {
        match self.word(place) {
            Some("T") => Ok(true),
            Some("F") => Ok(false),
            _ => Err(self.wrong(place, "`.T.` or `.F.`")),
        }
    }

    /// A word between points.
    pub fn word(&self, place: usize) -> Option<&'a str> {
        match self.value(place) {
            Some(Value::Word(span)) => Some(self.file.name(span)),
            _ => None,
        }
    }

    /// A text; empty if it is absent.
    pub fn text(&self, place: usize) -> String {
        match self.value(place) {
            Some(Value::Text(span)) => decoded(cut(self.file.text, span)),
            _ => String::new(),
        }
    }
}

/// A text without the marks that stand for letters beyond ASCII.
fn decoded(bytes: &[u8]) -> String {
    let text: Cow<str> = match std::str::from_utf8(bytes) {
        Ok(text) => text.into(),
        // Old programs write the bytes of ISO 8859-1.
        Err(_) => bytes.iter().map(|byte| char::from(*byte)).collect(),
    };
    let mut out = String::with_capacity(text.len());
    let mut rest = text.as_ref();
    while let Some(place) = rest.find(['\\', '\'']) {
        out.push_str(&rest[..place]);
        rest = &rest[place..];
        let codes = |width: usize, body: &str, out: &mut String| {
            let digits: Vec<char> = body.chars().collect();
            let units = digits.chunks(width).map(|own| own.iter().collect::<String>());
            let units: Vec<u32> =
                units.map(|own| u32::from_str_radix(&own, 16).unwrap_or(0xfffd)).collect();
            if width == 4 {
                let units: Vec<u16> =
                    units.iter().map(|own| u16::try_from(*own).unwrap_or(0xfffd)).collect();
                out.push_str(&String::from_utf16_lossy(&units));
            } else {
                out.extend(units.iter().map(|own| char::from_u32(*own).unwrap_or('\u{fffd}')));
            }
        };
        let wide = [("\\X2\\", 4), ("\\X4\\", 8)];
        let found = wide.iter().find(|(mark, _)| rest.starts_with(mark));
        if let Some((_, width)) = found
            && let Some(end) = rest[4..].find("\\X0\\")
        {
            codes(*width, &rest[4..4 + end], &mut out);
            rest = &rest[4 + end + 4..];
        } else if rest.starts_with("\\X\\") && rest.get(3..5).is_some() {
            codes(2, &rest[3..5], &mut out);
            rest = &rest[5..];
        } else if let Some(own) = rest.strip_prefix("\\S\\").and_then(|own| own.chars().next()) {
            out.push(char::from_u32(u32::from(own) + 128).unwrap_or('\u{fffd}'));
            rest = &rest[3 + own.len_utf8()..];
        } else {
            // Marks of code pages and doubled signs.
            let page = rest.starts_with("\\P") && rest.as_bytes().get(3) == Some(&b'\\');
            if page {
                rest = rest.get(4..).unwrap_or("");
                continue;
            }
            out.push_str(&rest[..1]);
            let twice = rest.starts_with("\\\\") || rest.starts_with("''");
            rest = &rest[if twice { 2 } else { 1 }..];
        }
    }
    out.push_str(rest);
    // Control characters would confuse messages.
    out.retain(|own| !own.is_control());
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn file(data: &str) -> String {
        format!(
            "ISO-10303-21;\nHEADER;\nFILE_SCHEMA(('CONFIG_CONTROL_DESIGN'));\nENDSEC;\nDATA;\n\
             {data}\nENDSEC;\nEND-ISO-10303-21;\n"
        )
    }

    #[test]
    fn records_have_values_of_all_kinds() {
        let text = file(
            "#7 = A('it''s; #1', (1, -2.5E-1, 3.), .T., #9, $, *, L(4.), \"0F\");\n\
             /* ; */ #9=(B(#7)C()D('x'));",
        );
        let records = Records::read(text.as_bytes()).unwrap();
        assert_eq!(records.schema, "CONFIG_CONTROL_DESIGN");
        let a = records.get(7).unwrap();
        let own = a.only();
        assert_eq!((a.name(), own.len(), own.text(0).as_str()), ("A", 8, "it's; #1"));
        assert_eq!(own.reals(1).unwrap(), [1.0, -0.25, 3.0]);
        assert!(own.flag(2).unwrap() && own.maybe(4).unwrap().is_none());
        assert_eq!(own.real(6).unwrap(), 4.0);
        assert_eq!(a.references(), [9]);
        let b = own.record(3).unwrap();
        assert!(b.is("C") && !b.is("A") && b.names() == "B+C+D");
        assert_eq!(b.part("D").unwrap().text(0), "x");
        let message = own.whole(0).unwrap_err().message;
        assert_eq!(message, "#7 (A): value 1 should be a whole number");
        assert!(records.get(8).is_err());
    }

    #[test]
    fn letters_beyond_ascii_are_understood() {
        for (text, meaning) in [
            ("Tr\\X\\E4ger", "Träger"),
            ("\\X2\\03B103B2\\X0\\!", "αβ!"),
            ("\\X4\\0001F600\\X0\\", "\u{1f600}"),
            ("\\S\\d", "ä"),
            ("\\PA\\x", "x"),
            ("a\\\\b", "a\\b"),
            ("\\X2\\03", "\\X2\\03"),
        ] {
            assert_eq!(decoded(text.as_bytes()), meaning, "{text}");
        }
        assert_eq!(decoded(b"Tr\xe4ger"), "Träger");
    }

    #[test]
    fn broken_files_say_where() {
        let whole = file("#1=A();\n#2=B((1.,2.),'x');");
        assert!(Records::read(whole.as_bytes()).is_ok());
        // No shorter file is accepted, and nothing panics.
        for end in 0..whole.len() - 3 {
            assert!(Records::read(&whole.as_bytes()[..end]).is_err(), "{end}");
        }
        let message = |data: &str| Records::read(file(data).as_bytes()).err().unwrap().message;
        assert_eq!(message("#1=A(\n1..2);"), "line 7: `1..2` is not a number");
        assert!(message("#1=A(1 2);").contains("missing"));
        assert!(message("#1=A(,);").contains("begins no value"));
        assert!(message("#1=A(1,);").contains("begins no value"));
        assert!(message("#1=A();#1=B();").contains("twice"));
        assert!(message("#1=A(1e999);").contains("not a number"));
        let deep = format!("#1=A({}1{});", "(".repeat(100_000), ")".repeat(100_000));
        assert!(message(&deep).contains("inside each other"));
    }
}
