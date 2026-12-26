//! What a page says about one part of the library.

use rustscape::language::syntax::Parse;
use rustscape::language::syntax::ast::{
    Argument, Attribute, BinaryOperator, Comment, Component, Definition, Domain, Expr, ExprKind,
    MemberClass, Section, Target, UnaryOperator,
};

use crate::library::Library;

/// A connection point or signal.
#[derive(Debug, Clone)]
pub struct Port {
    pub name: String,
    pub class: MemberClass,
    /// The domain of a node, or the unit of a signal.
    pub kind: String,
}

/// A value that the user can set.
#[derive(Debug, Clone)]
pub struct Parameter {
    pub name: String,
    pub default: String,
    pub unit: String,
    pub text: String,
}

/// A way to fail that the user can choose.
#[derive(Debug, Clone)]
pub struct Fault {
    pub name: String,
    pub text: String,
    pub parameters: Vec<Parameter>,
}

/// Everything about a component or domain.
#[derive(Debug, Clone)]
pub struct Part {
    /// The full name, beginning with `foundation`.
    pub name: String,
    /// What it is, in a few words.
    pub title: String,
    pub description: Vec<String>,
    /// `None` for a domain.
    pub assumptions: Option<String>,
    pub equations: Option<String>,
    pub ports: Vec<Port>,
    pub parameters: Vec<Parameter>,
    /// Its own faults and those of its bases.
    pub faults: Vec<Fault>,
    /// The potentials and flows of a domain with their units.
    pub quantities: Vec<(String, String, bool)>,
    pub missing: Vec<String>,
    component: bool,
}

/// Whether an attribute has a value written as a name or text.
fn has(attributes: &[Attribute], name: &str, values: &[&str]) -> bool {
    attributes.iter().any(|attribute| {
        attribute.name.text == name
            && matches!(&attribute.value.kind,
                ExprKind::Name(value) | ExprKind::Text(value) if values.contains(&value.as_str()))
    })
}

pub fn is_hidden(attributes: &[Attribute]) -> bool {
    has(attributes, "Hidden", &["true"])
}

/// Whether the members of a section are for the component itself.
fn is_internal(attributes: &[Attribute]) -> bool {
    is_hidden(attributes)
        || has(attributes, "Access", &["private", "protected"])
        || has(attributes, "ExternalAccess", &["none"])
}

/// The paragraphs of comments; an empty line separates them.
fn paragraphs(comments: &[Comment]) -> Vec<String> {
    let mut found = vec![String::new()];
    for comment in comments {
        let begins = ["Assumptions:", "Equations:"].iter().any(|s| comment.text.starts_with(s));
        if comment.text.is_empty() || begins {
            found.push(String::new());
        }
        if let Some(last) = found.last_mut() {
            if !last.is_empty() {
                last.push(' ');
            }
            last.push_str(&comment.text);
        }
    }
    found.retain(|paragraph| !paragraph.is_empty());
    found
}

/// A name from a wider scope for a unit that is known only in a model.
const ANY: &str = "any";

/// Units of parameters.
struct Units<'a> {
    /// Name, value, whether any unit fits, and the file.
    values: Vec<(&'a str, &'a Expr, bool, &'a Parse)>,
}

impl Units<'_> {
    fn of_parameter(&self, name: &str, depth: usize) -> Option<String> {
        let (_, value, any, parse) = self.values.iter().find(|(other, ..)| *other == name)?;
        if *any && depth == 0 {
            return Some(ANY.to_owned());
        }
        if *any {
            return Some(format!("unit({name})"));
        }
        // Defaults cannot depend on each other in a circle, but files can be wrong.
        if depth > 20 { None } else { self.of(value, parse, depth) }
    }

    /// The unit of a value as text, empty for a plain number.
    fn of(&self, value: &Expr, parse: &Parse, depth: usize) -> Option<String> {
        let of = |value: &Expr| self.of(value, parse, depth);
        match &value.kind {
            ExprKind::Quantity(_, unit) => match &unit.kind {
                ExprKind::Text(unit) if unit == "1" => Some(String::new()),
                ExprKind::Text(unit) => Some(unit.clone()),
                _ => None,
            },
            ExprKind::Number(_) => Some(String::new()),
            ExprKind::Name(name) => {
                self.of_parameter(name, depth + 1).or_else(|| Some(String::new()))
            }
            ExprKind::Paren(inner)
            | ExprKind::Transpose(inner)
            | ExprKind::Unary(UnaryOperator::Plus | UnaryOperator::Minus, inner) => of(inner),
            ExprKind::Matrix(rows) => rows.first()?.first().map_or(Some(String::new()), of),
            ExprKind::Call(callee, arguments) if matches!(&callee.kind, ExprKind::Name(name) if name == "max" || name == "min") => {
                of(&arguments.first()?.value)
            }
            ExprKind::Call(callee, _) => {
                let unit = matches!(&callee.kind, ExprKind::Name(name) if name == "unit");
                Some(if unit { parse.text(value.span).to_owned() } else { String::new() })
            }
            ExprKind::Binary(op, left, right) => {
                let (left, right) = (of(left)?, of(right)?);
                match op {
                    BinaryOperator::Multiply | BinaryOperator::MultiplyElements => {
                        Some(match (left.is_empty(), right.is_empty()) {
                            (true, _) => right,
                            (_, true) => left,
                            _ => format!("{left}*{right}"),
                        })
                    }
                    BinaryOperator::Divide | BinaryOperator::DivideElements => {
                        Some(match (left.is_empty(), right.is_empty()) {
                            (_, true) => left,
                            (true, _) => format!("1/{right}"),
                            _ => format!("{left}/{right}"),
                        })
                    }
                    _ => Some(left),
                }
            }
            _ => None,
        }
    }
}

