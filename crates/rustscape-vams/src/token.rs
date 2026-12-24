//! Tokens, and where they come from.

use std::num::NonZeroU32;
use std::sync::Arc;

use crate::source::{Sources, Span, to_u32};

/// What a token is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum TokenKind {
    /// Spaces and line ends.
    Space,
    /// A comment.
    Comment,
    /// Part of a compiler directive.
    Directive,
    /// The use of a macro, whose replacement follows it.
    MacroUse,
    /// Text that a conditional directive leaves out.
    Skipped,
    /// A name.
    Identifier,
    /// A name that begins with a backslash, without the space that ends it.
    EscapedIdentifier,
    /// A reserved word.
    Keyword,
    /// A name that begins with `$`.
    SystemName,
    /// A whole number without a base.
    Integer,
    /// A number with a point, an exponent or a scale letter.
    Real,
    /// The base of a number, such as `'h`.
    Base,
    /// The digits after a base.
    Digits,
    /// A text in quotes.
    String,
    /// An operator or a punctuation mark.
    Symbol,
    /// One sign in the table of a primitive.
    TableSign,
    /// A character without a meaning.
    Unknown,
    /// The end of a line; used only within the preprocessor.
    LineEnd,
    /// A backslash before a line end; used only within the preprocessor.
    Continuation,
    /// A name after a grave accent; used only within the preprocessor.
    Accent,
}

impl TokenKind {
    /// Whether the parser passes over it.
    #[must_use]
    pub const fn is_trivia(self) -> bool {
        matches!(
            self,
            Self::Space | Self::Comment | Self::Directive | Self::MacroUse | Self::Skipped
        )
    }
}

/// Identifies one replacement of a macro.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct ExpansionId(NonZeroU32);

/// A token after the preprocessor.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Token {
    /// What it is.
    pub kind: TokenKind,
    /// Where its text is written: in the definition of a macro, if it comes
    /// from there.
    pub span: Span,
    /// The replacement that put it here, unless it stands here itself.
    pub expansion: Option<ExpansionId>,
    /// Put here by a replacement, and not by its own text.
    pub replaced: bool,
}

/// One replacement of a macro.
#[derive(Debug, Clone)]
pub struct Expansion {
    /// The name of the macro.
    pub name: Arc<str>,
    /// The use that was replaced.
    pub used: Span,
    /// The name in its definition, unless the macro is built in.
    pub defined: Option<Span>,
    /// The replacement in which the use stands.
    pub parent: Option<ExpansionId>,
    pub(crate) depth: u32,
}

/// The replacements of macros, in the order in which they happened.
#[derive(Debug, Clone, Default)]
pub struct Expansions(Vec<Expansion>);

impl Expansions {
    pub(crate) fn add(&mut self, expansion: Expansion) -> ExpansionId {
        self.0.push(expansion);
        ExpansionId(NonZeroU32::new(to_u32(self.0.len())).unwrap_or(NonZeroU32::MAX))
    }

    /// Looks up a replacement.
    #[must_use]
    pub fn get(&self, id: ExpansionId) -> &Expansion {
        &self.0[id.0.get() as usize - 1]
    }

    /// All replacements in the order in which they happened.
    pub fn iter(&self) -> impl Iterator<Item = &Expansion> {
        self.0.iter()
    }

    /// A replacement and those around it, from the inside to the outside.
    pub fn chain(&self, id: Option<ExpansionId>) -> impl Iterator<Item = &Expansion> {
        std::iter::successors(id.map(|id| self.get(id)), |expansion| {
            expansion.parent.map(|id| self.get(id))
        })
    }
}

/// The places to name in a message about a token: first the one the user
/// wrote in the program itself, then the way through the macros.
pub(crate) fn places(
    sources: &Sources,
    expansions: &Expansions,
    token: Token,
) -> Vec<(Span, String)> {
    const SHOWN: usize = 8;
    let mut chain: Vec<&Expansion> = expansions.chain(token.expansion).collect();
    chain.reverse();
    let Some(outermost) = chain.first() else { return vec![(token.span, String::new())] };
    let mut places = vec![(outermost.used, format!("in the replacement of `{}`", outermost.name))];
    for (outer, inner) in chain.iter().zip(chain.iter().skip(1)) {
        let label = format!("`{}` is used in the definition of `{}`", inner.name, outer.name);
        places.push((inner.used, label));
    }
    if places.len() > SHOWN {
        places.drain(SHOWN / 2..places.len() - SHOWN / 2);
    }
    if !sources.is_generated(token.span.file) {
        let name = chain.last().map_or("", |expansion| &expansion.name);
        let text = sources.text(token.span);
        let label = format!("`{text}` in the definition of `{name}`");
        places.push((token.span, label));
    }
    places
}
