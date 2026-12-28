//! What differs between two versions of a component.
//!
//! Parts and connections are compared by their names, not by lines of text, and
//! everything else by what it says. So spaces, comments and the order of
//! declarations make no difference, but the hints `at` and `turn` do.

mod draw;
mod items;
mod matching;
mod report;

use std::collections::{BTreeMap, BTreeSet};

use rustscape_ir::Diagnostic;
use serde::Serialize;

use crate::hints::stem;
use crate::picture::{Block, BlockKind};
use crate::sheet::Sheet;
use draw::Drawing;
use items::{Item, Reading, Renames, items, uses};
use matching::{NetMatch, Side, nets, renames};
use report::carried;

/// What happened to a part or a connection.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize)]
#[serde(rename_all = "lowercase")]
#[non_exhaustive]
pub enum ChangeKind {
    /// Only the new version has it.
    New,
    /// Only the old version has it.
    Removed,
    /// It has another component, other values or other ends.
    Changed,
    /// It has another name, and everything else is equal.
    Renamed,
    /// A comment places or turns it in another way, which changes only the
    /// picture.
    Moved,
}

/// A text of one version.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[non_exhaustive]
pub struct Written {
    /// The text in one line, without comments, and with the condition or loop
    /// before it that it depends on.
    pub text: String,
    /// Its first line in the file, counted from one.
    pub line: u32,
}

/// A value that differs.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[non_exhaustive]
pub struct ValueDifference {
    /// The parameter, or `value` for what a port declares.
    pub name: String,
    /// The old value as it is written, or nothing if it was not set.
    pub old: Option<String>,
    /// The new value.
    pub new: Option<String>,
}

/// Where a comment puts a part in the picture.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[non_exhaustive]
pub struct Position {
    /// The column and row, if a comment asks for them.
    pub place: Option<(usize, usize)>,
    /// The degrees by which it is turned clockwise.
    pub turn: u16,
}

/// A part, or a connection point of the component, that differs.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[non_exhaustive]
pub struct PartDifference {
    /// Its name, in the new version if it is there.
    pub name: String,
    /// The name in the old version if it was renamed.
    pub old_name: Option<String>,
    /// What it is.
    pub kind: BlockKind,
    /// What happened to it, at least one thing.
    pub changes: Vec<ChangeKind>,
    /// The full name of its component; empty for a connection point.
    pub component: String,
    /// The component in the old version if it was another one.
    pub old_component: Option<String>,
    /// The values that differ, for a part that both versions have.
    pub values: Vec<ValueDifference>,
    /// Whether the definition of its component differs, which the parts of a
    /// project can have.
    pub definition: bool,
    /// Its old place if it was moved.
    pub old_position: Option<Position>,
    /// Its new place if it was moved.
    pub new_position: Option<Position>,
    /// The line in the old file.
    pub old_line: Option<u32>,
    /// The line in the new file.
    pub new_line: Option<u32>,
}

/// A connection that differs. All ends that are joined count as one, however
/// many `connect` there are.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[non_exhaustive]
pub struct ConnectionDifference {
    /// Whether it is new, removed or changed.
    pub change: ChangeKind,
    /// The domain, or `signal`.
    pub carrier: String,
    /// The ends in both versions, such as `coil.p`, with their new names.
    pub ends: Vec<String>,
    /// The ends that only the new version has.
    pub added: Vec<String>,
    /// The ends that only the old version has.
    pub removed: Vec<String>,
    /// The lines in the old file that connect the removed ends.
    pub old_lines: Vec<u32>,
    /// The lines in the new file that connect the added ends.
    pub new_lines: Vec<u32>,
}

/// Something else that differs, such as a parameter or an equation.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[non_exhaustive]
pub struct OtherDifference {
    /// The section, such as `parameters` or `equations`.
    pub section: String,
    /// What it declares, if it has a name.
    pub name: Option<String>,
    /// What the old version says.
    pub old: Option<Written>,
    /// What the new version says.
    pub new: Option<Written>,
}

/// What two versions of a component have in common and what not.
#[derive(Debug, Clone, Serialize)]
#[non_exhaustive]
pub struct Comparison {
    /// The full name of the component in the old version, if it is there.
    pub old: Option<String>,
    /// The full name in the new version, if it is there.
    pub new: Option<String>,
    /// Parts and connection points, in the order of the new version, then those
    /// that were removed.
    pub parts: Vec<PartDifference>,
    /// Connections in the same order.
    pub connections: Vec<ConnectionDifference>,
    /// Everything else, by section.
    pub others: Vec<OtherDifference>,
    /// Definitions of the project that the component uses, directly or not, and
    /// that say something else.
    pub definitions: Vec<String>,
    /// Definitions in other languages that it uses and that were not compared.
    pub unread: Vec<String>,
    #[serde(skip)]
    drawing: Drawing,
}

