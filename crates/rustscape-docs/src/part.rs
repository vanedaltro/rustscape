//! What a page says about one definition.

use std::collections::BTreeMap;

use rustscape_diagram::chain::{chain, has, sections};
use rustscape_diagram::without_hints;
use rustscape_ir::Diagnostic;
use rustscape_lang::model::{Described, Listing, Nature, Project};
use rustscape_lang::syntax::Parse;
use rustscape_lang::syntax::ast::{
    Argument, Attribute, Comment, Component, Definition, Domain, Enumeration, Expr, ExprKind,
    Fault, Function, Member, MemberClass, Section, Target,
};
use rustscape_units::Unit;

/// The members of a component by name.
pub type Members = BTreeMap<String, Described>;

/// A line of a table: a port, parameter, variable or part.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Row {
    pub name: String,
    /// The value as it was written, without its unit.
    pub value: String,
    /// The unit, domain or component.
    pub kind: String,
    /// The values to choose from, if the kind is an enumeration.
    pub choices: Vec<String>,
    pub text: String,
}

/// Text from a file that says how something behaves.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Excerpt {
    /// The component it comes from.
    pub from: String,
    pub text: String,
}

/// What is told about a definition.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Content {
    Component {
        ports: Vec<(MemberClass, Row)>,
        parameters: Vec<Row>,
        variables: Vec<Row>,
        parts: Vec<Row>,
        /// The faults that can be chosen, each followed by its parameters.
        faults: Vec<Row>,
        equations: Vec<Excerpt>,
    },
    Domain {
        potentials: Vec<Row>,
        flows: Vec<Row>,
        parameters: Vec<Row>,
    },
    /// The values that can be chosen.
    Enumeration(Vec<Row>),
    /// How it is called.
    Function(String),
}

/// A definition that others may use.
#[derive(Debug, Clone)]
pub struct Part<'p> {
    pub listing: Listing<'p>,
    /// Comments that describe it.
    pub description: &'p [Comment],
    pub content: Content,
    /// What its author forgot.
    pub missing: Vec<Diagnostic>,
}

/// Whether a member is for the component itself.
fn is_internal(attributes: &[Attribute]) -> bool {
    has(attributes, "Hidden", &["true"])
        || has(attributes, "Access", &["private", "protected"])
        || has(attributes, "ExternalAccess", &["none"])
}

/// Whether others are meant to see a definition.
pub fn is_public(listing: &Listing) -> bool {
    match &listing.file.definition {
        Some(Definition::Component(component)) => !has(&component.attributes, "Hidden", &["true"]),
        Some(Definition::Domain(domain)) => !has(&domain.attributes, "Hidden", &["true"]),
        Some(_) => true,
        None => false,
    }
}

/// Removes what all lines but the first have in front.
fn dedent(text: &str) -> String {
    let lines = || text.lines().skip(1).filter(|line| !line.trim().is_empty());
    let indent = |line: &str| line.len() - line.trim_start().len();
    let least = lines().map(indent).min().unwrap_or(0);
    let cut = |(number, line): (usize, &str)| {
        let line = if number == 0 { line } else { line.get(least..).unwrap_or_default() };
        line.trim_end().to_owned()
    };
    text.lines().enumerate().map(cut).collect::<Vec<_>>().join("\n")
}

/// The part of a member declaration that is its main value: the first of
/// `{value, unit}`, and `value` of `{value = ..., priority = ...}`.
fn main_value(value: &Expr) -> &Expr {
    match &value.kind {
        ExprKind::Quantity(number, _) => number,
        ExprKind::Fields(fields) => {
            let named =
                |field: &&Argument| field.name.as_ref().is_some_and(|name| name.text() == "value");
            fields.iter().find(named).map_or(value, |field| main_value(&field.value))
        }
        _ => value,
    }
}

/// A unit for readers; a plain number has none.
fn unit_text(unit: &Unit) -> String {
    let text = unit.to_string();
    if text == "1" { String::new() } else { text }
}

