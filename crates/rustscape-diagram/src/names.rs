//! Names in a file, as its syntax tree has them.

use rustscape_lang::syntax::{Parse, Span, SyntaxKind, SyntaxNode};

/// A name that stands alone or before the first point.
#[derive(Debug, Clone, Copy)]
pub struct Occurrence<'t> {
    pub text: &'t str,
    pub span: Span,
    /// Whether it names something else than a member: a mode, a fault, a
    /// statement, or a value of `let` or of a loop.
    pub other: bool,
}

/// All names in the main definition of a file that can stand for a member, and
/// all that could be mistaken for one.
pub fn occurrences(parse: &Parse) -> Vec<Occurrence<'_>> {
    let mut found = Vec::new();
    let root = parse.tree().root();
    if let Some(own) = root.child(SyntaxKind::Component) {
        let name = own.child(SyntaxKind::Name).map(SyntaxNode::span);
        for child in own.child_nodes().filter(|child| Some(child.span()) != name) {
            walk(child, &mut found);
        }
    }
    found
}

fn note<'t>(node: SyntaxNode<'t>, other: bool, found: &mut Vec<Occurrence<'t>>) {
    if let Some(token) = node.child_tokens().next() {
        found.push(Occurrence { text: token.text(), span: token.span(), other });
    }
}

fn walk<'t>(node: SyntaxNode<'t>, found: &mut Vec<Occurrence<'t>>) {
    let children = node.child_nodes();
    match node.kind() {
        SyntaxKind::Name => note(node, false, found),
        // Names of definitions, of attributes, and of functions of the file.
        SyntaxKind::Path | SyntaxKind::Attributes | SyntaxKind::Function => {}
        // What follows a point belongs to what is before it.
        SyntaxKind::Field => children.take(1).for_each(|child| walk(child, found)),
        // The name of an argument belongs to what is called.
        SyntaxKind::Named => children.skip(1).for_each(|child| walk(child, found)),
        SyntaxKind::Annotation => {
            if node.child_tokens().any(|token| token.kind() == SyntaxKind::Colon) {
                children.take(1).for_each(|child| walk(child, found));
            }
        }
        SyntaxKind::Mode
        | SyntaxKind::ModeChart
        | SyntaxKind::Fault
        | SyntaxKind::NamedStatement
        | SyntaxKind::InitialMode
        | SyntaxKind::ForSection
        | SyntaxKind::ForStatement => named(children, found),
        SyntaxKind::Transition => {
            let colon = node.child_tokens().find(|token| token.kind() == SyntaxKind::Colon);
            let colon = colon.map_or(0, |token| token.span().start);
            for child in children {
                if child.kind() == SyntaxKind::Name && child.span().start < colon {
                    note(child, true, found);
                } else {
                    walk(child, found);
                }
            }
        }
        SyntaxKind::LetStatement | SyntaxKind::LetExpression => {
            let mut children = children;
            if let Some(definitions) = children.next() {
                for own in definitions.child_nodes() {
                    if own.kind() == SyntaxKind::Assignment {
                        named(own.child_nodes(), found);
                    } else {
                        walk(own, found);
                    }
                }
            }
            children.for_each(|child| walk(child, found));
        }
        _ => children.for_each(|child| walk(child, found)),
    }
}

/// Something that begins with a name of its own.
fn named<'t>(mut children: impl Iterator<Item = SyntaxNode<'t>>, found: &mut Vec<Occurrence<'t>>) {
    if let Some(first) = children.next() {
        if first.kind() == SyntaxKind::Name {
            note(first, true, found);
        } else {
            // Several names in brackets.
            first.child_nodes().for_each(|child| match child.kind() {
                SyntaxKind::Row => child.child_nodes().for_each(|own| note(own, true, found)),
                _ => walk(child, found),
            });
        }
    }
    children.for_each(|child| walk(child, found));
}
