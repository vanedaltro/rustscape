//! Splits one source text into tokens.

use crate::source::{FileId, Span, to_u32};
use crate::token::{Token, TokenKind};

/// Operators and punctuation marks, longer ones first.
const SYMBOLS: [&str; 51] = [
    "===", "!==", "<<<", ">>>", "&&&", "==", "!=", "<=", ">=", "&&", "||", "**", "<<", ">>", "~&",
    "~|", "~^", "^~", "<+", "->", "=>", "*>", "+:", "-:", "'{", "+", "-", "*", "/", "%", "!", "~",
    "&", "|", "^", "<", ">", "=", "?", ":", ";", ",", ".", "(", ")", "[", "]", "{", "}", "#", "@",
];

/// What is wrong with a token: a code and a message.
pub(crate) type LexError = (&'static str, String);

/// How the text is divided at the current place.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Mode {
    Usual,
    /// After a base: the digits, which may look like a name.
    Digits,
    /// In the table of a primitive, until `endtable`.
    Table,
    /// In the list after `edge`, until `]`.
    Edges,
}

struct Lexer<'t> {
    text: &'t str,
    file: FileId,
    position: usize,
    mode: Mode,
    /// Within `(* *)`.
    attribute: bool,
    /// The kind and text of the last token that is not white space.
    last: (TokenKind, &'t str),
    errors: Vec<(usize, LexError)>,
}

/// Splits a text into tokens, which together contain all of it. An error
/// belongs to the token with the given index.
pub(crate) fn tokenize(file: FileId, text: &str) -> (Vec<Token>, Vec<(usize, LexError)>) {
    let mut lexer = Lexer {
        text,
        file,
        position: 0,
        mode: Mode::Usual,
        attribute: false,
        last: (TokenKind::Space, ""),
        errors: Vec::new(),
    };
    let mut tokens = Vec::new();
    while lexer.position < text.len() {
        let start = lexer.position;
        let (kind, error) = lexer.next();
        // Whatever happens, there is progress and the text stays whole.
        lexer.position = lexer.position.clamp(start + 1, text.len());
        while !text.is_char_boundary(lexer.position) {
            lexer.position += 1;
        }
        if let Some(error) = error {
            lexer.errors.push((tokens.len(), error));
        }
        let end = lexer.position;
        lexer.follow(kind, &text[start..end]);
        let span = Span::new(lexer.file, to_u32(start), to_u32(end));
        tokens.push(Token { kind, span, expansion: None, replaced: false });
    }
    (tokens, lexer.errors)
}

/// Whether a character can stand in a name after its beginning.
fn in_name(c: char) -> bool {
    c.is_ascii_alphanumeric() || matches!(c, '_' | '$')
}

type Lexed = (TokenKind, Option<LexError>);

