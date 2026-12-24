//! Splits source text into tokens.
//!
//! Every byte belongs to exactly one token, so the tokens in order are the
//! source. Three rules need context: a quote after a value is a transpose
//! operator, white space inside square brackets and braces separates elements,
//! and `%{` starts a block comment only when it is alone on its line.

use super::error::{ErrorCode, SyntaxError};
use super::kind::SyntaxKind;
use super::span::Span;

/// A piece of source text.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Token {
    /// What it is.
    pub kind: SyntaxKind,
    /// Where it is.
    pub span: Span,
}

/// Splits text into tokens. The last one is always `EndOfFile`.
#[must_use]
pub fn tokenize(source: &str) -> (Vec<Token>, Vec<SyntaxError>) {
    split(source, false)
}

/// Like [`tokenize`]. In a text that a program made, names can contain `#`, so
/// that they differ from all names that a person can write.
pub(super) fn split(source: &str, generated: bool) -> (Vec<Token>, Vec<SyntaxError>) {
    let mut lexer = Lexer {
        source,
        generated,
        position: 0,
        tokens: Vec::with_capacity(source.len() / 3 + 1),
        errors: Vec::new(),
        brackets: Vec::new(),
        previous: None,
    };
    while lexer.position < source.len() {
        let start = lexer.position;
        let kind = lexer.next_kind();
        debug_assert!(lexer.position > start, "the lexer must advance");
        lexer.push(kind, start);
    }
    let end = Span::new(source.len(), source.len());
    lexer.tokens.push(Token { kind: SyntaxKind::EndOfFile, span: end });
    (lexer.tokens, lexer.errors)
}

struct Lexer<'s> {
    source: &'s str,
    /// Whether a program made the text.
    generated: bool,
    position: usize,
    tokens: Vec<Token>,
    errors: Vec<SyntaxError>,
    /// The brackets that are open here.
    brackets: Vec<SyntaxKind>,
    /// The last token on this line that is not white space.
    previous: Option<SyntaxKind>,
}

