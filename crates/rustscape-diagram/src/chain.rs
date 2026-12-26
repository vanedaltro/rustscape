//! Components with those that they extend.

use rustscape_lang::model::{Listing, Project};
use rustscape_lang::syntax::ast::{
    Attribute, Component, Definition, ExprKind, MemberClass, MemberSection, Section, Target,
};

/// Longest chain of components that extend each other.
const LONGEST: usize = 64;

/// A component and its bases, from itself to the last one.
pub fn chain<'p>(project: &'p Project, name: &str) -> Vec<(Listing<'p>, &'p Component)> {
    let mut found = Vec::new();
    let mut next = Some(name.to_owned());
    while let Some(listing) = next.and_then(|name| project.listing(&name)) {
        let Some(Definition::Component(component)) = &listing.file.definition else { break };
        let base = component.base.as_ref();
        next = base.and_then(|base| project.resolve(listing.name, &base.path));
        found.push((listing, component));
        if found.len() >= LONGEST {
            // Only a circle is this long, which is an error elsewhere.
            break;
        }
    }
    found
}

/// Whether an attribute has a value written as a name or text.
#[must_use]
pub fn has(attributes: &[Attribute], name: &str, values: &[&str]) -> bool {
    attributes.iter().any(|attribute| {
        attribute.name.text == name
            && matches!(&attribute.value.kind,
                ExprKind::Name(value) | ExprKind::Text(value) if values.contains(&value.as_str()))
    })
}

/// Calls something for every section, also those that depend on a condition.
pub fn sections<'p>(list: &'p [Section], visit: &mut impl FnMut(&'p Section)) {
    for section in list {
        visit(section);
        match section {
            Section::If(conditional) => {
                let branches = conditional.clauses.iter().map(|clause| &clause.items);
                for items in branches.chain(&conditional.otherwise) {
                    sections(items, visit);
                }
            }
            Section::For(block) => sections(&block.sections, visit),
            _ => {}
        }
    }
}

/// The names in a section with members of some class.
pub fn names(section: &MemberSection, class: MemberClass) -> impl Iterator<Item = &str> {
    let own = section.members.iter().filter(move |_| section.class == class);
    own.filter_map(|member| match &member.target {
        Target::Name(name) | Target::Element(name, _) => Some(name.text.as_str()),
        _ => None,
    })
}
