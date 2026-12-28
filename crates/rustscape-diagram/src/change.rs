//! Turns actions into changes of the text, and checks what comes of them.

use std::collections::{BTreeMap, BTreeSet};

use rustscape_ir::Diagnostic;
use rustscape_lang::syntax::ast::{
    Component, Definition, Member, MemberClass, Name, Path, Section, Target,
};
use rustscape_lang::syntax::{Profile, Span, parse};
use rustscape_lang::value::{function, time_operator};

use crate::action::Action;
use crate::edit::{Edit, Lines, apply, arranged, hints, inverse};
use crate::hints::{MOST_CELLS, Marks};
use crate::names::occurrences;
use crate::picture::{BlockKind, BlockPort, Carrier, End, Role};
use crate::sheet::{Declaration, Sheet, argument_name, called, declarations};
use crate::wiring::Wiring;

/// Reasons why something is not done.
pub type Refusals = Vec<Diagnostic>;

/// What an action does to a text.
#[derive(Debug, Clone)]
#[non_exhaustive]
pub struct Change {
    /// The edits of the old text, in the order of their places.
    pub edits: Vec<Edit>,
    /// The edits of the new text that take them back.
    pub undo: Vec<Edit>,
    /// The names of parts that were added, or the new name of a renamed one.
    pub names: Vec<String>,
    /// The new diagram with the new text.
    pub sheet: Sheet,
}

/// The ends of a wire by name.
type Ends = BTreeSet<String>;

/// The component of a block, its place and its turn.
type Look = (String, Option<(usize, usize)>, u16);

/// A block with its new place and turn. What is nothing stays as it is.
type Mark<'n> = (&'n str, Option<Option<(usize, usize)>>, Option<u16>);

/// What a diagram says, without its order and without how it is drawn.
#[derive(Debug, Clone, PartialEq, Eq)]
struct View {
    blocks: BTreeMap<String, Look>,
    /// Sorted. Two parallel connections of mechanisms have the same names.
    wires: Vec<Ends>,
}

impl View {
    fn new(sheet: &Sheet) -> Self {
        let diagram = &sheet.diagram;
        // Members of bundles have blocks only while something is connected.
        let blocks = diagram
            .blocks
            .iter()
            .filter(|block| block.kind != BlockKind::Reference && !block.name.contains('.'));
        let blocks = blocks
            .map(|block| (block.name.clone(), (block.component.clone(), block.place, block.turn)))
            .collect();
        let name = |end: &End| diagram.end_name(*end);
        let wires = diagram.wires.iter().map(|wire| wire.ends.iter().map(name).collect());
        let mut view = Self { blocks, wires: wires.collect() };
        view.wires.sort_unstable();
        view
    }

    fn take(&mut self, wire: &Ends) {
        if let Some(position) = self.wires.iter().position(|own| own == wire) {
            self.wires.remove(position);
        }
    }

    fn put(&mut self, wire: Ends) {
        if wire.len() > 1 {
            self.wires.push(wire);
            self.wires.sort_unstable();
        }
    }
}

/// How the new diagram has to differ from the old one.
enum Expected {
    /// It is exactly this.
    View(View),
    /// This wire falls into parts, or stays whole if other connections hold it
    /// together, and all else is the same.
    Split(View, Ends),
}

/// What an action wants.
struct Plan {
    edits: Vec<Edit>,
    names: Vec<String>,
    expected: Expected,
}

fn refuse<T>(message: impl Into<String>, help: &str) -> Result<T, Refusals> {
    let refusal = Diagnostic::error("not-changeable", message.into());
    Err(vec![if help.is_empty() { refusal } else { refusal.help(help) }])
}

fn unknown<T>(what: &str, name: &str) -> Result<T, Refusals> {
    Err(vec![Diagnostic::error("unknown-name", format!("the diagram has no {what} `{name}`"))])
}

/// Whether a text is one value and nothing else.
fn is_value(text: &str) -> bool {
    let head = "component c\nparameters\nx = ";
    let file = parse("value", &format!("{head}{text};\nend\nend\n"), Profile::Native);
    let ast = file.ast();
    let Some(Definition::Component(own)) = &ast.definition else { return false };
    let [Section::Members(section)] = own.sections.as_slice() else { return false };
    let [Member { value: Some(value), comment: None, .. }] = section.members.as_slice() else {
        return false;
    };
    file.is_valid() && value.span == Span::new(head.len(), head.len() + text.len())
}

/// Whether a text can be the name of a part.
fn is_name(text: &str) -> bool {
    let file = format!("component c\ncomponents\n{text} = x;\nend\nend\n");
    let file = parse("name", &file, Profile::Native);
    let ast = file.ast();
    let Some(Definition::Component(own)) = &ast.definition else { return false };
    let [Section::Members(section)] = own.sections.as_slice() else { return false };
    let [Member { target: Target::Name(name), .. }] = section.members.as_slice() else {
        return false;
    };
    file.is_valid() && name.text == text
}

fn is_path(text: &str) -> bool {
    text.split('.').all(is_name)
}

fn check_turn(degrees: u16) -> Result<(), Refusals> {
    if [0, 90, 180, 270].contains(&degrees) {
        return Ok(());
    }
    refuse(format!("a block cannot be turned by {degrees} degrees"), "use 0, 90, 180 or 270")
}