/// The sections whose members are blocks of the picture.
const DRAWN: [&str; 8] =
    ["components", "nodes", "inputs", "outputs", "bodies", "joints", "constraints", "contacts"];

/// Whether a section declares connection points.
fn is_point(section: &str) -> bool {
    matches!(section, "nodes" | "inputs" | "outputs")
}

/// One version with what its text says.
struct Version<'s> {
    sheet: &'s Sheet,
    reading: Reading<'s>,
    items: Vec<Item>,
}

impl<'s> Version<'s> {
    fn new(sheet: &'s Sheet, renames: &Renames) -> Result<Self, Vec<Diagnostic>> {
        let (listing, component) = sheet.source()?;
        let reading = Reading::new(listing, renames);
        let items = items(&reading, component, renames);
        Ok(Self { sheet, reading, items })
    }

    /// The declaration of a connection point.
    fn port(&self, name: &str) -> Option<&Item> {
        let is_port = |own: &&Item| is_point(own.section);
        self.items.iter().filter(is_port).find(|own| own.name.as_deref() == Some(name))
    }

    fn line(&self, block: usize) -> Option<u32> {
        self.sheet.blocks[block].span.map(|span| self.reading.line(span))
    }

    /// The lines of the connections that touch some ends.
    fn lines(&self, wire: usize, ends: &BTreeSet<&str>, renames: &Renames) -> Vec<u32> {
        let own = self.sheet.connections.iter().filter(|own| own.wires.contains(&wire));
        let touches = own.filter(|own| {
            own.ends.iter().flat_map(|own| &own.ends).any(|end| {
                ends.contains(matching::end_name(&self.sheet.diagram, *end, renames).as_str())
            })
        });
        let lines: BTreeSet<u32> = touches.map(|own| self.reading.line(own.span)).collect();
        lines.into_iter().collect()
    }
}

/// The values of a block that differ.
fn values(old: &Version<'_>, new: &Version<'_>, a: usize, b: usize) -> Vec<ValueDifference> {
    let mut found = Vec::new();
    let block = &new.sheet.diagram.blocks[b];
    if block.kind == BlockKind::Port {
        let old_name = &old.sheet.diagram.blocks[a].name;
        // The items of the old version already have the new names.
        let pair = old.port(&block.name).or_else(|| old.port(old_name)).zip(new.port(&block.name));
        if let Some((a, b)) = pair.filter(|(a, b)| a.meaning != b.meaning) {
            let shown = |own: &Item| Some(own.written.text.clone());
            found.push(ValueDifference { name: "value".into(), old: shown(a), new: shown(b) });
        }
        return found;
    }
    let (before, after) = (&old.sheet.blocks[a].settings, &new.sheet.blocks[b].settings);
    let names = after.iter().chain(before).map(|own| &own.name);
    let mut seen = BTreeSet::new();
    for name in names.filter(|name| seen.insert(*name)) {
        let own = |version: &Version<'_>, list: &[crate::sheet::Setting]| {
            let own = list.iter().find(|own| own.name == *name)?;
            Some((version.reading.meaning(own.value_span), version.reading.shown(own.value_span)))
        };
        let (a, b) = (own(old, before), own(new, after));
        if a.as_ref().map(|own| &own.0) != b.as_ref().map(|own| &own.0) {
            let (old, new) = (a.map(|own| own.1), b.map(|own| own.1));
            found.push(ValueDifference { name: name.clone(), old, new });
        }
    }
    found
}

fn position(block: &Block) -> Position {
    Position { place: block.place, turn: block.turn }
}

/// A part that only one version has.
fn alone(version: &Version<'_>, block: usize, change: ChangeKind) -> PartDifference {
    let own = &version.sheet.diagram.blocks[block];
    let line = version.line(block);
    let is_new = change == ChangeKind::New;
    PartDifference {
        name: own.name.clone(),
        old_name: None,
        kind: own.kind,
        changes: vec![change],
        component: own.component.clone(),
        old_component: None,
        values: Vec::new(),
        definition: false,
        old_position: None,
        new_position: None,
        old_line: line.filter(|_| !is_new),
        new_line: line.filter(|_| is_new),
    }
}

