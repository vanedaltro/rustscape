//! Puts chosen joints into the text of a mechanism.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;

use rustscape_ir::Diagnostic;
use rustscape_lang::syntax::Span;
use rustscape_lang::syntax::ast::PartClass;
use rustscape_multibody::Frame;

use crate::assembly::{Names, is_name};
use crate::propose::{JointKind, Proposal};
use crate::text::{Item, Mark, Text, frame, refused, seat_settings, six};
use crate::update::drawing;
use crate::write::{sum, without_joint};
use crate::{Assembly, Written};

/// How far a place may be from the one in the text, in mm or degrees.
const NEAR: f64 = 1e-6;

/// A proposal that the user wants, perhaps with changes.
#[derive(Debug, Clone, PartialEq)]
pub struct Chosen<'a> {
    /// The proposal.
    pub proposal: &'a Proposal,
    /// What the joint is, which can differ from what was proposed.
    pub kind: JointKind,
    /// Its name; one is made if there is none.
    pub name: Option<String>,
}

impl<'a> Chosen<'a> {
    /// The joint as it was proposed.
    #[must_use]
    pub fn new(proposal: &'a Proposal) -> Self {
        Self { proposal, kind: proposal.kind, name: None }
    }

    /// The same with a name.
    #[must_use]
    pub fn named(self, name: &str) -> Self {
        Self { name: Some(name.into()), ..self }
    }

    /// The same as another kind of joint.
    #[must_use]
    pub fn of_kind(self, kind: JointKind) -> Self {
        Self { kind, ..self }
    }
}

/// The settings of a joint: where it is on the parent and on the child, such
/// that both stay at their places in the file.
pub(crate) fn seats(parent: &Frame, child: &Frame, on_parent: &Frame) -> [Frame; 2] {
    // From the rounded numbers, so that the text gives exactly this.
    let on_parent = frame(six(on_parent));
    [on_parent, child.inverse().then(&parent.then(&on_parent))]
}

/// The text of a joint, without `;`.
fn joint(name: &str, kind: JointKind, bodies: [&str; 2], seats: &[Frame; 2]) -> String {
    let axis = if kind == JointKind::Fixed { "" } else { ", [0 0 1]" };
    let mut own = format!("{name} = {}({}, {}{axis}", kind.word(), bodies[0], bodies[1]);
    for (seat, side) in seats.iter().zip(["parent", "child"]) {
        let settings: Vec<String> = seat_settings(seat, side)
            .into_iter()
            .map(|(name, value)| format!("{name} = {value}"))
            .collect();
        if !settings.is_empty() {
            let _ = write!(own, ", ...\n    {}", settings.join(", "));
        }
    }
    own + ")"
}

/// Which use of a part each body of a text is.
pub(crate) fn uses(assembly: &Assembly, text: &Text) -> BTreeMap<usize, String> {
    let mut found = BTreeMap::new();
    let mut waiting: BTreeMap<&str, Vec<usize>> = BTreeMap::new();
    for (k, own) in assembly.bodies().iter().enumerate() {
        waiting.entry(&own.path).or_default().push(k);
    }
    for item in &text.items {
        let Some((Mark::Body { path, at, .. }, _)) = &item.mark else { continue };
        let Some(all) = waiting.get_mut(path.as_str()) else { continue };
        let same = |k: &usize| {
            let own = six(&assembly.bodies()[*k].frame);
            own.iter().zip(at).all(|(a, b)| (a - b).abs() <= NEAR)
        };
        if let Some(place) = all.iter().position(same) {
            found.insert(all.remove(place), item.name.clone());
        }
    }
    found
}

/// A joint to be put in: its two bodies and its name, which can be empty.
type Open<'a> = (&'a Chosen<'a>, [&'a str; 2], String);

/// Which body carries each one.
struct Tree<'t> {
    /// Its parent, the joint, and whether that only keeps its place.
    above: BTreeMap<&'t str, (&'t str, &'t Item)>,
    /// What new joints change.
    new: BTreeMap<String, String>,
}

impl<'t> Tree<'t> {
    fn new(text: &'t Text) -> Self {
        let joints = text.items.iter().filter(|own| own.class == PartClass::Joints);
        let above = joints.filter_map(|own| own.ends().map(|[a, b]| (b, (a, own)))).collect();
        Self { above, new: BTreeMap::new() }
    }

