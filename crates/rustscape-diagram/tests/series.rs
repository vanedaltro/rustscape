//! Long random series of actions on models with every component of the library
//! and of the packages, and on the texts of the packages and examples.
//!
//! What a diagram must be after an action is worked out here a second time, so
//! that a mistake in the crate cannot hide behind its own check.
//!
//! `RUSTSCAPE_SERIES=10` makes the series ten times as long. With
//! `SHOW_REFUSALS=1` and `--nocapture`, everything that was refused is listed.
#![allow(clippy::unwrap_used, clippy::print_stdout)]

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;

use rustscape_diagram::{Action, BlockKind, Carrier, Diagram, Role, Sheet, apply};
use rustscape_lang::model::Project;
use rustscape_lang::syntax::ast::{Definition, MemberClass, Section, Target};
use rustscape_step::Vocabulary;

fn repository() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

const PACKS: [&str; 12] = [
    "battery",
    "driveline",
    "electrical",
    "electronics",
    "energy",
    "fluid_power",
    "marine",
    "mechanics",
    "piping",
    "propulsion",
    "rf",
    "vehicle",
];

fn packs() -> Project {
    let packs = repository().join("packs");
    let project = Project::new().mechanics(Arc::new(Vocabulary::default()));
    PACKS.iter().fold(project, |project, pack| project.root(packs.join(pack).join("models")))
}

/// Numbers that look random and are the same in each run.
struct Dice(u64);

impl Dice {
    fn below(&mut self, limit: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        usize::try_from((self.0 >> 11) % limit.max(1) as u64).unwrap()
    }

    fn pick<'l, T>(&mut self, list: &'l [T]) -> Option<&'l T> {
        (!list.is_empty()).then(|| &list[self.below(list.len())])
    }
}

type Look = (String, Option<(usize, usize)>, u16);