/// Compares a part that both versions have. `differs` says which definitions
/// are not what they were.
fn both(
    old: &Version<'_>,
    new: &Version<'_>,
    (a, b): (usize, usize),
    differs: impl Fn(&str) -> bool,
) -> Option<PartDifference> {
    let (before, after) = (&old.sheet.diagram.blocks[a], &new.sheet.diagram.blocks[b]);
    let values = values(old, new, a, b);
    let old_component = (before.component != after.component).then(|| before.component.clone());
    let old_name = (before.name != after.name).then(|| before.name.clone());
    let definition = old_component.is_none() && differs(&after.component);
    let moved = position(before) != position(after);
    let mut changes = Vec::new();
    if old_component.is_some() || definition || !values.is_empty() {
        changes.push(ChangeKind::Changed);
    }
    if old_name.is_some() {
        changes.push(ChangeKind::Renamed);
    }
    if moved {
        changes.push(ChangeKind::Moved);
    }
    (!changes.is_empty()).then(|| PartDifference {
        name: after.name.clone(),
        old_name,
        kind: after.kind,
        changes,
        component: after.component.clone(),
        old_component,
        values,
        definition,
        old_position: moved.then(|| position(before)),
        new_position: moved.then(|| position(after)),
        old_line: old.line(a),
        new_line: new.line(b),
    })
}

/// Compares what is not in the picture.
fn others(
    old: &[Item],
    new: &[Item],
    parts: &[PartDifference],
    has_text: impl Fn(&Item, bool) -> bool,
) -> Vec<OtherDifference> {
    type Key<'i> = (&'static str, Option<&'i str>);
    let mut order: Vec<Key<'_>> = Vec::new();
    let mut found: BTreeMap<Key<'_>, [Vec<&Item>; 2]> = BTreeMap::new();
    for (side, list) in [(1, new), (0, old)] {
        for item in list.iter().filter(|item| has_text(item, side == 0)) {
            let key = (item.section, item.name.as_deref());
            let entry = found.entry(key).or_insert_with(|| {
                order.push(key);
                [Vec::new(), Vec::new()]
            });
            entry[side].push(item);
        }
    }
    // The parts whose difference is told already.
    let told = |name: &str| {
        parts.iter().any(|part| {
            let first = stem(&part.name).split('.').next();
            first == Some(name) && part.changes.iter().any(|own| *own != ChangeKind::Moved)
        })
    };
    let mut differences = Vec::new();
    for key in order {
        let (section, name) = key;
        let [mut before, mut after] = found.remove(&key).unwrap_or_default();
        // What both have, however often, is equal.
        before.retain(|own| {
            let same = after.iter().position(|other| other.meaning == own.meaning);
            same.map(|position| after.remove(position)).is_none()
        });
        // The picture has one declaration of a part, without its condition. What it
        // says of a connection point is all of it.
        let is_whole = match (&before[..], &after[..]) {
            ([old], [new]) => old.context == new.context || is_point(section),
            ([_], []) | ([], [_]) => true,
            _ => false,
        };
        if is_whole && DRAWN.contains(&section) && name.is_some_and(told) {
            continue;
        }
        let written = |own: &&Item| Some(own.written.clone());
        let mut add = |old: Option<&&Item>, new: Option<&&Item>| {
            differences.push(OtherDifference {
                section: section.to_owned(),
                name: name.map(ToOwned::to_owned),
                old: old.and_then(written),
                new: new.and_then(written),
            });
        };
        if let ([old], [new]) = (&before[..], &after[..]) {
            add(Some(old), Some(new));
            continue;
        }
        for own in &before {
            add(Some(own), None);
        }
        for own in &after {
            add(None, Some(own));
        }
    }
    differences
}

/// Whether the wires of the picture do not say everything about a connection.
fn beyond_wires(sheet: Option<&Sheet>, item: &Item) -> bool {
    if item.section != "connections" {
        return true;
    }
    let own = sheet.and_then(|own| own.connections.iter().find(|own| own.span == item.span));
    let open = |own: &crate::sheet::ConnectionText| {
        own.ends.iter().any(|end| end.ends.is_empty() && end.name.as_deref() != Some("*"))
    };
    item.nested || own.is_none_or(open)
}

/// Definitions that both versions use: those that differ, and those that cannot
/// be compared.
fn definitions(old: &Sheet, new: &Sheet) -> (BTreeSet<String>, Vec<String>) {
    let (mut differing, mut unread) = (BTreeSet::new(), Vec::new());
    let before = uses(&old.project, old.name());
    for name in uses(&new.project, new.name()).intersection(&before) {
        let (Some(a), Some(b)) = (old.project.listing(name), new.project.listing(name)) else {
            unread.push(name.clone());
            continue;
        };
        let none = Renames::new();
        if Reading::new(a, &none).whole() != Reading::new(b, &none).whole() {
            differing.insert(name.clone());
        }
    }
    (differing, unread)
}