fn check_place(place: Option<(usize, usize)>) -> Result<(), Refusals> {
    match place {
        Some((column, row)) if column.max(row) >= MOST_CELLS => {
            let text = format!("column {column} and row {row} are too far away");
            refuse(text, &format!("columns and rows go from 0 to {}", MOST_CELLS - 1))
        }
        _ => Ok(()),
    }
}

/// What an end of a connection does for the signals in the component.
fn supplies(kind: BlockKind, port: &BlockPort) -> bool {
    matches!((kind, port.role), (BlockKind::Part, Role::Output) | (BlockKind::Port, Role::Input))
}

/// The space in front of a new item of a section.
struct Indents<'t> {
    section: &'t str,
    item: String,
}

impl Sheet {
    pub(crate) fn refusal(&self, why: &str, span: Span) -> Diagnostic {
        let refusal = Diagnostic::error("not-changeable", why.to_owned());
        let refusal = match self.project.listing(self.name()) {
            Some(own) => {
                let line = own.parse.line(span);
                refusal.at(&own.parse.origin(span), "stands here").with_excerpt(line)
            }
            None => refusal,
        };
        refusal.help("change it in the text")
    }

    pub(crate) fn not_in_text(&self, wire: usize) -> Diagnostic {
        let ends = self.diagram.wires[wire].ends.iter().take(3);
        let ends: Vec<String> =
            ends.map(|end| format!("`{}`", self.diagram.end_name(*end))).collect();
        let text = format!("no `connect` of this text joins {}", ends.join(", "));
        let help = "an equation, a mechanism or the component that this one extends does so";
        Diagnostic::error("not-changeable", text).help(help)
    }

    /// Finds the changes of the text for an action. The sheet itself stays as
    /// it is.
    ///
    /// # Errors
    ///
    /// Says why the action is not possible. Ports of different domains are
    /// `domain-mismatch`, names that are not there `unknown-name`, names that are
    /// taken `duplicate-name`, and all else is `not-changeable`, followed by the
    /// messages of the compiler if there are any.
    pub fn change(&self, action: &Action) -> Result<Change, Refusals> {
        let (listing, component) = self.source()?;
        if listing.builtin {
            let text = format!("`{}` belongs to the built-in library", self.name());
            return refuse(text, "copy its text into a file of your own");
        }
        let lines = Lines::new(listing.parse);
        let plan = Planner { sheet: self, component, lines, text: self.text() }.plan(action)?;
        let edits = arranged(plan.edits);
        let new = apply(self.text(), &edits);
        let Some((new, project)) = new
            .and_then(|new| Some((self.project.with_text(listing.path, &new)?, new)))
            .map(|(project, new)| (new, project))
        else {
            return refuse("this change is not possible in the text", "");
        };
        let sheet = Self::new(&std::sync::Arc::new(project), self.name()).map_err(|errors| {
            let text = "the text would have a mistake after this change";
            let first = Diagnostic::error("not-changeable", text);
            std::iter::once(first).chain(errors).collect::<Refusals>()
        })?;
        debug_assert_eq!(sheet.text(), new);
        let found = View::new(&sheet);
        let fits = match plan.expected {
            Expected::View(view) => view == found,
            Expected::Split(view, wire) => {
                let rest = |own: &Ends| !own.is_subset(&wire) || view.wires.contains(own);
                let others: Vec<Ends> = found.wires.into_iter().filter(rest).collect();
                view.blocks == found.blocks && view.wires == others
            }
        };
        if !fits {
            let text = match action {
                Action::Remove { .. } | Action::Detach { .. } | Action::Cut { .. } => {
                    "an equation, a loop or an inherited connection also joins these ports"
                }
                _ => "this change would alter other parts of the diagram as well",
            };
            return refuse(text, "make it in the text");
        }
        let undo = inverse(self.text(), &edits);
        Ok(Change { edits, undo, names: plan.names, sheet })
    }
}

/// Everything that is needed to plan a change.
struct Planner<'s> {
    sheet: &'s Sheet,
    component: &'s Component,
    lines: Lines<'s>,
    text: &'s str,
}

impl<'s> Planner<'s> {
    fn plan(&self, action: &Action) -> Result<Plan, Refusals> {
        match action {
            Action::Add { component, name, place, turn, parameters } => {
                check_place(*place)?;
                check_turn(*turn)?;
                self.add(component, name.as_deref(), (*place, *turn), parameters)
            }
            Action::Remove { blocks } => self.remove(blocks),
            Action::Rename { block, name } => self.rename(block, name),
            Action::Move { places } => {
                let mut changes = Vec::new();
                for (block, place) in places {
                    check_place(*place)?;
                    changes.push((block.as_str(), Some(*place), None));
                }
                self.mark(&changes)
            }
            Action::Turn { block, degrees } => {
                check_turn(*degrees)?;
                self.mark(&[(block, None, Some(*degrees))])
            }
            Action::Connect { ends } => self.connect(ends),
            Action::Disconnect { connection } => self.disconnect(*connection),
            Action::Detach { end, from } => self.detach(end, from.as_deref()),
            Action::Cut { end } => {
                let wire = self.wire(end)?;
                let mut wiring = Wiring::new(self.sheet);
                wiring.cut(wire).map_err(|refusal| vec![refusal])?;
                let mut view = View::new(self.sheet);
                view.take(&self.ends(wire));
                self.rewired(&wiring, view)
            }
            Action::Set { block, parameter, value, unit } => {
                self.set(block, parameter, value.as_deref(), unit.as_deref())
            }
            Action::Value { parameter, value, unit } => {
                self.value(parameter, value, unit.as_deref())
            }
            Action::Replace { block, component } => self.replace(block, component),
            Action::Copy { blocks, by } => self.copy(blocks, *by),
        }
    }

