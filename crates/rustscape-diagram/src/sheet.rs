//! A diagram with the places of everything in the text.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use rustscape_ir::{Diagnostic, ItemClass, Word};
use rustscape_lang::model::{Listing, Project};
use rustscape_lang::syntax::Span;
use rustscape_lang::syntax::ast::{
    Argument, Component, Definition, Expr, ExprKind, Member, MemberClass, PartClass, Path, Section,
    Target,
};

use crate::hints::{Marks, stem};
use crate::network;
use crate::picture::{Block, BlockKind, Diagram, End};

/// A value that a declaration gives to a parameter of its part.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct Setting {
    /// The parameter.
    pub name: String,
    /// The value as it is written, with its unit.
    pub value: String,
    /// Where the value is.
    pub value_span: Span,
    /// Where the whole `name = value` is.
    pub span: Span,
}

/// Where a block of a diagram stands in the text.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
#[non_exhaustive]
pub struct BlockText {
    /// The declaration. There is none for what is inherited and for `*`.
    pub span: Option<Span>,
    /// The name in the declaration.
    pub name: Option<Span>,
    /// The name of the component in the declaration of a part.
    pub component: Option<Span>,
    /// The values in the declaration of a part.
    pub settings: Vec<Setting>,
    /// The hint with the column and row.
    pub place: Option<Span>,
    /// The hint with the degrees.
    pub turn: Option<Span>,
    /// Whether it can be moved and turned.
    pub movable: bool,
    /// Why it cannot be renamed, removed or copied, if this is so.
    pub locked: Option<String>,
    /// Why its values cannot be set, if this is so.
    pub fixed: Option<String>,
    /// What a body, a joint or something like it can be given.
    pub word: Option<Word>,
}

/// One argument of a `connect`.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct ConnectionEnd {
    /// Where it is.
    pub span: Span,
    /// The ports of the diagram that it means. There are several for a whole
    /// array, and none if its index is calculated.
    pub ends: Vec<End>,
    /// Its full name, if it is a single port or `*`.
    pub(crate) name: Option<String>,
}

/// A `connect` of the text.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct ConnectionText {
    /// Where it is.
    pub span: Span,
    /// What it connects.
    pub ends: Vec<ConnectionEnd>,
    /// The wires of the diagram that it is a part of.
    pub wires: Vec<usize>,
    /// Why it cannot be changed, if this is so.
    pub locked: Option<String>,
}

/// The diagram of a component, with the places of everything in its text. See
/// the [crate] for what can be done with it.
#[derive(Debug, Clone)]
#[non_exhaustive]
pub struct Sheet {
    pub(crate) project: Arc<Project>,
    /// The blocks and wires. Unlike in [`Diagram::new`], the ports of the
    /// component are there even if nothing is connected to them.
    pub diagram: Diagram,
    /// Where each block of the diagram stands, in the same order.
    pub blocks: Vec<BlockText>,
    /// Every `connect` of the text, in its order.
    pub connections: Vec<ConnectionText>,
    /// The names of all members, also of inherited ones.
    pub(crate) members: BTreeSet<String>,
}

/// What a declaration is inside of.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Nesting {
    None,
    Condition,
    Loop,
}

/// What is declared: something of a component, or of a mechanism.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Class {
    Member(MemberClass),
    Item(PartClass),
}

/// A declaration of something that has a block.
#[derive(Debug, Clone, Copy)]
pub struct Declaration<'p> {
    pub member: &'p Member,
    pub name: Span,
    pub class: Class,
    pub nesting: Nesting,
    /// Whether it has an index or stands for several names.
    pub several: bool,
}

fn declared<'p>(
    list: &'p [Section],
    nesting: Nesting,
    found: &mut BTreeMap<&'p str, Vec<Declaration<'p>>>,
) {
    let mut add = |member: &'p Member, class| {
        let (names, several) = match &member.target {
            Target::Name(name) => (vec![name], false),
            Target::Element(name, _) => (vec![name], true),
            Target::List(names) => (names.iter().flatten().collect(), true),
            Target::Other(_) => (Vec::new(), true),
        };
        for name in names {
            let own = Declaration { member, name: name.span, class, nesting, several };
            found.entry(&name.text).or_default().push(own);
        }
    };
    for section in list {
        match section {
            Section::Members(own)
                if matches!(
                    own.class,
                    MemberClass::Components
                        | MemberClass::Nodes
                        | MemberClass::Inputs
                        | MemberClass::Outputs
                ) =>
            {
                own.members.iter().for_each(|member| add(member, Class::Member(own.class)));
            }
            Section::Mechanism(own)
                if !matches!(own.class, PartClass::Ports | PartClass::Sensors) =>
            {
                own.members.iter().for_each(|member| add(member, Class::Item(own.class)));
            }
            _ => {}
        }
    }
    for (items, nesting) in inside(list, nesting) {
        declared(items, nesting, found);
    }
}

