//! The parts of a statement.

use rustscape_ir::{Diagnostic, Origin};

use crate::text::Statement;

/// What a token is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Kind {
    /// Anything between separators.
    Word,
    /// An expression in braces or single quotes, without them.
    Expression,
    /// A text in double quotes, without them.
    Quoted,
    Equals,
    Open,
    Close,
    Comma,
}

/// A part of a statement.
#[derive(Debug, Clone)]
pub(crate) struct Token {
    pub kind: Kind,
    /// In lower case, because SPICE does not distinguish.
    pub text: String,
    /// Where the text begins and ends in the statement.
    pub start: usize,
    pub end: usize,
}

impl Token {
    pub fn is(&self, word: &str) -> bool {
        self.kind == Kind::Word && self.text == word
    }

    /// The text as it was written.
    pub fn original(&self, statement: &Statement) -> String {
        statement.text[self.start..self.end].iter().collect()
    }
}

/// Lower case of the characters that keywords and names are made of.
pub(crate) fn lower(text: &[char]) -> String {
    text.iter().map(char::to_ascii_lowercase).collect()
}

/// Where the text in brackets or quotes ends that begins after `start`.
fn closing(text: &[char], start: usize, open: char, close: char) -> usize {
    let mut depth = 1;
    for (k, &c) in text.iter().enumerate().skip(start) {
        if c == close {
            depth -= 1;
        } else if c == open {
            depth += 1;
        }
        if depth == 0 {
            return k;
        }
    }
    text.len()
}

/// Divides a statement into tokens. Brackets and quotes that are never closed
/// reach to the end; see [`check_closed`].
pub(crate) fn tokenize(statement: &Statement) -> Vec<Token> {
    tokens(&statement.text, 0)
}

/// Refuses brackets and quotes that are never closed.
pub(crate) fn check_closed(statement: &Statement, tokens: &[Token]) -> Result<(), Diagnostic> {
    let Some(last) = tokens.last() else { return Ok(()) };
    let begins = matches!(last.kind, Kind::Expression | Kind::Quoted);
    if !begins || last.end < statement.text.len() {
        return Ok(());
    }
    let text = "this bracket or quote is never closed";
    let place = statement.place(last.start - 1);
    Err(Diagnostic::error("unclosed-bracket", text).at(&place, "opened here"))
}

/// The tokens of a text from a position on.
pub(crate) fn tokens(text: &[char], from: usize) -> Vec<Token> {
    let mut tokens = Vec::new();
    let mut k = from;
    while k < text.len() {
        let c = text[k];
        let (kind, start, end, next) = match c {
            c if c.is_whitespace() => {
                k += 1;
                continue;
            }
            '=' => (Kind::Equals, k, k + 1, k + 1),
            '(' => (Kind::Open, k, k + 1, k + 1),
            ')' => (Kind::Close, k, k + 1, k + 1),
            ',' => (Kind::Comma, k, k + 1, k + 1),
            '{' => {
                let end = closing(text, k + 1, '{', '}');
                (Kind::Expression, k + 1, end, end + 1)
            }
            '\'' | '"' => {
                let end = text[k + 1..].iter().position(|other| *other == c);
                let end = end.map_or(text.len(), |length| k + 1 + length);
                let kind = if c == '"' { Kind::Quoted } else { Kind::Expression };
                (kind, k + 1, end, end + 1)
            }
            _ => {
                let stops = |c: &char| c.is_whitespace() || "=(),{'\"".contains(*c);
                let end = text[k..].iter().position(stops).map_or(text.len(), |length| k + length);
                (Kind::Word, k, end, end)
            }
        };
        tokens.push(Token { kind, text: lower(&text[start..end]), start, end });
        k = next;
    }
    tokens
}

/// Goes through the tokens of a statement.
#[derive(Debug, Clone)]
pub(crate) struct Cursor<'a> {
    pub statement: &'a Statement,
    pub tokens: &'a [Token],
    pub next: usize,
}

impl<'a> Cursor<'a> {
    pub fn new(statement: &'a Statement, tokens: &'a [Token]) -> Self {
        Self { statement, tokens, next: 0 }
    }

    pub fn peek(&self) -> Option<&'a Token> {
        self.tokens.get(self.next)
    }

    /// The token after the next one.
    pub fn second(&self) -> Option<&'a Token> {
        self.tokens.get(self.next + 1)
    }

    pub fn take(&mut self) -> Option<&'a Token> {
        let token = self.peek()?;
        self.next += 1;
        Some(token)
    }

    /// Takes the next token if it has this kind.
    pub fn accept(&mut self, kind: Kind) -> bool {
        let found = self.peek().is_some_and(|token| token.kind == kind);
        self.next += usize::from(found);
        found
    }

    /// Takes the next token if it is this word.
    pub fn accept_word(&mut self, word: &str) -> bool {
        let found = self.peek().is_some_and(|token| token.is(word));
        self.next += usize::from(found);
        found
    }

    /// Skips brackets and commas, which only separate in most statements.
    pub fn skip(&mut self) {
        while self.peek().is_some_and(|t| matches!(t.kind, Kind::Open | Kind::Close | Kind::Comma))
        {
            self.next += 1;
        }
    }

    /// Whether a name with `=` comes next.
    pub fn at_assignment(&self) -> bool {
        self.peek().is_some_and(|token| token.kind == Kind::Word)
            && self.second().is_some_and(|token| token.kind == Kind::Equals)
    }

    /// Where the next token stands, or the end of the statement.
    pub fn place(&self) -> Origin {
        let position = self.peek().map_or(self.statement.text.len(), |token| token.start);
        self.statement.place(position)
    }

    /// An error at the next token.
    pub fn error(&self, code: &'static str, message: impl Into<String>) -> Diagnostic {
        let found = self.peek().map_or("the line ends here".to_owned(), |token| {
            let mut text: String = token.text.chars().take(40).collect();
            if text.len() < token.text.len() {
                text.push_str("...");
            }
            match token.kind {
                Kind::Equals => "found `=`".to_owned(),
                Kind::Open => "found `(`".to_owned(),
                Kind::Close => "found `)`".to_owned(),
                Kind::Comma => "found `,`".to_owned(),
                _ => format!("found `{text}`"),
            }
        });
        Diagnostic::error(code, message).at(&self.place(), found)
    }

    /// The name of a node or another thing, after any brackets.
    pub fn name(&mut self, what: &str) -> Result<&'a Token, Diagnostic> {
        self.skip();
        match self.peek() {
            Some(token) if token.kind == Kind::Word => {
                self.next += 1;
                Ok(token)
            }
            _ => Err(self.error("unexpected", format!("expected {what}"))),
        }
    }
}
