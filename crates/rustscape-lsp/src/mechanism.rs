//! The words for the parts of a mechanism.
//!
//! In a name of the language such as `joints.revolute.damping`, the points
//! divide the section, the kind and one of its settings or results. No other
//! name of the language has points.

use rustscape::language::model::File;
use rustscape::language::syntax::ast::{
    Argument, Expr, ExprKind, MechanismSection, Member, PartClass, Section,
};
use rustscape::multibody::Vocabulary;
use rustscape::{Count, ItemClass, Mechanics, Setting, Wants, Word};

use crate::names::sections;

/// The sections of a mechanism with what they list.
pub const PARTS: [(&str, PartClass, ItemClass); 6] = [
    ("bodies", PartClass::Bodies, ItemClass::Body),
    ("joints", PartClass::Joints, ItemClass::Joint),
    ("constraints", PartClass::Constraints, ItemClass::Constraint),
    ("contacts", PartClass::Contacts, ItemClass::Contact),
    ("ports", PartClass::Ports, ItemClass::Port),
    ("sensors", PartClass::Sensors, ItemClass::Sensor),
];

/// Where the shapes of contacts would be listed.
pub const SHAPES: &str = "shapes";

/// The section for a class and what it lists.
pub fn section_of(class: PartClass) -> (&'static str, ItemClass) {
    let own = PARTS.iter().find(|(_, other, _)| *other == class);
    own.map_or((SHAPES, ItemClass::Shape), |(section, _, item)| (*section, *item))
}

/// All kinds of a class.
pub fn kinds(class: ItemClass) -> impl Iterator<Item = &'static Word> {
    Vocabulary.words().iter().filter(move |word| word.class == class)
}

fn class_named(section: &str) -> ItemClass {
    let own = PARTS.iter().find(|(other, ..)| *other == section);
    own.map_or(ItemClass::Shape, |(.., class)| *class)
}

/// A kind by the name of its section and its own.
pub fn kind(section: &str, name: &str) -> Option<&'static Word> {
    kinds(class_named(section)).find(|word| word.name == name)
}

/// The kind and the arguments of an item.
pub fn made_of(value: &Expr) -> Option<(&Expr, &str, &[Argument])> {
    let (callee, arguments) = match &value.kind {
        ExprKind::Call(callee, arguments) => (&**callee, arguments.as_slice()),
        _ => (value, &[][..]),
    };
    match &callee.kind {
        ExprKind::Name(name) => Some((callee, name, arguments)),
        _ => None,
    }
}

/// The section of a mechanism around a place.
pub fn around(file: File<'_>, offset: usize) -> Option<&MechanismSection> {
    fn find(sections: &[Section], offset: usize) -> Option<&MechanismSection> {
        sections.iter().find_map(|section| match section {
            Section::Mechanism(own) => {
                (own.span.start < offset && offset < own.span.end).then_some(own)
            }
            Section::If(conditional) => {
                let clauses = conditional.clauses.iter().map(|clause| &clause.items);
                clauses.chain(&conditional.otherwise).find_map(|items| find(items, offset))
            }
            _ => None,
        })
    }
    find(sections(file), offset)
}

/// The name of the kind in the declaration of an item.
pub fn kind_of(member: &Member) -> Option<&str> {
    member.value.as_ref().and_then(made_of).map(|(_, name, _)| name)
}

/// What a setting takes.
pub fn wanted(setting: &Setting) -> String {
    match &setting.wants {
        Wants::Body => "a body".into(),
        Wants::Bodies => "bodies".into(),
        Wants::Joint => "a joint".into(),
        Wants::Joints => "joints".into(),
        Wants::Truth => "`true` or `false`".into(),
        Wants::Shape => "a shape".into(),
        Wants::File => "the path of a file".into(),
        Wants::Motion(unit) => format!("a value in `{unit}`"),
        Wants::Numbers(units, count) => {
            let units = units.join("` or `");
            let numbers = match count {
                Count::One => "a number".to_owned(),
                Count::Exactly(count) => format!("{count} numbers"),
                Count::Any => "numbers".to_owned(),
                Count::Rows(count) => format!("rows of {count} numbers"),
            };
            if units == "1" { numbers } else { format!("{numbers} in `{units}`") }
        }
    }
}

/// Describes a word such as `joints.revolute.damping`: a line of code and its
/// meaning.
pub fn describe(name: &str) -> Option<(String, String)> {
    let mut parts = name.splitn(3, '.');
    let (section, own) = (parts.next()?, parts.next()?);
    let word = kind(section, own)?;
    let Some(inside) = parts.next() else {
        let needed = word.settings.iter().filter(|setting| setting.needed);
        let needed: Vec<&str> = needed.map(|setting| setting.name.as_str()).collect();
        let mut usage = format!("{own}({}", needed.join(", "));
        if needed.len() < word.settings.len() {
            usage += if needed.is_empty() { "..." } else { ", ..." };
        }
        let more = word.settings.iter().filter(|setting| !setting.needed);
        let more: Vec<String> = more.map(|setting| format!("`{}`", setting.name)).collect();
        let more = if more.is_empty() {
            String::new()
        } else {
            format!("\n\nIt can also have {}.", more.join(", "))
        };
        return Some((usage + ")", format!("{}{more}", word.text)));
    };
    if let Some(setting) = word.settings.iter().find(|setting| setting.name == inside) {
        let text = format!("{}\n\nTakes {}.", setting.text, wanted(setting));
        return Some((format!("{own}({inside} = ...)"), text));
    }
    let (_, text) = word.results.iter().find(|(result, _)| result == inside)?;
    Some((format!("result {inside} of {own}"), format!("{text}.")))
}
