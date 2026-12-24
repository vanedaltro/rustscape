//! The syntax tree.
//!
//! Nodes live in one array and refer to their children by index. The tree has
//! the tokens that matter to the grammar. White space, comments and directives
//! stay in the list of tokens, where each node covers a range.

use std::fmt;

use super::kind::Kind;
use crate::source::{Sources, Span, to_u32};
use crate::token::{Expansions, Token, TokenKind};

/// A range of tokens: the place of something in the program.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Place {
    /// The first token.
    pub first: u32,
    /// The last token.
    pub last: u32,
}

#[derive(Debug, Clone, Copy)]
struct NodeData {
    kind: Kind,
    place: Place,
    /// Its children, as positions in `SyntaxTree::children`.
    start: u32,
    end: u32,
}

#[derive(Debug, Clone, Copy)]
enum Child {
    Node(u32),
    Token(u32),
}

/// The parsed program: its texts, tokens and nodes.
#[derive(Debug, Clone, Default)]
pub struct SyntaxTree {
    pub(crate) sources: Sources,
    pub(crate) expansions: Expansions,
    pub(crate) tokens: Vec<Token>,
    nodes: Vec<NodeData>,
    children: Vec<Child>,
}

/// A reference to a node of a tree.
#[derive(Clone, Copy)]
pub struct Node<'t> {
    tree: &'t SyntaxTree,
    index: u32,
}

/// A reference to a token of a tree.
#[derive(Clone, Copy)]
pub struct Leaf<'t> {
    tree: &'t SyntaxTree,
    index: u32,
}

/// A node or a token.
#[derive(Clone, Copy)]
pub enum Element<'t> {
    /// An inner node.
    Node(Node<'t>),
    /// A token.
    Leaf(Leaf<'t>),
}

impl SyntaxTree {
    /// The node that stands for the whole program.
    #[must_use]
    pub fn root(&self) -> Node<'_> {
        Node { tree: self, index: to_u32(self.nodes.len().saturating_sub(1)) }
    }

    /// The source texts.
    #[must_use]
    pub const fn sources(&self) -> &Sources {
        &self.sources
    }

    /// The macros that were replaced.
    #[must_use]
    pub const fn expansions(&self) -> &Expansions {
        &self.expansions
    }

    /// All tokens. Those of one text that are not `replaced` have together
    /// all of its characters.
    #[must_use]
    pub fn tokens(&self) -> &[Token] {
        &self.tokens
    }

    /// The whole text of a file put together from its tokens, so also the
    /// parts that conditions left out. It equals what was read.
    #[must_use]
    pub fn file_text(&self, file: crate::FileId) -> String {
        let own = self.tokens.iter().filter(|token| !token.replaced && token.span.file == file);
        own.map(|token| self.sources.text(token.span)).collect()
    }

    /// Where a place begins: the text in the program itself, also if it comes
    /// from a macro.
    #[must_use]
    pub fn span(&self, place: Place) -> Span {
        let Some(token) = self.tokens.get(place.first as usize) else {
            return Span::new(crate::source::FileId(0), 0, 0);
        };
        self.expansions.chain(token.expansion).last().map_or(token.span, |outer| outer.used)
    }

    /// The source text of a place, with the white space between tokens
    /// reduced to one space.
    #[must_use]
    pub fn text(&self, place: Place) -> String {
        let mut result = String::new();
        let mut space = false;
        let range = place.first as usize..=place.last as usize;
        for token in self.tokens.get(range).unwrap_or_default() {
            if token.kind.is_trivia() {
                space = true;
            } else {
                if space && !result.is_empty() {
                    result.push(' ');
                }
                space = false;
                result += self.sources.text(token.span);
            }
        }
        result
    }
}

impl<'t> Node<'t> {
    fn data(self) -> &'t NodeData {
        &self.tree.nodes[self.index as usize]
    }

    /// What the node is.
    #[must_use]
    pub fn kind(self) -> Kind {
        self.data().kind
    }

    /// The tokens it covers.
    #[must_use]
    pub fn place(self) -> Place {
        self.data().place
    }

    /// The source text it covers.
    #[must_use]
    pub fn text(self) -> String {
        self.tree.text(self.place())
    }

    /// The nodes and tokens directly below it, in source order.
    pub fn children(self) -> impl DoubleEndedIterator<Item = Element<'t>> + Clone {
        let data = self.data();
        let children = &self.tree.children[data.start as usize..data.end as usize];
        children.iter().map(move |child| match *child {
            Child::Node(index) => Element::Node(Self { tree: self.tree, index }),
            Child::Token(index) => Element::Leaf(Leaf { tree: self.tree, index }),
        })
    }

    /// The nodes directly below it.
    pub fn nodes(self) -> impl DoubleEndedIterator<Item = Self> + Clone {
        self.children().filter_map(|child| match child {
            Element::Node(node) => Some(node),
            Element::Leaf(_) => None,
        })
    }

    /// The tokens directly below it.
    pub fn leaves(self) -> impl DoubleEndedIterator<Item = Leaf<'t>> + Clone {
        self.children().filter_map(|child| match child {
            Element::Leaf(leaf) => Some(leaf),
            Element::Node(_) => None,
        })
    }

    /// The nodes of a kind directly below it.
    pub fn all(self, kind: Kind) -> impl DoubleEndedIterator<Item = Self> + Clone {
        self.nodes().filter(move |node| node.kind() == kind)
    }

    /// The first node of a kind directly below it.
    #[must_use]
    pub fn child(self, kind: Kind) -> Option<Self> {
        self.nodes().find(|node| node.kind() == kind)
    }

    /// The expressions directly below it.
    pub fn expressions(self) -> impl DoubleEndedIterator<Item = Self> + Clone {
        self.nodes().filter(|node| node.kind().is_expression())
    }

    /// The first token directly below it that is a name.
    #[must_use]
    pub fn name(self) -> Option<Leaf<'t>> {
        self.leaves().find(|leaf| leaf.is_name())
    }

    /// Whether a word or sign stands directly below it.
    #[must_use]
    pub fn has(self, text: &str) -> bool {
        self.leaves().any(|leaf| leaf.is(text))
    }
}

