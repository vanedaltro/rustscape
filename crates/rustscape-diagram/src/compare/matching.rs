//! Which parts and connections of two versions belong together.

use std::collections::{BTreeMap, BTreeSet};

use super::ChangeKind;
use super::items::{Reading, Renames};
use crate::picture::{BlockKind, Carrier, Diagram, End};
use crate::sheet::Sheet;

/// The full name of an end, with the new name of a renamed part.
pub fn end_name(diagram: &Diagram, end: End, renames: &Renames) -> String {
    let block = &diagram.blocks[end.block];
    let name = renames.get(&block.name).unwrap_or(&block.name);
    match block.kind {
        BlockKind::Part => format!("{name}.{}", block.ports[end.port].name),
        BlockKind::Port => name.clone(),
        BlockKind::Reference => "*".to_owned(),
    }
}

/// The blocks and wires of one version by name.
pub struct Side<'d> {
    pub diagram: Option<&'d Diagram>,
    /// Parts and connection points with their new names, without references.
    pub blocks: Vec<(String, usize)>,
    /// The ends of each wire.
    pub wires: Vec<Vec<(String, End)>>,
}

impl<'d> Side<'d> {
    pub fn new(diagram: Option<&'d Diagram>, renames: &Renames) -> Self {
        let blocks = diagram.iter().flat_map(|own| own.blocks.iter().enumerate());
        let blocks = blocks.filter(|(_, own)| own.kind != BlockKind::Reference);
        let name = |name: &String| renames.get(name).unwrap_or(name).clone();
        let blocks = blocks.map(|(position, own)| (name(&own.name), position)).collect();
        let wires = diagram.iter().flat_map(|own| {
            own.wires.iter().map(|wire| {
                let ends = wire.ends.iter();
                ends.map(|end| (end_name(own, *end, renames), *end)).collect()
            })
        });
        Self { diagram, blocks, wires: wires.collect() }
    }

    fn carrier(&self, wire: usize) -> Option<&'d Carrier> {
        self.diagram.map(|own| &own.wires[wire].carrier)
    }
}

/// A wire of one version with that of the other one.
#[derive(Debug, Clone)]
pub struct NetMatch {
    pub old: Option<usize>,
    pub new: Option<usize>,
    pub kept: Vec<String>,
    pub added: Vec<String>,
    pub removed: Vec<String>,
    pub carrier: Carrier,
}

impl NetMatch {
    pub fn change(&self) -> Option<ChangeKind> {
        match (self.old, self.new) {
            (None, _) => Some(ChangeKind::New),
            (_, None) => Some(ChangeKind::Removed),
            _ if self.added.is_empty() && self.removed.is_empty() => None,
            _ => Some(ChangeKind::Changed),
        }
    }
}

/// Finds the wires that belong together: those that share the most ends.
pub fn nets(old: &Side<'_>, new: &Side<'_>) -> Vec<NetMatch> {
    let mut places: BTreeMap<&str, Vec<usize>> = BTreeMap::new();
    for (wire, ends) in old.wires.iter().enumerate() {
        for (name, _) in ends.iter().filter(|(name, _)| name != "*") {
            places.entry(name).or_default().push(wire);
        }
    }
    let mut shared: BTreeMap<(usize, usize), usize> = BTreeMap::new();
    for (wire, ends) in new.wires.iter().enumerate() {
        for (name, _) in ends {
            for other in places.get(name.as_str()).into_iter().flatten() {
                if old.carrier(*other) == new.carrier(wire) {
                    *shared.entry((wire, *other)).or_default() += 1;
                }
            }
        }
    }
    let mut pairs: Vec<((usize, usize), usize)> = shared.into_iter().collect();
    pairs.sort_by_key(|(pair, count)| (std::cmp::Reverse(*count), *pair));
    let mut partner: BTreeMap<usize, usize> = BTreeMap::new();
    let mut taken = BTreeSet::new();
    for ((wire, other), _) in pairs {
        if !partner.contains_key(&wire) && taken.insert(other) {
            partner.insert(wire, other);
        }
    }
    let names = |ends: &[(String, End)]| -> Vec<String> {
        let mut seen = BTreeSet::new();
        ends.iter().map(|own| own.0.clone()).filter(|name| seen.insert(name.clone())).collect()
    };
    let mut found = Vec::new();
    for (wire, ends) in new.wires.iter().enumerate() {
        let other = partner.get(&wire).copied();
        let before = other.map_or_default(|other| names(&old.wires[other]));
        let after = names(ends);
        found.push(NetMatch {
            old: other,
            new: Some(wire),
            kept: after.iter().filter(|name| before.contains(name)).cloned().collect(),
            added: after.iter().filter(|name| !before.contains(name)).cloned().collect(),
            removed: before.into_iter().filter(|name| !after.contains(name)).collect(),
            carrier: new.carrier(wire).cloned().unwrap_or(Carrier::Signal),
        });
    }
    for (wire, ends) in old.wires.iter().enumerate().filter(|(wire, _)| !taken.contains(wire)) {
        found.push(NetMatch {
            old: Some(wire),
            new: None,
            kept: Vec::new(),
            added: Vec::new(),
            removed: names(ends),
            carrier: old.carrier(wire).cloned().unwrap_or(Carrier::Signal),
        });
    }
    found
}

