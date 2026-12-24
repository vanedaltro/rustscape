//! The lossless syntax tree.
//!
//! Nodes and tokens live in arrays and refer to each other by index. Every
//! token of the file, white space and comments included, is the child of one
//! node, so writing the tokens of the root in order gives back the source.

use std::fmt;
use std::ops::Range;
use std::sync::Arc;

use super::kind::SyntaxKind;
use super::lexer::Token;
use super::span::Span;

/// A syntax tree and the text it was made from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SyntaxTree {
    source: Arc<str>,
    tokens: Vec<Token>,
    nodes: Vec<NodeData>,
    children: Vec<Child>,
    root: usize,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct NodeData {
    kind: SyntaxKind,
    /// The tokens it covers, at any depth.
    tokens: Range<usize>,
    /// Its direct children, as indices into `SyntaxTree::children`.
    children: Range<usize>,
    height: usize,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Child {
    Node(usize),
    Token(usize),
}

/// A node or a token.
#[derive(Debug, Clone, Copy)]
pub enum SyntaxElement<'t> {
    /// An inner node.
    Node(SyntaxNode<'t>),
    /// A leaf.
    Token(SyntaxToken<'t>),
}

impl<'t> SyntaxElement<'t> {
    /// The kind of the node or token.
    #[must_use]
    pub fn kind(self) -> SyntaxKind {
        match self {
            Self::Node(node) => node.kind(),
            Self::Token(token) => token.kind(),
        }
    }

    pub(crate) fn node(self) -> Option<SyntaxNode<'t>> {
        if let Self::Node(node) = self { Some(node) } else { None }
    }

    pub(crate) fn token(self) -> Option<SyntaxToken<'t>> {
        if let Self::Token(token) = self { Some(token) } else { None }
    }
}

/// A reference to a node of a tree.
#[derive(Clone, Copy)]
pub struct SyntaxNode<'t> {
    tree: &'t SyntaxTree,
    index: usize,
}

/// A reference to a token of a tree.
#[derive(Clone, Copy)]
pub struct SyntaxToken<'t> {
    tree: &'t SyntaxTree,
    index: usize,
}

impl SyntaxTree {
    /// The text the tree was made from.
    #[must_use]
    pub fn source(&self) -> &str {
        &self.source
    }

    /// The node that stands for the whole file.
    #[must_use]
    pub fn root(&self) -> SyntaxNode<'_> {
        SyntaxNode { tree: self, index: self.root }
    }
}

/// Writes the source back by walking the tree.
impl fmt::Display for SyntaxTree {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Display::fmt(&self.root(), f)
    }
}

impl<'t> SyntaxNode<'t> {
    fn data(self) -> &'t NodeData {
        &self.tree.nodes[self.index]
    }

    /// What the node is.
    #[must_use]
    pub fn kind(self) -> SyntaxKind {
        self.data().kind
    }

    /// The text it covers, without white space and comments at its ends.
    #[must_use]
    pub fn span(self) -> Span {
        let range = self.data().tokens.clone();
        let tokens = &self.tree.tokens[range.clone()];
        let solid = |token: &&Token| !token.kind.is_trivia();
        if let Some(first) = tokens.iter().find(solid)
            && let Some(last) = tokens.iter().rfind(solid)
        {
            return first.span.to(last.span);
        }
        let start = self.tree.tokens.get(range.start).map_or(0, |token| token.span.start);
        Span::new(start, start)
    }

    /// The nodes and tokens directly below it, in source order.
    pub fn children(self) -> impl DoubleEndedIterator<Item = SyntaxElement<'t>> + Clone {
        self.tree.children[self.data().children.clone()].iter().map(move |child| match *child {
            Child::Node(index) => SyntaxElement::Node(SyntaxNode { tree: self.tree, index }),
            Child::Token(index) => SyntaxElement::Token(SyntaxToken { tree: self.tree, index }),
        })
    }

    /// The nodes directly below it.
    pub fn child_nodes(self) -> impl DoubleEndedIterator<Item = Self> + Clone {
        self.children().filter_map(SyntaxElement::node)
    }

    /// The tokens directly below it, without white space and comments.
    pub fn child_tokens(self) -> impl DoubleEndedIterator<Item = SyntaxToken<'t>> + Clone {
        self.children().filter_map(SyntaxElement::token).filter(|token| !token.kind().is_trivia())
    }

    /// Every token below it at any depth, in source order.
    pub fn tokens(self) -> impl DoubleEndedIterator<Item = SyntaxToken<'t>> + Clone {
        self.data().tokens.clone().map(move |index| SyntaxToken { tree: self.tree, index })
    }

    /// The first node of a kind directly below it.
    #[must_use]
    pub fn child(self, kind: SyntaxKind) -> Option<Self> {
        self.child_nodes().find(|node| node.kind() == kind)
    }
}

