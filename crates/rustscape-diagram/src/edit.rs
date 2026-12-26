//! Small changes of a text.

use rustscape_lang::syntax::ast::Member;
use rustscape_lang::syntax::{Parse, Span, SyntaxKind, SyntaxToken};
use serde::{Deserialize, Serialize};

use crate::hints::Marks;

/// A part of a text and what comes in its place. Places are counted in bytes
/// of UTF-8.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Edit {
    /// The first byte that is replaced.
    pub start: usize,
    /// The byte after the last one that is replaced.
    pub end: usize,
    /// The new text.
    pub text: String,
}

impl Edit {
    pub(crate) fn insert(at: usize, text: impl Into<String>) -> Self {
        Self { start: at, end: at, text: text.into() }
    }

    pub(crate) fn delete(start: usize, end: usize) -> Self {
        Self { start, end, text: String::new() }
    }

    pub(crate) fn replace(span: Span, text: impl Into<String>) -> Self {
        Self { start: span.start, end: span.end, text: text.into() }
    }
}

/// Applies edits that all speak of the same text. They must be in the order of
/// their places and not overlap, as in [`Change`](crate::Change); otherwise, or
/// if one does not fit the text, the result is `None`.
#[must_use]
pub fn apply(text: &str, edits: &[Edit]) -> Option<String> {
    let mut new = String::with_capacity(text.len());
    let mut done = 0;
    for edit in edits {
        new.push_str(text.get(done..edit.start)?);
        new.push_str(&edit.text);
        text.get(edit.start..edit.end)?;
        done = edit.end;
    }
    new.push_str(text.get(done..)?);
    Some(new)
}

/// The edits of the new text that give the old one again.
pub fn inverse(text: &str, edits: &[Edit]) -> Vec<Edit> {
    // How many bytes were added and removed before a place.
    let (mut added, mut removed) = (0, 0);
    let mut found = Vec::with_capacity(edits.len());
    for edit in edits {
        let start = edit.start + added - removed;
        let end = start + edit.text.len();
        found.push(Edit { start, end, text: text[edit.start..edit.end].to_owned() });
        added += edit.text.len();
        removed += edit.end - edit.start;
    }
    found
}

/// Puts edits into order and joins those that remove something twice.
pub fn arranged(mut edits: Vec<Edit>) -> Vec<Edit> {
    edits.sort_by_key(|edit| (edit.start, edit.end));
    let mut found: Vec<Edit> = Vec::with_capacity(edits.len());
    for own in edits {
        match found.last_mut() {
            Some(before)
                if own.start < before.end && before.text.is_empty() && own.text.is_empty() =>
            {
                before.end = before.end.max(own.end);
            }
            _ => found.push(own),
        }
    }
    found
}

/// The tokens of a text, to find where lines and items begin and end.
pub struct Lines<'t> {
    tokens: Vec<SyntaxToken<'t>>,
    /// How lines end in this text.
    pub newline: &'t str,
}

fn is_line_end(kind: SyntaxKind) -> bool {
    matches!(kind, SyntaxKind::Newline | SyntaxKind::EndOfFile)
}

fn is_comment(kind: SyntaxKind) -> bool {
    matches!(kind, SyntaxKind::LineComment | SyntaxKind::BlockComment | SyntaxKind::Continuation)
}

impl<'t> Lines<'t> {
    pub fn new(parse: &'t Parse) -> Self {
        let tokens: Vec<_> = parse.tree().root().tokens().collect();
        let first = tokens.iter().find(|token| token.kind() == SyntaxKind::Newline);
        Self { newline: first.map_or("\n", |token| token.text()), tokens }
    }

    /// The position of the first token that begins at a place or after it.
    fn at(&self, offset: usize) -> usize {
        self.tokens.partition_point(|token| token.span().start < offset)
    }

    fn kind(&self, position: usize) -> SyntaxKind {
        self.tokens.get(position).map_or(SyntaxKind::EndOfFile, |token| token.kind())
    }

    /// The first token at a place or after it that is no space.
    fn solid(&self, offset: usize) -> usize {
        let mut position = self.at(offset);
        while self.kind(position) == SyntaxKind::Whitespace {
            position += 1;
        }
        position
    }