    /// The position of a block.
    fn block(&self, name: &str) -> Result<usize, Refusals> {
        let blocks = &self.sheet.diagram.blocks;
        let own = |kind| blocks.iter().position(|block| block.kind == kind && block.name == name);
        own(BlockKind::Part)
            .or_else(|| own(BlockKind::Port))
            .map_or_else(|| unknown("block", name), Ok)
    }

    /// The declaration of a part that can be changed.
    fn part(&self, name: &str) -> Result<Declaration<'s>, Refusals> {
        let text = &self.sheet.blocks[self.block(name)?];
        self.unlocked(name, text.locked.as_deref())
    }

    /// The declaration of something, unless there is a reason against a change.
    fn unlocked(&self, name: &str, why: Option<&str>) -> Result<Declaration<'s>, Refusals> {
        let Some(why) = why else { return self.declaration(name) };
        match self.sheet.blocks[self.block(name)?].span {
            Some(span) => Err(vec![self.sheet.refusal(why, span)]),
            None => refuse(why, "change it where it is declared"),
        }
    }

    fn declaration(&self, name: &str) -> Result<Declaration<'s>, Refusals> {
        let found = declarations(self.component).remove(name).and_then(|mut own| own.pop());
        found.map_or_else(|| unknown("block", name), Ok)
    }

    fn end(&self, name: &str) -> Result<End, Refusals> {
        self.sheet.diagram.end(name).map_or_else(|| unknown("port", name), Ok)
    }

    fn wire(&self, end: &str) -> Result<usize, Refusals> {
        let own = self.end(end)?;
        if end == "*" {
            return refuse("there can be several references", "name another end of the wire");
        }
        match self.sheet.wire_of(own) {
            Some(wire) => Ok(wire),
            None => refuse(format!("nothing is connected to `{end}`"), ""),
        }
    }

    /// The names of the ends of a wire.
    fn ends(&self, wire: usize) -> Ends {
        let diagram = &self.sheet.diagram;
        diagram.wires[wire].ends.iter().map(|end| diagram.end_name(*end)).collect()
    }

    /// Changes hints.
    fn mark(&self, changes: &[Mark<'_>]) -> Result<Plan, Refusals> {
        let mut view = View::new(self.sheet);
        let mut edits = Vec::new();
        let mut seen = BTreeSet::new();
        for (name, place, turn) in changes {
            let block = self.block(name)?;
            let text = &self.sheet.blocks[block];
            if !text.movable {
                let why = text.locked.as_deref().unwrap_or("this block has no place of its own");
                return match text.span {
                    Some(span) => Err(vec![self.sheet.refusal(why, span)]),
                    None => refuse(why, "change it where it is declared"),
                };
            }
            if !seen.insert(*name) {
                return refuse(format!("`{name}` cannot go to two places"), "");
            }
            let own = &self.sheet.diagram.blocks[block];
            let (place, turn) = (place.unwrap_or(own.place), turn.unwrap_or(own.turn));
            edits.extend(self.lines.mark(self.declaration(name)?.member, place, turn));
            if let Some(look) = view.blocks.get_mut(*name) {
                (look.1, look.2) = (place, turn);
            }
        }
        Ok(Plan { edits, names: Vec::new(), expected: Expected::View(view) })
    }

    fn no_mechanism(&self) -> Result<(), Refusals> {
        if self.component.mechanism {
            let text = "a mechanism has bodies and joints, but no components and connections";
            return refuse(text, "use the mechanism as a part of a component");
        }
        Ok(())
    }

    /// The space at the beginning of new lines in a section of the component.
    /// `last` is the last item of the section.
    fn indents(&self, last: Option<Span>) -> Indents<'s> {
        let outer = self.lines.indent(self.component.span.start);
        let spans = self.component.sections.iter().map(span_of);
        // Of sections in one line, the indent says nothing.
        let inner =
            spans.map(|span| self.lines.indent(span.start)).find(|own| own.len() > outer.len());
        let section = inner.unwrap_or("    ");
        let step = section.strip_prefix(outer).filter(|step| !step.is_empty()).unwrap_or("    ");
        let item = last.map_or_else(
            || format!("{section}{step}"),
            |last| self.lines.indent(last.start).to_owned(),
        );
        Indents { section, item }
    }

    /// Adds items behind the last one of a section of the component itself, or
    /// in a new section.
    fn insert(&self, word: &str, items: &[String]) -> Edit {
        let sections = self.component.sections.iter();
        // A section without items stays as it is: it may be there for its
        // comments, and removing the items again must not remove it.
        let last = sections.rev().find_map(|section| match section {
            Section::Members(own) if word == "components" => {
                let is_it = own.class == MemberClass::Components;
                own.members.last().filter(|_| is_it).map(|member| member.span)
            }
            Section::Connections(own) if word == "connections" => {
                own.items.last().map(|item| item.span)
            }
            _ => None,
        });
        let Indents { section, item } = self.indents(last);
        if let Some(last) = last {
            return self.lines.insert_after(last.end, &item, items);
        }
        let is_components = |own: &&Section| matches!(own, Section::Members(own) if own.class == MemberClass::Components);
        let sections = &self.component.sections;
        let before = sections.iter().rfind(is_components).or(sections.last()).map(span_of);
        let mut lines = vec![word.to_owned()];
        lines.extend(items.iter().map(|own| format!("{}{own}", &item[section.len()..])));
        lines.push("end".to_owned());
        if let Some(before) = before {
            return self.lines.insert_after(before.end, section, &lines);
        }
        let end = self.lines.last_place_in(self.component.span);
        let text = lines.iter().flat_map(|own| [self.lines.newline, section, own.as_str()]);
        Edit::insert(end, text.collect::<String>())
    }

    /// Removes items, and sections of the component that have no others.
    fn take_out(&self, gone: &[Span]) -> Vec<Edit> {
        let mut edits = Vec::new();
        for (position, section) in self.component.sections.iter().enumerate() {
            let (span, items): (Span, Vec<Span>) = match section {
                Section::Members(own) => (own.span, own.members.iter().map(|m| m.span).collect()),
                Section::Connections(own) => (own.span, own.items.iter().map(|c| c.span).collect()),
                _ => continue,
            };
            let own: Vec<Span> = items.iter().copied().filter(|own| gone.contains(own)).collect();
            if own.is_empty() {
                continue;
            }
            let whole = |own: &Span| Span::new(own.start, self.lines.end_of_item(own.end));
            let wholes: Vec<Span> = own.iter().map(whole).collect();
            // With a comment behind its `end`, too, it stays.
            let section = Span::new(span.start, self.lines.end_of_item(span.end));
            if own.len() == items.len() && !self.lines.has_comments(section, &wholes) {
                edits.push(self.lines.remove(span, position == 0));
            } else {
                edits.extend(own.iter().map(|own| self.lines.remove(*own, false)));
            }
        }
        edits
    }

    /// The shortest name by which the file can use a component.
    fn short(&self, full: &str) -> String {
        let imports = self.sheet.project.listing(self.sheet.name()).map(|own| &own.file.imports);
        let mut found = full.to_owned();
        for import in imports.into_iter().flatten() {
            let path = import.path.text();
            let Some(rest) = full.strip_prefix(&path) else { continue };
            let last = import.alias.as_ref().or(import.path.names.last());
            let short = match (import.wildcard, rest.strip_prefix('.'), last) {
                (true, Some(rest), _) => rest.to_owned(),
                (false, Some(rest), Some(last)) => format!("{}.{rest}", last.text),
                (false, None, Some(last)) if rest.is_empty() => last.text.clone(),
                _ => continue,
            };
            let first = short.split('.').next().unwrap_or_default();
            if short.len() < found.len()
                && !self.sheet.members.contains(first)
                && self.resolved(&short).as_deref() == Some(full)
            {
                found = short;
            }
        }
        found
    }

    /// What a path means in the file.
    fn resolved(&self, path: &str) -> Option<String> {
        let span = Span::default();
        let names = path.split('.').map(|text| Name { text: text.to_owned(), span }).collect();
        self.sheet.project.resolve(self.sheet.name(), &Path { names, span })
    }

    /// All names that a new part must not have.
    fn taken(&self) -> BTreeSet<String> {
        let parse = self.sheet.project.listing(self.sheet.name()).map(|own| own.parse);
        let used = parse.into_iter().flat_map(occurrences).map(|own| own.text.to_owned());
        self.sheet.members.iter().cloned().chain(used).collect()
    }

    fn check_name(name: &str, taken: &BTreeSet<String>) -> Result<(), Refusals> {
        if !is_name(name) {
            let text = format!("`{name}` cannot be a name");
            return refuse(text, "names have letters, digits and `_`, and begin with a letter");
        }
        if taken.contains(name) {
            let text = format!("the name `{name}` is taken in this component");
            return Err(vec![Diagnostic::error("duplicate-name", text)]);
        }
        Ok(())
    }

    /// A free name that begins with another one.
    fn free_name(&self, wanted: &str, taken: &BTreeSet<String>) -> String {
        let base = wanted.trim_end_matches(|c: char| c.is_ascii_digit());
        let base = if base.is_empty() { "part" } else { base };
        let is_free = |name: &String| {
            !taken.contains(name)
                && is_name(name)
                && function(name).is_none()
                && time_operator(name).is_none()
                && self.resolved(name).is_none()
        };
        let numbered = (2_u32..).map(|number| format!("{base}{number}"));
        let mut names = std::iter::once(wanted.to_owned()).chain(numbered);
        names.find(is_free).unwrap_or_default()
    }

    fn add(
        &self,
        component: &str,
        name: Option<&str>,
        (place, turn): (Option<(usize, usize)>, u16),
        parameters: &[(String, String)],
    ) -> Result<Plan, Refusals> {
        self.no_mechanism()?;
        if !is_path(component) {
            return refuse(format!("`{component}` cannot be the name of a component"), "");
        }
        let taken = self.taken();
        let short = component.rsplit('.').next().unwrap_or(component);
        let name = match name {
            Some(name) => {
                Self::check_name(name, &taken)?;
                name.to_owned()
            }
            None => self.free_name(short, &taken),
        };
        let mut values = Vec::with_capacity(parameters.len());
        for (parameter, value) in parameters {
            values.push(argument(parameter, value, None)?);
        }
        let values =
            if values.is_empty() { String::new() } else { format!("({})", values.join(", ")) };
        let hints = hints(place, turn);
        let hints = if hints.is_empty() { hints } else { format!(" % {hints}") };
        let used = self.short(component);
        // The file itself may define what the part would be called.
        let used = if used.split('.').next() == Some(&name) { component } else { &used };
        let item = format!("{name} = {used}{values};{hints}");
        let mut view = View::new(self.sheet);
        view.blocks.insert(name.clone(), (component.to_owned(), place, turn));
        let edits = vec![self.insert("components", &[item])];
        Ok(Plan { edits, names: vec![name], expected: Expected::View(view) })
    }

    fn remove(&self, blocks: &[String]) -> Result<Plan, Refusals> {
        let blocks: BTreeSet<&str> = blocks.iter().map(String::as_str).collect();
        let mut gone = Vec::new();
        for name in &blocks {
            gone.push(self.part(name)?.member.span);
        }
        self.check_uses(&blocks, &gone)?;
        let diagram = &self.sheet.diagram;
        let is_gone = |end: &End| blocks.contains(diagram.blocks[end.block].name.as_str());
        let mut view = View::new(self.sheet);
        view.blocks.retain(|name, _| !blocks.contains(name.as_str()));
        let mut wiring = Wiring::new(self.sheet);
        for (position, wire) in diagram.wires.iter().enumerate() {
            let ends: Vec<&End> = wire.ends.iter().filter(|end| is_gone(end)).collect();
            if ends.is_empty() {
                continue;
            }
            let mut left = self.ends(position);
            view.take(&left);
            for end in &ends {
                let name = diagram.end_name(**end);
                wiring.detach(position, &name).map_err(|refusal| vec![refusal])?;
                left.remove(&name);
            }
            // Without its source, nothing is left of a signal.
            let source = wire.carrier == Carrier::Signal && wire.ends.first().is_some_and(is_gone);
            if !source {
                view.put(left);
            }
        }
        let mut plan = self.rewired(&wiring, view)?;
        // The section of the parts may go as a whole.
        plan.edits.extend(self.take_out(&gone));
        Ok(plan)
    }

    /// Refuses if parts are used elsewhere than in connections.
    fn check_uses(&self, blocks: &BTreeSet<&str>, declared: &[Span]) -> Result<(), Refusals> {
        let Some(listing) = self.sheet.project.listing(self.sheet.name()) else { return Ok(()) };
        let is_in = |own: Span, outer: &Span| outer.start <= own.start && own.end <= outer.end;
        let used = occurrences(listing.parse).into_iter();
        for own in used.filter(|own| blocks.contains(own.text) && !own.other) {
            let connections = &self.sheet.connections;
            if let Some(connection) = connections.iter().find(|one| is_in(own.span, &one.span)) {
                // One under a condition that is not met is in no wire, but it
                // would name a part that is gone.
                if let Some(why) = &connection.locked {
                    return Err(vec![self.sheet.refusal(why, connection.span)]);
                }
            } else if !declared.iter().any(|one| is_in(own.span, one)) {
                let why = format!("`{}` is also used outside of connections", own.text);
                return Err(vec![self.sheet.refusal(&why, own.span)]);
            }
        }
        Ok(())
    }

    /// A plan with changed connections.
    fn rewired(&self, wiring: &Wiring<'_>, view: View) -> Result<Plan, Refusals> {
        let mut refusals = Vec::new();
        let (gone, mut edits) = wiring.finish(&self.lines, &mut refusals);
        if !refusals.is_empty() {
            return Err(refusals);
        }
        edits.extend(self.take_out(&gone));
        Ok(Plan { edits, names: Vec::new(), expected: Expected::View(view) })
    }

    fn rename(&self, block: &str, name: &str) -> Result<Plan, Refusals> {
        self.part(block)?;
        let mut view = View::new(self.sheet);
        if block == name {
            return Ok(Plan {
                edits: Vec::new(),
                names: Vec::new(),
                expected: Expected::View(view),
            });
        }
        Self::check_name(name, &self.taken())?;
        let Some(listing) = self.sheet.project.listing(self.sheet.name()) else {
            return unknown("block", block);
        };
        let mut edits = Vec::new();
        for own in occurrences(listing.parse).into_iter().filter(|own| own.text == block) {
            if own.other {
                let why = format!("`{block}` is also the name of something else");
                return Err(vec![self.sheet.refusal(&why, own.span)]);
            }
            edits.push(Edit::replace(own.span, name));
        }
        if let Some(look) = view.blocks.remove(block) {
            view.blocks.insert(name.to_owned(), look);
        }
        let front = format!("{block}.");
        let renamed = |end: &String| match end.strip_prefix(&front) {
            Some(port) => format!("{name}.{port}"),
            None => end.clone(),
        };
        view.wires = view.wires.iter().map(|wire| wire.iter().map(renamed).collect()).collect();
        view.wires.sort_unstable();
        Ok(Plan { edits, names: vec![name.to_owned()], expected: Expected::View(view) })
    }

    fn connect(&self, names: &[String]) -> Result<Plan, Refusals> {
        self.no_mechanism()?;
        let diagram = &self.sheet.diagram;
        let distinct: BTreeSet<&String> = names.iter().collect();
        let grounded = names.iter().any(|name| name == "*");
        let mut ends = Vec::new();
        for name in names.iter().filter(|name| *name != "*") {
            let end = self.end(name)?;
            let block = &diagram.blocks[end.block];
            ends.push((name, end, block.kind, &block.ports[end.port]));
        }
        if distinct.len() < 2 || distinct.len() < names.len() || ends.is_empty() {
            return refuse("a connection needs at least two different ends", "");
        }
        let (first, .., port) = ends[0];
        for (name, .., other) in &ends[1..] {
            if port.carrier != other.carrier {
                let what = |name: &str, port: &BlockPort| match &port.carrier {
                    Carrier::Domain(domain) => format!("`{name}` with domain `{domain}`"),
                    Carrier::Signal => format!("`{name}`, which is a signal"),
                };
                let text = format!("cannot connect {} to {}", what(first, port), what(name, other));
                return Err(vec![Diagnostic::error("domain-mismatch", text)]);
            }
        }
        let mut view = View::new(self.sheet);
        let mut order: Vec<&str> = names.iter().map(String::as_str).collect();
        let mut wires: BTreeSet<usize> = BTreeSet::new();
        if port.carrier == Carrier::Signal {
            if grounded {
                let text = format!("`{first}` is a signal, which has no reference");
                return Err(vec![Diagnostic::error("domain-mismatch", text)]);
            }
            let source = self.source_of(&ends)?;
            order.sort_by_key(|name| *name != source);
            wires.extend(self.sheet.wire_of(self.end(source)?));
        } else {
            wires.extend(ends.iter().filter_map(|(_, end, ..)| self.sheet.wire_of(*end)));
        }
        let mut joined: Ends = names.iter().cloned().collect();
        for wire in &wires {
            let own = self.ends(*wire);
            if names.iter().all(|name| own.contains(name)) {
                return refuse("these ports are connected already", "");
            }
            view.take(&own);
            joined.extend(own);
        }
        view.put(joined);
        let item = format!("connect({});", order.join(", "));
        let edits = vec![self.insert("connections", &[item])];
        Ok(Plan { edits, names: Vec::new(), expected: Expected::View(view) })
    }

    /// The end that supplies the value of a signal, if all others can take it.
    fn source_of<'n>(
        &self,
        ends: &[(&'n String, End, BlockKind, &BlockPort)],
    ) -> Result<&'n str, Refusals> {
        let mut source = None;
        for (name, end, kind, port) in ends {
            if port.role == Role::Inner {
                let text = format!("`{name}` is a value inside of a part and not a port");
                return refuse(text, "");
            }
            if supplies(*kind, port) {
                if let Some(other) = source.replace(name.as_str()) {
                    let text = format!("`{other}` and `{name}` both supply a value");
                    return refuse(text, "connect an output to inputs");
                }
            } else if let Some(wire) = self.sheet.wire_of(*end) {
                let first = self.sheet.diagram.wires[wire].ends[0];
                let first = self.sheet.diagram.end_name(first);
                // More ends may be added to a wire that is there.
                if !ends.iter().any(|(name, ..)| **name == first) {
                    let text = format!("`{name}` has its value from `{first}` already");
                    return refuse(text, "remove that connection first");
                }
            }
        }
        let own = |(name, _, kind, _): &&(&String, End, BlockKind, &BlockPort)| {
            *kind == BlockKind::Port && Some(name.as_str()) != source
        };
        match source {
            Some(source) if !source.contains('.') && ends.iter().any(|end| own(&end)) => {
                let text = format!("`{source}` would go through the component without a part");
                refuse(text, "write an equation for it")
            }
            Some(source) => Ok(source),
            None => refuse("none of these ports supplies a value", "connect an output to inputs"),
        }
    }

    fn disconnect(&self, connection: usize) -> Result<Plan, Refusals> {
        let Some(own) = self.sheet.connections.get(connection) else {
            let count = self.sheet.connections.len();
            return refuse(format!("the text has {count} connections, and no {connection}"), "");
        };
        let mut wiring = Wiring::new(self.sheet);
        wiring.drop_all(connection).map_err(|refusal| vec![refusal])?;
        let [wire] = own.wires[..] else {
            let why = "this connection is a part of several wires";
            return Err(vec![self.sheet.refusal(why, own.span)]);
        };
        let ends = self.ends(wire);
        let mut view = View::new(self.sheet);
        view.take(&ends);
        let plan = self.rewired(&wiring, view.clone())?;
        // What else holds the wire together shows in the new diagram.
        Ok(Plan { expected: Expected::Split(view, ends), ..plan })
    }

    fn detach(&self, end: &str, from: Option<&str>) -> Result<Plan, Refusals> {
        let wire = self.wire(from.unwrap_or(end))?;
        let mut left = self.ends(wire);
        if !left.contains(end) {
            return refuse(format!("`{end}` is not connected to `{}`", from.unwrap_or(end)), "");
        }
        let mut view = View::new(self.sheet);
        view.take(&left);
        left.remove(end);
        let own = &self.sheet.diagram.wires[wire];
        let source = own.ends.first().is_some_and(|own| self.sheet.diagram.end_name(*own) == end);
        if !(own.carrier == Carrier::Signal && source) {
            view.put(left);
        }
        let mut wiring = Wiring::new(self.sheet);
        wiring.detach(wire, end).map_err(|refusal| vec![refusal])?;
        self.rewired(&wiring, view)
    }

    fn set(
        &self,
        block: &str,
        parameter: &str,
        value: Option<&str>,
        unit: Option<&str>,
    ) -> Result<Plan, Refusals> {
        let text = &self.sheet.blocks[self.block(block)?];
        let own = self.unlocked(block, text.fixed.as_deref())?;
        let Some(declared) = &own.member.value else { return unknown("block", block) };
        let (component, arguments) = called(declared);
        let given = arguments.unwrap_or_default();
        let name = |position: usize| argument_name(text.word.as_ref(), position, &given[position]);
        let known = (0..given.len()).find(|own| name(*own).as_deref() == Some(parameter));
        if value.is_none() && known.is_some_and(|own| given[own].name.is_none()) {
            let why = format!("`{parameter}` has its value by its place, so it cannot be left out");
            return Err(vec![self.sheet.refusal(&why, own.member.span)]);
        }
        let view = View::new(self.sheet);
        let edit = match (value, known) {
            (None, None) => None,
            (None, Some(_)) if given.len() == 1 => {
                Some(Edit::delete(component.span.end, declared.span.end))
            }
            (None, Some(0)) => Some(Edit::delete(given[0].span.start, given[1].span.start)),
            (None, Some(known)) => {
                Some(Edit::delete(given[known - 1].span.end, given[known].span.end))
            }
            (Some(value), known) => {
                let new = argument(parameter, value, unit)?;
                Some(match (known, given.last()) {
                    (Some(known), _) => {
                        let value = new[parameter.len() + 3..].to_owned();
                        Edit::replace(given[known].value.span, value)
                    }
                    (None, Some(last)) => Edit::insert(last.span.end, format!(", {new}")),
                    (None, None) => {
                        let rest = Span::new(component.span.end, declared.span.end);
                        Edit::replace(rest, format!("({new})"))
                    }
                })
            }
        };
        if let Some(edit) = &edit
            && self.lines.has_comments(Span::new(edit.start, edit.end), &[])
        {
            let why = "there are comments within these values";
            return Err(vec![self.sheet.refusal(why, own.member.span)]);
        }
        let edits = edit.into_iter().collect();
        Ok(Plan { edits, names: Vec::new(), expected: Expected::View(view) })
    }

    /// Gives a parameter of the component itself another value.
    fn value(&self, name: &str, value: &str, unit: Option<&str>) -> Result<Plan, Refusals> {
        let sections = self.component.sections.iter().filter_map(|section| match section {
            Section::Members(own) if own.class == MemberClass::Parameters => Some(&own.members),
            _ => None,
        });
        let is_it = |own: &&Member| matches!(&own.target, Target::Name(own) if own.text == name);
        let Some(member) = sections.flatten().find(is_it) else {
            let text = format!("this text does not declare a parameter `{name}` for every case");
            return refuse(text, "it can belong to a condition or to what this one extends");
        };
        let Some(old) = &member.value else { return unknown("parameter", name) };
        if self.lines.has_comments(old.span, &[]) {
            let why = "there are comments within this value";
            return Err(vec![self.sheet.refusal(why, member.span)]);
        }
        let new = argument(name, value, unit)?[name.len() + 3..].to_owned();
        let edits = vec![Edit::replace(old.span, new)];
        let expected = Expected::View(View::new(self.sheet));
        Ok(Plan { edits, names: Vec::new(), expected })
    }

    /// Makes a part one of another component.
    fn replace(&self, block: &str, component: &str) -> Result<Plan, Refusals> {
        self.part(block)?;
        if !is_path(component) {
            return refuse(format!("`{component}` cannot be the name of a component"), "");
        }
        let Some(old) = self.sheet.blocks[self.block(block)?].component else {
            return unknown("block", block);
        };
        let short = self.short(component);
        let first = short.split('.').next().unwrap_or_default();
        if self.sheet.members.contains(first) {
            let text = format!("`{first}` is also the name of something in this component");
            return Err(vec![Diagnostic::error("duplicate-name", text)]);
        }
        let mut view = View::new(self.sheet);
        if let Some(look) = view.blocks.get_mut(block) {
            component.clone_into(&mut look.0);
        }
        let edits = vec![Edit::replace(old, short)];
        Ok(Plan { edits, names: Vec::new(), expected: Expected::View(view) })
    }

    fn copy(&self, blocks: &[String], by: (i32, i32)) -> Result<Plan, Refusals> {
        let mut taken = self.taken();
        let mut view = View::new(self.sheet);
        let mut names: BTreeMap<&str, String> = BTreeMap::new();
        let (mut items, mut made) = (Vec::new(), Vec::new());
        // In the order of the text, whatever the order of the choice.
        let mut parts = Vec::new();
        for name in blocks {
            parts.push((self.part(name)?.member.span.start, name.as_str()));
        }
        parts.sort_unstable();
        parts.dedup();
        for (_, name) in parts {
            let member = self.part(name)?.member;
            let own = &self.sheet.diagram.blocks[self.block(name)?];
            let new = self.free_name(name, &taken);
            taken.insert(new.clone());
            let shifted =
                |at: usize, by: i32| i32::try_from(at).ok()?.checked_add(by)?.try_into().ok();
            let place = match own.place {
                None => None,
                Some((column, row)) => {
                    let Some(place) = shifted(column, by.0).zip(shifted(row, by.1)) else {
                        return refuse(
                            format!("there is no room for a copy of `{name}` there"),
                            "",
                        );
                    };
                    Some(place)
                }
            };
            check_place(place)?;
            let value = member.value.as_ref().map_or("", |value| self.slice(value.span));
            let comment = member.comment.as_ref().map_or("", |own| self.slice(own.span));
            let comment = &comment[..Marks::new(comment).end];
            let hints = hints(place, own.turn);
            let comment = match (comment.trim_matches('%').trim().is_empty(), hints.is_empty()) {
                (true, true) => String::new(),
                (true, false) => format!(" % {hints}"),
                (false, true) => format!(" {comment}"),
                (false, false) => format!(" {comment} {hints}"),
            };
            items.push(format!("{new} = {value};{comment}"));
            view.blocks.insert(new.clone(), (own.component.clone(), place, own.turn));
            made.push(new.clone());
            names.insert(name, new);
        }
        if items.is_empty() {
            return refuse("nothing was chosen to copy", "");
        }
        let connections = self.copied(&names, &mut view);
        let mut edits = vec![self.insert("components", &items)];
        if !connections.is_empty() {
            edits.push(self.insert("connections", &connections));
        }
        Ok(Plan { edits, names: made, expected: Expected::View(view) })
    }

    fn slice(&self, span: Span) -> &'s str {
        self.text.get(span.start..span.end).unwrap_or_default()
    }

    /// The connections among copies of parts, which are added to the view.
    fn copied(&self, names: &BTreeMap<&str, String>, view: &mut View) -> Vec<String> {
        let diagram = &self.sheet.diagram;
        let mut found = Vec::new();
        for (position, wire) in diagram.wires.iter().enumerate() {
            // What an equation does is not copied.
            let written = self.sheet.connections.iter().any(|own| own.wires.contains(&position));
            let new = |end: &End| {
                let block = &diagram.blocks[end.block];
                let name =
                    names.get(block.name.as_str()).filter(|_| block.kind == BlockKind::Part)?;
                Some(format!("{name}.{}", block.ports[end.port].name))
            };
            let kind = |end: &&End| diagram.blocks[end.block].kind != BlockKind::Reference;
            let all = wire.ends.iter().filter(kind).count();
            let mut ends: Vec<String> = wire.ends.iter().filter_map(new).collect();
            if all < wire.ends.len() && all == ends.len() {
                // A wire that is copied as a whole keeps its reference.
                ends.push("*".to_owned());
            }
            let sourceless = wire.carrier == Carrier::Signal
                && wire.ends.first().is_none_or(|first| new(first).is_none());
            if ends.len() < 2 || sourceless || !written {
                continue;
            }
            found.push(format!("connect({});", ends.join(", ")));
            view.put(ends.into_iter().collect());
        }
        found
    }
}

/// `name = value` in a declaration, with the unit if there is one.
fn argument(name: &str, value: &str, unit: Option<&str>) -> Result<String, Refusals> {
    let value = value.trim();
    let value = match unit.map(str::trim).filter(|unit| !unit.is_empty()) {
        Some(unit) => format!("{{{value}, '{}'}}", unit.replace('\'', "''")),
        None => value.to_owned(),
    };
    if !is_path(name) {
        return unknown("parameter", name);
    }
    if !is_value(&value) {
        return refuse(
            format!("`{value}` is not a value"),
            "write it as in the text, such as `{10, 'Ohm'}`",
        );
    }
    Ok(format!("{name} = {value}"))
}

/// Where a section of a component is.
fn span_of(section: &Section) -> Span {
    match section {
        Section::Members(own) => own.span,
        Section::Mechanism(own) => own.span,
        Section::Branches(own) => own.span,
        Section::Connections(own) => own.span,
        Section::Equations(own) => own.span,
        Section::Events(own) => own.span,
        Section::ModeCharts(own) => own.span,
        Section::Faults(own) => own.span,
        Section::Annotations(own) => own.span,
        Section::If(own) => own.span,
        Section::For(own) => own.span,
        Section::Function(own) => own.span,
    }
}