    /// The joint that only keeps a body at its place.
    fn waits(&self, body: &str) -> Option<&'t Item> {
        if self.new.contains_key(body) {
            return None;
        }
        let (_, item) = self.above.get(body)?;
        item.holds().is_some().then_some(*item)
    }

    /// Whether other bodies hang on one.
    fn carries(&self, body: &str) -> bool {
        self.new.values().any(|own| own == body)
            || self
                .above
                .iter()
                .any(|(own, (above, _))| *above == body && !self.new.contains_key(*own))
    }

    /// The last body on the way to the ground.
    fn root<'b>(&'b self, body: &'b str) -> &'b str {
        let mut own = body;
        for _ in 0..=self.above.len() + self.new.len() {
            let above = match self.new.get(own) {
                Some(above) => above.as_str(),
                None => self.above.get(own).map_or("ground", |own| own.0),
            };
            if above == "ground" {
                return own;
            }
            own = above;
        }
        own
    }
}

impl Assembly {
    /// Puts joints into a text that [`write`](Self::write) made and that may
    /// have been changed since. Everything else in it stays as it is.
    ///
    /// Each body hangs on one that is nearer to the ground. `base` names the
    /// body from which the others are reached; it keeps its place. It can be
    /// left out if the text already says which of two bodies hangs on the
    /// other. A joint between bodies that are connected already closes a loop
    /// and goes to `constraints`.
    ///
    /// # Errors
    ///
    /// Fails if a body of the proposal is not in the text at its place in the
    /// file, if two bodies are joined already, if a name cannot be used, or if
    /// it is not clear which body hangs on the other.
    pub fn accept(
        &self,
        text: &str,
        chosen: &[Chosen],
        base: Option<&str>,
    ) -> Result<Written, Vec<Diagnostic>> {
        let text = Text::new(text)?;
        let known = uses(self, &text);
        let mut tree = Tree::new(&text);
        if let Some(base) = base
            && !text.items.iter().any(|own| own.class == PartClass::Bodies && own.name == base)
        {
            let text = format!("the text has no body `{base}`");
            return Err(vec![Diagnostic::error("unknown-name", text)]);
        }
        let mut names = Names::new(text.words().map(|own| own.0.to_owned()));
        let mut open = self.opened(&text, &known, chosen)?;
        for (_, _, name) in &open {
            names.take(name);
        }

        let mut edits: Vec<(Span, String)> = Vec::new();
        let mut closing = Vec::new();
        while !open.is_empty() {
            // First what hangs on something that has its place for certain.
            let next = open.iter().enumerate().find_map(|(k, (_, [a, b], _))| {
                let side = [[*a, *b], [*b, *a]].into_iter().find(|[parent, child]| {
                    let root = tree.root(parent);
                    let chosen = base.is_none() && tree.carries(root) && !tree.carries(child);
                    let certain = Some(root) == base || tree.waits(root).is_none() || chosen;
                    certain && Some(*child) != base && tree.waits(child).is_some() && root != *child
                });
                side.map(|own| (k, own))
            });
            let next = next.or_else(|| {
                // A loop, once no body is left that hangs on nothing.
                let same = |own: &Open| {
                    let [a, b] = own.1;
                    let fixed = |own: &str| Some(own) == base || tree.waits(own).is_none();
                    tree.root(a) == tree.root(b) || (fixed(tree.root(a)) && fixed(tree.root(b)))
                };
                open.iter().position(same).map(|k| (k, open[k].1))
            });
            let Some((k, [parent, child])) = next else {
                let (_, [a, b], _) = &open[0];
                let message = format!(
                    "it is not clear which of `{a}` and `{b}` hangs on the other, because both \
                     only have their places in the file"
                );
                let help = match base {
                    Some(base) => format!("first accept joints that lead there from `{base}`"),
                    None => "name the body from which the others are reached as `base`".into(),
                };
                return Err(vec![Diagnostic::error("ambiguous-joint", message).help(help)]);
            };
            let (own, ends, name) = open.remove(k);
            let sides = own.proposal.sides.each_ref();
            let [on, under] = if ends[0] == parent { sides } else { [sides[1], sides[0]] };
            let frames = [on, under].map(|own| self.bodies()[own.body].frame);
            let seats = seats(&frames[0], &frames[1], &on.frame);
            let loops = tree.waits(child).is_none() || tree.root(parent) == tree.root(child);
            let name = if name.is_empty() {
                names.make(&format!("{child}_{}", own.kind.name()), "joint")
            } else {
                name
            };
            let item = joint(&name, own.kind, [parent, child], &seats);
            let features = [on.features.clone(), under.features.clone()];
            let mark = Mark::Joint { features, sum: sum(&item) }.write();
            if loops {
                closing.push(format!("{item};  % {mark}"));
                continue;
            }
            let old = tree.waits(child).ok_or_else(|| vec![refused("a body has no place")])?;
            edits.extend(replaced(&text, old, &name, &item, &mark));
            tree.new.insert(child.to_owned(), parent.to_owned());
        }
        edits.extend(text.add(PartClass::Constraints, &closing));
        let new = text.changed(edits)?;
        let messages = without_joint(&Text::new(&new)?).into_iter().collect();
        Ok(Written { text: new, messages })
    }