    /// The last token before a place that is no space.
    fn before(&self, offset: usize) -> Option<SyntaxToken<'t>> {
        let tokens = self.tokens[..self.at(offset)].iter().rev();
        tokens.copied().find(|token| token.kind() != SyntaxKind::Whitespace)
    }

    /// The space at the beginning of the line of a place.
    pub fn indent(&self, offset: usize) -> &'t str {
        let before = &self.tokens[..self.at(offset)];
        let line = before.iter().rposition(|token| token.kind() == SyntaxKind::Newline);
        let first = self.tokens.get(line.map_or(0, |line| line + 1));
        first.filter(|token| token.kind() == SyntaxKind::Whitespace).map_or("", |t| t.text())
    }

    /// The end of an item with the `;` and the comment behind it. `end` is
    /// where its last token ends.
    pub fn end_of_item(&self, end: usize) -> usize {
        let mut found = end;
        for token in &self.tokens[self.at(end)..] {
            match token.kind() {
                SyntaxKind::Whitespace => {}
                SyntaxKind::Semicolon | SyntaxKind::Comma => found = token.span().end,
                SyntaxKind::LineComment => return token.span().end,
                _ => break,
            }
        }
        found
    }

    /// Whether there is a comment in a span outside of another one.
    pub fn has_comments(&self, span: Span, besides: &[Span]) -> bool {
        let tokens = &self.tokens[self.at(span.start)..self.at(span.end)];
        tokens.iter().any(|token| {
            let at = token.span().start;
            is_comment(token.kind()) && !besides.iter().any(|own| own.start <= at && at < own.end)
        })
    }

    /// A new line with this text behind an item.
    pub fn insert_after(&self, end: usize, indent: &str, items: &[String]) -> Edit {
        let mut text: String =
            items.iter().flat_map(|item| [self.newline, indent, item.as_str()]).collect();
        let end = self.end_of_item(end);
        let commented = items.last().is_some_and(|item| item.contains('%'));
        if commented && !is_line_end(self.kind(self.solid(end))) {
            // The comment would swallow what follows on this line.
            text += self.newline;
        }
        Edit::insert(end, text)
    }

    /// Removes an item with its comment, and its line if nothing else is on it.
    /// `head` tells that it is the first section, behind the name of a component.
    pub fn remove(&self, span: Span, head: bool) -> Edit {
        let end = self.end_of_item(span.end);
        let next = self.solid(end);
        let before = self.before(span.start);
        let first = before.is_none_or(|token| token.kind() == SyntaxKind::Newline);
        if !first {
            return Edit::delete(before.map_or(0, |token| token.span().end), end);
        }
        let line = before.map_or(span.start, |token| token.span().start);
        // What follows on the same line can move up only behind a finished item.
        let above = self.before(line).map(SyntaxToken::kind);
        let ends = [SyntaxKind::Semicolon, SyntaxKind::Comma, SyntaxKind::EndKeyword];
        let finished = above.is_some_and(|above| head || ends.contains(&above));
        if is_line_end(self.kind(next)) || self.kind(next) == SyntaxKind::EndKeyword && finished {
            return Edit::delete(line, end);
        }
        Edit::delete(span.start, self.tokens[next].span().start)
    }

    /// Where something new can stand before the `end` of a definition: behind
    /// the last thing in it.
    pub fn last_place_in(&self, definition: Span) -> usize {
        let own = &self.tokens[..self.at(definition.end)];
        let end = own.iter().rposition(|token| token.kind() == SyntaxKind::EndKeyword);
        let mut inside = own[..end.unwrap_or(0)].iter().rev();
        let empty = |kind| matches!(kind, SyntaxKind::Whitespace | SyntaxKind::Newline);
        let last = inside.find(|token| !empty(token.kind()));
        last.map_or(definition.start, |token| token.span().end)
    }

    /// Changes the hints in the comment behind a member, or gives it a comment.
    /// The result is `None` if nothing changes.
    pub fn mark(&self, member: &Member, place: Option<(usize, usize)>, turn: u16) -> Option<Edit> {
        let new = hints(place, turn);
        let Some(comment) = &member.comment else {
            if new.is_empty() {
                return None;
            }
            let end = self.end_of_item(member.span.end);
            let next = self.solid(end);
            if is_line_end(self.kind(next)) {
                return Some(Edit::insert(end, format!(" % {new}")));
            }
            // The comment would swallow what follows on this line.
            let indent = self.indent(member.span.start);
            let text = format!(" % {new}{}{indent}", self.newline);
            return Some(Edit { start: end, end: self.tokens[next].span().start, text });
        };
        let start = comment.span.start;
        let raw = self.tokens[self.at(start)].text();
        let marks = Marks::new(raw);
        let old = (marks.place.as_ref().map(|own| own.0), marks.turn.as_ref().map_or(0, |t| t.0));
        if old == (place, turn) {
            return None;
        }
        if let (Some((_, range)), Some((column, row))) = (&marks.place, place)
            && old.1 == turn
        {
            let span = Span::new(start + range.start, start + range.end);
            return Some(Edit::replace(span, at(column, row)));
        }
        let end = start + raw.trim_end().len();
        if new.is_empty() && raw[..marks.end].trim_matches('%').trim().is_empty() {
            let before = self.before(start).map_or(start, |token| token.span().end);
            return Some(Edit::delete(before, start + raw.len()));
        }
        let new = if new.is_empty() { new } else { format!(" {new}") };
        Some(Edit { start: start + marks.end, end, text: new })
    }
}

fn at(column: usize, row: usize) -> String {
    format!("at({column}, {row})")
}

/// The hints for a place and a turn.
pub fn hints(place: Option<(usize, usize)>, turn: u16) -> String {
    let turn = (turn != 0).then(|| format!("turn({turn})"));
    let place = place.map(|(column, row)| at(column, row));
    turn.into_iter().chain(place).collect::<Vec<_>>().join(" ")
}