/// The value of a quantity without its unit, as it was written.
fn default(value: &Expr, parse: &Parse) -> String {
    let value = if let ExprKind::Quantity(number, _) = &value.kind { number } else { value };
    parse.text(value.span).to_owned()
}

/// Components from the one that is described to its last base.
type Chain<'a> = Vec<(&'a Parse, &'a Component)>;

fn chain<'a>(library: &'a Library, name: &str) -> Result<Chain<'a>, String> {
    let mut found: Chain<'a> = Vec::new();
    let mut next = Some(name.to_owned());
    while let Some(name) = next {
        let Some((parse, file)) = library.get(&name) else {
            return Err(format!("there is no `{name}` in the library"));
        };
        let Some(Definition::Component(component)) = &file.definition else {
            return Err(format!("`{name}` is not a component"));
        };
        if found.iter().any(|(_, other)| std::ptr::eq(*other, component)) {
            return Err(format!("`{name}` extends itself"));
        }
        found.push((parse, component));
        next = component.base.as_ref().map(|base| base.path.text());
    }
    Ok(found)
}

impl Part {
    pub fn new(library: &Library, name: &str) -> Result<Self, String> {
        let Some((_, file)) = library.get(name) else {
            return Err(format!("there is no `{name}` in the library"));
        };
        let mut part = Self {
            name: name.to_owned(),
            title: String::new(),
            description: Vec::new(),
            assumptions: None,
            equations: None,
            ports: Vec::new(),
            parameters: Vec::new(),
            faults: Vec::new(),
            quantities: Vec::new(),
            missing: Vec::new(),
            component: false,
        };
        match &file.definition {
            Some(Definition::Component(component)) => {
                part.component = true;
                part.describe(&component.description);
                part.members(&chain(library, name)?);
                if part.assumptions.is_none() {
                    part.missing.push("no line `Assumptions:`".to_owned());
                }
                if part.equations.is_none() {
                    part.missing.push("no line `Equations:`".to_owned());
                }
            }
            Some(Definition::Domain(domain)) => {
                part.describe(&domain.description);
                part.domain(domain, library.get(name).map(|(parse, _)| parse));
            }
            // Functions and enumerations have no place for a description yet.
            _ => part.missing.push("cannot be described".to_owned()),
        }
        Ok(part)
    }

    pub fn is_component(&self) -> bool {
        self.component
    }

    /// The part of the library it belongs to, such as `electrical`.
    pub fn area(&self) -> &str {
        self.name.split('.').nth(1).unwrap_or(&self.name)
    }

    /// The name without `foundation` and the area.
    pub fn short(&self) -> &str {
        self.name.splitn(3, '.').nth(2).unwrap_or(&self.name)
    }

    /// The namespace, such as `foundation.electrical.elements`.
    pub fn namespace(&self) -> &str {
        self.name.rsplit_once('.').map_or(&*self.name, |(namespace, _)| namespace)
    }

    fn describe(&mut self, comments: &[Comment]) {
        let mut comments = comments;
        if let Some((first, rest)) = comments.split_first() {
            self.title.clone_from(&first.text);
            comments = rest;
        }
        for paragraph in paragraphs(comments) {
            if let Some(text) = paragraph.strip_prefix("Assumptions:") {
                self.assumptions = Some(text.trim().to_owned());
            } else if let Some(text) = paragraph.strip_prefix("Equations:") {
                self.equations = Some(text.trim().to_owned());
            } else {
                self.description.push(paragraph);
            }
        }
        if self.title.is_empty() || self.description.is_empty() {
            self.missing.push("no description".to_owned());
        }
    }