    /// The path of the STEP file from which a text has its parts, as it names it,
    /// or nothing if it names none.
    ///
    /// # Errors
    ///
    /// Fails if the text cannot be read.
    pub fn file_of(text: &str) -> Result<Option<String>, Vec<Diagnostic>> {
        let text = Text::new(text)?;
        Ok(text.items.iter().find_map(|item| {
            let Some((Mark::Body { .. }, _)) = &item.mark else { return None };
            let file = item.setting("file", 0).filter(|_| item.kind == "mesh")?;
            Some(drawing(file.text.as_deref()?)?.0.to_owned())
        }))
    }

    /// Which of some proposals a text can still take: those whose two bodies it
    /// has at their places, not joined yet.
    ///
    /// # Errors
    ///
    /// Fails if the text cannot be read.
    pub fn open(&self, text: &str, proposals: &[Proposal]) -> Result<Vec<usize>, Vec<Diagnostic>> {
        let text = Text::new(text)?;
        let known = uses(self, &text);
        let is_open = |own: &Proposal| {
            let ends = own.sides.each_ref().map(|side| known.get(&side.body));
            let [Some(a), Some(b)] = ends else { return false };
            joined(&text, a, b).is_none()
        };
        Ok((0..proposals.len()).filter(|k| is_open(&proposals[*k])).collect())
    }

    /// The chosen joints with their bodies and names, if all of that fits.
    fn opened<'a>(
        &self,
        text: &Text,
        known: &'a BTreeMap<usize, String>,
        chosen: &'a [Chosen<'a>],
    ) -> Result<Vec<Open<'a>>, Vec<Diagnostic>> {
        let mut errors = Vec::new();
        let mut open: Vec<Open> = Vec::new();
        let mut given = BTreeSet::new();
        for own in chosen {
            let ends = own.proposal.sides.each_ref().map(|side| known.get(&side.body));
            let [Some(a), Some(b)] = ends else {
                errors.push(self.not_there(own.proposal, ends.map(|own| own.is_none())));
                continue;
            };
            let (a, b) = (a.as_str(), b.as_str());
            if let Some(item) = joined(text, a, b) {
                let message = format!("`{a}` and `{b}` are joined already by `{}`", item.name);
                errors.push(text.at(refused(message), item.named));
                continue;
            }
            if open.iter().any(|own| own.1 == [a, b] || own.1 == [b, a]) {
                errors.push(refused(format!("`{a}` and `{b}` are to be joined twice")));
                continue;
            }
            let name = match &own.name {
                Some(name) => {
                    let used = text.words().any(|own| own.0 == name) || !given.insert(name);
                    if used || !is_name(name) || name == "ground" {
                        let why = if used { "is used already" } else { "cannot be a name" };
                        let message = format!("`{name}` {why}");
                        errors.push(Diagnostic::error("invalid-name", message));
                    }
                    name.clone()
                }
                None => String::new(),
            };
            open.push((own, [a, b], name));
        }
        if !errors.is_empty() {
            return Err(errors);
        }
        Ok(open)
    }

    fn not_there(&self, proposal: &Proposal, missing: [bool; 2]) -> Diagnostic {
        let names = proposal.sides.iter().zip(missing).filter(|own| own.1);
        let names =
            names.map(|(own, _)| self.bodies().get(own.body).map_or("?", |own| own.path.as_str()));
        let names = names.map(|own| format!("`{own}`")).collect::<Vec<_>>().join(" and ");
        let text = format!("the text does not have {names} at the place in the file");
        refused(text).help("bring the text up to date with the file first")
    }
}

/// What joins two bodies already.
fn joined<'t>(text: &'t Text, a: &str, b: &str) -> Option<&'t Item> {
    text.items.iter().find(|item| {
        matches!(item.class, PartClass::Joints | PartClass::Constraints)
            && item.ends().is_some_and(|ends| ends == [a, b] || ends == [b, a])
    })
}

/// Puts a joint in place of the one that kept a body at its place. What the
/// user wrote behind it stays.
fn replaced(text: &Text, old: &Item, name: &str, item: &str, mark: &str) -> Vec<(Span, String)> {
    let start = text.source()[..old.span.start].rfind(['\n', '\r']).map_or(0, |own| own + 1);
    let indent: String =
        text.source()[start..].chars().take_while(|own| [' ', '\t'].contains(own)).collect();
    let item = item.replace('\n', &format!("{}{indent}", text.newline()));
    let mut edits = vec![(old.span, item)];
    if let Some((_, span)) = &old.mark {
        edits.push((*span, mark.to_owned()));
    }
    // Something else may name the old joint, such as a sensor.
    let other = text.words().filter(|(word, at)| *word == old.name && *at != old.named);
    edits.extend(other.map(|(_, at)| (at, name.to_owned())));
    edits
}
