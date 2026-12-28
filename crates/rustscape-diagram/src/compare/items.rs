//! What a file says, without its spaces and comments.
//!
//! Two texts mean the same if their syntax trees have the same shape and words.
//! The shape matters: `[1 -2]` and `[1 - 2]` have the same words.

use std::collections::{BTreeMap, BTreeSet, HashMap};

use rustscape_ir::Origin;
use rustscape_lang::model::{Listing, Project};
use rustscape_lang::syntax::ast::{
    self, Attribute, Component, Definition, File, Member, MemberClass, Name, PartClass, Section,
    Statement, Target,
};
use rustscape_lang::syntax::{Parse, Span, SyntaxElement, SyntaxKind, SyntaxNode};

use super::Written;
use crate::chain::sections;
use crate::names::occurrences;

/// The names of an old version that others have replaced.
pub type Renames = BTreeMap<String, String>;

/// A word of a text, or the begin or end of something that consists of words.
#[derive(Debug)]
struct Mark {
    /// Whether something begins or ends here, or it is a word.
    node: bool,
    /// Where it stands among the others.
    at: usize,
    /// What it covers, which for an end is all of what ends.
    span: Span,
    text: String,
}

/// A text that can be compared.
#[derive(Debug)]
pub struct Reading<'p> {
    pub listing: Listing<'p>,
    marks: Vec<Mark>,
}

/// Notes the words below a node, and where it begins and ends without what only
/// separates: a `;` at its end can be there or not.
fn walk(node: SyntaxNode<'_>, new_names: &HashMap<usize, &str>, marks: &mut Vec<Mark>) {
    let first = marks.len();
    marks.push(Mark {
        node: true,
        at: 0,
        span: Span::new(0, 0),
        text: format!("<{:?}", node.kind()),
    });
    for child in node.children() {
        match child {
            SyntaxElement::Node(node) => walk(node, new_names, marks),
            SyntaxElement::Token(token) => {
                let kind = token.kind();
                // The shape already says what these separate.
                let separates = matches!(kind, SyntaxKind::Semicolon | SyntaxKind::Comma);
                if kind.is_trivia() || separates || token.span().is_empty() {
                    continue;
                }
                let own = token.text();
                let text = match new_names.get(&token.span().start) {
                    Some(name) => (*name).to_owned(),
                    None if kind == SyntaxKind::Number => {
                        own.parse::<f64>().map_or_else(|_| own.to_owned(), |own| format!("{own:e}"))
                    }
                    None => own.to_owned(),
                };
                marks.push(Mark { node: false, at: token.span().start, span: token.span(), text });
            }
        }
    }
    let Some(begin) = marks.get(first + 1).map(|own| own.span.start) else {
        marks.truncate(first);
        return;
    };
    let span = Span::new(begin, marks.last().map_or(begin, |own| own.span.end));
    (marks[first].at, marks[first].span) = (begin, span);
    marks.push(Mark { node: true, at: span.end, span, text: ">".to_owned() });
}

impl<'p> Reading<'p> {
    pub fn new(listing: Listing<'p>, renames: &Renames) -> Self {
        let used = if renames.is_empty() { Vec::new() } else { occurrences(listing.parse) };
        let used = used.into_iter().filter(|own| !own.other);
        let new_names: HashMap<usize, &str> = used
            .filter_map(|own| Some((own.span.start, renames.get(own.text)?.as_str())))
            .collect();
        let mut marks = Vec::new();
        walk(listing.parse.tree().root(), &new_names, &mut marks);
        Self { listing, marks }
    }

    /// The same for all texts that mean the same.
    pub fn meaning(&self, span: Span) -> String {
        let first = self.marks.partition_point(|mark| mark.at < span.start);
        let own = self.marks[first..].iter().take_while(|mark| mark.at <= span.end);
        let own: Vec<&Mark> =
            own.filter(|mark| mark.span.start >= span.start && mark.span.end <= span.end).collect();
        let whole = own.first().zip(own.last()).map(|(a, b)| a.span.to(b.span));
        // A list with one entry covers the same as the entry, and is no part of
        // what the entry says. Its words say what it is.
        let own = own.into_iter().filter(|mark| !mark.node || Some(mark.span) != whole);
        own.fold(String::new(), |all, mark| all + &mark.text + "\u{0}")
    }

    /// The meaning of the whole file.
    pub fn whole(&self) -> String {
        self.meaning(Span::new(0, self.listing.parse.tree().source().len()))
    }

    /// The text in one line, without comments.
    pub fn shown(&self, span: Span) -> String {
        shown(self.listing.parse, span)
    }

    pub fn line(&self, span: Span) -> u32 {
        match self.listing.parse.origin(span) {
            Origin::Source { line, .. } => line,
            Origin::Generated { .. } => 1,
        }
    }

    fn written(&self, context: &Context, span: Span) -> Written {
        let text = format!("{}{}", context.shown, self.shown(span));
        Written { text, line: self.line(span) }
    }
}