impl<'t> Lexer<'t> {
    fn rest(&self) -> &'t str {
        &self.text[self.position..]
    }

    /// The character at a distance in bytes; ASCII is all that matters.
    fn at(&self, distance: usize) -> char {
        self.text.as_bytes().get(self.position + distance).map_or('\0', |byte| char::from(*byte))
    }

    fn skip_while(&mut self, wanted: impl Fn(char) -> bool) {
        let rest = self.rest();
        self.position += rest.find(|c| !wanted(c)).unwrap_or(rest.len());
    }

    /// Notes what a token means for those after it.
    fn follow(&mut self, kind: TokenKind, text: &'t str) {
        use TokenKind::{Base, Comment, Continuation, Identifier, LineEnd, Space, Symbol};
        if matches!(kind, Space | Comment | LineEnd | Continuation) {
            return;
        }
        self.mode = match (self.mode, kind, text) {
            (Mode::Table, _, "endtable") | (Mode::Edges, _, "]") => Mode::Usual,
            (Mode::Table | Mode::Edges, ..) => self.mode,
            (_, Base, _) => Mode::Digits,
            // No row begins like an assignment, so this is a misused name.
            (_, Identifier, "table")
                if self.last == (Symbol, ";")
                    && !self.rest().trim_start().starts_with(['[', '=', ',']) =>
            {
                Mode::Table
            }
            (_, Symbol, "[") if self.last == (Identifier, "edge") => Mode::Edges,
            _ => Mode::Usual,
        };
        match text {
            "(*" if kind == Symbol => self.attribute = true,
            "*)" if kind == Symbol => self.attribute = false,
            _ => {}
        }
        self.last = (kind, text);
    }

    fn next(&mut self) -> Lexed {
        let c = self.at(0);
        let next = self.at(1);
        match c {
            '\n' => self.take(1, TokenKind::LineEnd),
            ' ' | '\t' | '\r' | '\x0b' | '\x0c' => {
                self.skip_while(|c| matches!(c, ' ' | '\t' | '\r' | '\x0b' | '\x0c'));
                (TokenKind::Space, None)
            }
            '/' if next == '/' => {
                self.skip_while(|c| c != '\n');
                (TokenKind::Comment, None)
            }
            '/' if next == '*' => self.block_comment(),
            '\\' if matches!((next, self.at(2)), ('\n', _) | ('\r', '\n')) => {
                self.take(if next == '\n' { 2 } else { 3 }, TokenKind::Continuation)
            }
            '`' if next.is_ascii_alphabetic() || next == '_' => {
                self.position += 1;
                self.skip_while(in_name);
                (TokenKind::Accent, None)
            }
            '`' if next == '\\' => {
                self.position += 1;
                self.skip_while(|c| c.is_ascii_graphic());
                (TokenKind::Accent, None)
            }
            _ if matches!(self.mode, Mode::Table | Mode::Edges) => self.sign(),
            _ if self.mode == Mode::Digits && (in_name(c) && c != '$' || c == '?') => {
                self.skip_while(|c| in_name(c) && c != '$' || c == '?');
                (TokenKind::Digits, None)
            }
            '\\' if next.is_ascii_graphic() => {
                self.skip_while(|c| c.is_ascii_graphic());
                (TokenKind::EscapedIdentifier, None)
            }
            '"' => self.string(),
            '0'..='9' => self.number(),
            '.' if next.is_ascii_digit() && !self.after_value() => self.number(),
            '\'' if self.base() > 0 => self.take(self.base(), TokenKind::Base),
            '$' if in_name(next) => {
                self.position += 1;
                self.skip_while(in_name);
                (TokenKind::SystemName, None)
            }
            _ if c.is_ascii_alphabetic() || c == '_' => {
                self.skip_while(in_name);
                (TokenKind::Identifier, None)
            }
            _ => self.symbol(),
        }
    }

    fn take(&mut self, length: usize, kind: TokenKind) -> Lexed {
        self.position += length;
        (kind, None)
    }

    /// Whether the last token ends a value, so that a point begins a member.
    fn after_value(&self) -> bool {
        let (kind, text) = self.last;
        matches!(kind, TokenKind::Identifier | TokenKind::EscapedIdentifier)
            || matches!(text, ")" | "]" | "}")
    }

    fn block_comment(&mut self) -> Lexed {
        if let Some(length) = self.rest()[2..].find("*/") {
            return self.take(length + 4, TokenKind::Comment);
        }
        self.position = self.text.len();
        let message = "the comment never ends".to_owned();
        (TokenKind::Comment, Some(("unterminated", message)))
    }

    /// The length of a base such as `'sh`, or zero.
    fn base(&self) -> usize {
        let signed = usize::from(matches!(self.at(1), 's' | 'S'));
        let letter = self.at(1 + signed);
        if matches!(letter.to_ascii_lowercase(), 'b' | 'o' | 'd' | 'h') { 2 + signed } else { 0 }
    }

    /// One sign of a table, or a word such as `endtable`.
    fn sign(&mut self) -> Lexed {
        let word = self.rest().strip_prefix("endtable");
        if word.is_some_and(|rest| !rest.starts_with(in_name)) {
            return self.take(8, TokenKind::Identifier);
        }
        // Without its `endtable` a table must not swallow the whole file.
        for end in ["endprimitive", "endmodule", "module"] {
            if self.rest().strip_prefix(end).is_some_and(|rest| !rest.starts_with(in_name)) {
                self.mode = Mode::Usual;
                return self.take(end.len(), TokenKind::Identifier);
            }
        }
        match self.at(0) {
            ';' | ':' | '(' | ')' | '[' | ']' | ',' => self.take(1, TokenKind::Symbol),
            c if c.is_ascii_graphic() => self.take(1, TokenKind::TableSign),
            _ => self.symbol(),
        }
    }

    fn string(&mut self) -> Lexed {
        self.position += 1;
        let mut continued = None;
        loop {
            self.skip_while(|c| !matches!(c, '"' | '\\' | '\n'));
            match (self.at(0), self.at(1)) {
                ('"', _) => {
                    self.position += 1;
                    return (TokenKind::String, continued);
                }
                ('\\', '\n' | '\r')
                    if self.rest()[1..].trim_start_matches('\r').starts_with('\n') =>
                {
                    self.skip_while(|c| c != '\n');
                    self.position += 1;
                    let message = "a text that goes on in the next line is not standard";
                    continued = Some(("continued-text", message.to_owned()));
                }
                ('\\', '\0') | ('\n' | '\0', _) => {
                    let message = "the text has no closing quote on its line".to_owned();
                    return (TokenKind::String, Some(("unterminated", message)));
                }
                _ => {
                    // The escaped character may have several bytes.
                    self.position += 1;
                    let length = self.rest().chars().next().map_or(0, char::len_utf8);
                    self.position += length;
                }
            }
        }
    }

    fn number(&mut self) -> Lexed {
        let start = self.position;
        let digit = |c: char| c.is_ascii_digit() || c == '_';
        let mut kind = TokenKind::Integer;
        let mut problem = None;
        self.skip_while(digit);
        if self.at(0) == '.' {
            kind = TokenKind::Real;
            if self.position == start {
                problem = Some("a digit is needed before the decimal point");
            }
            self.position += 1;
            if !self.at(0).is_ascii_digit() {
                problem = Some("a digit is needed after the decimal point");
            }
            self.skip_while(digit);
        }
        if matches!(self.at(0), 'e' | 'E') {
            let signed = usize::from(matches!(self.at(1), '+' | '-'));
            if self.at(1 + signed).is_ascii_digit() {
                kind = TokenKind::Real;
                self.position += 1 + signed;
                self.skip_while(digit);
            }
        } else if "TGMKkmunpfa".contains(self.at(0)) && !in_name(self.at(1)) {
            kind = TokenKind::Real;
            self.position += 1;
        }
        if in_name(self.at(0)) {
            self.skip_while(in_name);
            problem = problem.or(Some("the letters after the number are not a scale such as `u`"));
        }
        let text = &self.text[start..self.position];
        (
            kind,
            problem.map(|problem| ("invalid-number", format!("`{text}` is no number: {problem}"))),
        )
    }

    fn symbol(&mut self) -> Lexed {
        let rest = self.rest();
        if let Some(inner) = rest.strip_prefix("(*") {
            // `@(*)` is not an attribute.
            let empty = inner.trim_start().starts_with(')');
            return self.take(if empty { 1 } else { 2 }, TokenKind::Symbol);
        }
        if self.attribute && rest.starts_with("*)") {
            return self.take(2, TokenKind::Symbol);
        }
        if let Some(symbol) = SYMBOLS.iter().find(|symbol| rest.starts_with(**symbol)) {
            return self.take(symbol.len(), TokenKind::Symbol);
        }
        if rest.starts_with('\u{feff}') {
            return self.take(3, TokenKind::Space);
        }
        let c = rest.chars().next().unwrap_or_default();
        self.position += c.len_utf8();
        if c == '`' {
            // Two of them join names in another language.
            self.position += usize::from(self.at(0) == '`');
            let message = "a grave accent must stand before the name of a macro or directive";
            return (TokenKind::Unknown, Some(("invalid-character", message.to_owned())));
        }
        let message = format!("the character `{}` has no meaning here", c.escape_debug());
        (TokenKind::Unknown, Some(("invalid-character", message)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::source::Sources;

    /// The tokens that are not white space, and the codes of errors.
    fn split(text: &str) -> (Vec<String>, Vec<&'static str>) {
        let mut sources = Sources::default();
        let file = sources.add("a.va".into(), text.into(), None);
        let (tokens, errors) = tokenize(file, text);
        let whole: String = tokens.iter().map(|token| sources.text(token.span)).collect();
        assert_eq!(whole, text);
        let solid = tokens
            .iter()
            .filter(|token| !matches!(token.kind, TokenKind::Space | TokenKind::LineEnd))
            .map(|token| sources.text(token.span).to_owned());
        (solid.collect(), errors.into_iter().map(|(_, (code, _))| code).collect())
    }

    fn words(text: &str) -> Vec<String> {
        let (words, errors) = split(text);
        assert_eq!(errors, [""; 0], "{text}");
        words
    }

    #[test]
    fn reads_numbers() {
        for text in ["12", "1_000", "1.5", "1e3", "1.5E-3", "7k", "1.3u", "2.0T", "3a"] {
            assert_eq!(words(text), [text]);
        }
        assert_eq!(
            words("4'b10x1 'h 3F 8 'shz3"),
            ["4", "'b", "10x1", "'h", "3F", "8", "'sh", "z3"]
        );
        assert_eq!(words("1e3-2"), ["1e3", "-", "2"]);
        for text in ["9.", ".5", "4.E3", "4af", "10ns", "1.2.3", "1e", "1e3k"] {
            assert_eq!(split(text).1, ["invalid-number"], "{text}");
        }
    }

    #[test]
    fn tells_attributes_from_other_brackets() {
        assert_eq!(words("(* a=1 *) b"), ["(*", "a", "=", "1", "*)", "b"]);
        assert_eq!(words("@(*) @( * )"), ["@", "(", "*", ")", "@", "(", "*", ")"]);
        assert_eq!(words("a*(b)"), ["a", "*", "(", "b", ")"]);
    }

    #[test]
    fn reads_operators_and_names() {
        assert_eq!(words("V(a)<+-b;"), ["V", "(", "a", ")", "<+", "-", "b", ";"]);
        assert_eq!(words("\\a+b c$d $x$y"), ["\\a+b", "c$d", "$x$y"]);
        assert_eq!(words("'{1,2}"), ["'{", "1", ",", "2", "}"]);
        assert_eq!(words("I(<p>)>=0"), ["I", "(", "<", "p", ">", ")", ">=", "0"]);
        assert_eq!(words("a.b[1].c"), ["a", ".", "b", "[", "1", "]", ".", "c"]);
        assert_eq!(split("a \u{20ac} b").1, ["invalid-character"]);
    }

    #[test]
    fn reads_tables_by_sign() {
        let table = words("; table 0x : 1 : - ; endtable x1");
        assert_eq!(table, [";", "table", "0", "x", ":", "1", ":", "-", ";", "endtable", "x1"]);
        assert_eq!(words("edge [01, x1] a1"), ["edge", "[", "0", "1", ",", "x", "1", "]", "a1"]);
    }

    #[test]
    fn reads_texts_and_comments() {
        assert_eq!(words(r#""a\"b" // c"#), [r#""a\"b""#, "// c"]);
        assert_eq!(words("/* a\nb */ c"), ["/* a\nb */", "c"]);
        assert_eq!(split("\"abc\nd").1, ["unterminated"]);
        for text in ["\"ab\\\nc\" d", "\"ab\\\r\nc\" d"] {
            assert_eq!(split(text).1, ["continued-text"], "{text}");
            assert_eq!(split(text).0.len(), 2, "{text}");
        }
        assert_eq!(split("\"ab\\\nc\nd").1, ["unterminated"]);
        assert_eq!(split("/* abc").1, ["unterminated"]);
    }
}