    fn members(&mut self, chain: &Chain) {
        let mut units = Units { values: Vec::new() };
        // Members of a base can be overridden further down.
        let mut overrides: Vec<(&Argument, &Parse)> = Vec::new();
        let mut found = Vec::new();
        for (parse, component) in chain {
            let mut own = Vec::new();
            for section in &component.sections {
                let Section::Members(section) = section else { continue };
                let internal = is_internal(&section.attributes);
                let any = has(&section.attributes, "Unit", &["any"]);
                for member in &section.members {
                    let Target::Name(name) = &member.target else { continue };
                    let changed = overrides.iter().find(|(argument, _)| {
                        argument.name.as_ref().is_some_and(|path| path.text() == name.text)
                    });
                    let value = changed.map(|(argument, parse)| (&argument.value, *parse));
                    let value = value.or(member.value.as_ref().map(|value| (value, *parse)));
                    if section.class == MemberClass::Parameters
                        && let Some((value, parse)) = value
                    {
                        units.values.push((&name.text, value, any, parse));
                    }
                    if !internal {
                        own.push((section.class, name.text.as_str(), value, &member.comment));
                    }
                }
            }
            if let Some(base) = &component.base {
                overrides.extend(base.overrides.iter().map(|argument| (argument, *parse)));
            }
            // What a base declares comes first.
            own.append(&mut found);
            found = own;
        }
        self.faults(chain, &mut units);
        for (class, name, value, comment) in found {
            let text = comment.as_ref().map_or("", |c| c.text.trim());
            match class {
                MemberClass::Parameters => self.parameter(name, value, text, &units),
                MemberClass::Nodes | MemberClass::Inputs | MemberClass::Outputs => {
                    if text.is_empty() {
                        self.missing.push(format!("port `{name}` has no label"));
                    }
                    let kind = match (class, value) {
                        (_, None) => ANY.to_owned(),
                        (MemberClass::Nodes, Some((value, parse))) => {
                            parse.text(value.span).to_owned()
                        }
                        (_, Some((value, parse))) => units.of(value, parse, 0).unwrap_or_default(),
                    };
                    self.ports.push(Port { name: name.to_owned(), class, kind });
                }
                _ => {}
            }
        }
    }

    /// The faults of all bases, with those of the last base first.
    fn faults<'a>(&mut self, chain: &Chain<'a>, units: &mut Units<'a>) {
        for (parse, component) in chain.iter().rev() {
            let blocks = component.sections.iter().filter_map(|section| match section {
                Section::Faults(block) => Some(&block.items),
                _ => None,
            });
            for fault in blocks.flatten() {
                let name = &fault.name.text;
                let text: Vec<&str> = fault.description.iter().map(|c| c.text.trim()).collect();
                if text.is_empty() {
                    self.missing.push(format!("fault `{name}` has no description"));
                }
                // Its parameters are known only within it, and hide those of the component.
                let own = fault.parameters.iter().filter_map(|member| {
                    let Target::Name(name) = &member.target else { return None };
                    Some((member, name.text.as_str(), member.value.as_ref()?))
                });
                let own: Vec<_> = own.collect();
                units.values.splice(
                    0..0,
                    own.iter().map(|(_, name, value)| (*name, *value, false, *parse)),
                );
                let mut parameters = Vec::new();
                for (member, parameter, value) in &own {
                    let text = member.comment.as_ref().map_or("", |c| c.text.trim());
                    if text.is_empty() {
                        let place = format!("parameter `{parameter}` of fault `{name}`");
                        self.missing.push(format!("{place} has no description"));
                    }
                    parameters.push(Parameter {
                        name: (*parameter).to_owned(),
                        default: default(value, parse),
                        unit: units.of_parameter(parameter, 0).unwrap_or_default(),
                        text: text.to_owned(),
                    });
                }
                units.values.drain(..own.len());
                self.faults.push(Fault { name: name.clone(), text: text.join(" "), parameters });
            }
        }
    }

    fn parameter(&mut self, name: &str, value: Option<(&Expr, &Parse)>, text: &str, units: &Units) {
        if text.is_empty() {
            self.missing.push(format!("parameter `{name}` has no description"));
        }
        let Some((value, parse)) = value else {
            self.missing.push(format!("parameter `{name}` has no default"));
            return;
        };
        self.parameters.push(Parameter {
            name: name.to_owned(),
            default: default(value, parse),
            unit: units.of_parameter(name, 0).unwrap_or_default(),
            text: text.to_owned(),
        });
    }

    fn domain(&mut self, domain: &Domain, parse: Option<&Parse>) {
        let Some(parse) = parse else { return };
        let units = Units { values: Vec::new() };
        for section in &domain.sections {
            let Section::Members(section) = section else { continue };
            for member in &section.members {
                let (Target::Name(name), Some(value)) = (&member.target, &member.value) else {
                    continue;
                };
                let unit = units.of(value, parse, 0).unwrap_or_default();
                if section.class == MemberClass::Variables {
                    let flow = has(&section.attributes, "Balancing", &["true"]);
                    self.quantities.push((name.text.clone(), unit, flow));
                } else if section.class == MemberClass::Parameters {
                    let text = member.comment.as_ref().map_or_else(String::new, |c| c.text.clone());
                    if text.is_empty() {
                        self.missing.push(format!("parameter `{}` has no description", name.text));
                    }
                    let (name, default) = (name.text.clone(), default(value, parse));
                    self.parameters.push(Parameter { name, default, unit, text });
                }
            }
        }
    }
}