fn shown(parse: &Parse, span: Span) -> String {
    let mut text = String::new();
    let mut end = span.start;
    for token in parse.tree().root().tokens() {
        let own = token.span();
        if own.start < span.start || own.end > span.end || token.kind().is_trivia() {
            continue;
        }
        if own.start > end {
            text.push(' ');
        }
        end = own.end;
        text.push_str(token.text());
    }
    text
}

/// What a declaration or equation depends on: conditions, loops and the
/// attributes of its section.
#[derive(Debug, Clone, Default)]
struct Context {
    meaning: String,
    shown: String,
}

impl Context {
    fn with(&self, meaning: &str, shown: &str) -> Self {
        let (meaning, shown) =
            (format!("{}{meaning}\u{1}", self.meaning), format!("{}{shown}: ", self.shown));
        Self { meaning, shown }
    }

    fn attributes(&self, reading: &Reading<'_>, own: &[Attribute]) -> Self {
        let mut own: Vec<(String, String)> = own
            .iter()
            .map(|own| (reading.meaning(own.span), format!("({})", reading.shown(own.span))))
            .collect();
        own.sort();
        own.iter().fold(self.clone(), |all, (meaning, shown)| all.with(meaning, shown))
    }
}

/// Something that a component states.
#[derive(Debug, Clone)]
pub struct Item {
    /// The section, as it is called in the text.
    pub section: &'static str,
    /// The name of what is declared.
    pub name: Option<String>,
    /// What it means, with what it depends on.
    pub meaning: String,
    /// What it depends on.
    pub context: String,
    pub written: Written,
    /// Whether it depends on a condition or stands in a loop.
    pub nested: bool,
    pub span: Span,
}

fn statement_span(own: &Statement) -> Span {
    match own {
        Statement::Equation(own) => own.span,
        Statement::Named(own) => own.span,
        Statement::Assert(own) => own.span,
        Statement::If(own) => own.span,
        Statement::Let(own) => own.span,
        Statement::Assignment(own) => own.span,
        Statement::For(own) => own.span,
        Statement::Expression(own) => own.span,
    }
}

/// The names of the sections.
pub fn member_section(class: MemberClass) -> &'static str {
    match class {
        MemberClass::Parameters => "parameters",
        MemberClass::Variables => "variables",
        MemberClass::Inputs => "inputs",
        MemberClass::Outputs => "outputs",
        MemberClass::Nodes => "nodes",
        MemberClass::Intermediates => "intermediates",
        MemberClass::Components => "components",
    }
}

fn part_section(class: PartClass) -> &'static str {
    match class {
        PartClass::Bodies => "bodies",
        PartClass::Joints => "joints",
        PartClass::Constraints => "constraints",
        PartClass::Contacts => "contacts",
        PartClass::Ports => "ports",
        PartClass::Sensors => "sensors",
    }
}

/// Collects what a file states.
struct Collector<'r, 'p> {
    reading: &'r Reading<'p>,
    renames: &'r Renames,
    found: Vec<Item>,
}

impl Collector<'_, '_> {
    fn add(&mut self, section: &'static str, name: Option<&Name>, span: Span, context: &Context) {
        let name = name.map(|own| self.renames.get(&own.text).unwrap_or(&own.text).clone());
        let meaning = format!("{}{}", context.meaning, self.reading.meaning(span));
        let written = self.reading.written(context, span);
        let context = context.meaning.clone();
        self.found.push(Item { section, name, meaning, context, written, nested: false, span });
    }

    fn members(&mut self, section: &'static str, own: &[Member], context: &Context) {
        for member in own {
            let name = match &member.target {
                Target::Name(name) => Some(name),
                _ => None,
            };
            self.add(section, name, member.span, context);
        }
    }

    fn spans(
        &mut self,
        section: &'static str,
        attributes: &[Attribute],
        spans: impl Iterator<Item = Span>,
        context: &Context,
    ) {
        let context = context.attributes(self.reading, attributes);
        spans.for_each(|span| self.add(section, None, span, &context));
    }