/// The sections within conditions and loops.
fn inside(list: &[Section], nesting: Nesting) -> impl Iterator<Item = (&[Section], Nesting)> {
    list.iter().flat_map(move |section| {
        let mut found: Vec<(&[Section], Nesting)> = Vec::new();
        match section {
            Section::If(own) => {
                let nesting = if nesting == Nesting::Loop { nesting } else { Nesting::Condition };
                let clauses = own.clauses.iter().map(|clause| &clause.items);
                found.extend(clauses.chain(&own.otherwise).map(|items| (&**items, nesting)));
            }
            Section::For(own) => found.push((&own.sections, Nesting::Loop)),
            _ => {}
        }
        found
    })
}

/// The declarations of parts, ports, bodies and joints by their names.
pub fn declarations(component: &Component) -> BTreeMap<&str, Vec<Declaration<'_>>> {
    let mut found = BTreeMap::new();
    declared(&component.sections, Nesting::None, &mut found);
    found
}

/// Every connection of a component with what it is inside of.
fn connections(list: &[Section], nesting: Nesting) -> Vec<(Span, &[Argument], Nesting)> {
    let mut found: Vec<(Span, &[Argument], Nesting)> = Vec::new();
    for section in list {
        if let Section::Connections(own) = section {
            found.extend(own.items.iter().map(|own| (own.span, own.ports.as_slice(), nesting)));
        }
    }
    for (items, nesting) in inside(list, nesting) {
        found.extend(connections(items, nesting));
    }
    found.sort_by_key(|(span, ..)| span.start);
    found
}

/// The component in a declaration and its values: `a.b(R = 1)`.
pub fn called(value: &Expr) -> (&Expr, Option<&[Argument]>) {
    match &value.kind {
        ExprKind::Call(callee, arguments) => (callee, Some(arguments)),
        _ => (value, None),
    }
}

/// Whether a value makes an array of parts.
fn is_repeated(value: &Expr) -> bool {
    matches!(&called(value).0.kind, ExprKind::Name(name) if name == "repmat")
}

/// The full name of a port in a connection, with indices as in the names of
/// blocks. Nothing if an index is calculated.
fn full_name(expr: &Expr) -> Option<String> {
    Some(match &expr.kind {
        ExprKind::Reference => "*".to_owned(),
        ExprKind::Name(name) => name.clone(),
        ExprKind::Paren(inner) => full_name(inner)?,
        ExprKind::Field(object, name) => format!("{}.{}", full_name(object)?, name.text),
        ExprKind::Call(callee, arguments) => {
            let index = |argument: &Argument| match argument.value.kind {
                ExprKind::Number(number) if argument.name.is_none() => Some(number.to_string()),
                _ => None,
            };
            let indices: Option<Vec<String>> = arguments.iter().map(index).collect();
            format!("{}({})", full_name(callee)?, indices?.join(","))
        }
        _ => return None,
    })
}

/// The names in a connection that can stand for ports, and whether there is
/// only one. Those with a calculated index are left out.
fn port_names(expr: &Expr) -> Vec<String> {
    match &expr.kind {
        ExprKind::Matrix(rows) => rows.iter().flatten().flat_map(port_names).collect(),
        ExprKind::Paren(inner) => port_names(inner),
        _ => full_name(expr).into_iter().collect(),
    }
}

impl Diagram {
    /// The full name of an end, as in `coil.p`; `*` for a reference.
    #[must_use]
    pub fn end_name(&self, end: End) -> String {
        let block = &self.blocks[end.block];
        match block.kind {
            BlockKind::Part => format!("{}.{}", block.name, block.ports[end.port].name),
            BlockKind::Port | BlockKind::Reference => block.name.clone(),
        }
    }

    /// The end with a full name. For `*`, it is the first reference.
    #[must_use]
    pub fn end(&self, name: &str) -> Option<End> {
        self.ends().find(|end| self.end_name(*end) == name)
    }

    pub(crate) fn ends(&self) -> impl Iterator<Item = End> {
        self.blocks
            .iter()
            .enumerate()
            .flat_map(|(block, own)| (0..own.ports.len()).map(move |port| End { block, port }))
    }

    /// The ends that a name in a connection means: a port, all members of a
    /// bundle, or the same port of all elements of an array.
    fn meant(&self, name: &str) -> Vec<End> {
        let ends = |end: &End| {
            let own = self.end_name(*end);
            let mut parts = own.split('.');
            let fits = name.split('.').all(|wanted| {
                parts.next().is_some_and(|part| {
                    part == wanted || !wanted.contains('(') && stem(part) == wanted
                })
            });
            fits && parts.count() <= 1
        };
        self.ends().filter(ends).collect()
    }
}

