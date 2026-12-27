//! Reads a changed assembly again and brings the text of its mechanism up to
//! date.

use std::cell::{Cell, RefCell};
use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

use rustscape_ir::Diagnostic;
use rustscape_lang::syntax::Span;
use rustscape_lang::syntax::ast::PartClass;
use rustscape_multibody::Frame;

use crate::accept::seats;
use crate::assembly::Names;
use crate::contacts::Pieces;
use crate::propose::{mm, seat};
use crate::text::{Item, Mark, Text, quoted, refused, same_shape, seat_settings, six};
use crate::vector::{Vector, distance, dot, length, scale, sub};
use crate::write::{body, check_file, place, sum, without_joint};
use crate::{Assembly, Feature, FeatureKind, Mass, Part};

/// How far a part may be from its old place without having moved, in mm and
/// degrees. Another export may write other digits.
const NEAR: f64 = 1e-6;

/// What a changed file needs that neither it nor the text says.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Updating {
    /// Another path of the file from the folder of the text, if it has one now.
    pub file: Option<String>,
    /// The density of new parts in kg/m^3. If nothing is given, it is the
    /// parameter of the text that has the density of all parts.
    pub density: Option<f64>,
    /// The masses of single new parts, by their names.
    pub masses: BTreeMap<String, Mass>,
}

/// One difference between a file and the text that was made from it.
#[derive(Debug, Clone, PartialEq)]
#[non_exhaustive]
pub enum Change {
    /// A part is used that the text did not have. It has no joint yet.
    Added {
        /// The name of its new body.
        body: String,
    },
    /// A part is not used any more.
    Removed {
        /// The name that its body had.
        body: String,
        /// What named it and is a comment now, such as joints and sensors.
        silenced: Vec<String>,
    },
    /// A part has another shape, and so another mass.
    Reshaped {
        /// The bodies with this shape.
        bodies: Vec<String>,
        /// The volumes before and now, in m^3.
        volumes: [f64; 2],
    },
    /// A part is at another place.
    Moved {
        /// The name of its body.
        body: String,
        /// How far it moved, in m.
        distance: f64,
    },
    /// A part has another name in the file. Its body keeps its own.
    Renamed {
        /// The name of its body.
        body: String,
        /// Its old and new names in the file.
        paths: [String; 2],
    },
}

impl Change {
    /// The word for its kind, such as `moved`.
    #[must_use]
    pub fn word(&self) -> &'static str {
        match self {
            Self::Added { .. } => "added",
            Self::Removed { .. } => "removed",
            Self::Reshaped { .. } => "reshaped",
            Self::Moved { .. } => "moved",
            Self::Renamed { .. } => "renamed",
        }
    }

    /// The bodies that it is about.
    #[must_use]
    pub fn bodies(&self) -> &[String] {
        match self {
            Self::Added { body }
            | Self::Removed { body, .. }
            | Self::Moved { body, .. }
            | Self::Renamed { body, .. } => std::slice::from_ref(body),
            Self::Reshaped { bodies, .. } => bodies,
        }
    }
}

impl fmt::Display for Change {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let listed = |all: &[String]| {
            all.iter().map(|own| format!("`{own}`")).collect::<Vec<_>>().join(", ")
        };
        match self {
            Self::Added { body } => write!(f, "`{body}` is new"),
            Self::Removed { body, silenced } if silenced.is_empty() => {
                write!(f, "`{body}` is gone")
            }
            Self::Removed { body, silenced } => {
                write!(f, "`{body}` is gone; what named it is a comment now: {}", listed(silenced))
            }
            Self::Reshaped { bodies, volumes: [old, new] } => {
                let [old, new] = [old, new].map(|x| (x * 1e9).round() / 1e3);
                let has = if bodies.len() == 1 { "has" } else { "have" };
                let bodies = listed(bodies);
                write!(f, "{bodies} {has} another shape: {old} cm^3 before, {new} cm^3 now")
            }
            Self::Moved { body, distance } if *distance < 1e-9 => write!(f, "`{body}` is turned"),
            Self::Moved { body, distance } => write!(f, "`{body}` moved by {}", mm(*distance)),
            Self::Renamed { body, paths: [old, new] } => {
                write!(f, "`{body}` is called `{new}` in the file and no longer `{old}`")
            }
        }
    }
}

/// A text that fits the file again.
#[derive(Debug, Clone, PartialEq)]
#[non_exhaustive]
pub struct Updated {
    /// The mechanism in Scape.
    pub text: String,
    /// What is different in the file.
    pub changes: Vec<Change>,
    /// What needs a look: joints whose features are gone, masses that the text
    /// gives although the shape is another one, masses that were given for parts
    /// that are not new, and parts without a joint.
    pub messages: Vec<Diagnostic>,
}

/// A body of the text that came from the file.
struct Old {
    /// Its place in the list of items.
    item: usize,
    path: String,
    at: [f64; 6],
    /// The shape that it had, which may be stated where it is copied from.
    shape: Option<Vec<f64>>,
}

/// The file and the part of a setting such as `'arm.step#lever'`.
pub(crate) fn drawing(text: &str) -> Option<(&str, &str)> {
    let lower = text.to_ascii_lowercase();
    [".step#", ".stp#"]
        .iter()
        .filter_map(|own| lower.find(own).map(|at| at + own.len()))
        .min()
        .map(|at| (&text[..at - 1], &text[at..]))
}

/// The numbers in a text such as `{[1 2 3], 'mm'}`.
fn numbers(text: &str) -> Vec<f64> {
    let head = text.split('\'').next().unwrap_or_default();
    let words = head.split(|c: char| c.is_whitespace() || "{}[],".contains(c));
    words.filter_map(|own| own.parse().ok()).collect()
}

fn apart(a: &[f64; 6], b: &[f64; 6]) -> f64 {
    a.iter().zip(b).map(|(a, b)| (a - b).abs()).fold(0.0, f64::max)
}