    fn sections(&mut self, list: &[Section], context: &Context) {
        for section in list {
            let begin = self.found.len();
            match section {
                Section::Members(own) => {
                    let context = context.attributes(self.reading, &own.attributes);
                    self.members(member_section(own.class), &own.members, &context);
                }
                Section::Mechanism(own) => {
                    self.members(part_section(own.class), &own.members, context);
                }
                Section::Branches(own) => {
                    let spans = own.items.iter().map(|own| own.span);
                    self.spans("branches", &own.attributes, spans, context);
                }
                Section::Connections(own) => {
                    let spans = own.items.iter().map(|own| own.span);
                    self.spans("connections", &own.attributes, spans, context);
                }
                Section::Equations(own) => {
                    let spans = own.items.iter().map(statement_span);
                    self.spans("equations", &own.attributes, spans, context);
                }
                Section::Events(own) => {
                    let spans = own.items.iter().map(|own| own.span);
                    self.spans("events", &own.attributes, spans, context);
                }
                Section::ModeCharts(own) => {
                    let context = context.attributes(self.reading, &own.attributes);
                    for own in &own.items {
                        self.add("modecharts", Some(&own.name), own.span, &context);
                    }
                }
                Section::Faults(own) => {
                    let context = context.attributes(self.reading, &own.attributes);
                    for own in &own.items {
                        self.add("faults", Some(&own.name), own.span, &context);
                    }
                }
                Section::Annotations(own) => {
                    let spans = own.items.iter().map(|own| own.span);
                    self.spans("annotations", &own.attributes, spans, context);
                }
                Section::Function(own) => {
                    self.add("functions", Some(&own.name), own.span, context);
                }
                Section::If(own) => {
                    // What is under `else` depends on all conditions before it.
                    let mut before = context.clone();
                    for clause in &own.clauses {
                        let span = clause.condition.span;
                        let (meaning, shown) =
                            (self.reading.meaning(span), self.reading.shown(span));
                        let word = if own.elementwise { ".if" } else { "if" };
                        self.sections(
                            &clause.items,
                            &before.with(&meaning, &format!("{word} {shown}")),
                        );
                        before =
                            before.with(&format!("not {meaning}"), &format!("if not ({shown})"));
                    }
                    if let Some(items) = &own.otherwise {
                        self.sections(items, &before);
                    }
                }
                Section::For(own) => {
                    let span = own.range.span;
                    let meaning = format!("for {} {}", own.index.text, self.reading.meaning(span));
                    let shown = format!("for {} = {}", own.index.text, self.reading.shown(span));
                    self.sections(&own.sections, &context.with(&meaning, &shown));
                }
            }
            if matches!(section, Section::If(_) | Section::For(_)) {
                self.found[begin..].iter_mut().for_each(|own| own.nested = true);
            }
        }
    }

    fn file(&mut self, file: &File, component: &Component) {
        let none = Context::default();
        if let Some(edition) = &file.edition {
            self.add("edition", None, edition.span, &none);
        }
        for import in &file.imports {
            self.add("imports", None, import.span, &none);
        }
        for function in &file.functions {
            self.add("functions", Some(&function.name), function.span, &none);
        }
        for enumeration in &file.enumerations {
            self.add("enumerations", Some(&enumeration.name), enumeration.span, &none);
        }
        for attribute in &component.attributes {
            self.add("attributes", Some(&attribute.name), attribute.span, &none);
        }
        if let Some(base) = &component.base {
            self.add("base", None, base.span, &none);
        }
        self.sections(&component.sections, &none);
    }
}

/// Everything that the file of a component states.
pub fn items(reading: &Reading<'_>, component: &Component, renames: &Renames) -> Vec<Item> {
    let mut collector = Collector { reading, renames, found: Vec::new() };
    collector.file(reading.listing.file, component);
    collector.found
}

/// The names that a component declares.
fn own_names(file: &File) -> BTreeSet<&str> {
    let mut found = BTreeSet::new();
    if let Some(Definition::Component(component)) = &file.definition {
        sections(&component.sections, &mut |section| {
            let members = match section {
                Section::Members(own) => &own.members,
                Section::Mechanism(own) => &own.members,
                _ => return,
            };
            for member in members {
                match &member.target {
                    Target::Name(name) | Target::Element(name, _) => {
                        found.insert(name.text.as_str());
                    }
                    Target::List(names) => {
                        found.extend(names.iter().flatten().map(|name| name.text.as_str()));
                    }
                    Target::Other(_) => {}
                }
            }
        });
    }
    found
}

/// The names with points in a text, such as `foundation.electrical.electrical`.
fn paths(parse: &Parse) -> BTreeSet<Vec<&str>> {
    let mut found = BTreeSet::new();
    let mut path: Vec<&str> = Vec::new();
    let mut joined = false;
    let solid = parse.tree().root().tokens().filter(|token| !token.kind().is_trivia());
    for token in solid {
        match token.kind() {
            SyntaxKind::Ident if joined || path.is_empty() => {
                path.push(token.text());
                joined = false;
            }
            SyntaxKind::Dot if !path.is_empty() => joined = true,
            kind => {
                found.insert(std::mem::take(&mut path));
                joined = false;
                if kind == SyntaxKind::Ident {
                    path.push(token.text());
                }
            }
        }
    }
    found.insert(path);
    found.remove(&Vec::new());
    found
}

/// The definitions outside the built-in library that a definition mentions,
/// directly or through others, without itself.
pub fn uses(project: &Project, name: &str) -> BTreeSet<String> {
    let mut found = BTreeSet::new();
    let mut open = vec![name.to_owned()];
    while let Some(from) = open.pop() {
        let Some(listing) = project.listing(&from) else { continue };
        let own = own_names(listing.file);
        for path in paths(listing.parse) {
            if path.len() == 1 && own.contains(path[0]) || path[0] == "foundation" {
                continue;
            }
            let names =
                path.iter().map(|text| Name { text: (*text).into(), span: Span::new(0, 0) });
            let path = ast::Path { names: names.collect(), span: Span::new(0, 0) };
            let Some(target) = project.resolve(&from, &path) else { continue };
            let builtin = project.listing(&target).is_some_and(|own| own.builtin);
            if target != name && !builtin && found.insert(target.clone()) {
                open.push(target);
            }
        }
    }
    found
}