/// A wire: whether it is a signal, its first end, and all of them.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
struct Net {
    source: Option<String>,
    ends: BTreeSet<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct Picture {
    blocks: BTreeMap<String, Look>,
    nets: Vec<Net>,
}

fn end_name(diagram: &Diagram, end: rustscape_diagram::End) -> String {
    let block = &diagram.blocks[end.block];
    match block.kind {
        BlockKind::Part => format!("{}.{}", block.name, block.ports[end.port].name),
        _ => block.name.clone(),
    }
}

fn picture(diagram: &Diagram) -> Picture {
    let blocks = diagram
        .blocks
        .iter()
        .filter(|block| block.kind == BlockKind::Part)
        .map(|block| (block.name.clone(), (block.component.clone(), block.place, block.turn)));
    let net = |wire: &rustscape_diagram::Wire| {
        let source = wire.carrier == Carrier::Signal;
        let source = source.then(|| end_name(diagram, wire.ends[0]));
        Net { source, ends: wire.ends.iter().map(|end| end_name(diagram, *end)).collect() }
    };
    let mut nets: Vec<Net> = diagram.wires.iter().map(net).collect();
    nets.sort();
    Picture { blocks: blocks.collect(), nets }
}

/// Wires without some ends.
fn without(nets: &[Net], is_gone: impl Fn(&str) -> bool) -> Vec<Net> {
    let mut left = Vec::new();
    for net in nets {
        let mut net = net.clone();
        net.ends.retain(|end| !is_gone(end));
        if net.ends.len() > 1 && !net.source.as_deref().is_some_and(&is_gone) {
            left.push(net);
        }
    }
    left
}

/// What has to be there after an action, or nothing if this is checked apart.
fn expected(old: &Picture, action: &Action, names: &[String]) -> Option<Picture> {
    let mut new = old.clone();
    let block_of = |end: &str| end.split_once('.').map(|(block, _)| block.to_owned());
    match action {
        Action::Add { component, place, turn, .. } => {
            new.blocks.insert(names[0].clone(), (component.clone(), *place, *turn));
        }
        Action::Remove { blocks } => {
            new.blocks.retain(|name, _| !blocks.contains(name));
            new.nets =
                without(&old.nets, |end| block_of(end).is_some_and(|own| blocks.contains(&own)));
        }
        Action::Rename { block, name } => {
            let look = new.blocks.remove(block).unwrap();
            new.blocks.insert(name.clone(), look);
            let change = |end: &str| match end.split_once('.') {
                Some((own, port)) if own == block => format!("{name}.{port}"),
                _ => end.to_owned(),
            };
            for net in &mut new.nets {
                net.source = net.source.as_deref().map(change);
                net.ends = net.ends.iter().map(|end| change(end)).collect();
            }
        }
        Action::Move { places } => {
            for (block, place) in places {
                if let Some(look) = new.blocks.get_mut(block) {
                    look.1 = *place;
                }
            }
        }
        Action::Turn { block, degrees } => {
            if let Some(look) = new.blocks.get_mut(block) {
                look.2 = *degrees;
            }
        }
        Action::Connect { ends } => {
            let joins = |net: &Net| ends.iter().any(|end| end != "*" && net.ends.contains(end));
            let (joined, mut others): (Vec<Net>, Vec<Net>) =
                old.nets.iter().cloned().partition(joins);
            let mut all: BTreeSet<String> = ends.iter().cloned().collect();
            all.extend(joined.iter().flat_map(|net| net.ends.iter().cloned()));
            // Which end supplies a signal is known only from the new diagram.
            others.push(Net { source: None, ends: all });
            new.nets = others;
        }
        Action::Detach { end, from } => {
            let wire = from.as_ref().unwrap_or(end);
            let (own, others): (Vec<Net>, Vec<Net>) =
                old.nets.iter().cloned().partition(|net| net.ends.contains(wire));
            new.nets = without(&own, |own| own == end);
            new.nets.extend(others);
        }
        Action::Cut { end } => new.nets.retain(|net| !net.ends.contains(end)),
        Action::Set { .. } | Action::Value { .. } => {}
        Action::Replace { block, component } => {
            new.blocks.get_mut(block).unwrap().0.clone_from(component);
        }
        Action::Disconnect { .. } | Action::Copy { .. } => return None,
    }
    Some(new)
}

fn same(expected: &Picture, found: &Picture) -> bool {
    let ends = |picture: &Picture| {
        let mut nets: Vec<_> = picture.nets.iter().map(|net| net.ends.clone()).collect();
        nets.sort();
        nets
    };
    expected.blocks == found.blocks && ends(expected) == ends(found)
}

/// The values that the text gives to the parameters of each part.
type Values = BTreeMap<String, BTreeMap<String, String>>;

fn values(sheet: &Sheet) -> Values {
    let parts = sheet.diagram.blocks.iter().zip(&sheet.blocks);
    parts
        .filter(|(block, _)| block.kind == BlockKind::Part)
        .map(|(block, text)| {
            let own = text.settings.iter().map(|own| (own.name.clone(), own.value.clone()));
            (block.name.clone(), own.collect())
        })
        .collect()
}

/// Checks that an action changes the values it is meant to, and no others.
fn check_values(old: &Values, action: &Action, names: &[String], mut new: Values) {
    let mut expected = old.clone();
    match action {
        Action::Add { .. } => drop(expected.insert(names[0].clone(), BTreeMap::new())),
        Action::Remove { blocks } => expected.retain(|name, _| !blocks.contains(name)),
        Action::Rename { block, name } => {
            let own = expected.remove(block).unwrap();
            expected.insert(name.clone(), own);
        }
        Action::Set { block, parameter, value, .. } => {
            let own = expected.get_mut(block).unwrap();
            match value {
                Some(value) => drop(own.insert(parameter.clone(), value.clone())),
                None => drop(own.remove(parameter)),
            }
        }
        Action::Copy { blocks, .. } => {
            let mut made: Vec<_> = names.iter().map(|name| new.remove(name).unwrap()).collect();
            let mut copied: Vec<_> = blocks.iter().map(|name| old[name].clone()).collect();
            made.sort();
            copied.sort();
            assert_eq!(made, copied, "{action:?}");
        }
        _ => {}
    }
    assert_eq!(new, expected, "{action:?}");
}

/// Checks what is not worked out as a whole.
fn check_parts(old: &Picture, action: &Action, names: &[String], new: &Picture, wire: &[String]) {
    match action {
        Action::Copy { blocks, by } => {
            assert_eq!(names.len(), blocks.len());
            assert_eq!(new.blocks.len(), old.blocks.len() + names.len());
            for block in blocks {
                let (component, place, turn) = &old.blocks[block];
                let shift =
                    |at: usize, by: i32| at.checked_add_signed(isize::try_from(by).unwrap());
                let place = place.map(|(c, r)| (shift(c, by.0).unwrap(), shift(r, by.1).unwrap()));
                let look = (component.clone(), place, *turn);
                assert!(names.iter().any(|name| new.blocks[name] == look));
            }
            let is_new = |end: &String| {
                end == "*"
                    || end.split_once('.').is_some_and(|(own, _)| names.contains(&own.to_owned()))
            };
            let (copies, others): (Vec<Net>, Vec<Net>) =
                new.nets.iter().cloned().partition(|net| net.ends.iter().all(is_new));
            let mut others = others;
            others.sort();
            assert_eq!(others, old.nets);
            for net in copies {
                let ports = |net: &Net| -> BTreeSet<String> {
                    net.ends.iter().map(|end| end.rsplit('.').next().unwrap().to_owned()).collect()
                };
                assert!(old.nets.iter().any(|own| ports(&net).is_subset(&ports(own))));
            }
        }
        Action::Disconnect { .. } => {
            assert_eq!(new.blocks, old.blocks);
            let wire: BTreeSet<String> = wire.iter().cloned().collect();
            let rest = |picture: &Picture| {
                let nets = picture.nets.iter().filter(|net| !net.ends.is_subset(&wire));
                nets.cloned().collect::<Vec<_>>()
            };
            assert_eq!(rest(old), rest(new));
        }
        _ => unreachable!(),
    }
}

/// The parameters of a component with the texts of their values.
fn parameters(project: &Project, component: &str) -> Vec<(String, String)> {
    let Some(listing) = project.listing(component) else { return Vec::new() };
    let Some(Definition::Component(own)) = &listing.file.definition else { return Vec::new() };
    let mut found = Vec::new();
    for section in &own.sections {
        if let Section::Members(section) = section
            && section.class == MemberClass::Parameters
        {
            for member in &section.members {
                if let (Target::Name(name), Some(value)) = (&member.target, &member.value) {
                    found.push((name.text.clone(), listing.parse.text(value.span).to_owned()));
                }
            }
        }
    }
    found
}

/// Something that could be done next.
fn propose(sheet: &Sheet, dice: &mut Dice, palette: &[String]) -> Option<Action> {
    let diagram = &sheet.diagram;
    let parts: Vec<&str> = diagram
        .blocks
        .iter()
        .filter(|block| block.kind == BlockKind::Part)
        .map(|block| block.name.as_str())
        .collect();
    let mut ends: Vec<(String, &Carrier, Role)> = Vec::new();
    for (block, own) in diagram.blocks.iter().enumerate() {
        for (port, point) in own.ports.iter().enumerate() {
            let end = rustscape_diagram::End { block, port };
            ends.push((end_name(diagram, end), &point.carrier, point.role));
        }
    }
    let part = |dice: &mut Dice| dice.pick(&parts).map(|name| (*name).to_owned());
    let group = |dice: &mut Dice| {
        let first = part(dice)?;
        let mut group = BTreeSet::from([first]);
        for _ in 0..dice.below(3) {
            group.extend(part(dice));
        }
        Some(group.into_iter().collect::<Vec<_>>())
    };
    Some(match dice.below(16) {
        0..=2 => Action::Add {
            component: dice.pick(palette)?.clone(),
            name: None,
            place: (dice.below(2) == 0).then(|| (dice.below(9), dice.below(9))),
            turn: u16::try_from(dice.below(4)).unwrap() * 90,
            parameters: Vec::new(),
        },
        3 => Action::Remove { blocks: group(dice)? },
        4 => Action::Rename { block: part(dice)?, name: format!("other_{}", dice.below(50)) },
        5 => Action::Move {
            places: group(dice)?
                .into_iter()
                .map(|name| (name, (dice.below(3) > 0).then(|| (dice.below(9), dice.below(9)))))
                .collect(),
        },
        6 => {
            let block = dice.pick(&diagram.blocks)?.name.clone();
            Action::Turn { block, degrees: u16::try_from(dice.below(4)).unwrap() * 90 }
        }
        7..=10 => {
            let first = dice.pick(&ends)?;
            let fitting: Vec<_> = ends.iter().filter(|end| end.1 == first.1).collect();
            let mut chosen = BTreeSet::from([first.0.clone(), dice.pick(&fitting)?.0.clone()]);
            if dice.below(4) == 0 {
                chosen.insert(dice.pick(&fitting)?.0.clone());
            }
            if dice.below(8) == 0 {
                chosen.insert("*".to_owned());
            }
            Action::Connect { ends: chosen.into_iter().collect() }
        }
        11 => Action::Disconnect { connection: dice.below(sheet.connections.len()) },
        12 => {
            let wire = dice.pick(&diagram.wires)?;
            let end = end_name(diagram, *dice.pick(&wire.ends)?);
            let from = wire.ends.iter().map(|end| end_name(diagram, *end)).find(|end| end != "*");
            Action::Detach { from: from.filter(|_| end == "*"), end }
        }
        13 => {
            let wire = dice.pick(&diagram.wires)?;
            let end = wire.ends.iter().map(|end| end_name(diagram, *end)).find(|end| end != "*")?;
            Action::Cut { end }
        }
        14 => {
            let block = part(dice)?;
            let own = diagram.blocks.iter().find(|own| own.name == block)?;
            let list = parameters(sheet.project(), &own.component);
            let (parameter, value) = dice.pick(&list)?.clone();
            let value = (dice.below(3) > 0).then_some(value);
            Action::Set { block, parameter, value, unit: None }
        }
        _ => Action::Copy {
            blocks: group(dice)?,
            by: (i32::try_from(dice.below(4)).unwrap(), i32::try_from(dice.below(4)).unwrap()),
        },
    })
}

fn kind(action: &Action) -> &'static str {
    match action {
        Action::Add { .. } => "add",
        Action::Remove { .. } => "remove",
        Action::Rename { .. } => "rename",
        Action::Move { .. } => "move",
        Action::Turn { .. } => "turn",
        Action::Connect { .. } => "connect",
        Action::Disconnect { .. } => "disconnect",
        Action::Detach { .. } => "detach",
        Action::Cut { .. } => "cut",
        Action::Set { .. } => "set",
        Action::Value { .. } => "value",
        Action::Copy { .. } => "copy",
        Action::Replace { .. } => "replace",
    }
}