struct Update<'a> {
    assembly: &'a Assembly,
    updating: &'a Updating,
    /// The masses of `updating` by the places of the parts.
    masses: BTreeMap<usize, &'a Mass>,
    /// Which of them a new part has taken, and whether one took the density.
    taken: RefCell<BTreeSet<usize>>,
    dense: Cell<bool>,
    text: Text,
    old: Vec<Old>,
    /// The new use of each old body.
    now: Vec<Option<usize>>,
    /// The path of the file in the text, before and now.
    files: Option<[String; 2]>,
    references: Vec<Option<String>>,
    /// The shape of each part, if it is used and can be computed.
    shapes: BTreeMap<usize, Vec<f64>>,
    changes: Vec<Change>,
    messages: Vec<Diagnostic>,
}

type Edits = Vec<(Span, String)>;

impl Assembly {
    /// Brings a text up to date with this file. The text was made with
    /// [`write`](Self::write) from an older state of the file, and may have
    /// been changed since.
    ///
    /// Places, shapes and with them the masses are those of the new file. All
    /// that the user wrote stays: names, joints with their settings, comments,
    /// own masses and own places. Joints that were
    /// [accepted](Self::accept) look for their features in the new parts. What
    /// names a part that is gone becomes a comment.
    ///
    /// # Errors
    ///
    /// Fails if the text is no mechanism from a file, or if the mass of a part
    /// cannot be computed or is not known. The text is then as it was.
    pub fn update(&self, text: &str, updating: &Updating) -> Result<Updated, Vec<Diagnostic>> {
        let mut own = Update::new(self, text, updating)?;
        own.pair();
        let decided = own.bodies()?;
        let mut edits = decided.edits;
        edits.extend(own.joints());
        let gone: Vec<usize> = (0..own.old.len()).filter(|k| own.now[*k].is_none()).collect();
        let homeless = own.remove(&gone, &decided.saved, &mut edits);
        let text = own.text.changed(edits)?;
        let taken = own.now.iter().flatten().copied().collect::<BTreeSet<usize>>();
        let text = own.add(&text, &taken, &homeless, decided.declared)?;
        let unused = own.unused();
        let mut messages = own.messages;
        messages.extend(unused);
        messages.extend(self.model().warnings().iter().cloned());
        messages.extend(without_joint(&Text::new(&text)?));
        Ok(Updated { text, changes: own.changes, messages })
    }
}

/// What becomes of the bodies that are still there.
struct Decided {
    edits: Edits,
    /// Which body declares each part.
    declared: BTreeMap<usize, String>,
    /// Bodies of the user that were copies of one that is gone and are copies
    /// of another one now, as places in the list of items.
    saved: BTreeSet<usize>,
}

/// A copy that is declared itself now.
struct Fresh {
    /// Its place in the list of bodies of the text.
    old: usize,
    /// The one that it was a copy of, as a place in the list of items.
    source: Option<usize>,
}

impl<'a> Update<'a> {
    fn new(
        assembly: &'a Assembly,
        text: &str,
        updating: &'a Updating,
    ) -> Result<Self, Vec<Diagnostic>> {
        let masses = assembly.masses(&updating.masses)?;
        let mut text = Text::new(text)?;
        let mut messages = std::mem::take(&mut text.damaged);
        let mut old = Vec::new();
        let mut file: Option<String> = None;
        let bodies: BTreeMap<&str, &Item> = text
            .items
            .iter()
            .filter(|own| own.class == PartClass::Bodies)
            .map(|own| (own.name.as_str(), own))
            .collect();
        for (k, item) in text.items.iter().enumerate() {
            if item.class != PartClass::Bodies {
                continue;
            }
            let named = item.setting("file", 0).filter(|_| item.kind == "mesh");
            let named = named.and_then(|own| drawing(own.text.as_deref()?));
            let Some((Mark::Body { path, at, shape }, _)) = &item.mark else {
                if named.is_some() {
                    let message = format!(
                        "`{}` has no mark that says where in the file it is, so it is taken for \
                         a body of your own",
                        item.name
                    );
                    messages
                        .push(text.at(Diagnostic::warning("damaged-mark", message), item.named));
                }
                continue;
            };
            if let Some((name, _)) = named {
                let first = file.get_or_insert_with(|| name.to_owned());
                if first != name {
                    let message = format!(
                        "the text has parts of `{first}` and of `{name}`, and all but those of one \
                         file would be lost"
                    );
                    let own =
                        refused(message).help("keep the parts of each file in a text of its own");
                    return Err(vec![text.at(own, item.named)]);
                }
            }
            let shape = shape.clone().or_else(|| {
                let source = item.copied().and_then(|own| bodies.get(own))?;
                let Some((Mark::Body { shape, .. }, _)) = &source.mark else { return None };
                shape.clone()
            });
            old.push(Old { item: k, path: path.clone(), at: *at, shape });
        }
        if old.is_empty() {
            let own = refused("nothing in the text says which parts of a file its bodies are");
            messages.push(own.help("write the mechanism from the assembly anew"));
            return Err(messages);
        }
        if let Some(own) = &updating.file {
            check_file(own).map_err(|own| vec![own])?;
        }
        let new = updating.file.clone().or_else(|| file.clone());
        let files = new.map(|new| [file.unwrap_or_else(|| new.clone()), new]);
        let now = vec![None; old.len()];
        let references = assembly.model().references();
        let parts = assembly.uses().into_keys();
        let shapes = parts.filter_map(|part| {
            let mass = assembly.model().parts()[part].mass_properties(1.0).ok()?;
            Some((part, crate::text::shape(&mass)))
        });
        let shapes = shapes.collect();
        Ok(Self {
            assembly,
            updating,
            masses,
            taken: RefCell::default(),
            dense: Cell::default(),
            text,
            old,
            now,
            files,
            references,
            shapes,
            changes: Vec::new(),
            messages,
        })
    }

