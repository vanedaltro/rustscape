//! Natures and disciplines: what potential and flow mean.

use std::collections::HashMap;
use std::sync::Arc;

use super::session::Session;
use super::unit::Unit;
use super::value::{Type, Value};
use crate::report::{Outcome, closest};
use crate::syntax::{Kind, Leaf, Node, Place};

/// The position of a nature in [`Natures::natures`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct NatureId(pub u32);

/// The position of a discipline in [`Natures::disciplines`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct DisciplineId(pub u32);

/// A physical quantity.
#[derive(Debug, Clone, PartialEq)]
pub struct Nature {
    /// Its name. A discipline that changes a nature makes a new one, whose
    /// name is that of the discipline with `.potential` or `.flow`.
    pub name: Arc<str>,
    /// The nature from which all related ones are derived.
    pub base: NatureId,
    /// The name of its access function.
    pub access: Arc<str>,
    /// The unit as the program writes it.
    pub units: Arc<str>,
    /// Differences below this do not matter.
    pub abstol: f64,
    /// The nature of its integral over time.
    pub idt: NatureId,
    /// The nature of its derivative with respect to time.
    pub ddt: NatureId,
    /// Other attributes.
    pub attributes: Vec<(Arc<str>, Value)>,
    /// Where it is declared.
    pub place: Place,
}

/// Whether signals are continuous.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Domain {
    /// An analog signal.
    Continuous,
    /// A digital signal.
    Discrete,
}

/// The kind of a net.
#[derive(Debug, Clone, PartialEq)]
pub struct Discipline {
    /// Its name.
    pub name: Arc<str>,
    /// The nature of the potential.
    pub potential: Option<NatureId>,
    /// The nature of the flow.
    pub flow: Option<NatureId>,
    /// Nothing if the connections decide it.
    pub domain: Option<Domain>,
    /// Where it is declared.
    pub place: Place,
}

/// All natures and disciplines of a program.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Natures {
    natures: Vec<Nature>,
    disciplines: Vec<Discipline>,
}

impl std::ops::Index<NatureId> for Natures {
    type Output = Nature;

    fn index(&self, id: NatureId) -> &Nature {
        &self.natures[id.0 as usize]
    }
}

impl std::ops::Index<DisciplineId> for Natures {
    type Output = Discipline;

    fn index(&self, id: DisciplineId) -> &Discipline {
        &self.disciplines[id.0 as usize]
    }
}

impl Natures {
    /// All natures.
    #[must_use]
    pub fn natures(&self) -> &[Nature] {
        &self.natures
    }

    /// All disciplines.
    #[must_use]
    pub fn disciplines(&self) -> &[Discipline] {
        &self.disciplines
    }

    /// The discipline with a name.
    #[must_use]
    pub fn discipline(&self, name: &str) -> Option<DisciplineId> {
        let position = self.disciplines.iter().position(|other| &*other.name == name)?;
        u32::try_from(position).ok().map(DisciplineId)
    }

    /// The nature with a name.
    #[must_use]
    pub fn nature(&self, name: &str) -> Option<NatureId> {
        let position = self.natures.iter().position(|other| &*other.name == name)?;
        u32::try_from(position).ok().map(NatureId)
    }

    /// The nature of the potential or flow of a discipline.
    #[must_use]
    pub fn bound(&self, discipline: DisciplineId, flow: bool) -> Option<NatureId> {
        let discipline = &self[discipline];
        if flow { discipline.flow } else { discipline.potential }
    }

    /// Whether nets of two disciplines can be connected.
    #[must_use]
    pub fn compatible(&self, a: DisciplineId, b: DisciplineId) -> bool {
        let (left, right) = (&self[a], &self[b]);
        let natures = |a: Option<NatureId>, b: Option<NatureId>| match (a, b) {
            (Some(a), Some(b)) => {
                let (a, b) = (&self[a], &self[b]);
                a.base == b.base || a.units == b.units
            }
            _ => true,
        };
        a == b
            || left.domain.is_none()
            || right.domain.is_none()
            || left.domain == right.domain
                && natures(left.potential, right.potential)
                && natures(left.flow, right.flow)
    }