fn nature(nature: &Nature, size: &[usize]) -> String {
    let kind = match nature {
        Nature::Number(unit) => unit_text(unit),
        Nature::Truth => "true or false".to_owned(),
        Nature::Text => "text".to_owned(),
        Nature::Choice(name) => name.clone(),
        Nature::Node(domain) => domain.clone(),
        Nature::Parts(components) => components.join(", "),
    };
    if size.iter().product::<usize>() == 1 {
        return kind;
    }
    let size: Vec<String> = size.iter().map(ToString::to_string).collect();
    format!("{} array {kind}", size.join(" by ")).trim_end().to_owned()
}

fn comment(member: &Member) -> &str {
    member.comment.as_ref().map_or("", |comment| comment.text.trim())
}

/// The text of a port comment without a hint for the picture.
fn without_side(text: &str) -> &str {
    let text = without_hints(text);
    let side = |own: &str| matches!(own.trim(), "left" | "right" | "top" | "bottom");
    text.rsplit_once(':').filter(|(_, own)| side(own)).map_or(text, |(label, _)| label.trim())
}

impl<'p> Part<'p> {
    /// Describes a definition; `built` has the members of the component
    /// with its usual values.
    pub fn new(
        project: &'p Project,
        listing: Listing<'p>,
        built: Option<&Members>,
    ) -> Option<Self> {
        let definition = listing.file.definition.as_ref()?;
        let mut missing = Vec::new();
        let (description, content) = match definition {
            Definition::Component(component) => (
                component.description.as_slice(),
                members(project, &chain(project, listing.name), built, &mut missing),
            ),
            Definition::Domain(own) => {
                (own.description.as_slice(), domain(own, listing.parse, &mut missing))
            }
            Definition::Enumeration(own) => {
                (own.description.as_slice(), choices(own, listing.parse))
            }
            Definition::Function(own) => {
                (own.description.as_slice(), Content::Function(signature(own)))
            }
        };
        if description.is_empty() {
            let text = format!("`{}` has no description", listing.name);
            let origin = listing.parse.origin(definition.name().span);
            missing.push(
                Diagnostic::warning("undocumented", text)
                    .at(&origin, "a comment below this line would describe it"),
            );
        }
        Some(Self { listing, description, content, missing })
    }

    /// The name without its namespace.
    pub fn short(&self) -> &str {
        self.listing.name.rsplit('.').next().unwrap_or(self.listing.name)
    }

    /// The namespace.
    pub fn area(&self) -> &str {
        area(self.listing.name)
    }
}

/// The namespace of a name, or the name itself if it is at the root.
pub fn area(name: &str) -> &str {
    name.rsplit_once('.').map_or(name, |(area, _)| area)
}

fn signature(function: &Function) -> String {
    let names = |names: &[rustscape_lang::syntax::ast::Name]| {
        names.iter().map(|name| name.text.as_str()).collect::<Vec<_>>().join(", ")
    };
    let outputs = names(&function.outputs);
    let outputs = if function.outputs.len() == 1 { outputs } else { format!("[{outputs}]") };
    format!("{outputs} = {}({})", function.name.text, names(&function.inputs))
}

fn choices(own: &Enumeration, parse: &Parse) -> Content {
    let row = |member: &rustscape_lang::syntax::ast::EnumerationMember| Row {
        name: member.name.text.clone(),
        value: member.value.as_ref().map_or("", |value| parse.text(value.span)).to_owned(),
        kind: String::new(),
        choices: Vec::new(),
        text: member.comment.as_ref().map_or("", |comment| comment.text.trim()).to_owned(),
    };
    Content::Enumeration(own.members.iter().map(row).collect())
}

/// The unit in `{1, 'V'}`.
fn written_unit(value: &Expr, parse: &Parse) -> String {
    let ExprKind::Quantity(_, unit) = &value.kind else { return String::new() };
    match &unit.kind {
        ExprKind::Text(unit) if unit == "1" => String::new(),
        ExprKind::Text(unit) => unit.clone(),
        _ => parse.text(unit.span).to_owned(),
    }
}

fn undocumented(what: &str, name: &str, member: &Member, parse: &Parse) -> Diagnostic {
    Diagnostic::warning("undocumented", format!("the {what} `{name}` has no description"))
        .at(&parse.origin(member.span), "a comment at the end of this line would describe it")
}