impl fmt::Display for SyntaxNode<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.children().try_for_each(|child| match child {
            SyntaxElement::Node(node) => fmt::Display::fmt(&node, f),
            SyntaxElement::Token(token) => f.write_str(token.text()),
        })
    }
}

/// Writes the outline of the tree: one line for each node and token, without
/// white space.
impl fmt::Debug for SyntaxNode<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fn write(node: SyntaxNode<'_>, level: usize, f: &mut fmt::Formatter<'_>) -> fmt::Result {
            writeln!(f, "{:1$}{2:?}", "", level * 2, node.kind())?;
            node.children().try_for_each(|child| match child {
                SyntaxElement::Node(node) => write(node, level + 1, f),
                SyntaxElement::Token(token) if token.kind().is_trivia() => Ok(()),
                SyntaxElement::Token(token) => {
                    writeln!(f, "{:1$}{2:?}", "", level * 2 + 2, token.text())
                }
            })
        }
        write(*self, 0, f)
    }
}

impl<'t> SyntaxToken<'t> {
    fn data(self) -> Token {
        self.tree.tokens[self.index]
    }

    /// What the token is.
    #[must_use]
    pub fn kind(self) -> SyntaxKind {
        self.data().kind
    }

    /// Where it is.
    #[must_use]
    pub fn span(self) -> Span {
        self.data().span
    }

    /// Its text.
    #[must_use]
    pub fn text(self) -> &'t str {
        let span = self.span();
        &self.tree.source[span.start..span.end]
    }

    /// The token after it in the file, white space included.
    #[must_use]
    pub fn next(self) -> Option<Self> {
        let index = self.index + 1;
        (index < self.tree.tokens.len()).then_some(Self { tree: self.tree, index })
    }
}

impl fmt::Debug for SyntaxToken<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{:?} {:?}", self.kind(), self.text())
    }
}

/// A place in the node being built, from which a new node can start.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Checkpoint(usize);

/// Builds a tree from the leaves up.
#[derive(Debug, Default)]
pub(crate) struct TreeBuilder {
    nodes: Vec<NodeData>,
    children: Vec<Child>,
    open: Vec<OpenNode>,
    /// Number of tokens added.
    position: usize,
}

#[derive(Debug)]
struct OpenNode {
    kind: SyntaxKind,
    start: usize,
    children: Vec<Child>,
}

impl TreeBuilder {
    pub(crate) fn open(&mut self, kind: SyntaxKind) {
        self.open.push(OpenNode { kind, start: self.position, children: Vec::new() });
    }

    /// Adds the next token to the innermost open node.
    pub(crate) fn token(&mut self) {
        if let Some(node) = self.open.last_mut() {
            node.children.push(Child::Token(self.position));
            self.position += 1;
        }
    }

    pub(crate) fn checkpoint(&self) -> Checkpoint {
        Checkpoint(self.open.last().map_or(0, |node| node.children.len()))
    }

    /// Opens a node that also takes everything added since the checkpoint.
    pub(crate) fn open_at(&mut self, checkpoint: Checkpoint, kind: SyntaxKind) {
        let children = self
            .open
            .last_mut()
            .map_or_default(|node| node.children.split_off(checkpoint.0.min(node.children.len())));
        let start = match children.first() {
            Some(Child::Token(index)) => *index,
            Some(Child::Node(index)) => self.nodes[*index].tokens.start,
            None => self.position,
        };
        self.open.push(OpenNode { kind, start, children });
    }