    fn item(&self, old: usize) -> &Item {
        &self.text.items[self.old[old].item]
    }

    /// The shape of a part now, if it can be computed.
    fn shape(&self, body: usize) -> Option<Vec<f64>> {
        self.shapes.get(&self.assembly.bodies()[body].part).cloned()
    }

    fn is_same(&self, old: usize, new: usize) -> bool {
        let part = self.assembly.bodies()[new].part;
        match (&self.old[old].shape, self.shapes.get(&part)) {
            (Some(a), Some(b)) => same_shape(a, b),
            _ => false,
        }
    }

    /// Pairs bodies with one name. The result are those that are left.
    fn nearest(
        &self,
        mut old: Vec<usize>,
        mut new: Vec<usize>,
        places: &[[f64; 6]],
        pairs: &mut Vec<(usize, usize)>,
        unclear: &mut Vec<String>,
    ) -> (Vec<usize>, Vec<usize>) {
        // First those that did not move, by their places in some order.
        old.retain(|k| {
            let at = &self.old[*k].at;
            let found = new.iter().position(|own| apart(&places[*own], at) <= NEAR);
            found.map(|place| pairs.push((*k, new.remove(place)))).is_none()
        });
        let several = old.len() > 1 && !new.is_empty() || new.len() > 1 && !old.is_empty();
        if several {
            unclear.extend(old.iter().map(|k| self.item(*k).name.clone()));
        }
        // Then the nearest ones, those with the same shape before others.
        for same in [true, false] {
            old.retain(|k| {
                let at: Vector = std::array::from_fn(|i| self.old[*k].at[i]);
                let far = |own: &usize| distance(std::array::from_fn(|i| places[*own][i]), at);
                let fits = new.iter().enumerate().filter(|own| !same || self.is_same(*k, *own.1));
                let best = fits.min_by(|a, b| far(a.1).total_cmp(&far(b.1))).map(|own| own.0);
                best.map(|place| pairs.push((*k, new.remove(place)))).is_none()
            });
        }
        (old, new)
    }

    /// Finds the new use of each part that the text has.
    fn pair(&mut self) {
        let places: Vec<[f64; 6]> =
            self.assembly.bodies().iter().map(|own| six(&own.frame)).collect();
        let mut paths: BTreeMap<&str, (Vec<usize>, Vec<usize>)> = BTreeMap::new();
        for (k, own) in self.old.iter().enumerate() {
            paths.entry(&own.path).or_default().0.push(k);
        }
        for (k, own) in self.assembly.bodies().iter().enumerate() {
            paths.entry(&own.path).or_default().1.push(k);
        }
        let mut pairs: Vec<(usize, usize)> = Vec::new();
        let mut rest: (Vec<usize>, Vec<usize>) = (Vec::new(), Vec::new());
        let mut unclear = Vec::new();
        for (old, new) in paths.into_values() {
            let (old, new) = self.nearest(old, new, &places, &mut pairs, &mut unclear);
            rest.0.extend(old);
            rest.1.extend(new);
        }
        // The same shape at the same place, but with another name.
        rest.0.retain(|k| {
            let at = &self.old[*k].at;
            let fits = |own: &usize| apart(&places[*own], at) <= NEAR && self.is_same(*k, *own);
            let found = rest.1.iter().position(fits);
            found.map(|place| pairs.push((*k, rest.1.remove(place)))).is_none()
        });
        // The same names with one assembly more or less around them. A file
        // with a part beside its assembly has the name of that too.
        let short = |own: &str| own.split_once('/').map(|own| own.1.to_owned());
        let old_paths: BTreeSet<&str> = rest.0.iter().map(|k| self.old[*k].path.as_str()).collect();
        let new_paths: BTreeSet<&str> =
            rest.1.iter().map(|k| self.assembly.bodies()[*k].path.as_str()).collect();
        let key = |path: &str, others: &BTreeSet<&str>| {
            short(path).filter(|own| others.contains(own.as_str())).unwrap_or_else(|| path.into())
        };
        let mut paths: BTreeMap<String, (Vec<usize>, Vec<usize>)> = BTreeMap::new();
        for k in &rest.0 {
            paths.entry(key(&self.old[*k].path, &new_paths)).or_default().0.push(*k);
        }
        for k in &rest.1 {
            let path = &self.assembly.bodies()[*k].path;
            paths.entry(key(path, &old_paths)).or_default().1.push(*k);
        }
        for (old, new) in paths.into_values() {
            self.nearest(old, new, &places, &mut pairs, &mut unclear);
        }
        if !unclear.is_empty() {
            let names: Vec<String> =
                unclear.iter().take(20).map(|own| format!("`{own}`")).collect();
            let text = format!(
                "several parts with one name moved, so the file does not say which is which: {}",
                names.join(", ")
            );
            let help = "each one was taken for the nearest one; check their joints";
            self.messages.push(Diagnostic::warning("ambiguous-part", text).help(help));
        }
        pairs.sort_unstable();
        for (old, new) in pairs {
            self.now[old] = Some(new);
            let (own, body) = (&self.old[old], &self.assembly.bodies()[new]);
            let name = self.item(old).name.clone();
            if own.path != body.path {
                let paths = [own.path.clone(), body.path.clone()];
                self.changes.push(Change::Renamed { body: name.clone(), paths });
            }
            if apart(&own.at, &places[new]) > NEAR {
                let [a, b] =
                    [&own.at, &places[new]].map(|own| std::array::from_fn(|i| own[i] / 1e3));
                self.changes.push(Change::Moved { body: name, distance: distance(a, b) });
            }
        }
    }

    /// Whether a body has nothing but the density of all parts.
    fn is_plain(&self, item: &Item) -> bool {
        let density = item.setting("density", 2).and_then(|own| own.names.as_ref());
        item.kind == "mesh"
            && item.settings.len() == 2
            && density.is_some()
            && density == self.text.density.as_ref()
    }