fn domain(own: &Domain, parse: &Parse, missing: &mut Vec<Diagnostic>) -> Content {
    let (mut potentials, mut flows, mut parameters) = (Vec::new(), Vec::new(), Vec::new());
    sections(&own.sections, &mut |section| {
        let Section::Members(section) = section else { return };
        for member in &section.members {
            let (Target::Name(name), Some(value)) = (&member.target, &member.value) else {
                continue;
            };
            let row = Row {
                name: name.text.clone(),
                value: parse.text(main_value(value).span).to_owned(),
                kind: written_unit(value, parse),
                choices: Vec::new(),
                text: comment(member).to_owned(),
            };
            match section.class {
                MemberClass::Variables if has(&section.attributes, "Balancing", &["true"]) => {
                    flows.push(row);
                }
                MemberClass::Variables => potentials.push(row),
                MemberClass::Parameters => {
                    if row.text.is_empty() {
                        missing.push(undocumented("parameter", &row.name, member, parse));
                    }
                    parameters.push(row);
                }
                _ => {}
            }
        }
    });
    Content::Domain { potentials, flows, parameters }
}

/// Whether a section says how the component behaves.
fn behaves(section: &Section) -> bool {
    match section {
        Section::Mechanism(_)
        | Section::Branches(_)
        | Section::Equations(_)
        | Section::Events(_)
        | Section::ModeCharts(_)
        | Section::Faults(_)
        | Section::Connections(_) => true,
        Section::Members(section) => section.class == MemberClass::Intermediates,
        _ => false,
    }
}

/// The sections that say how a component behaves, each with its conditions.
fn excerpts(from: &str, parse: &Parse, component: &Component) -> Option<Excerpt> {
    let shown = |section: &Section| {
        let mut found = false;
        sections(std::slice::from_ref(section), &mut |inner| found |= behaves(inner));
        let span = match section {
            Section::Members(section) => section.span,
            Section::Mechanism(section) => section.span,
            Section::Branches(block) => block.span,
            Section::Connections(block) => block.span,
            Section::Equations(block) => block.span,
            Section::Events(block) => block.span,
            Section::ModeCharts(block) => block.span,
            Section::Faults(block) => block.span,
            Section::If(conditional) => conditional.span,
            Section::For(block) => block.span,
            Section::Annotations(_) | Section::Function(_) => return None,
        };
        found.then(|| dedent(parse.text(span)))
    };
    let texts: Vec<String> = component.sections.iter().filter_map(shown).collect();
    let from = from.to_owned();
    (!texts.is_empty()).then(|| Excerpt { from, text: texts.join("\n\n") })
}

/// The rows of a fault and its parameters.
fn fault(own: &Fault, parse: &Parse, missing: &mut Vec<Diagnostic>) -> Vec<Row> {
    let description: Vec<&str> = own.description.iter().map(|line| line.text.trim()).collect();
    if description.is_empty() {
        let text = format!("the fault `{}` has no description", own.name.text);
        let origin = parse.origin(own.name.span);
        let help = "a comment at the end of this line or below it would describe it";
        missing.push(Diagnostic::warning("undocumented", text).at(&origin, help));
    }
    let mut rows = vec![Row {
        name: own.name.text.clone(),
        value: String::new(),
        kind: String::new(),
        choices: Vec::new(),
        text: description.join(" "),
    }];
    for member in &own.parameters {
        let (Target::Name(name), Some(value)) = (&member.target, &member.value) else { continue };
        let name = format!("{}.{}", own.name.text, name.text);
        if comment(member).is_empty() {
            missing.push(undocumented("parameter", &name, member, parse));
        }
        rows.push(Row {
            name,
            value: parse.text(main_value(value).span).to_owned(),
            kind: written_unit(value, parse),
            choices: Vec::new(),
            text: comment(member).to_owned(),
        });
    }
    rows
}

/// The names of the values of an enumeration.
fn values(project: &Project, enumeration: &str) -> Vec<String> {
    let definition = project.listing(enumeration).and_then(|own| own.file.definition.as_ref());
    let Some(Definition::Enumeration(own)) = definition else { return Vec::new() };
    own.members.iter().map(|member| member.name.text.clone()).collect()
}