/// Writes the outline of the tree: one line for each node and token.
impl fmt::Debug for Node<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fn write(node: Node<'_>, level: usize, f: &mut fmt::Formatter<'_>) -> fmt::Result {
            writeln!(f, "{:1$}{2:?}", "", level * 2, node.kind())?;
            node.children().try_for_each(|child| match child {
                Element::Node(node) => write(node, level + 1, f),
                Element::Leaf(leaf) => writeln!(f, "{:1$}{2:?}", "", level * 2 + 2, leaf.raw()),
            })
        }
        write(*self, 0, f)
    }
}

impl<'t> Leaf<'t> {
    fn token(self) -> Token {
        self.tree.tokens[self.index as usize]
    }

    /// What the token is.
    #[must_use]
    pub fn kind(self) -> TokenKind {
        self.token().kind
    }

    /// Its text as it is written.
    #[must_use]
    pub fn raw(self) -> &'t str {
        self.tree.sources.text(self.token().span)
    }

    /// Its text, without the backslash of an escaped name.
    #[must_use]
    pub fn text(self) -> &'t str {
        let raw = self.raw();
        if self.kind() == TokenKind::EscapedIdentifier { &raw[1..] } else { raw }
    }

    /// Whether it is this word or sign. An escaped name is neither.
    #[must_use]
    pub fn is(self, text: &str) -> bool {
        self.raw() == text
    }

    /// Whether it is a name that the program can declare.
    #[must_use]
    pub fn is_name(self) -> bool {
        matches!(self.kind(), TokenKind::Identifier | TokenKind::EscapedIdentifier)
    }

    /// Its place.
    #[must_use]
    pub fn place(self) -> Place {
        Place { first: self.index, last: self.index }
    }
}

/// A position within the open nodes, from which a node can begin later.
#[derive(Debug, Clone, Copy)]
pub(super) struct Checkpoint(usize);

/// Builds a tree from the leaves to the root.
#[derive(Default)]
pub(super) struct Builder {
    nodes: Vec<NodeData>,
    children: Vec<Child>,
    /// The kind of each open node and where its children begin in `pending`.
    open: Vec<(Kind, usize)>,
    pending: Vec<Child>,
    /// The token added last.
    last: u32,
}

impl Builder {
    pub fn token(&mut self, index: u32) {
        self.pending.push(Child::Token(index));
        self.last = index;
    }

    pub fn open(&mut self, kind: Kind) {
        self.open.push((kind, self.pending.len()));
    }

    pub fn checkpoint(&self) -> Checkpoint {
        Checkpoint(self.pending.len())
    }

    /// Opens a node that also takes everything since the checkpoint.
    pub fn open_at(&mut self, checkpoint: Checkpoint, kind: Kind) {
        self.open.push((kind, checkpoint.0));
    }

    pub fn close(&mut self) {
        let Some((kind, from)) = self.open.pop() else { return };
        let start = to_u32(self.children.len());
        let first = match self.pending.get(from) {
            Some(Child::Token(index)) => *index,
            Some(Child::Node(index)) => self.nodes[*index as usize].place.first,
            None => self.last,
        };
        self.children.extend(self.pending.drain(from..));
        let place = Place { first, last: self.last.max(first) };
        let end = to_u32(self.children.len());
        self.nodes.push(NodeData { kind, place, start, end });
        self.pending.push(Child::Node(to_u32(self.nodes.len() - 1)));
    }

    pub fn finish(
        mut self,
        sources: Sources,
        expansions: Expansions,
        tokens: Vec<Token>,
    ) -> SyntaxTree {
        while !self.open.is_empty() {
            self.close();
        }
        SyntaxTree { sources, expansions, tokens, nodes: self.nodes, children: self.children }
    }
}
