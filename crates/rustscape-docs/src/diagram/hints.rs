//! What files say about the look of their components.

use std::collections::BTreeMap;

use rustscape_lang::model::Project;
use rustscape_lang::syntax::ast::{Annotation, ExprKind, MemberClass, Section, Target};

use super::Side;
use crate::chain::{chain, names, sections};

/// Hints of one component with those it extends.
#[derive(Debug, Default)]
pub struct Hints {
    /// Sides of ports.
    sides: BTreeMap<String, Side>,
    /// Texts beside ports.
    labels: BTreeMap<String, String>,
    /// Columns and rows of parts.
    pub places: BTreeMap<String, (usize, usize)>,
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

/// Reads `at(2, 0)` at the end of a comment.
fn place(comment: &str) -> Option<(usize, usize)> {
    let inner = comment.trim_end().strip_suffix(')')?;
    let (before, inner) = inner.rsplit_once("at(")?;
    if before.ends_with(char::is_alphanumeric) {
        return None;
    }
    let (column, row) = inner.split_once(',')?;
    let number = |text: &str| text.trim().parse::<usize>().ok().filter(|number| *number < 1000);
    Some((number(column)?, number(row)?))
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
                    if section.class == MemberClass::Components
                        && let Some(place) = place(&comment.text)
                    {
                        self.places.insert(name.text.clone(), place);
                    }
                    if port
                        && let Some((label, own)) = comment.text.rsplit_once(':')
                        && let Some(own) = side(own)
                    {
                        self.sides.insert(name.text.clone(), own);
                        self.labels.insert(name.text.clone(), label.trim().to_owned());
                    }
                }
            }
            Section::Annotations(block) => {
                block.items.iter().for_each(|annotation| self.annotation(annotation));
            }
            _ => {}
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
        assert_eq!(place("Main pump at(2, 0)"), Some((2, 0)));
        assert_eq!(place("at(12,3) "), Some((12, 3)));
        for text in ["Main pump", "that(1, 2)", "at(1)", "at(-1, 2)", "at(1, 2) m", "at(1, 9999)"] {
            assert_eq!(place(text), None, "{text}");
        }
    }
}
