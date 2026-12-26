//! What files say about the look of their components.

use std::collections::BTreeMap;
use std::ops::Range;

use rustscape_lang::model::Project;
use rustscape_lang::syntax::ast::{Annotation, ExprKind, MemberClass, PartClass, Section, Target};

use crate::chain::{chain, names, sections};
use crate::picture::Side;

/// Hints of one component with those it extends.
#[derive(Debug, Clone, Default)]
pub struct Hints {
    /// Sides of ports.
    sides: BTreeMap<String, Side>,
    /// Texts beside ports.
    labels: BTreeMap<String, String>,
    /// Columns and rows of parts and ports.
    pub places: BTreeMap<String, (usize, usize)>,
    /// How far parts and ports are turned.
    turns: BTreeMap<String, u16>,
    /// The names of outputs in the order of their declaration.
    pub outputs: Vec<String>,
    /// Whether it has bodies and joints.
    pub mechanism: bool,
}

fn side(text: &str) -> Option<Side> {
    // The picture has ports at two sides only.
    match text.trim().to_ascii_lowercase().as_str() {
        "left" | "top" => Some(Side::Left),
        "right" | "bottom" => Some(Side::Right),
        _ => None,
    }
}

/// The number of columns and of rows that a hint can name.
pub const MOST_CELLS: usize = 1000;

/// What the end of a comment says about the picture: `at(2, 0)`, `turn(90)` or
/// both, in any order.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Marks {
    /// The column and row, and which bytes say so.
    pub place: Option<((usize, usize), Range<usize>)>,
    /// The degrees, and which bytes say so.
    pub turn: Option<(u16, Range<usize>)>,
    /// Where the rest of the comment ends, without the space behind it.
    pub end: usize,
}

impl Marks {
    /// Reads the end of a comment.
    pub fn new(comment: &str) -> Self {
        let mut marks = Self { end: comment.trim_end().len(), ..Self::default() };
        while let Some(start) = marks.read(&comment[..marks.end]) {
            marks.end = comment[..start].trim_end().len();
        }
        marks
    }

    /// Reads the last hint of a text and returns where it begins. A second one
    /// of the same kind is a part of the comment.
    fn read(&mut self, text: &str) -> Option<usize> {
        let (head, inner) = text.strip_suffix(')')?.rsplit_once('(')?;
        let word = |name| {
            let before = head.strip_suffix(name)?;
            (!before.ends_with(char::is_alphanumeric)).then_some(before.len())
        };
        if let Some(start) = word("at").filter(|_| self.place.is_none()) {
            let (column, row) = inner.split_once(',')?;
            let number = |text: &str| {
                text.trim().parse::<usize>().ok().filter(|number| *number < MOST_CELLS)
            };
            self.place = Some(((number(column)?, number(row)?), start..text.len()));
            return Some(start);
        }
        let start = word("turn").filter(|_| self.turn.is_none())?;
        let turn = inner.trim().parse::<u16>().ok()?;
        [90, 180, 270].contains(&turn).then(|| {
            self.turn = Some((turn, start..text.len()));
            start
        })
    }
}

/// A comment without what it says about the picture.
#[must_use]
pub fn without_hints(comment: &str) -> &str {
    &comment[..Marks::new(comment).end]
}

/// The name of an array element without its index.
pub fn stem(name: &str) -> &str {
    name.split('(').next().unwrap_or(name)
}

impl Hints {
    pub fn new(project: &Project, component: &str) -> Self {
        let mut hints = Self::default();
        // What a component says itself counts more than what its bases say.
        for (_, component) in chain(project, component).iter().rev() {
            hints.mechanism |= component.mechanism;
            sections(&component.sections, &mut |section| hints.section(section));
        }
        hints
    }