    /// Brings the declarations of bodies up to date.
    fn bodies(&mut self) -> Result<Decided, Vec<Diagnostic>> {
        let mut edits = Edits::new();
        let mut errors = Vec::new();
        // Which part each body has now, by name.
        let mut parts: BTreeMap<&str, usize> = BTreeMap::new();
        // What other things of the text call a part, and which one it is now.
        let mut called: BTreeMap<&str, Option<usize>> = BTreeMap::new();
        let mut own_files: BTreeSet<usize> = BTreeSet::new();
        let kept: Vec<(usize, usize)> =
            self.now.iter().enumerate().filter_map(|(k, own)| Some((k, (*own)?))).collect();
        for (old, new) in &kept {
            let item = self.item(*old);
            if item.copied().is_some() {
                continue;
            }
            let part = self.assembly.bodies()[*new].part;
            parts.insert(&item.name, part);
            if item.kind != "mesh" {
                continue;
            }
            let Some(file) = item.setting("file", 0) else { continue };
            let Some((name, reference)) = file.text.as_deref().and_then(drawing) else { continue };
            own_files.insert(file.value.start);
            // The text must still compile, and with the right mass.
            let own = &self.assembly.model().parts()[part];
            if let Err(error) = own.mass_properties(1.0).and_then(|_| own.mesh(None)) {
                errors.push(self.text.at(error, item.named));
                continue;
            }
            let Some(wanted) = &self.references[part] else {
                errors.push(refused(format!("a text cannot name the part `{}`", own.name())));
                continue;
            };
            let same = called.entry(reference).or_insert(Some(part));
            if *same != Some(part) {
                *same = None;
            }
            let to = self.updating.file.as_deref().unwrap_or(name);
            if self.assembly.model().find(Some(reference)).ok() != Some(part) || to != name {
                edits.push((file.value, quoted(&format!("{to}#{wanted}"))));
            }
        }
        let (declared, saved, fresh) = self.copies(&kept, &parts, &mut edits, &mut errors);
        if !errors.is_empty() {
            return Err(errors);
        }
        let messages = self.others(&called, &own_files, &mut edits);
        self.messages.extend(messages);
        self.header(&mut edits);
        self.marks(&kept, &fresh, &mut edits);
        Ok(Decided { edits, declared, saved })
    }

    /// Brings copies up to date, also those of what is gone or of what is
    /// another part now. The result is which body declares each part, which
    /// copies of the user have another source, and which are none any more.
    fn copies(
        &self,
        kept: &[(usize, usize)],
        parts: &BTreeMap<&str, usize>,
        edits: &mut Edits,
        errors: &mut Vec<Diagnostic>,
    ) -> (BTreeMap<usize, String>, BTreeSet<usize>, Vec<Fresh>) {
        // Copies of a part are best made of one with nothing of its own.
        let mut declared: BTreeMap<usize, String> = BTreeMap::new();
        let mut plain: BTreeSet<usize> = BTreeSet::new();
        for is_plain in [true, false] {
            for (old, new) in kept {
                let item = self.item(*old);
                let part = self.assembly.bodies()[*new].part;
                if self.is_plain(item) == is_plain && has_mass(item) {
                    declared.entry(part).or_insert_with(|| item.name.clone());
                    if is_plain {
                        plain.insert(part);
                    }
                }
            }
        }
        let mut fresh: Vec<Fresh> = Vec::new();
        // Which copy now stands for one that is gone or is another part.
        let mut heirs: BTreeMap<(&str, usize), String> = BTreeMap::new();
        for (old, new) in kept {
            let item = self.item(*old);
            let Some(source) = item.copied() else { continue };
            let part = self.assembly.bodies()[*new].part;
            if parts.get(source) == Some(&part) {
                continue;
            }
            if let Some(heir) = heirs.get(&(source, part)) {
                edits.push((item.value, format!("copy({heir})")));
                continue;
            }
            let mut bodies = self.text.items.iter().enumerate();
            let before =
                bodies.find(|own| own.1.class == PartClass::Bodies && own.1.name == source);
            // A copy of a body that is the user's own stays one.
            if before.is_some_and(|own| !matches!(own.1.mark, Some((Mark::Body { .. }, _)))) {
                continue;
            }
            // What the user said about the mass of the source counts for it too.
            let before = before.filter(|own| own.1.copied().is_none());
            let as_all = before.is_none_or(|own| self.is_plain(own.1));
            if let Some(first) = declared.get(&part)
                && as_all
                && (plain.contains(&part) || before.is_none())
            {
                edits.push((item.value, format!("copy({first})")));
                heirs.insert((source, part), first.clone());
                continue;
            }
            match self.inherited(part, before.map(|own| own.1)) {
                Ok(value) => {
                    declared.entry(part).or_insert_with(|| item.name.clone());
                    if as_all && plain.insert(part) {
                        declared.insert(part, item.name.clone());
                    }
                    heirs.insert((source, part), item.name.clone());
                    edits.push((item.value, value));
                    fresh.push(Fresh { old: *old, source: before.map(|own| own.0) });
                }
                Err(error) => errors.push(error),
            }
        }
        // Copies that the user made of a body that is gone.
        let mut saved = BTreeSet::new();
        for (k, item) in self.text.items.iter().enumerate() {
            let Some(source) = item.copied() else { continue };
            let is_own = !matches!(item.mark, Some((Mark::Body { .. }, _)));
            if !is_own || parts.contains_key(source) {
                continue;
            }
            if let Some((_, heir)) = heirs.iter().find(|own| own.0.0 == source) {
                edits.push((item.value, format!("copy({heir})")));
                saved.insert(k);
            }
        }
        (declared, saved, fresh)
    }