    /// Finds and checks the declarations of a program.
    pub(crate) fn new(session: &Session<'_>) -> Self {
        let mut builder = Builder {
            session,
            unit: Unit::empty(session),
            result: Self::default(),
            links: Vec::new(),
            names: HashMap::new(),
        };
        for node in session.tree.root().nodes() {
            match node.kind() {
                Kind::Nature => builder.nature(node),
                Kind::Discipline => builder.discipline(node),
                _ => {}
            }
        }
        builder.link();
        builder.result
    }
}

/// A nature that another one names as its integral or derivative.
struct Link<'t> {
    nature: NatureId,
    /// The derivative and not the integral.
    ddt: bool,
    name: Leaf<'t>,
}

struct Builder<'s, 't> {
    session: &'s Session<'t>,
    unit: Unit<'s, 't>,
    result: Natures,
    links: Vec<Link<'t>>,
    names: HashMap<&'t str, Place>,
}

/// The attributes that a base nature must have.
#[derive(Default)]
struct Required {
    access: Option<Arc<str>>,
    units: Option<Arc<str>>,
    abstol: Option<f64>,
}

impl<'t> Builder<'_, 't> {
    fn declare(&mut self, node: Node<'t>) -> Option<Arc<str>> {
        let name = node.name()?;
        if let Some(first) = self.names.get(name.text()) {
            self.session.duplicate(name.place(), name.text(), *first);
            return None;
        }
        self.names.insert(name.text(), name.place());
        Some(name.text().into())
    }

    fn nature(&mut self, node: Node<'t>) {
        let Some(name) = self.declare(node) else { return };
        let id = NatureId(crate::source::to_u32(self.result.natures.len()));
        let parent = node.child(Kind::Name).and_then(|parent| self.parent(parent));
        let derived = node.child(Kind::Name).is_some();
        let mut required = Required::default();
        let mut nature = Nature {
            name,
            base: id,
            access: "".into(),
            units: "".into(),
            abstol: 1e-6,
            idt: id,
            ddt: id,
            attributes: Vec::new(),
            place: node.place(),
        };
        if let Some(parent) = parent {
            let from = self.result[parent].clone();
            let own = |other: NatureId| if other == parent { id } else { other };
            nature = Nature {
                name: nature.name,
                idt: own(from.idt),
                ddt: own(from.ddt),
                place: nature.place,
                ..from
            };
        }
        self.result.natures.push(nature);
        let mut seen: Vec<&str> = Vec::new();
        for item in node.all(Kind::NatureItem) {
            let Some(leaf) = item.leaves().next() else { continue };
            if seen.contains(&leaf.text()) {
                let message = format!("the attribute `{}` is given twice", leaf.text());
                self.session.error(leaf.place(), "duplicate-name", message);
                continue;
            }
            seen.push(leaf.text());
            let fixed = matches!(leaf.raw(), "access" | "units");
            if derived && fixed {
                let message = format!("a derived nature cannot change `{}`", leaf.raw());
                self.session.error(leaf.place(), "invalid-nature", message);
                continue;
            }
            let _ = self.attribute(id, item, &mut required);
        }
        if !derived {
            self.require(id, node, &required);
        }
    }

    /// The nature that is named after a colon.
    fn parent(&self, name: Node<'t>) -> Option<NatureId> {
        let words: Vec<Leaf<'_>> = name.leaves().filter(|leaf| !leaf.is(".")).collect();
        let found = match words.as_slice() {
            [nature] => self.result.nature(nature.text()),
            [discipline, bound] if bound.is("potential") || bound.is("flow") => {
                let id = self.result.discipline(discipline.text());
                id.and_then(|id| self.result.bound(id, bound.is("flow")))
            }
            _ => None,
        };
        if found.is_none() {
            let message = format!("there is no nature `{}` before this place", name.text());
            self.session.error(name.place(), "unknown-nature", message);
        }
        found
    }

    fn require(&mut self, id: NatureId, node: Node<'t>, required: &Required) {
        let missing: Vec<&str> = [
            (required.abstol.is_none(), "abstol"),
            (required.access.is_none(), "access"),
            (required.units.is_none(), "units"),
        ]
        .into_iter()
        .filter_map(|(missing, name)| missing.then_some(name))
        .collect();
        let place = node.name().map_or(node.place(), Leaf::place);
        if !missing.is_empty() && !node.nodes().any(|child| child.kind() == Kind::Error) {
            let message = format!("the nature has no `{}`", missing.join("` and no `"));
            self.session.error(place, "invalid-nature", message);
        }
        let access = self.result[id].access.clone();
        let same = self.result.natures[..id.0 as usize]
            .iter()
            .find(|other| !access.is_empty() && other.access == access);
        if let Some(other) = same {
            let message = format!("the nature `{}` has the access function `{access}`", other.name);
            let help = "derive one of the natures from the other, or choose another name";
            self.session.error_help(place, "invalid-nature", message, help);
        }
    }

    /// Reads one attribute of a nature.
    fn attribute(&mut self, id: NatureId, item: Node<'t>, required: &mut Required) -> Outcome {
        let Some(name) = item.leaves().next() else { return Ok(()) };
        let Some(value) = item.expressions().next() else { return Ok(()) };
        let word = value
            .leaves()
            .next()
            .filter(|_| value.kind() == Kind::Name && value.children().count() == 1);
        let session = self.session;
        let nature = id.0 as usize;
        match name.raw() {
            "access" | "idt_nature" | "ddt_nature" => {
                let Some(word) = word else {
                    let message = format!("`{}` must be a name without quotes", name.raw());
                    return Err(session.error(value.place(), "invalid-nature", message));
                };
                if name.is("access") {
                    let access: Arc<str> = word.text().into();
                    self.result.natures[nature].access = Arc::clone(&access);
                    required.access = Some(access);
                } else {
                    let ddt = name.is("ddt_nature");
                    self.links.push(Link { nature: id, ddt, name: word });
                }
            }
            "units" => {
                let units = self.unit.constant_as(value, Type::String)?;
                if let Value::String(units) = units {
                    self.result.natures[nature].units = Arc::clone(&units);
                    required.units = Some(units);
                }
            }
            "abstol" => {
                // An error is reported, but the attribute is there.
                required.abstol = Some(0.0);
                let abstol = self.unit.constant_as(value, Type::Real)?.real().unwrap_or(0.0);
                if abstol <= 0.0 {
                    let message = "the tolerance `abstol` must be positive";
                    return Err(session.error(value.place(), "invalid-value", message));
                }
                self.result.natures[nature].abstol = abstol;
            }
            _ => {
                let value = self.unit.constant(value)?;
                let attributes = &mut self.result.natures[nature].attributes;
                attributes.retain(|(other, _)| **other != *name.text());
                attributes.push((name.text().into(), value));
            }
        }
        Ok(())
    }

    fn discipline(&mut self, node: Node<'t>) {
        let Some(name) = self.declare(node) else { return };
        let mut result =
            Discipline { name, potential: None, flow: None, domain: None, place: node.place() };
        let mut changes: [Vec<Node<'t>>; 2] = [Vec::new(), Vec::new()];
        for item in node.all(Kind::DisciplineItem) {
            let Some(word) = item.leaves().next() else { continue };
            if word.is("domain") {
                if result.domain.is_some() {
                    self.session.error(word.place(), "duplicate-name", "`domain` is given twice");
                }
                let discrete = item.has("discrete");
                result.domain = Some(if discrete { Domain::Discrete } else { Domain::Continuous });
                continue;
            }
            let flow = word.is("flow");
            if let Some(change) = item.child(Kind::NatureItem) {
                changes[usize::from(flow)].push(change);
                continue;
            }
            let Some(name) = item.name() else { continue };
            let id = self.result.nature(name.text());
            if id.is_none() {
                self.unknown_nature(name);
            }
            let slot = if flow { &mut result.flow } else { &mut result.potential };
            if slot.is_some() {
                let message = format!("`{}` is given twice", word.raw());
                self.session.error(word.place(), "duplicate-name", message);
            }
            *slot = id;
        }
        self.check_discipline(&mut result, node);
        for (flow, items) in changes.into_iter().enumerate() {
            let slot = if flow == 1 { &mut result.flow } else { &mut result.potential };
            self.change(&result.name.clone(), slot, flow == 1, &items);
        }
        self.result.disciplines.push(result);
    }

    fn check_discipline(&self, result: &mut Discipline, node: Node<'t>) {
        let place = node.name().map_or(node.place(), Leaf::place);
        let bound = result.potential.is_some() || result.flow.is_some();
        if bound && result.domain == Some(Domain::Discrete) {
            let message = "a discipline with the domain `discrete` cannot have natures";
            self.session.error(place, "invalid-discipline", message);
        }
        if bound {
            result.domain = Some(result.domain.unwrap_or(Domain::Continuous));
        }
        if result.potential.is_some() && result.potential == result.flow {
            let message = "potential and flow have the same nature";
            self.session.error(place, "invalid-discipline", message);
        }
    }

    /// Makes a new nature for the attributes that a discipline changes.
    fn change(&mut self, name: &str, slot: &mut Option<NatureId>, flow: bool, items: &[Node<'t>]) {
        let Some(first) = items.first() else { return };
        let word = if flow { "flow" } else { "potential" };
        let Some(parent) = *slot else {
            let message = format!("the discipline has no `{word}` whose attributes could change");
            self.session.error(first.place(), "invalid-discipline", message);
            return;
        };
        let id = NatureId(crate::source::to_u32(self.result.natures.len()));
        let from = self.result[parent].clone();
        self.result.natures.push(Nature {
            name: format!("{name}.{word}").into(),
            place: first.place(),
            ..from
        });
        *slot = Some(id);
        for item in items {
            let Some(leaf) = item.leaves().next() else { continue };
            if matches!(leaf.raw(), "access" | "units") {
                let message = format!("a discipline cannot change `{}`", leaf.raw());
                self.session.error(leaf.place(), "invalid-discipline", message);
            } else {
                let _ = self.attribute(id, *item, &mut Required::default());
            }
        }
    }

    fn unknown_nature(&self, name: Leaf<'t>) {
        let message = format!("there is no nature `{}`", name.text());
        let known = self.result.natures.iter().map(|nature| &*nature.name);
        match closest(name.text(), known) {
            Some(near) => {
                let help = format!("did you mean `{near}`?");
                self.session.error_help(name.place(), "unknown-nature", message, help);
            }
            None => {
                self.session.error(name.place(), "unknown-nature", message);
            }
        }
    }

    /// Connects natures with those of their integrals and derivatives, which
    /// may be declared later.
    fn link(&mut self) {
        for link in std::mem::take(&mut self.links) {
            let Some(target) = self.result.nature(link.name.text()) else {
                self.unknown_nature(link.name);
                continue;
            };
            let nature = &self.result[link.nature];
            let before = if link.ddt { nature.ddt } else { nature.idt };
            let derived = nature.base != link.nature;
            if derived && self.result[before].base != self.result[target].base {
                let message = "a derived nature must keep a related nature here";
                self.session.error(link.name.place(), "invalid-nature", message);
                continue;
            }
            let nature = &mut self.result.natures[link.nature.0 as usize];
            *(if link.ddt { &mut nature.ddt } else { &mut nature.idt }) = target;
        }
    }
}

/// Whether a discipline has a potential and a flow, if it is continuous.
pub(super) fn natures_of(node: Node<'_>) -> [bool; 2] {
    let items = || node.all(Kind::DisciplineItem);
    let discrete = items().any(|item| item.has("domain") && item.has("discrete"));
    ["potential", "flow"].map(|word| {
        !discrete && items().any(|item| item.has(word) && item.child(Kind::NatureItem).is_none())
    })
}