impl Comparison {
    /// Compares two versions of a component. One of them can be missing; then
    /// everything of the other one is new or removed.
    ///
    /// ```
    /// use std::sync::Arc;
    ///
    /// use rustscape_diagram::{ChangeKind, Comparison, Sheet};
    /// use rustscape_lang::model::Project;
    ///
    /// let text = "component lamp\n components\n  \
    ///             wire = foundation.electrical.elements.resistor(R = {10, 'Ohm'});\n end\nend\n";
    /// let sheet = |text: &str| {
    ///     Sheet::new(&Arc::new(Project::new().source("lamp.scape", text)), "lamp").unwrap()
    /// };
    /// let (old, new) = (sheet(text), sheet(&text.replace("10", "20")));
    /// let found = Comparison::new(Some(&old), Some(&new)).unwrap();
    /// let [wire] = &found.parts[..] else { panic!("one part differs") };
    /// assert_eq!((&*wire.name, &wire.changes[..]), ("wire", &[ChangeKind::Changed][..]));
    /// assert_eq!(wire.values[0].old.as_deref(), Some("{10, 'Ohm'}"));
    /// assert!(Comparison::new(Some(&old), Some(&old)).unwrap().is_same());
    /// ```
    ///
    /// # Errors
    ///
    /// Fails if a component is not written in Scape.
    pub fn new(old: Option<&Sheet>, new: Option<&Sheet>) -> Result<Self, Vec<Diagnostic>> {
        let renames = old.zip(new).map_or_default(|(old, new)| renames(old, new));
        let before = old.map(|sheet| Version::new(sheet, &renames)).transpose()?;
        let after = new.map(|sheet| Version::new(sheet, &Renames::new())).transpose()?;
        let (differing, unread) = old.zip(new).map_or_default(|(old, new)| definitions(old, new));

        let old_side = Side::new(old.map(|own| &own.diagram), &renames);
        let new_side = Side::new(new.map(|own| &own.diagram), &Renames::new());
        let differs = |component: &str| {
            differing.contains(component)
                || !differing.is_empty()
                    && new.is_some_and(|new| !uses(&new.project, component).is_disjoint(&differing))
        };
        let mut parts = Vec::new();
        for (name, block) in &new_side.blocks {
            let partner = old_side.blocks.iter().find(|(other, _)| other == name);
            parts.extend(match (&before, &after, partner) {
                (Some(old), Some(new), Some((_, a))) => both(old, new, (*a, *block), differs),
                (_, Some(new), _) => Some(alone(new, *block, ChangeKind::New)),
                _ => None,
            });
        }
        for (name, block) in &old_side.blocks {
            if let Some(old) = &before
                && !new_side.blocks.iter().any(|(other, _)| other == name)
            {
                parts.push(alone(old, *block, ChangeKind::Removed));
            }
        }

        let nets = nets(&old_side, &new_side);
        let none = Renames::new();
        let mut connections = Vec::new();
        for net in nets.iter().filter(|net| net.change().is_some()) {
            let NetMatch { old: a, new: b, kept, added, removed, carrier } = net;
            let lines =
                |version: &Option<Version<'_>>, wire: &Option<usize>, ends: &[String], names| {
                    let ends = ends.iter().map(String::as_str).collect();
                    let own = version.as_ref().zip(*wire);
                    own.map_or_default(|(own, wire)| own.lines(wire, &ends, names))
                };
            connections.push(ConnectionDifference {
                change: net.change().unwrap_or(ChangeKind::Changed),
                carrier: carried(carrier),
                ends: kept.clone(),
                added: added.clone(),
                removed: removed.clone(),
                old_lines: lines(&before, a, removed, &renames),
                new_lines: lines(&after, b, added, &none),
            });
        }

        let texts = |version: &Option<Version<'_>>| {
            version.as_ref().map_or_default(|own| own.items.clone())
        };
        let has_text =
            |item: &Item, is_old: bool| beyond_wires(if is_old { old } else { new }, item);
        let others = others(&texts(&before), &texts(&after), &parts, has_text);
        let drawing = Drawing::new(&old_side, &new_side, &nets, &parts);
        let name = |sheet: Option<&Sheet>| sheet.map(|own| own.name().to_owned());
        Ok(Self {
            old: name(old),
            new: name(new),
            parts,
            connections,
            others,
            definitions: differing.into_iter().collect(),
            unread,
            drawing,
        })
    }

    /// Whether both versions are the same model. Parts can still stand at
    /// other places in the picture.
    #[must_use]
    pub fn is_same(&self) -> bool {
        self.old.is_some()
            && self.new.is_some()
            && self.parts.iter().all(|part| part.changes == [ChangeKind::Moved])
            && self.connections.is_empty()
            && self.others.is_empty()
            && self.definitions.is_empty()
    }

    /// The number of parts, connections and other things that differ.
    #[must_use]
    pub fn count(&self) -> usize {
        self.parts.len() + self.connections.len() + self.others.len()
    }

    /// The name for people: that of the new version, if there is one.
    fn name(&self) -> &str {
        self.new.as_deref().or(self.old.as_deref()).unwrap_or_default()
    }
}