/// Why something nested or with several names is not changed.
fn nested(what: &str, nesting: Nesting) -> Option<String> {
    match nesting {
        Nesting::None => None,
        Nesting::Condition => Some(format!("{what} is under a condition")),
        Nesting::Loop => Some(format!("{what} is in a loop, so it stands for several")),
    }
}

impl Sheet {
    /// Reads the diagram of a component.
    ///
    /// # Errors
    ///
    /// Returns the mistakes in the component, or one error if there is no such
    /// component or it can be built only inside others.
    pub fn new(project: &Arc<Project>, name: &str) -> Result<Self, Vec<Diagnostic>> {
        let mistakes = project.listing(name).map(|own| own.parse.diagnostics());
        if let Some(mistakes) = mistakes.filter(|own| !own.is_empty()) {
            return Err(mistakes);
        }
        let built = project.build(name, &[]).map_err(|errors| {
            errors.into_iter().map(|error| project.with_line(error)).collect::<Vec<_>>()
        })?;
        let built = built.ok_or_else(|| vec![crate::picture::open_type(name)])?;
        let diagram = network::diagram(project, &built.library, built.component, 1, true);
        let mut sheet = Self {
            project: Arc::clone(project),
            diagram,
            blocks: Vec::new(),
            connections: Vec::new(),
            members: built.members.into_keys().collect(),
        };
        let (blocks, connections) = {
            let (listing, component) = sheet.source()?;
            let declarations = declarations(component);
            let blocks = sheet.diagram.blocks.iter();
            let blocks: Vec<BlockText> = blocks
                .map(|block| block_text(project, &listing, component, &declarations, block))
                .collect();
            (blocks, sheet.read_connections(component))
        };
        (sheet.blocks, sheet.connections) = (blocks, connections);
        Ok(sheet)
    }

    /// The full name of the component.
    #[must_use]
    pub fn name(&self) -> &str {
        &self.diagram.name
    }

    /// The project with the text.
    #[must_use]
    pub fn project(&self) -> &Arc<Project> {
        &self.project
    }

    /// The name of the file, as in messages.
    #[must_use]
    pub fn path(&self) -> &str {
        self.project.listing(self.name()).map_or("", |own| own.path)
    }

    /// The text of the file.
    #[must_use]
    pub fn text(&self) -> &str {
        self.project.listing(self.name()).map_or("", |own| own.parse.tree().source())
    }

    /// The file and the component in it.
    pub(crate) fn source(&self) -> Result<(Listing<'_>, &Component), Vec<Diagnostic>> {
        let listing = self.project.listing(self.name());
        listing
            .and_then(|own| match &own.file.definition {
                Some(Definition::Component(component)) => Some((own, component)),
                _ => None,
            })
            .ok_or_else(|| {
                let text = format!("`{}` is not written in Scape", self.name());
                vec![Diagnostic::error("not-drawable", text)]
            })
    }

    /// The position of the wire at a port.
    pub(crate) fn wire_of(&self, end: End) -> Option<usize> {
        self.diagram.wires.iter().position(|wire| wire.ends.contains(&end))
    }

    fn read_connections(&self, component: &Component) -> Vec<ConnectionText> {
        let read = |(span, ports, nesting): (Span, &[Argument], Nesting)| {
            let mut ends: Vec<ConnectionEnd> =
                ports.iter().map(|port| self.read_end(port)).collect();
            let wires: BTreeSet<usize> = ends
                .iter()
                .flat_map(|own| &own.ends)
                .filter_map(|end| self.wire_of(*end))
                .collect();
            // The reference has no name of its own; it is that of the wire.
            for own in ends.iter_mut().filter(|own| own.name.as_deref() == Some("*")) {
                let ends = wires.iter().flat_map(|wire| &self.diagram.wires[*wire].ends);
                let kind = |end: &&End| self.diagram.blocks[end.block].kind;
                let ends = ends.filter(|end| kind(end) == BlockKind::Reference);
                own.ends = ends.copied().collect();
            }
            let locked = nested("this connection", nesting);
            ConnectionText { span, ends, wires: wires.into_iter().collect(), locked }
        };
        connections(&component.sections, Nesting::None).into_iter().map(read).collect()
    }