    /// Brings up to date what else names parts of the file, such as shapes for
    /// contact, and says which of them are gone.
    fn others(
        &self,
        called: &BTreeMap<&str, Option<usize>>,
        done: &BTreeSet<usize>,
        edits: &mut Edits,
    ) -> Vec<Diagnostic> {
        let mut messages = Vec::new();
        let Some([old, new]) = &self.files else { return messages };
        for (text, at) in self.text.quotes() {
            if text == *old && old != new {
                edits.push((at, quoted(new)));
            }
            let Some((file, reference)) = drawing(&text) else { continue };
            if file != old || done.contains(&at.start) {
                continue;
            }
            let model = self.assembly.model();
            let found = model.find(Some(reference));
            let part = called.get(reference).copied().flatten().or(found.as_ref().ok().copied());
            let wanted = part.and_then(|own| self.references[own].as_deref());
            if wanted.is_none() {
                let message =
                    format!("the text still names `{reference}`, which is not in the file");
                let own = Diagnostic::warning("unknown-part", message);
                messages.push(self.text.at(own.help("name another part"), at));
            }
            let wanted = if found.ok() == part { reference } else { wanted.unwrap_or(reference) };
            if file != new || wanted != reference {
                edits.push((at, quoted(&format!("{new}#{wanted}"))));
            }
        }
        messages
    }

    /// The declaration of a part whose first use is gone.
    fn inherited(&self, part: usize, before: Option<&Item>) -> Result<String, Diagnostic> {
        let own = &self.assembly.model().parts()[part];
        let Some(before) = before else { return self.declaration(part).map(|own| own.0) };
        let whole = self.text.parse.text(before.value);
        let file = before.setting("file", 0).filter(|_| before.kind == "mesh");
        let Some(file) = file.filter(|own| own.text.as_deref().and_then(drawing).is_some()) else {
            // A body that the user described.
            return Ok(whole.to_owned());
        };
        own.mass_properties(1.0)?;
        own.mesh(None)?;
        let (Some([_, name]), Some(reference)) = (&self.files, &self.references[part]) else {
            return Err(refused(format!("a text cannot name the part `{}`", own.name())));
        };
        let at = [file.value.start, file.value.end].map(|own| own - before.value.start);
        let file = quoted(&format!("{name}#{reference}"));
        Ok(format!("{}{file}{}", &whole[..at[0]], &whole[at[1]..]))
    }

    /// The declaration of a new part.
    fn declaration(&self, part: usize) -> Result<(String, Option<Vec<f64>>), Diagnostic> {
        let model = self.assembly.model();
        let mass = match self.masses.get(&part) {
            Some(own) => {
                self.taken.borrow_mut().insert(part);
                Some((*own).clone())
            }
            None => self.updating.density.map(|own| {
                self.dense.set(true);
                Mass::Density(own)
            }),
        };
        let Some([_, file]) = &self.files else {
            let text = "the text does not name the file any more";
            return Err(refused(text).help("give its path"));
        };
        let density = match (&self.text.density, &mass) {
            (Some(own), _) => own,
            (None, Some(_)) => "",
            (None, None) => {
                let name = model.parts()[part].name();
                let text =
                    format!("neither the text nor anything else says the density of `{name}`");
                return Err(Diagnostic::error("unknown-density", text).help("give a density"));
            }
        };
        self.assembly.declared(part, file, mass.as_ref(), density, &self.references)
    }

    /// What was given for new parts and that no new part needed. The text says
    /// the masses of the others, and nobody must believe that they changed.
    fn unused(&self) -> Vec<Diagnostic> {
        let taken = self.taken.borrow();
        let unused = |own: &&String| {
            let part = self.assembly.model().find(Some(own));
            part.is_ok_and(|part| !taken.contains(&part))
        };
        let names: Vec<String> =
            self.updating.masses.keys().filter(unused).map(|own| format!("`{own}`")).collect();
        let mut messages = Vec::new();
        if !names.is_empty() {
            let text = format!(
                "the mass that was given for {} is not used, because it is no new part",
                names.join(", ")
            );
            let help = "change it in the text, which says the masses of the parts that it has";
            messages.push(Diagnostic::warning("unused-mass", text).help(help));
        }
        if self.updating.density.is_some() && !self.dense.get() {
            let text = "the density that was given is not used, because no new part needs it";
            let help = "change it in the text, which says that of the parts that it has";
            messages.push(Diagnostic::note("unused-mass", text).help(help));
        }
        messages
    }

    /// Another path of the file in the first comment.
    fn header(&self, edits: &mut Edits) {
        let Some([old, new]) = self.files.as_ref().filter(|own| own[0] != own[1]) else { return };
        for own in &self.text.own.description {
            let text = self.text.parse.text(own.span);
            if let Some(at) = text.find(&quoted(old)) {
                let start = own.span.start + at;
                edits.push((Span::new(start, start + quoted(old).len()), quoted(new)));
            }
        }
    }