/// How often each kind of action was done, and how often not.
#[derive(Debug, Default)]
struct Counts(BTreeMap<&'static str, (usize, usize)>);

/// Does one action and checks everything about it. Returns the new sheet with
/// the edits that take the action back.
fn step(
    sheet: &Sheet,
    action: &Action,
    counts: &mut Counts,
) -> Option<(Sheet, Vec<rustscape_diagram::Edit>)> {
    let count = counts.0.entry(kind(action)).or_default();
    let change = match sheet.change(action) {
        Ok(change) => change,
        Err(refusals) => {
            count.1 += 1;
            let first = &refusals[0];
            assert!(first.code.is_some() && !first.message.is_empty());
            if std::env::var_os("SHOW_REFUSALS").is_some() {
                let more = refusals.get(1).map_or("", |own| own.message.as_str());
                println!(
                    "REFUSED {}: {} | {more} | {action:?} in {}",
                    kind(action),
                    first.message,
                    sheet.name()
                );
            }
            return None;
        }
    };
    count.0 += 1;
    let (old, text) = (sheet.text(), change.sheet.text());
    let context = || format!("{action:?} in\n{old}\ngives\n{text}");
    assert_eq!(apply(old, &change.edits).unwrap(), text, "{}", context());
    assert_eq!(apply(text, &change.undo).unwrap(), old, "{}", context());
    if matches!(action, Action::Add { .. } | Action::Connect { .. } | Action::Copy { .. }) {
        assert!(change.edits.iter().all(|edit| edit.start == edit.end), "{}", context());
    }
    let parse = change.sheet.project().listing(sheet.name()).unwrap().parse;
    assert!(parse.is_valid() && parse.tree().source() == text, "{}", context());
    check_values(&values(sheet), action, &change.names, values(&change.sheet));
    let found = picture(&change.sheet.diagram);
    let before = picture(&sheet.diagram);
    if let Some(expected) = expected(&before, action, &change.names) {
        let shown = || format!("{}\nexpected {expected:#?}\nfound {found:#?}", context());
        assert!(same(&expected, &found), "{}", shown());
    } else {
        let wire = match action {
            Action::Disconnect { connection } => {
                let wire = sheet.connections[*connection].wires[0];
                let ends = &sheet.diagram.wires[wire].ends;
                ends.iter().map(|end| end_name(&sheet.diagram, *end)).collect()
            }
            _ => Vec::new(),
        };
        check_parts(&before, action, &change.names, &found, &wire);
    }
    Some((change.sheet, change.undo))
}

/// A series of actions, and then all of them back.
fn series(
    start: &Sheet,
    actions: impl IntoIterator<Item = Action>,
    (length, dice, palette): (usize, &mut Dice, &[String]),
    counts: &mut Counts,
) {
    let mut sheet = start.clone();
    let mut undo = Vec::new();
    let mut apply_one = |sheet: &mut Sheet, action: &Action, counts: &mut Counts| {
        let Some((next, back)) = step(sheet, action, counts) else { return false };
        *sheet = next;
        undo.push(back);
        true
    };
    for action in actions {
        assert!(apply_one(&mut sheet, &action, counts), "{action:?}");
    }
    for _ in 0..length {
        if let Some(action) = propose(&sheet, dice, palette) {
            apply_one(&mut sheet, &action, counts);
        }
    }
    // The last text is read again, without anything that the changes knew.
    let project = start.project().with_text(start.path(), sheet.text()).unwrap();
    let again = picture(&Diagram::new(&project, start.name(), &[], 1).unwrap());
    assert!(same(&again, &picture(&sheet.diagram)));
    let mut text = sheet.text().to_owned();
    for back in undo.iter().rev() {
        text = apply(&text, back).unwrap();
    }
    assert_eq!(text, start.text());
}

/// The length of a series, for longer runs by hand.
fn times(length: usize) -> usize {
    let factor = std::env::var("RUSTSCAPE_SERIES").ok().and_then(|own| own.parse().ok());
    length * factor.unwrap_or(1)
}

/// Whether a component can be a part of a model on its own.
fn is_usable(project: &Project, name: &str) -> bool {
    matches!(project.build(name, &[]), Ok(Some(_)))
}

fn check_counts(counts: &Counts, least: usize) {
    println!("{counts:?}");
    for (kind, (done, _)) in &counts.0 {
        assert!(*done >= least, "{kind} was done {done} times: {counts:?}");
    }
    assert_eq!(counts.0.len(), 11);
}

/// Every component is added to a model at least once.
fn palette_series(is_ours: impl Fn(&str) -> bool, least: usize) {
    let project =
        packs().source("bench.scape", "component bench\n    % All sorts of things\nend\n");
    let names: Vec<String> = project
        .listings()
        .filter(|own| matches!(own.file.definition, Some(Definition::Component(_))))
        .map(|own| own.name.to_owned())
        .filter(|name| name != "bench" && is_ours(name) && is_usable(&project, name))
        .collect();
    println!("{} components", names.len());
    assert!(names.len() >= least);
    let start = Sheet::new(&Arc::new(project), "bench").unwrap();
    let (mut dice, mut counts) = (Dice(0x2545_f491_4f6c_dd1d), Counts::default());
    for own in names.chunks(8) {
        let adds = own.iter().map(|component| Action::Add {
            component: component.clone(),
            name: None,
            place: None,
            turn: 0,
            parameters: Vec::new(),
        });
        series(&start, adds, (times(16), &mut dice, own), &mut counts);
    }
    check_counts(&counts, 5);
}

#[test]
fn series_with_every_component_of_the_library() {
    palette_series(|name| name.starts_with("foundation."), 150);
}

#[test]
fn series_with_every_component_of_the_packages() {
    palette_series(|name| !name.starts_with("foundation."), 200);
}

/// The texts themselves are changed, with everything that people write.
fn text_series(project: Project, is_ours: impl Fn(&str) -> bool, length: usize) -> Counts {
    let palette = [
        "foundation.electrical.elements.resistor",
        "foundation.electrical.elements.capacitor",
        "foundation.mechanical.rotational.inertia",
        "foundation.mechanical.translational.mass",
        "foundation.signal.arithmetic.gain",
        "foundation.signal.sources.constant",
    ]
    .map(str::to_owned);
    let names = project.components();
    let project = Arc::new(project);
    let (mut dice, mut counts) = (Dice(0x9e37_79b9_7f4a_7c15), Counts::default());
    let (mut texts, mut skipped) = (0, 0);
    for name in names.iter().filter(|name| is_ours(name)) {
        match Sheet::new(&project, name) {
            Ok(sheet) => {
                texts += 1;
                // Many components have only equations; those with parts are worth more.
                let length = if sheet.connections.is_empty() { length / 4 } else { length };
                series(&sheet, [], (length, &mut dice, &palette), &mut counts);
            }
            Err(errors) => {
                skipped += 1;
                assert_eq!(errors[0].code.as_deref(), Some("not-drawable"), "{name}: {errors:?}");
            }
        }
    }
    println!("{texts} texts, {skipped} without a diagram");
    assert!(texts > 10 * skipped, "{skipped} of {texts}");
    counts
}

#[test]
fn series_on_the_texts_of_the_packages() {
    let counts = text_series(packs(), |name| !name.starts_with("foundation."), times(12));
    check_counts(&counts, 5);
}

#[test]
fn series_on_the_examples() {
    let mut all = Counts::default();
    let packs = repository().join("packs");
    let own = repository().join("docs/examples");
    let mut folders = vec![own.clone(), own.join("mechanisms"), own.join("robot")];
    folders.extend(PACKS.map(|pack| packs.join(pack).join("examples")));
    let known: BTreeSet<String> = self::packs().components().into_iter().collect();
    for folder in folders {
        let project = self::packs().root(&folder);
        // The mechanisms and the robot are folders of their own.
        let is_other =
            |name: &str| ["mechanisms.", "robot."].iter().any(|own| name.starts_with(own));
        let is_ours = |name: &str| !known.contains(name) && !is_other(name);
        let counts = text_series(project, is_ours, times(16));
        for (kind, (done, refused)) in counts.0 {
            let own = all.0.entry(kind).or_default();
            *own = (own.0 + done, own.1 + refused);
        }
    }
    check_counts(&all, 5);
}