    fn read_end(&self, port: &Argument) -> ConnectionEnd {
        let names = port_names(&port.value);
        let meant = |name: &String| if name == "*" { Vec::new() } else { self.diagram.meant(name) };
        let ends: Vec<End> = names.iter().flat_map(meant).collect();
        let name = match names.as_slice() {
            [one] if one == "*" => Some(one.clone()),
            [one] if ends.iter().any(|end| self.diagram.end_name(*end) == *one) => {
                // Brackets can make a list with one element.
                (!matches!(port.value.kind, ExprKind::Matrix(_))).then(|| one.clone())
            }
            _ => None,
        };
        ConnectionEnd { span: port.span, ends, name }
    }
}

/// What the sections of a mechanism list, in the words for mechanisms.
fn item_class(class: PartClass) -> ItemClass {
    match class {
        PartClass::Bodies => ItemClass::Body,
        PartClass::Joints => ItemClass::Joint,
        PartClass::Constraints => ItemClass::Constraint,
        PartClass::Contacts => ItemClass::Contact,
        PartClass::Ports => ItemClass::Port,
        PartClass::Sensors => ItemClass::Sensor,
    }
}

/// The name of an argument. Those of a body or a joint can be given without
/// names, in the order of the word for its kind.
pub fn argument_name(word: Option<&Word>, position: usize, own: &Argument) -> Option<String> {
    let usual = || Some(word?.settings.get(position)?.name.clone());
    own.name.as_ref().map(Path::text).or_else(usual)
}

/// Finds the declaration of a block.
fn block_text(
    project: &Project,
    listing: &Listing<'_>,
    component: &Component,
    declarations: &BTreeMap<&str, Vec<Declaration<'_>>>,
    block: &Block,
) -> BlockText {
    let lock = |text: String| BlockText {
        fixed: Some(text.clone()),
        locked: Some(text),
        ..BlockText::default()
    };
    let name = &block.name;
    if block.kind == BlockKind::Reference {
        return lock("the reference is an end of its wire".to_owned());
    }
    let is_port = block.kind == BlockKind::Port;
    let own = declarations.get(stem(name).split('.').next().unwrap_or(name));
    let fits = |own: &&Declaration<'_>| match own.class {
        Class::Member(MemberClass::Components) | Class::Item(_) => !is_port,
        Class::Member(_) => is_port,
    };
    let own: Vec<&Declaration<'_>> = own.into_iter().flatten().filter(fits).collect();
    let Some(first) = own.first() else {
        return lock(match &component.base {
            _ if component.mechanism && name == "ground" => {
                "`ground` is what does not move".to_owned()
            }
            Some(base) => format!("`{name}` comes from `{}`", base.path.text()),
            None => format!("`{name}` has no declaration of its own"),
        });
    };
    let member = first.member;
    let value = member.value.as_ref().filter(|_| !is_port);
    let element = stem(name) != name || value.is_some_and(is_repeated) || first.several;
    let fixed = if own.len() > 1 {
        Some(format!("`{name}` is declared {} times", own.len()))
    } else if element {
        Some(format!("`{name}` is one of several with one declaration"))
    } else if is_port {
        Some(format!("others use the port `{name}` by its name"))
    } else {
        nested(&format!("`{name}`"), first.nesting)
    };
    let item = match first.class {
        Class::Item(class) => Some(class),
        Class::Member(_) => None,
    };
    let locked = fixed.clone().or_else(|| {
        item.map(|_| {
            format!("`{name}` belongs to a mechanism, where the diagram only moves, turns and sets")
        })
    });
    let mut found = BlockText {
        span: Some(member.span),
        name: Some(first.name),
        movable: own.len() == 1
            && !element
            && !name.contains('.')
            && first.nesting != Nesting::Loop,
        locked,
        fixed,
        ..BlockText::default()
    };
    if let Some(comment) = &member.comment {
        let marks = Marks::new(listing.parse.text(comment.span));
        let start = comment.span.start;
        let span =
            |range: std::ops::Range<usize>| Span::new(start + range.start, start + range.end);
        found.place = marks.place.map(|(_, range)| span(range));
        found.turn = marks.turn.map(|(_, range)| span(range));
    }
    if let Some(value) = value {
        let (component, arguments) = called(value);
        found.component = Some(component.span);
        found.word = item.and_then(|class| {
            let kind = listing.parse.text(component.span);
            let is_it = |own: &&Word| own.class == item_class(class) && own.name == kind;
            project.words().iter().find(is_it).cloned()
        });
        for (position, argument) in arguments.into_iter().flatten().enumerate() {
            let Some(name) = argument_name(found.word.as_ref(), position, argument) else {
                continue;
            };
            found.settings.push(Setting {
                name,
                value: listing.parse.text(argument.value.span).to_owned(),
                value_span: argument.value.span,
                span: argument.span,
            });
        }
    }
    found
}