    /// Writes the marks of all bodies that are still there again, and says
    /// which shapes are others.
    fn marks(&mut self, kept: &[(usize, usize)], fresh: &[Fresh], edits: &mut Edits) {
        let mut reshaped: BTreeMap<usize, (Vec<String>, [f64; 2])> = BTreeMap::new();
        let news: BTreeMap<usize, &Fresh> = fresh.iter().map(|own| (own.old, own)).collect();
        let owns = self.text.items.iter().filter(|own| {
            own.class == PartClass::Bodies && !matches!(own.mark, Some((Mark::Body { .. }, _)))
        });
        let owns: BTreeMap<&str, &Item> = owns.map(|own| (own.name.as_str(), own)).collect();
        let mut messages = Vec::new();
        for (old, new) in kept {
            let part = self.assembly.bodies()[*new].part;
            let item = self.item(*old);
            let Some((Mark::Body { path, at, shape }, span)) = &item.mark else { continue };
            let now = news.get(old);
            let is_new = now.is_some();
            // What the mass comes from: the body itself, the one that it was a
            // copy of, or a body of the user that it is a copy of.
            let source = match now {
                Some(own) => own.source.map(|own| &self.text.items[own]),
                None => match item.copied() {
                    Some(name) => owns.get(name).copied(),
                    None => Some(item),
                },
            };
            // Only copies of what came from the file need no shape of their own.
            let states = is_new || shape.is_some() || source.is_some();
            let mut wanted = if states { self.shape(*new) } else { None };
            let same = match (&self.old[*old].shape, self.shape(*new)) {
                (Some(a), Some(b)) => {
                    let same = same_shape(a, &b);
                    if !same {
                        let own = reshaped.entry(part).or_insert((Vec::new(), [a[0], b[0]]));
                        own.0.push(item.name.clone());
                    }
                    Some(same)
                }
                _ => None,
            };
            if same != Some(true)
                && let Some(source) = source
            {
                messages.extend(self.own_mass(item, source, same.is_none()));
            }
            let body = &self.assembly.bodies()[*new];
            // Small differences of another export would only make noise.
            let place = if apart(&six(&body.frame), at) > NEAR { six(&body.frame) } else { *at };
            if same == Some(true) && !is_new && shape.is_some() {
                wanted.clone_from(shape);
            }
            let mark = Mark::Body { path: body.path.clone(), at: place, shape: wanted.clone() };
            let before = Mark::Body { path: path.clone(), at: *at, shape: shape.clone() };
            if mark != before && item.mark.is_some() {
                edits.push((*span, mark.write()));
            }
        }
        self.messages.extend(messages);
        let reshaped = reshaped.into_values();
        self.changes.extend(reshaped.map(|(bodies, volumes)| Change::Reshaped { bodies, volumes }));
    }

    /// Whether the text gives a mass that a new shape does not change. `source`
    /// is the body that says it.
    fn own_mass(&self, item: &Item, source: &Item, unknown: bool) -> Option<Diagnostic> {
        let total = source.kind == "mesh" && source.setting("mass", 3).is_some();
        if source.kind == "mesh" && !total {
            return None;
        }
        let what = if total { "mass" } else { "mass, centre and inertia" };
        let text = if unknown {
            format!(
                "`{}` has a {what} from the text, and it is not known whether its shape is \
                 still the same",
                item.name
            )
        } else {
            format!("`{}` has another shape, but keeps the {what} from the text", item.name)
        };
        let own = Diagnostic::warning("own-mass", text).help("check whether it is still right");
        Some(self.text.at(own, item.named))
    }

    /// The new frame of a body of the text, by its name.
    fn frame(&self, name: &str) -> Option<(usize, usize)> {
        let old = self.old.iter().position(|own| self.text.items[own.item].name == name)?;
        Some((old, self.now[old]?))
    }

    /// Brings the places of joints up to date.
    fn joints(&mut self) -> Edits {
        let mut edits = Edits::new();
        let mut messages = Vec::new();
        for item in &self.text.items {
            if !matches!(item.class, PartClass::Joints | PartClass::Constraints) {
                continue;
            }
            let Some(ends @ [parent, child]) = item.ends() else { continue };
            let found = ends.map(|own| self.frame(own));
            let moved = |own: &Option<(usize, usize)>| {
                own.is_some_and(|(old, new)| {
                    let now = six(&self.assembly.bodies()[new].frame);
                    apart(&self.old[old].at, &now) > NEAR || !self.is_same(old, new)
                })
            };
            let touched = found.iter().any(moved);
            let warn = |why: &str| {
                let text = format!("the joint `{}` {why}", item.name);
                let own = Diagnostic::warning("own-place", text);
                let help = "it stays as it is; check whether its place still fits the parts";
                self.text.at(own.help(help), item.named)
            };
            let frames = found.map(|own| own.map(|own| self.assembly.bodies()[own.1].frame));
            let wanted = match (&item.mark, found, frames) {
                (Some((Mark::Place { sum }, _)), [_, Some(_)], [_, Some(frame)])
                    if parent == "ground" =>
                {
                    if self.text.sum(item) != *sum {
                        if touched {
                            messages.push(warn("has a place of your own, and its part changed"));
                        }
                        continue;
                    }
                    ([Some(frame), None], None)
                }
                (
                    Some((Mark::Joint { features, sum }, _)),
                    [Some(a), Some(b)],
                    [Some(p), Some(c)],
                ) => {
                    if self.text.sum(item) != *sum {
                        if touched {
                            messages.push(warn("has a place of your own, and its parts changed"));
                        }
                        continue;
                    }
                    let own = [(a.1, parent, &p), (b.1, child, &c)];
                    match self.seated(item, own, features) {
                        Ok((seats, features, more)) => {
                            messages.extend(more);
                            (seats.map(Some), Some(features))
                        }
                        Err(errors) => {
                            messages.extend(errors);
                            continue;
                        }
                    }
                }
                _ => {
                    // Joints with a part that is gone are reported with it.
                    let there = ends.iter().zip(found).all(|(name, own)| {
                        own.is_some()
                            || !self.old.iter().any(|own| self.text.items[own.item].name == *name)
                    });
                    if touched && there {
                        messages.push(warn("is your own, and its parts changed"));
                    }
                    continue;
                }
            };
            edits.extend(self.reseat(item, &wanted.0, wanted.1));
        }
        self.messages.extend(messages);
        edits
    }