    /// Closes the innermost node and returns its height.
    pub(crate) fn close(&mut self) -> usize {
        let Some(node) = self.open.pop() else { return 0 };
        let height = 1 + node
            .children
            .iter()
            .map(|child| match child {
                Child::Node(index) => self.nodes[*index].height,
                Child::Token(_) => 0,
            })
            .max()
            .unwrap_or(0);
        let start = self.children.len();
        self.children.extend(node.children);
        self.nodes.push(NodeData {
            kind: node.kind,
            tokens: node.start..self.position,
            children: start..self.children.len(),
            height,
        });
        if let Some(parent) = self.open.last_mut() {
            parent.children.push(Child::Node(self.nodes.len() - 1));
        }
        height
    }

    /// Turns the node closed last into an error without inner nodes.
    pub(crate) fn flatten_last(&mut self) {
        let Some(mut first) = self.nodes.len().checked_sub(1) else { return };
        let tokens = self.nodes[first].tokens.clone();
        // Inner nodes are closed before outer ones, so all that is below this
        // node, and nothing else, follows its first innermost node.
        while let Some(below) = self.nodes_below(first).next() {
            first = below;
        }
        // The innermost node has only tokens. If it starts where this node
        // does, its list can go on.
        let inner = &self.nodes[first];
        let (kept, next) = if inner.tokens.start == tokens.start {
            (inner.children.end, inner.tokens.end)
        } else {
            (inner.children.start, tokens.start)
        };
        let start = inner.children.start;
        self.children.truncate(kept);
        self.children.extend((next..tokens.end).map(Child::Token));
        self.nodes.truncate(first);
        let children = start..self.children.len();
        self.nodes.push(NodeData { kind: SyntaxKind::Error, tokens, children, height: 1 });
        if let Some(last) = self.open.last_mut().and_then(|parent| parent.children.last_mut()) {
            *last = Child::Node(first);
        }
    }

    /// The node closed last in the innermost open node, if nothing follows it.
    pub(crate) fn last(&self) -> Option<usize> {
        match self.open.last()?.children.last()? {
            Child::Node(index) => Some(*index),
            Child::Token(_) => None,
        }
    }

    pub(crate) fn kind(&self, node: usize) -> SyntaxKind {
        self.nodes[node].kind
    }

    /// The nodes directly below a closed node.
    pub(crate) fn nodes_below(&self, node: usize) -> impl Iterator<Item = usize> {
        self.children[self.nodes[node].children.clone()].iter().filter_map(|child| match child {
            Child::Node(index) => Some(*index),
            Child::Token(_) => None,
        })
    }

    /// The tokens directly below a closed node.
    pub(crate) fn tokens_below(&self, node: usize) -> impl Iterator<Item = usize> {
        self.children[self.nodes[node].children.clone()].iter().filter_map(|child| match child {
            Child::Token(index) => Some(*index),
            Child::Node(_) => None,
        })
    }

    /// The tokens covered by a closed node.
    pub(crate) fn token_range(&self, node: usize) -> Range<usize> {
        self.nodes[node].tokens.clone()
    }

    /// Closes what is still open and returns the tree.
    pub(crate) fn finish(mut self, source: Arc<str>, tokens: Vec<Token>) -> SyntaxTree {
        while !self.open.is_empty() {
            self.close();
        }
        let root = self.nodes.len().saturating_sub(1);
        SyntaxTree { source, tokens, nodes: self.nodes, children: self.children, root }
    }
}

#[cfg(test)]
mod tests {
    use super::super::{Profile, parse};

    /// A chain that is given up again and again must not leave its earlier
    /// tokens behind each time: memory would grow with the square of its length.
    #[test]
    fn long_chains_take_memory_in_proportion_to_their_length() {
        for link in [" + 1", "^-1", ".b", "'"] {
            let text = format!("component c\nequations\nx == a{}\nend\nend\n", link.repeat(5000));
            let file = parse("long.scape", &text, Profile::Compatible);
            let tree = file.tree();
            assert_eq!(tree.to_string(), text);
            let (children, tokens) = (tree.children.len(), tree.tokens.len());
            assert!(children < 2 * tokens, "`{link}`: {children} children of {tokens} tokens");
            assert!(tree.nodes.len() < 2000, "`{link}`: {} nodes", tree.nodes.len());
        }
    }
}