fn members(
    project: &Project,
    chain: &[(Listing<'_>, &Component)],
    built: Option<&Members>,
    missing: &mut Vec<Diagnostic>,
) -> Content {
    let (mut ports, mut parameters) = (Vec::new(), Vec::new());
    let (mut variables, mut children) = (Vec::new(), Vec::new());
    let (mut equations, mut faults) = (Vec::new(), Vec::new());
    // Values that a component gives to members of its bases. The first one, of
    // the component that is described, counts.
    let mut overrides: Vec<(String, String)> = Vec::new();
    let mut layers = Vec::new();
    for (listing, component) in chain {
        layers.push((listing, component, overrides.clone()));
        for argument in component.base.iter().flat_map(|base| &base.overrides) {
            if let Some(name) = &argument.name {
                let value = listing.parse.text(main_value(&argument.value).span);
                overrides.push((name.text(), value.to_owned()));
            }
        }
    }
    // What a base declares comes first.
    for (listing, component, overrides) in layers.into_iter().rev() {
        let parse = listing.parse;
        equations.extend(excerpts(listing.name, parse, component));
        sections(&component.sections, &mut |section| {
            if let Section::Faults(block) = section {
                faults.extend(block.items.iter().flat_map(|own| fault(own, parse, missing)));
            }
            let Section::Members(section) = section else { return };
            if is_internal(&section.attributes) {
                return;
            }
            let any = has(&section.attributes, "Unit", &["any"]);
            for member in &section.members {
                let Target::Name(name) = &member.target else { continue };
                let known = built.and_then(|built| built.get(&name.text));
                if known.is_some_and(|known| !known.public) {
                    continue;
                }
                let changed = overrides.iter().find(|(own, _)| *own == name.text);
                let written = || {
                    let value = member.value.as_ref().map(|value| main_value(value).span);
                    value.map_or(String::new(), |span| parse.text(span).to_owned())
                };
                // What is not written is a guess until somebody uses the component.
                let open = any || member.value.is_none();
                let kind = match known {
                    _ if open => "any".to_owned(),
                    Some(known) => nature(&known.nature, &known.size),
                    None => member.value.as_ref().map_or(String::new(), |v| written_unit(v, parse)),
                };
                let choices = match known.map(|known| &known.nature) {
                    Some(Nature::Choice(name)) if !open => values(project, name),
                    _ => Vec::new(),
                };
                let mut row = Row {
                    name: name.text.clone(),
                    value: changed.map_or_else(written, |(_, value)| value.clone()),
                    kind,
                    choices,
                    text: comment(member).to_owned(),
                };
                match section.class {
                    MemberClass::Nodes | MemberClass::Inputs | MemberClass::Outputs => {
                        without_side(comment(member)).clone_into(&mut row.text);
                        if section.class == MemberClass::Nodes && known.is_none() {
                            // The domain is the value.
                            row.kind.clone_from(&row.value);
                        }
                        ports.push((section.class, row));
                    }
                    MemberClass::Parameters => {
                        if row.text.is_empty() {
                            missing.push(undocumented("parameter", &row.name, member, parse));
                        }
                        parameters.push(row);
                    }
                    MemberClass::Variables => variables.push(row),
                    MemberClass::Components => children.push(row),
                    MemberClass::Intermediates => {}
                }
            }
        });
    }
    Content::Component { ports, parameters, variables, parts: children, faults, equations }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn text_moves_to_the_left_as_a_whole() {
        assert_eq!(
            dedent("equations\n    a == b;\n      c;\n\n  end"),
            "equations\n  a == b;\n    c;\n\nend"
        );
        assert_eq!(dedent("one line"), "one line");
    }

    #[test]
    fn hints_for_the_picture_are_left_out() {
        assert_eq!(without_side("+:left"), "+");
        assert_eq!(without_side("+:left turn(90) at(0, 1)"), "+");
        assert_eq!(without_side("Ratio 1:2"), "Ratio 1:2");
    }
}