    /// Where an accepted joint is on the new parts.
    #[allow(clippy::type_complexity)]
    fn seated(
        &self,
        item: &Item,
        sides: [(usize, &str, &Frame); 2],
        features: &[Vec<Feature>; 2],
    ) -> Result<([Frame; 2], [Vec<Feature>; 2], Vec<Diagnostic>), Vec<Diagnostic>> {
        let mut new = features.clone();
        let mut messages = Vec::new();
        let own = [0, 1].map(|k| {
            let (body, name, _) = sides[k];
            let part = self.assembly.part(body);
            let first = seat(part, &item.name, &features[k]);
            let found = first.or_else(|error| {
                // Far away, but there is no other one of its kind.
                let only = only_axis(part, &features[k]).ok_or(error)?;
                let frame = seat(part, &item.name, std::slice::from_ref(&only))?;
                let text = format!(
                    "the feature of the joint `{}` on `{name}` was taken for the one at {}, which \
                     is the only one with this radius",
                    item.name,
                    crate::place(frame.position)
                );
                let own = Diagnostic::note("moved-feature", text);
                messages.push(self.text.at(own, item.named));
                new[k] = vec![only];
                Ok(frame)
            });
            found.map_err(|error: Diagnostic| {
                let text = format!(
                    "the joint `{}` keeps its old place, because its feature on `{name}` is gone: \
                     {}",
                    item.name, error.message
                );
                self.text.at(Diagnostic { message: text, ..error }, item.named)
            })
        });
        let [on, under] = match own {
            [Ok(a), Ok(b)] => [a, b],
            other => return Err(other.into_iter().filter_map(Result::err).collect()),
        };
        for (own, frame) in new.iter_mut().zip([&on, &under]) {
            if let [axis] = own.as_mut_slice()
                && distance(axis.near, frame.position) > NEAR / 1e3
                && axis.kind != FeatureKind::Face
            {
                axis.near = frame.position;
            }
        }
        // The two features must still be in one line.
        let [a, b] = [(sides[0].2, &on), (sides[1].2, &under)].map(|(body, own)| body.then(own));
        let z = |own: &Frame| own.rotation.map(|row| row[2]);
        let way = sub(b.position, a.position);
        let off = length(sub(way, scale(z(&a), dot(way, z(&a)))));
        let axis = |own: &[Feature]| matches!(own, [own] if own.kind == FeatureKind::Axis);
        let round = features.iter().all(|own| axis(own))
            || features[0].len() == 1 && item.kind != "fixed" && item.kind != "prismatic";
        let room = 0.15 * features[0][0].radius.unwrap_or(0.0) + 1e-6;
        let turned = dot(z(&a), z(&b)).abs() < 1.0 - 5e-7;
        if turned && (round || item.kind != "fixed") || round && off > room {
            let text = format!(
                "the features of the joint `{}` are no longer in one line: they are {} apart",
                item.name,
                mm(off)
            );
            let own = Diagnostic::warning("apart", text);
            let help = "it is now on the feature of the parent; check it";
            messages.push(self.text.at(own.help(help), item.named));
        }
        Ok((seats(sides[0].2, sides[1].2, &on), new, messages))
    }

    /// Changes the settings that say where a joint is.
    fn reseat(
        &self,
        item: &Item,
        seats: &[Option<Frame>; 2],
        features: Option<[Vec<Feature>; 2]>,
    ) -> Edits {
        let mut edits = Edits::new();
        let mut added = String::new();
        let axis = usize::from(item.kind != "fixed");
        for (k, (seat, side)) in seats.iter().zip(["parent", "child"]).enumerate() {
            let Some(seat) = seat else { continue };
            let wanted = seat_settings(seat, side);
            for (more, word, unit) in [(0, "on", "mm"), (2, "turn", "deg")] {
                let name = format!("{word}_{side}");
                let new = wanted.iter().find(|own| own.0 == name).map(|own| own.1.clone());
                let new = new.unwrap_or_else(|| format!("{{[0 0 0], '{unit}'}}"));
                let old = item.setting(&name, 2 + axis + k + more);
                let text = old.map_or("", |own| self.text.parse.text(own.value));
                let mut before = numbers(text);
                before.resize(3, 0.0);
                let same = before.iter().zip(numbers(&new)).all(|(a, b)| (a - b).abs() <= NEAR);
                if same {
                    continue;
                }
                match old {
                    Some(own) => edits.push((own.value, new)),
                    None => added.extend([", ", &name, " = ", &new]),
                }
            }
        }
        if !added.is_empty() {
            let end = item.value.end - 1;
            edits.push((Span::new(end, end), added));
        }
        // The number in the mark belongs to the new places.
        let mut own = self.text.source()[item.span.start..item.span.end].to_owned();
        let mut order: Vec<&(Span, String)> = edits.iter().collect();
        order.sort_by_key(|own| std::cmp::Reverse(own.0.start));
        for (span, new) in order {
            let range = span.start - item.span.start..span.end - item.span.start;
            own.replace_range(range, new);
        }
        let sum = sum(&format!("{own};"));
        if let Some((mark, span)) = &item.mark {
            let new = match features {
                Some(features) => Mark::Joint { features, sum },
                None => Mark::Place { sum },
            };
            if new.write() != mark.write() {
                edits.push((*span, new.write()));
            }
        }
        edits
    }