/// Parts that differ only by their names: removed and new ones that agree in
/// everything else, with nothing else that agrees with them.
pub fn renames(old: &Sheet, new: &Sheet) -> Renames {
    let none = Renames::new();
    let missing = |sheet: &Sheet, other: &Sheet| -> Vec<usize> {
        let names: BTreeSet<&str> =
            other.diagram.blocks.iter().map(|block| block.name.as_str()).collect();
        let blocks = sheet.diagram.blocks.iter().enumerate();
        blocks
            .filter(|(position, own)| {
                own.kind != BlockKind::Reference
                    && !names.contains(own.name.as_str())
                    // One element of an array has no name of its own.
                    && sheet.blocks[*position].name.is_some()
                    && !own.name.contains(['(', '.'])
            })
            .map(|(position, _)| position)
            .collect()
    };
    let (gone, come) = (missing(old, new), missing(new, old));
    if gone.is_empty() || come.is_empty() {
        return none;
    }
    let (before, after) = (describe(old, &gone), describe(new, &come));
    let mut found = Renames::new();
    for (description, names) in &before {
        if let ([name], Some([other])) = (&names[..], after.get(description).map(|own| &own[..])) {
            found.insert(name.clone(), other.clone());
        }
    }
    found
}

/// The names of some blocks by everything else that is known about them.
fn describe(sheet: &Sheet, blocks: &[usize]) -> BTreeMap<String, Vec<String>> {
    let none = Renames::new();
    let mut found: BTreeMap<String, Vec<String>> = BTreeMap::new();
    let Ok((listing, _)) = sheet.source() else { return found };
    let reading = Reading::new(listing, &none);
    let diagram = &sheet.diagram;
    for position in blocks {
        let (block, text) = (&diagram.blocks[*position], &sheet.blocks[*position]);
        let settings: BTreeMap<&str, String> = text
            .settings
            .iter()
            .map(|own| (own.name.as_str(), reading.meaning(own.value_span)))
            .collect();
        // Other parts that could be renamed too have no names here.
        let end = |end: &End| {
            if blocks.contains(&end.block) {
                let port = &diagram.blocks[end.block].ports[end.port].name;
                let own = if end.block == *position { "own" } else { "other" };
                let kind = diagram.blocks[end.block].kind;
                return format!(
                    "{own} {}",
                    if kind == BlockKind::Part { port.as_str() } else { "" }
                );
            }
            end_name(diagram, *end, &none)
        };
        let mut wires = Vec::new();
        for wire in &diagram.wires {
            if wire.ends.iter().any(|own| own.block == *position) {
                let mut ends: Vec<String> = wire.ends.iter().map(end).collect();
                ends.sort();
                wires.push(ends);
            }
        }
        wires.sort();
        let (place, turn) = (block.place, block.turn);
        let kind = (block.kind, &block.component);
        // The values of a connection point stand in its declaration.
        let value = text.span.filter(|_| block.kind == BlockKind::Port).map(|span| {
            let own = text.name.map_or(0, |name| name.end);
            reading.meaning(rustscape_lang::syntax::Span::new(own, span.end))
        });
        let key = format!("{kind:?} {settings:?} {wires:?} {place:?} {turn} {value:?}");
        found.entry(key).or_default().push(block.name.clone());
    }
    found
}