    fn section(&mut self, section: &Section) {
        match section {
            Section::Members(section) => {
                let outputs = names(section, MemberClass::Outputs).map(str::to_owned);
                self.outputs.extend(outputs);
                let port = matches!(
                    section.class,
                    MemberClass::Nodes | MemberClass::Inputs | MemberClass::Outputs
                );
                for member in &section.members {
                    let (Target::Name(name), Some(comment)) = (&member.target, &member.comment)
                    else {
                        continue;
                    };
                    if port || section.class == MemberClass::Components {
                        self.marks(&name.text, &comment.text);
                    }
                    if port
                        && let Some((label, own)) = without_hints(&comment.text).rsplit_once(':')
                        && let Some(own) = side(own)
                    {
                        self.sides.insert(name.text.clone(), own);
                        self.labels.insert(name.text.clone(), label.trim().to_owned());
                    }
                }
            }
            // The items of `ports` have the names of nodes, which have comments
            // of their own.
            Section::Mechanism(section) if section.class != PartClass::Ports => {
                for member in &section.members {
                    if let (Target::Name(name), Some(comment)) = (&member.target, &member.comment) {
                        self.marks(&name.text, &comment.text);
                    }
                }
            }
            Section::Annotations(block) => {
                block.items.iter().for_each(|annotation| self.annotation(annotation));
            }
            _ => {}
        }
    }

    fn marks(&mut self, name: &str, comment: &str) {
        let marks = Marks::new(comment);
        if let Some((place, _)) = marks.place {
            self.places.insert(name.to_owned(), place);
        }
        if let Some((turn, _)) = marks.turn {
            self.turns.insert(name.to_owned(), turn);
        }
    }

    fn annotation(&mut self, annotation: &Annotation) {
        let settings = annotation.settings.iter().filter(|setting| setting.name.text == "Side");
        let mut own = settings.filter_map(|setting| match &setting.value.kind {
            ExprKind::Name(text) | ExprKind::Text(text) => side(text),
            _ => None,
        });
        if let Some(own) = own.next_back() {
            for name in &annotation.members {
                self.sides.insert(name.text.clone(), own);
            }
        }
    }

    /// How far something is turned, in degrees.
    pub fn turn(&self, name: &str) -> u16 {
        self.turns.get(name).copied().unwrap_or(0)
    }

    pub fn side(&self, name: &str) -> Option<Side> {
        self.sides.get(stem(name)).copied()
    }

    /// What is written beside a port. Members of bundles and elements of
    /// arrays have no text of their own.
    pub fn label(&self, name: &str) -> String {
        let own = self.labels.get(name).filter(|label| !label.is_empty());
        own.map_or_else(|| name.to_owned(), Clone::clone)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_comment_can_have_a_place() {
        let place = |text| Marks::new(text).place.map(|(place, _)| place);
        assert_eq!(place("Main pump at(2, 0)"), Some((2, 0)));
        assert_eq!(place("at(12,3) "), Some((12, 3)));
        for text in ["Main pump", "that(1, 2)", "at(1)", "at(-1, 2)", "at(1, 2) m", "at(1, 9999)"] {
            assert_eq!(place(text), None, "{text}");
        }
    }

    #[test]
    fn a_comment_can_say_how_to_turn() {
        let read = |text: &str| {
            let marks = Marks::new(text);
            let place = marks.place.map(|(place, _)| place);
            (without_hints(text).to_owned(), place, marks.turn.map(|(turn, _)| turn))
        };
        let pump = |place, turn| ("Main pump".to_owned(), place, turn);
        assert_eq!(read("Main pump turn(90) at(2, 0)"), pump(Some((2, 0)), Some(90)));
        assert_eq!(read("Main pump at(2, 0) turn( 270 ) "), pump(Some((2, 0)), Some(270)));
        assert_eq!(read("Main pump turn(180)"), pump(None, Some(180)));
        for text in ["turn(45)", "turn(0)", "return(90)", "turn(90) first", "f(x)"] {
            assert_eq!(read(text), (text.to_owned(), None, None));
        }
        // Only one of each kind counts, and the last one.
        assert_eq!(read("at(1, 1) at(2, 2)"), ("at(1, 1)".to_owned(), Some((2, 2)), None));
    }
}