impl Lexer<'_> {
    fn push(&mut self, kind: SyntaxKind, start: usize) {
        match kind {
            SyntaxKind::LeftParen | SyntaxKind::LeftBracket | SyntaxKind::LeftBrace => {
                self.brackets.push(kind);
            }
            SyntaxKind::RightParen | SyntaxKind::RightBracket | SyntaxKind::RightBrace => {
                self.brackets.pop();
            }
            _ => {}
        }
        match kind {
            SyntaxKind::Newline => self.previous = None,
            _ if kind.is_trivia() => {}
            _ => self.previous = Some(kind),
        }
        self.tokens.push(Token { kind, span: Span::new(start, self.position) });
    }

    fn rest(&self) -> &str {
        &self.source[self.position..]
    }

    fn byte(&self, ahead: usize) -> u8 {
        self.source.as_bytes().get(self.position + ahead).copied().unwrap_or(0)
    }

    fn error(&mut self, code: ErrorCode, start: usize, message: impl Into<String>, help: &str) {
        let span = Span::new(start, self.position);
        self.errors.push(SyntaxError::new(code, span, message).help(help));
    }

    /// Moves past the current token and returns its kind.
    fn next_kind(&mut self) -> SyntaxKind {
        let byte = self.byte(0);
        match byte {
            b'\n' | b'\r' => self.newline(),
            b' ' | b'\t' | 0x0b | 0x0c => self.whitespace(),
            b'%' => self.comment(),
            b'0'..=b'9' => self.number(),
            b'a'..=b'z' | b'A'..=b'Z' | b'_' => self.word(),
            b'\'' if self.quote_is_transpose() => self.take(1, SyntaxKind::Transpose),
            b'\'' | b'"' => self.string(byte),
            b'.' => self.dot(),
            0x80.. => self.foreign_character(),
            _ => self.symbol(byte),
        }
    }

    fn take(&mut self, length: usize, kind: SyntaxKind) -> SyntaxKind {
        self.position += length;
        kind
    }

    fn skip_while(&mut self, accept: impl Fn(u8) -> bool) {
        while self.position < self.source.len() && accept(self.byte(0)) {
            self.position += 1;
        }
    }

    fn newline(&mut self) -> SyntaxKind {
        let length = if self.rest().starts_with("\r\n") { 2 } else { 1 };
        self.take(length, SyntaxKind::Newline)
    }

    fn whitespace(&mut self) -> SyntaxKind {
        self.skip_while(|byte| matches!(byte, b' ' | b'\t' | 0x0b | 0x0c));
        SyntaxKind::Whitespace
    }

    fn skip_line(&mut self) {
        self.skip_while(|byte| !matches!(byte, b'\n' | b'\r'));
    }

    fn comment(&mut self) -> SyntaxKind {
        let start = self.position;
        let line_start = self.source[..start].rfind(['\n', '\r']).map_or(0, |index| index + 1);
        let before = self.source[line_start..start].trim_start_matches('\u{feff}');
        self.skip_line();
        let alone = before.trim().is_empty();
        if !alone || self.source[start..self.position].trim() != "%{" {
            return SyntaxKind::LineComment;
        }
        let opening = self.position;
        let mut depth = 1;
        while self.position < self.source.len() {
            self.newline();
            let line = self.position;
            self.skip_line();
            match self.source[line..self.position].trim() {
                "%{" => depth += 1,
                "%}" => depth -= 1,
                _ => {}
            }
            if depth == 0 {
                return SyntaxKind::BlockComment;
            }
        }
        self.errors.push(
            SyntaxError::new(
                ErrorCode::Unterminated,
                Span::new(start, opening),
                "this block comment never ends",
            )
            .help("close it with `%}` alone on a line"),
        );
        SyntaxKind::BlockComment
    }

    fn number(&mut self) -> SyntaxKind {
        let start = self.position;
        self.skip_while(|byte| byte.is_ascii_digit());
        // The dot in `1.*x` or `1...` belongs to what follows.
        let continues = matches!(self.byte(1), b'*' | b'/' | b'\\' | b'^' | b'\'');
        if self.byte(0) == b'.' && !continues && !self.rest().starts_with("..") {
            self.position += 1;
            self.skip_while(|byte| byte.is_ascii_digit());
        }
        self.exponent();
        self.number_suffix(start)
    }

    fn exponent(&mut self) {
        if matches!(self.byte(0), b'e' | b'E' | b'd' | b'D') {
            let sign = usize::from(matches!(self.byte(1), b'+' | b'-'));
            if self.byte(1 + sign).is_ascii_digit() {
                self.position += 1 + sign;
                self.skip_while(|byte| byte.is_ascii_digit());
            }
        }
    }

    fn number_suffix(&mut self, start: usize) -> SyntaxKind {
        let end = self.position;
        self.skip_while(|byte| byte.is_ascii_alphanumeric() || byte == b'_');
        if self.position > end {
            let number = self.source[start..end].to_owned();
            let suffix = self.source[end..self.position].to_owned();
            let message = format!("`{number}{suffix}` is not a number");
            let help = if matches!(suffix.as_str(), "i" | "j") {
                "imaginary numbers are not supported".to_owned()
            } else {
                format!("write `{number}*{suffix}` for a product")
            };
            self.error(ErrorCode::InvalidNumber, start, message, &help);
        }
        SyntaxKind::Number
    }

    fn word(&mut self) -> SyntaxKind {
        let start = self.position;
        let generated = self.generated;
        let belongs = |byte: u8| byte.is_ascii_alphanumeric() || byte == b'_';
        self.skip_while(|byte| belongs(byte) || generated && byte == b'#');
        if self.byte(0) >= 0x80 && self.rest().starts_with(char::is_alphanumeric) {
            return self.foreign_word(start);
        }
        let text = &self.source[start..self.position];
        if text.starts_with('_') {
            let message = format!("the name `{text}` starts with an underscore");
            self.error(ErrorCode::InvalidName, start, message, "start names with a letter");
        }
        reserved_word(&self.source[start..self.position]).unwrap_or(SyntaxKind::Ident)
    }

    fn foreign_word(&mut self, start: usize) -> SyntaxKind {
        let length = self
            .rest()
            .find(|c: char| !(c.is_alphanumeric() || c == '_'))
            .unwrap_or(self.rest().len());
        self.position += length;
        let message = format!("`{}` is not a valid name", &self.source[start..self.position]);
        let help = "use only letters from A to Z, digits and underscores in names";
        self.error(ErrorCode::InvalidName, start, message, help);
        SyntaxKind::Ident
    }

    fn quote_is_transpose(&self) -> bool {
        let Some(previous) = self.previous else { return false };
        let after_value = match previous {
            SyntaxKind::Ident
            | SyntaxKind::Number
            | SyntaxKind::RightParen
            | SyntaxKind::RightBracket
            | SyntaxKind::RightBrace
            | SyntaxKind::Transpose
            | SyntaxKind::DotTranspose => true,
            // `x(end')`, as opposed to `end 'text'`.
            SyntaxKind::EndKeyword => !self.brackets.is_empty(),
            _ => false,
        };
        let in_array =
            matches!(self.brackets.last(), Some(SyntaxKind::LeftBracket | SyntaxKind::LeftBrace));
        let spaced = self.tokens.last().is_some_and(|token| token.kind.is_trivia());
        after_value && !(in_array && spaced)
    }

    fn string(&mut self, quote: u8) -> SyntaxKind {
        let start = self.position;
        self.position += 1;
        loop {
            self.skip_while(|byte| byte != quote && !matches!(byte, b'\n' | b'\r'));
            if self.byte(0) != quote || self.position >= self.source.len() {
                let help = format!("close it with `{}` on the same line", char::from(quote));
                self.error(ErrorCode::Unterminated, start, "this text never ends", &help);
                break;
            }
            self.position += 1;
            // Two quotes stand for one inside the text.
            if self.byte(0) != quote {
                break;
            }
            self.position += 1;
        }
        if quote == b'"' { SyntaxKind::DoubleString } else { SyntaxKind::SingleString }
    }

    fn dot(&mut self) -> SyntaxKind {
        if self.rest().starts_with("...") {
            self.skip_line();
            if self.position < self.source.len() {
                self.newline();
            }
            return SyntaxKind::Continuation;
        }
        if self.byte(1).is_ascii_digit() {
            let start = self.position;
            self.position += 1;
            self.skip_while(|byte| byte.is_ascii_digit());
            self.exponent();
            return self.number_suffix(start);
        }
        match self.byte(1) {
            b'*' => return self.take(2, SyntaxKind::DotStar),
            b'/' => return self.take(2, SyntaxKind::DotSlash),
            b'\\' => return self.take(2, SyntaxKind::DotBackslash),
            b'^' => return self.take(2, SyntaxKind::DotCaret),
            b'\'' => return self.take(2, SyntaxKind::DotTranspose),
            _ => {}
        }
        // `.if` starts an element-wise conditional; `a.if` would be a field.
        let after_value = self
            .tokens
            .last()
            .is_some_and(|token| matches!(token.kind, SyntaxKind::Ident | SyntaxKind::RightParen));
        let word = &self.rest()[1..];
        let length =
            word.bytes().take_while(|byte| byte.is_ascii_alphanumeric() || *byte == b'_').count();
        let kind = match &word[..length] {
            "if" => SyntaxKind::DotIf,
            "elseif" => SyntaxKind::DotElseif,
            "else" => SyntaxKind::DotElse,
            "end" => SyntaxKind::DotEnd,
            _ => return self.take(1, SyntaxKind::Dot),
        };
        if after_value { self.take(1, SyntaxKind::Dot) } else { self.take(length + 1, kind) }
    }

    fn foreign_character(&mut self) -> SyntaxKind {
        let start = self.position;
        let Some(first) = self.rest().chars().next() else { return SyntaxKind::Unknown };
        if first == '\u{feff}' && start == 0 {
            return self.take(first.len_utf8(), SyntaxKind::Whitespace);
        }
        if first.is_alphabetic() {
            return self.foreign_word(start);
        }
        // Reports a run of such characters once.
        let rest = self.rest();
        let length = rest.find(|c: char| c.is_ascii() || c.is_alphabetic()).unwrap_or(rest.len());
        self.position += length;
        let help = match first {
            '\u{2018}' | '\u{2019}' | '\u{201c}' | '\u{201d}' => "use a straight quote: `'`",
            '\u{2010}'..='\u{2015}' | '\u{2212}' => "use the ASCII minus sign: `-`",
            '\u{d7}' | '\u{b7}' | '\u{22c5}' => "use `*` for a product",
            _ if first.is_whitespace() => "use an ordinary space",
            _ => "such characters may appear only in comments and quoted text",
        };
        let message = match first {
            _ if first.is_whitespace() || first.is_control() => {
                format!("unexpected character U+{:04X}", u32::from(first))
            }
            _ => format!("unexpected character `{first}`"),
        };
        self.error(ErrorCode::InvalidCharacter, start, message, help);
        SyntaxKind::Unknown
    }

    fn symbol(&mut self, byte: u8) -> SyntaxKind {
        let two = match (byte, self.byte(1)) {
            (b'=', b'=') => Some(SyntaxKind::EqualEqual),
            (b'~', b'=') => Some(SyntaxKind::NotEqual),
            (b'<', b'=') => Some(SyntaxKind::LessEqual),
            (b'>', b'=') => Some(SyntaxKind::GreaterEqual),
            (b'&', b'&') => Some(SyntaxKind::AndAnd),
            (b'|', b'|') => Some(SyntaxKind::OrOr),
            (b'-', b'>') => Some(SyntaxKind::Arrow),
            _ => None,
        };
        if let Some(kind) = two {
            return self.take(2, kind);
        }
        let kind = match byte {
            b'(' => SyntaxKind::LeftParen,
            b')' => SyntaxKind::RightParen,
            b'[' => SyntaxKind::LeftBracket,
            b']' => SyntaxKind::RightBracket,
            b'{' => SyntaxKind::LeftBrace,
            b'}' => SyntaxKind::RightBrace,
            b',' => SyntaxKind::Comma,
            b';' => SyntaxKind::Semicolon,
            b':' => SyntaxKind::Colon,
            b'=' => SyntaxKind::Assign,
            b'@' => SyntaxKind::At,
            b'+' => SyntaxKind::Plus,
            b'-' => SyntaxKind::Minus,
            b'*' if self.byte(1) != b'*' => SyntaxKind::Star,
            b'/' if self.byte(1) != b'/' => SyntaxKind::Slash,
            b'\\' => SyntaxKind::Backslash,
            b'^' => SyntaxKind::Caret,
            b'<' => SyntaxKind::Less,
            b'>' => SyntaxKind::Greater,
            b'&' => SyntaxKind::And,
            b'|' => SyntaxKind::Or,
            b'~' => SyntaxKind::Not,
            _ => return self.other_language(byte),
        };
        self.take(1, kind)
    }

    /// Accepts operators and comments of other languages, with an error.
    fn other_language(&mut self, byte: u8) -> SyntaxKind {
        let start = self.position;
        let (length, kind, help) = match (byte, self.byte(1)) {
            (b'!', b'=') => (2, SyntaxKind::NotEqual, "write `~=` for \"not equal\""),
            (b'!', _) => (1, SyntaxKind::Not, "write `~` for \"not\""),
            (b'*', _) => (2, SyntaxKind::Caret, "write `^` for a power"),
            (b'/' | b'#', _) => {
                self.skip_line();
                (0, SyntaxKind::LineComment, "start comments with `%`")
            }
            _ => (1, SyntaxKind::Unknown, "such characters may appear only in comments and text"),
        };
        self.position += length;
        let message = match kind {
            SyntaxKind::Unknown if byte.is_ascii_control() => {
                format!("unexpected character U+{byte:04X}")
            }
            SyntaxKind::LineComment if byte == b'/' => "unexpected `//`".to_owned(),
            SyntaxKind::LineComment => "unexpected `#`".to_owned(),
            _ => format!("unexpected `{}`", &self.source[start..self.position]),
        };
        self.error(ErrorCode::InvalidCharacter, start, message, help);
        kind
    }
}

fn reserved_word(word: &str) -> Option<SyntaxKind> {
    Some(match word {
        "if" => SyntaxKind::IfKeyword,
        "elseif" => SyntaxKind::ElseifKeyword,
        "else" => SyntaxKind::ElseKeyword,
        "end" => SyntaxKind::EndKeyword,
        "for" => SyntaxKind::ForKeyword,
        "function" => SyntaxKind::FunctionKeyword,
        "let" => SyntaxKind::LetKeyword,
        "break" | "case" | "catch" | "continue" | "global" | "otherwise" | "parfor"
        | "persistent" | "return" | "spmd" | "switch" | "try" | "while" => {
            SyntaxKind::ForeignKeyword
        }
        _ => return None,
    })
}