    /// Takes bodies away with the joints that kept their places, and makes a
    /// comment of all else that names them. The result are bodies that hang on
    /// nothing now.
    fn remove(
        &mut self,
        gone: &[usize],
        saved: &BTreeSet<usize>,
        edits: &mut Edits,
    ) -> Vec<String> {
        if gone.is_empty() {
            return Vec::new();
        }
        let items = &self.text.items;
        // Which items use each name, and where else it is used.
        let mut inside: BTreeMap<&str, Vec<usize>> = BTreeMap::new();
        let mut outside: BTreeMap<&str, Vec<Span>> = BTreeMap::new();
        let mut order: Vec<usize> = (0..items.len()).collect();
        order.sort_by_key(|k| items[*k].span.start);
        for (word, at) in self.text.used() {
            let place = order.partition_point(|k| items[*k].span.start <= at.start);
            let item = place.checked_sub(1).map(|own| order[own]);
            match item.filter(|k| at.end <= items[*k].span.end) {
                Some(k) if items[k].value.start <= at.start => {
                    inside.entry(word).or_default().push(k);
                }
                Some(_) => {}
                None => outside.entry(word).or_default().push(at),
            }
        }
        let mut homeless = Vec::new();
        let mut messages = Vec::new();
        let mut removed = Vec::new();
        let mut cut: Vec<Span> = Vec::new();
        let mut new = Edits::new();
        let mut done: BTreeSet<usize> = self.old.iter().map(|own| own.item).collect();
        done.extend(saved);
        for old in gone {
            let own = self.old[*old].item;
            let body = items[own].name.clone();
            let mut names: Vec<String> = vec![body.clone()];
            let mut silenced = Vec::new();
            cut.push(Span::new(items[own].span.start, self.text.end_of(&items[own])));
            new.extend(self.dropped(&items[own]));
            while let Some(name) = names.pop() {
                for k in inside.get(name.as_str()).into_iter().flatten() {
                    if !done.insert(*k) {
                        continue;
                    }
                    let item = &items[*k];
                    cut.push(Span::new(item.span.start, self.text.end_of(item)));
                    // Only what nobody changed goes without a trace.
                    let is_untouched = matches!(
                        item.mark, Some((Mark::Place { sum }, _)) if sum == self.text.sum(item)
                    );
                    if is_untouched && item.holds() == Some(&body) && !self.text.has_words(item) {
                        new.push(self.text.delete(item));
                        continue;
                    }
                    new.extend(self.text.silence(item));
                    silenced.push(item.name.clone());
                    if item.class == PartClass::Joints
                        && let Some([_, child]) = item.ends()
                        && child != body
                    {
                        homeless.push(child.to_owned());
                    }
                    if item.class != PartClass::Ports {
                        names.push(item.name.clone());
                    }
                }
            }
            // Equations and the like cannot be changed safely.
            for word in std::iter::once(&body).chain(&silenced) {
                for at in outside.get(word.as_str()).into_iter().flatten() {
                    let text = format!("the text still uses `{word}`, which is gone");
                    messages.push(self.text.at(Diagnostic::warning("unknown-name", text), *at));
                }
            }
            removed.push(Change::Removed { body, silenced });
        }
        // Edits inside of what is a comment now would overlap with it.
        cut.sort_by_key(|own| own.start);
        edits.retain(|(at, _)| {
            let place = cut.partition_point(|own| own.start <= at.start);
            place == 0 || at.end > cut[place - 1].end
        });
        edits.extend(new);
        let gone: BTreeSet<&str> = gone.iter().map(|own| self.item(*own).name.as_str()).collect();
        // A body of the user that is a comment now needs no place.
        let there = |own: &String| {
            let k =
                items.iter().position(|item| item.class == PartClass::Bodies && item.name == *own);
            k.is_some_and(|k| cut.iter().all(|cut| cut.start != items[k].span.start))
        };
        homeless.retain(|own| !gone.contains(own.as_str()) && there(own));
        self.messages.extend(messages);
        self.changes.extend(removed);
        homeless
    }

    /// A body that is gone. One that someone changed stays as a comment.
    fn dropped(&self, item: &Item) -> Edits {
        let plain = self.is_plain(item) || item.copied().is_some() && item.settings.len() == 1;
        if plain && !self.text.has_words(item) {
            vec![self.text.delete(item)]
        } else {
            self.text.silence(item)
        }
    }

    /// Adds bodies for new uses of parts, and places for all that hang on
    /// nothing.
    fn add(
        &mut self,
        text: &str,
        taken: &BTreeSet<usize>,
        homeless: &[String],
        mut declared: BTreeMap<usize, String>,
    ) -> Result<String, Vec<Diagnostic>> {
        let text = Text::new(text)?;
        let mut names = Names::new(text.words().map(|own| own.0.to_owned()));
        let (mut bodies, mut joints, mut errors) = (Vec::new(), Vec::new(), Vec::new());
        for name in homeless {
            let Some((_, new)) = self.frame(name) else {
                let text = format!("`{name}` hangs on nothing now, and its place is not known");
                let own = Diagnostic::warning("no-joint", text);
                self.messages.push(own.help("write a joint for it"));
                continue;
            };
            let joint = names.make(&format!("{name}_place"), "place");
            joints.push(place(&joint, name, &self.assembly.bodies()[new].frame));
        }
        for (k, own) in self.assembly.bodies().iter().enumerate() {
            if taken.contains(&k) {
                continue;
            }
            let name = names.make(&own.name, "part");
            let (value, shape) = match declared.get(&own.part) {
                Some(first) => (format!("copy({first})"), None),
                None => match self.declaration(own.part) {
                    Ok(own) => own,
                    Err(error) => {
                        errors.push(error);
                        continue;
                    }
                },
            };
            declared.entry(own.part).or_insert_with(|| name.clone());
            bodies.push(body(&name, &value, &self.assembly.body_mark(k, shape)));
            let joint = names.make(&format!("{name}_place"), "place");
            joints.push(place(&joint, &name, &own.frame));
            self.changes.push(Change::Added { body: name });
        }
        if !errors.is_empty() {
            return Err(errors);
        }
        let mut edits = Edits::new();
        edits.extend(text.add(PartClass::Bodies, &bodies));
        edits.extend(text.add(PartClass::Joints, &joints));
        text.changed(edits)
    }
}

/// The only pin or hole of a part with the radius of a feature.
fn only_axis(part: &Part, features: &[Feature]) -> Option<Feature> {
    let [Feature { kind: FeatureKind::Axis, radius: Some(wanted), .. }] = features else {
        return None;
    };
    let rods = Pieces::new(part).ok()?.rods;
    let mut same = rods.iter().filter(|own| (own.radius - wanted).abs() <= 1e-3 * wanted);
    let own = same.next()?;
    same.next().is_none().then(|| Feature::axis(own.middle).radius(own.radius))
}

/// Whether a body says its mass, so that others can be copies of it.
fn has_mass(item: &Item) -> bool {
    !["copy", "beam", "massless", "world"].contains(&item.kind.as_str())
}
