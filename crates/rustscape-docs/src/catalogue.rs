//! What there is to build with, for palettes and forms.

use rustscape_lang::model::Project;
use rustscape_lang::syntax::ast::{Definition, MemberClass};

use crate::part::{Content, Members, Part, Row, area, is_public};

/// A line about a port, a parameter or a fault.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct Field {
    /// Its name.
    pub name: String,
    /// What it is for.
    pub text: String,
    /// The default value as it is written, without its unit.
    pub value: String,
    /// The unit, `text`, `true or false`, the qualified name of an enumeration,
    /// or the domain of a node. Empty for plain numbers, and `any` if it is
    /// known only in a model.
    pub kind: String,
    /// The values to choose from, if it is an enumeration.
    pub choices: Vec<String>,
}

/// What a port of a component is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[allow(missing_docs)]
pub enum PortKind {
    Node,
    Input,
    Output,
}

/// A component as a palette and a sheet of parameters show it.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct Entry {
    /// The qualified name.
    pub name: String,
    /// The first line of its description, or else its name.
    pub title: String,
    /// The rest of the description.
    pub description: String,
    /// The namespace, which is a folder of the package.
    pub area: String,
    /// Whether it is a mechanism.
    pub mechanism: bool,
    /// Its connection points, also those that it inherits.
    pub ports: Vec<(PortKind, Field)>,
    /// What can be set, also what it inherits.
    pub parameters: Vec<Field>,
    /// The faults that can be chosen, each followed by its parameters, whose
    /// names begin with that of the fault and a point.
    pub faults: Vec<Field>,
}

fn field(row: Row) -> Field {
    let Row { name, value, kind, choices, text } = row;
    Field { name, text, value, kind, choices }
}

impl Entry {
    /// The qualified names of all components that others are meant to use, with
    /// those of the built-in library, in alphabetical order.
    #[must_use]
    pub fn names(project: &Project) -> Vec<String> {
        let own = project.listings().filter(is_public);
        let own = own.filter(|own| matches!(own.file.definition, Some(Definition::Component(_))));
        own.map(|own| own.name.to_owned()).collect()
    }

    /// Describes components in the order of their names here. They are compiled
    /// with their default values to find the units; for one with mistakes, the
    /// units are those of its text. What is no component is left out.
    #[must_use]
    pub fn describe(project: &Project, names: &[&str]) -> Vec<Self> {
        let all = names.iter().zip(project.members(names));
        all.filter_map(|(name, members)| Self::new(project, name, members.as_ref())).collect()
    }

    fn new(project: &Project, name: &str, members: Option<&Members>) -> Option<Self> {
        let listing = project.listing(name)?;
        let Some(Definition::Component(component)) = &listing.file.definition else { return None };
        let part = Part::new(project, listing, members)?;
        let mut lines = part.description.iter().map(|line| line.text.trim());
        let title = lines.next().filter(|line| !line.is_empty()).unwrap_or(part.short());
        let (title, description) = (title.to_owned(), lines.collect::<Vec<_>>().join("\n"));
        let Content::Component { ports, parameters, faults, .. } = part.content else {
            return None;
        };
        let point = |(class, row): (MemberClass, Row)| {
            let kind = match class {
                MemberClass::Inputs => PortKind::Input,
                MemberClass::Outputs => PortKind::Output,
                _ => PortKind::Node,
            };
            (kind, field(row))
        };
        Some(Self {
            name: name.to_owned(),
            title,
            description,
            area: area(name).to_owned(),
            mechanism: component.mechanism,
            ports: ports.into_iter().map(point).collect(),
            parameters: parameters.into_iter().map(field).collect(),
            faults: faults.into_iter().map(field).collect(),
        })
    }
}
