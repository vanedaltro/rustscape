//! Builds the instances of a design from its uppermost modules.
//!
//! First the tree of instances is made, in which instances with the same
//! parameters share one module. Then the connections are followed to find the
//! nodes of the design, and last the analog blocks are checked, which can
//! refer to all other instances.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::fmt::Write;
use std::rc::Rc;
use std::sync::Arc;

use rustscape_ir::Diagnostic;

use super::design::{Design, connect};
use super::instance::{Given, Target};
use super::module::{BranchKind, InstanceId, RemoteBranch};
use super::name::{Location, Segment};
use super::nature::DisciplineId;
use super::paramset::{Chosen, Wish, choose};
use super::session::{MAX_ELEMENTS, Session};
use super::structure::{Request, build};
use super::system::SystemValues;
use super::unit::{Above, Position, Symbol, Unit};
use crate::report::{Outcome, Reported};
use crate::syntax::{Element, Kind, Node, Place};

/// Instances within instances.
const MAX_DEPTH: usize = 200;

/// Instances of one design.
const MAX_INSTANCES: usize = 1_000_000;

/// What a module with its own parameter values needs beside its arrays, in
/// elements: it allows about 130,000 different ones in a design.
const VARIANT_SIZE: usize = 64;

/// How often the design is built again for `defparam`s that change which
/// instances there are.
const MAX_ROUNDS: usize = 16;

/// An uppermost module.
pub(crate) struct Top<'t> {
    pub name: String,
    pub target: Target<'t>,
    pub given: Vec<Given>,
    /// Whether it is meant to run. Otherwise it is only checked, and default
    /// values may be out of range.
    pub instantiated: bool,
    pub place: Place,
}

/// One instance.
#[derive(Clone)]
pub(crate) struct Slot<'t> {
    pub path: String,
    pub name: String,
    pub parent: Option<InstanceId>,
    pub module: Node<'t>,
    /// Its checked module in [`World::units`].
    pub unit: usize,
    /// Which child of its parent it is, and its position in an array.
    pub child: Option<(usize, usize)>,
    /// Its paramsets in [`Tree::chosen`].
    pub chosen: Option<usize>,
    pub place: Place,
}

/// All instances with their modules.
pub(crate) struct World<'s, 't> {
    pub slots: Vec<Slot<'t>>,
    pub units: Vec<Rc<Unit<'s, 't>>>,
    pub by_path: HashMap<String, InstanceId>,
}

impl<'s, 't> World<'s, 't> {
    pub fn unit(&self, instance: InstanceId) -> &Unit<'s, 't> {
        &self.units[self.slots[instance.index()].unit]
    }

    pub fn find(&self, path: &str) -> Option<InstanceId> {
        self.by_path.get(path).copied()
    }

    pub fn parent(&self, instance: InstanceId) -> Option<InstanceId> {
        self.slots[instance.index()].parent
    }

    /// The names of an instance and those around it, separated by points.
    pub fn path(&self, instance: InstanceId) -> &str {
        &self.slots[instance.index()].path
    }

    pub fn module_name(&self, instance: InstanceId) -> &str {
        &self.unit(instance).module.name
    }

    /// Makes new modules from the present ones.
    fn map(
        self: &Rc<Self>,
        mut change: impl FnMut(&mut Unit<'s, 't>, InstanceId),
    ) -> Vec<Rc<Unit<'s, 't>>> {
        let mut first: Vec<Option<InstanceId>> = vec![None; self.units.len()];
        for (index, slot) in self.slots.iter().enumerate() {
            first[slot.unit].get_or_insert(InstanceId::new(index));
        }
        let pairs = self.units.iter().zip(first);
        pairs
            .map(|(unit, instance)| {
                let Some(instance) = instance else { return Rc::clone(unit) };
                let mut unit = (**unit).clone();
                unit.position = Some(Position { world: Rc::clone(self), instance });
                change(&mut unit, instance);
                unit.position = None;
                Rc::new(unit)
            })
            .collect()
    }
}

/// An instance that must still be made.
struct Pending<'t> {
    path: String,
    name: String,
    parent: Option<InstanceId>,
    child: Option<(usize, usize)>,
    target: Target<'t>,
    given: Vec<Given>,
    system: SystemValues,
    /// The instance in the program, unless it is an uppermost module.
    node: Option<Node<'t>>,
    instantiated: bool,
    place: Place,
    depth: usize,
}

/// Values from `defparam`, by the path of the parameter.
pub(crate) type Defparams = BTreeMap<String, Given>;

/// The tree of instances while it grows.
pub(crate) struct Tree<'s, 't> {
    session: &'s Session<'t>,
    slots: Vec<Slot<'t>>,
    units: Vec<Rc<Unit<'s, 't>>>,
    by_path: HashMap<String, InstanceId>,
    by_key: HashMap<String, usize>,
    pub chosen: Vec<Chosen<'s, 't>>,
    chosen_keys: HashMap<String, Option<usize>>,
    /// Whether a module refers to names outside it.
    outward: HashMap<Place, bool>,
    /// The `defparam`s that found their parameter.
    applied: HashSet<String>,
    /// The uppermost instances.
    tops: Vec<InstanceId>,
    /// Whether there are too many instances to go on.
    aborted: bool,
}

/// Builds a design. `outside` has values from outside the program, which win
/// over those of a `defparam`. Mistakes are in the reports of the session.
pub(crate) fn elaborate<'t>(
    session: &Session<'t>,
    tops: &[Top<'t>],
    outside: &Defparams,
) -> Outcome<Design> {
    if session.aborted.get() {
        return Err(Reported);
    }
    session.static_uses.borrow_mut().clear();
    let saved = session.saved();
    let mut defparams = outside.clone();
    let mut tree = None;
    let mut grown = Ok(());
    for _ in 0..MAX_ROUNDS {
        session.restore(saved.clone());
        session.elements.set(MAX_ELEMENTS);
        let mut next = Tree::new(session);
        grown = next.grow(tops, &defparams);
        if next.aborted || session.aborted.get() {
            return Err(Reported);
        }
        let mut found = next.defparams();
        found.extend(outside.iter().map(|(path, given)| (path.clone(), given.clone())));
        if found == defparams {
            tree = Some(next);
            break;
        }
        defparams = found;
    }
    let Some(tree) = tree else {
        let place = defparams.values().next().map_or(Place { first: 0, last: 0 }, |g| g.place);
        let message = "the `defparam`s change each other without an end";
        return Err(session.error(place, "endless-loop", message));
    };
    // In a program with both parts, the digital side has looked for them.
    let shared = session.mixed.borrow().is_some();
    for (path, given) in defparams.iter().filter(|_| !shared) {
        if !tree.applied.contains(path) {
            let message = format!("there is no parameter `{path}`");
            session.error(given.place, "unused-override", message);
        }
    }
    // Without some of its instances, the others can still be checked.
    let design = tree.finish();
    grown.and(design)
}

fn key(node: Node<'_>, given: &[Given], connected: &[bool], system: SystemValues) -> String {
    let mut key = format!("{}|{:x?}|", node.place().first, system.key());
    key.extend(connected.iter().map(|connected| if *connected { '1' } else { '0' }));
    for given in given {
        let _ = write!(key, "|{:?}{:?}{}", given.name, given.sizes, given.fixed);
        for value in &given.values {
            let _ = write!(key, ",{}", value.key());
        }
    }
    key
}

impl<'s, 't> Tree<'s, 't> {
    fn new(session: &'s Session<'t>) -> Self {
        Self {
            session,
            slots: Vec::new(),
            units: Vec::new(),
            by_path: HashMap::new(),
            by_key: HashMap::new(),
            chosen: Vec::new(),
            chosen_keys: HashMap::new(),
            outward: HashMap::new(),
            applied: HashSet::new(),
            tops: Vec::new(),
            aborted: false,
        }
    }

    fn grow(&mut self, tops: &[Top<'t>], defparams: &Defparams) -> Outcome {
        let mut waiting: Vec<Pending<'t>> = Vec::new();
        for top in tops.iter().rev() {
            waiting.push(Pending {
                path: top.name.clone(),
                name: top.name.clone(),
                parent: None,
                child: None,
                target: top.target.clone(),
                given: top.given.clone(),
                system: SystemValues::default(),
                node: None,
                instantiated: top.instantiated,
                place: top.place,
                depth: 0,
            });
        }
        let mut result = Ok(());
        while let Some(pending) = waiting.pop() {
            if pending.depth > MAX_DEPTH {
                self.aborted = true;
                let message = format!("more than {MAX_DEPTH} instances are within each other");
                let help = "a module that contains itself needs a condition that ends this";
                let error =
                    self.session.error_help(pending.place, "recursive-module", message, help);
                return Err(error);
            }
            if self.slots.len() >= MAX_INSTANCES {
                self.aborted = true;
                let message = format!("the design has more than {MAX_INSTANCES} instances");
                return Err(self.session.error(pending.place, "too-large", message));
            }
            match self.instance(&pending, defparams) {
                Ok(children) => waiting.extend(children.into_iter().rev()),
                Err(Reported) => result = Err(Reported),
            }
        }
        result
    }

    /// Makes an instance and returns those within it.
    fn instance(
        &mut self,
        pending: &Pending<'t>,
        defparams: &Defparams,
    ) -> Outcome<Vec<Pending<'t>>> {
        let prefix = format!("{}.", pending.path);
        let mut given = pending.given.clone();
        let mut outer = Vec::new();
        for (path, value) in defparams.range(prefix.clone()..) {
            let Some(name) = path.strip_prefix(&prefix) else { break };
            given.retain(|other| other.name != name);
            outer.push(Given { name: name.to_owned(), ..value.clone() });
        }
        let explicit = given.len();
        given.append(&mut outer);
        let names: Vec<String> = given.iter().map(|given| given.name.clone()).collect();
        let (module, given, explicit, system, chosen) = match &pending.target {
            Target::Module(module) => (*module, given, explicit, pending.system, None),
            Target::Paramset(sets) => {
                let index = self.choose(sets, pending, given, explicit)?;
                let chosen = &self.chosen[index];
                self.apply(&prefix, &names, &chosen.used.clone(), explicit);
                let chosen = &self.chosen[index];
                let (given, system) = (chosen.given.clone(), chosen.system);
                (chosen.module, given.clone(), given.len(), system, Some(index))
            }
        };
        let connected = pending.node.map(|node| self.connected(node, module));
        let connected = connected.transpose()?;
        let mask = connected.clone().unwrap_or_default();
        let mut key = key(module, &given, &mask, system);
        key += if pending.instantiated { "|i" } else { "|c" };
        let shared = self.session.mixed.borrow().is_some();
        if shared || self.looks_outward(module) {
            key += &pending.path;
        }
        let unit = if let Some(unit) = self.by_key.get(&key) {
            *unit
        } else {
            let reserved = self.session.reserve(VARIANT_SIZE, pending.place);
            if reserved.is_err() {
                self.aborted = true;
                return Err(Reported);
            }
            let above =
                if self.looks_outward(module) { self.above(pending) } else { Rc::default() };
            let request = Request {
                above,
                node: module,
                path: pending.path.clone(),
                given,
                connected,
                system,
                instantiated: pending.instantiated,
            };
            let unit = build(self.session, &request);
            self.session.unknown_parameters(&unit, explicit);
            self.units.push(Rc::new(unit));
            self.by_key.insert(key, self.units.len() - 1);
            self.units.len() - 1
        };
        if chosen.is_none() {
            let used = self.units[unit].used.clone();
            self.apply(&prefix, &names, &used, explicit);
        }
        self.session.reached.borrow_mut().insert(module.place());
        let id = InstanceId::new(self.slots.len());
        if self.by_path.insert(pending.path.clone(), id).is_some() {
            let message = format!("there are two instances `{}`", pending.path);
            return Err(self.session.error(pending.place, "duplicate-name", message));
        }
        self.slots.push(Slot {
            path: pending.path.clone(),
            name: pending.name.clone(),
            parent: pending.parent,
            module,
            unit,
            child: pending.child,
            chosen,
            place: pending.place,
        });
        if pending.parent.is_none() {
            self.tops.push(id);
        }
        self.children(id, pending)
    }

    /// The parameters of the instances around a new one and of the uppermost
    /// ones, by the names of their modules.
    fn above(&self, pending: &Pending<'t>) -> Rc<Above<'t>> {
        let mut result = Above::new();
        let mut add = |slot: &Slot<'t>| {
            let unit = &self.units[slot.unit];
            let entry = result.entry(unit.module.name.to_string());
            entry.or_insert_with(|| Rc::new(unit.parameters_by_name()));
        };
        let mut present = pending.parent;
        while let Some(instance) = present {
            let slot = &self.slots[instance.index()];
            add(slot);
            present = slot.parent;
        }
        self.tops.iter().for_each(|top| add(&self.slots[top.index()]));
        Rc::new(result)
    }

    fn children(&self, id: InstanceId, pending: &Pending<'t>) -> Outcome<Vec<Pending<'t>>> {
        let unit = &self.units[self.slots[id.index()].unit];
        let mut result = Vec::new();
        let mixed = self.session.mixed.borrow();
        for (index, child) in unit.children.iter().enumerate() {
            let target = self.session.target(child.target)?;
            for position in 0..child.range.map_or(1, super::value::Range::len) {
                let name = match child.range {
                    Some(range) => format!("{}[{}]", child.name, range.index(position)),
                    None => child.name.clone(),
                };
                let path = format!("{}.{name}", pending.path);
                if mixed.as_ref().is_some_and(|info| !info.analog.contains(&path)) {
                    // It has only a digital part.
                    continue;
                }
                result.push(Pending {
                    path,
                    name,
                    parent: Some(id),
                    child: Some((index, position)),
                    target: target.clone(),
                    given: child.given.clone(),
                    system: unit.system,
                    node: Some(child.node),
                    instantiated: pending.instantiated,
                    place: child.node.place(),
                    depth: pending.depth + 1,
                });
            }
        }
        Ok(result)
    }

    /// Remembers which `defparam`s found their parameter.
    fn apply(&mut self, prefix: &str, names: &[String], used: &[bool], explicit: usize) {
        for (name, used) in names.iter().zip(used).skip(explicit) {
            if *used {
                self.applied.insert(format!("{prefix}{name}"));
            }
        }
    }

    fn choose(
        &mut self,
        sets: &[Node<'t>],
        pending: &Pending<'t>,
        given: Vec<Given>,
        explicit: usize,
    ) -> Outcome<usize> {
        // The connections decide as well, so other instances share nothing.
        let mut key = key(sets[0], &given, &[], pending.system);
        let _ = write!(key, "|{:?}", pending.node.map(Node::place));
        if let Some(known) = self.chosen_keys.get(&key) {
            return known.ok_or(Reported);
        }
        let wish = Wish {
            path: pending.path.clone(),
            given,
            explicit,
            system: pending.system,
            instantiated: pending.instantiated,
            node: pending.node,
            place: pending.place,
        };
        let chosen = choose(self.session, sets, wish);
        let index = chosen.ok().map(|chosen| {
            self.chosen.push(chosen);
            self.chosen.len() - 1
        });
        self.chosen_keys.insert(key, index);
        index.ok_or(Reported)
    }

    /// Which ports of a module an instance connects.
    fn connected(&self, instance: Node<'t>, module: Node<'t>) -> Outcome<Vec<bool>> {
        let mut result = vec![false; super::net::heads(module).len()];
        for (port, expression, _) in self.session.connections(instance, module)? {
            result[port] = expression.is_some();
        }
        Ok(result)
    }

    /// Whether a module may refer to names of others, so that it cannot be
    /// shared between instances.
    fn looks_outward(&mut self, module: Node<'t>) -> bool {
        *self.outward.entry(module.place()).or_insert_with(|| {
            let mut waiting = vec![module];
            while let Some(node) = waiting.pop() {
                let name = matches!(node.kind(), Kind::Name | Kind::Declarator);
                let attribute = node.has("potential") || node.has("flow");
                if name && (node.has(".") && !attribute || node.has("$root")) {
                    return true;
                }
                waiting.extend(node.nodes());
            }
            false
        })
    }

    /// All values from `defparam`, by the path of the parameter.
    fn defparams(&self) -> Defparams {
        let mut result = Defparams::new();
        for slot in &self.slots {
            for defparam in &self.units[slot.unit].defparams {
                if self.within_paramset(slot) {
                    let message = "a module that a paramset uses cannot have a `defparam`";
                    self.session.error(defparam.node.place(), "misplaced", message);
                    continue;
                }
                let joined = defparam.path.join(".");
                let path = if defparam.own {
                    format!("{}.{joined}", slot.path)
                } else {
                    self.outer_path(slot, &defparam.path[0], &joined)
                };
                let border = self.border(slot, &defparam.block);
                if !path.starts_with(&border) {
                    let message = "a `defparam` in a generate block or in an array of instances \
                        cannot change what is outside of it";
                    self.session.error(defparam.node.place(), "misplaced", message);
                    continue;
                }
                if let Some(first) = result.get(&path) {
                    let message = format!("the parameter `{path}` is given two values");
                    let error = Diagnostic::error("duplicate-value", message);
                    let place = defparam.given.place;
                    let error = self.session.at(error, place, "given again here");
                    self.session.push(self.session.at(error, first.place, "first given here"));
                    continue;
                }
                result.insert(path, defparam.given.clone());
            }
        }
        result
    }

    /// How the paths begin that a `defparam` in a block of an instance can
    /// change: with the innermost generate block or element of an array around.
    fn border(&self, slot: &Slot<'t>, block: &str) -> String {
        if !block.is_empty() {
            return format!("{}.{block}", slot.path);
        }
        let mut present = Some(slot);
        while let Some(slot) = present {
            if slot.child.is_some_and(|(_, _)| slot.name.ends_with(']')) {
                return format!("{}.", slot.path);
            }
            let own = slot.path.len() - slot.name.len();
            if let Some(end) = slot.name.rfind('.') {
                return slot.path[..=own + end].to_owned();
            }
            present = slot.parent.map(|parent| &self.slots[parent.index()]);
        }
        String::new()
    }

    fn within_paramset(&self, slot: &Slot<'t>) -> bool {
        let mut present = Some(slot);
        while let Some(slot) = present {
            if slot.chosen.is_some() {
                return true;
            }
            present = slot.parent.map(|parent| &self.slots[parent.index()]);
        }
        false
    }

    /// The path of a name that begins with an instance around this one or
    /// with an uppermost module.
    fn outer_path(&self, slot: &Slot<'t>, first: &str, joined: &str) -> String {
        let bare = first.split('[').next().unwrap_or(first);
        let mut present = Some(slot);
        while let Some(slot) = present {
            if &*self.units[slot.unit].module.name == first {
                let rest = joined.strip_prefix(first).unwrap_or_default();
                return format!("{}{rest}", slot.path);
            }
            present = slot.parent.map(|parent| &self.slots[parent.index()]);
            if let Some(parent) = present
                && let Some((symbol, _)) = self.units[parent.unit].scopes[0].symbols.get(bare)
                && matches!(symbol, Symbol::Instance(_) | Symbol::Block(..) | Symbol::Loop(_))
            {
                return format!("{}.{joined}", parent.path);
            }
        }
        joined.to_owned()
    }

    /// Follows the connections and checks the analog blocks.
    fn finish(self) -> Outcome<Design> {
        let session = self.session;
        let Self { slots, units, by_path, chosen, .. } = self;
        let world = foreign_disciplines(Rc::new(World { slots, units, by_path }));
        let rebuild = |world: &Rc<World<'s, 't>>, units| {
            let (slots, by_path) = (world.slots.clone(), world.by_path.clone());
            Rc::new(World { slots, units, by_path })
        };
        let mut children: HashMap<(usize, usize), Node<'t>> = HashMap::new();
        for slot in &world.slots {
            if let (Some(parent), Some((child, _))) = (slot.parent, slot.child) {
                children.entry((parent.index(), child)).or_insert(slot.module);
            }
        }
        let units = world.map(|unit, instance| {
            for (scope, node) in std::mem::take(&mut unit.remote_branches) {
                unit.within(scope, |unit| unit.branch(node));
            }
            unit.finish_port_branches();
            let modules: Vec<Option<Node<'t>>> = (0..unit.children.len())
                .map(|child| children.get(&(instance.index(), child)).copied())
                .collect();
            unit.link(&modules);
        });
        let world = rebuild(&world, units);
        let units = world.map(|unit, _| unit.procedures());
        let world = rebuild(&world, units);
        unnamed_branches(session, &world);
        static_uses(session, &world);
        for slot in &world.slots {
            session.reserve(world.units[slot.unit].module.nodes.len(), slot.place)?;
        }
        let design = connect(session, &world, chosen);
        if session.has_errors() { Err(Reported) } else { Ok(design) }
    }
}

/// Applies the disciplines that modules give to the nets of others. They come
/// before that of the net itself.
fn foreign_disciplines<'s, 't>(world: Rc<World<'s, 't>>) -> Rc<World<'s, 't>> {
    if world.units.iter().all(|unit| unit.remote_nets.is_empty()) {
        return world;
    }
    let mut changes: BTreeMap<(InstanceId, usize), (DisciplineId, Place)> = BTreeMap::new();
    world.map(|unit, _| {
        for remote in std::mem::take(&mut unit.remote_nets) {
            let segments = declarator_segments(remote.declarator);
            let place = remote.declarator.place();
            let own = unit.position.as_ref().map(|position| position.instance);
            let found =
                unit.within(remote.scope, |unit| unit.resolve_segments(false, &segments, place));
            let Ok(found) = found else { continue };
            let instance = match found.location {
                Location::Instance(instance) => Some(instance),
                _ => own,
            };
            let (Symbol::Net(net), Some(instance)) = (found.symbol, instance) else {
                let message = "only a net can be given a discipline";
                unit.error(place, "type-mismatch", message);
                continue;
            };
            let change = (remote.discipline, place);
            let first = *changes.entry((instance, net.index())).or_insert(change);
            if first.0 != remote.discipline {
                let message = "two modules give this net different disciplines";
                let error = Diagnostic::error("incompatible-disciplines", message);
                let error = unit.session.at(error, place, "a second discipline");
                unit.session.push(unit.session.at(error, first.1, "the first discipline"));
            }
        }
    });
    let mut slots = world.slots.clone();
    let mut units = world.units.clone();
    for ((instance, net), (discipline, place)) in changes {
        let slot = &mut slots[instance.index()];
        let mut unit = (*units[slot.unit]).clone();
        let own = &unit.module.nets[net];
        let natures = unit.session.natures();
        if let Some(first) = own.discipline.filter(|own| !natures.compatible(*own, discipline)) {
            let message = format!(
                "the net `{}` has the discipline `{}`, which does not fit `{}`",
                own.name, natures[first].name, natures[discipline].name
            );
            let error = Diagnostic::error("incompatible-disciplines", message);
            let error = unit.session.at(error, place, "given another discipline here");
            unit.session.push(unit.session.at(error, own.place, "declared here"));
            continue;
        }
        unit.module.nets[net].discipline = Some(discipline);
        for index in 0..unit.module.branches.len() {
            let branch = &unit.module.branches[index];
            let (positive, negative) = (branch.positive, branch.negative);
            if let Ok(discipline) = unit.common_discipline(positive, negative, place) {
                unit.module.branches[index].discipline = discipline;
            }
        }
        // The others with this module keep their disciplines.
        units.push(Rc::new(unit));
        slot.unit = units.len() - 1;
    }
    Rc::new(World { slots, units, by_path: world.by_path.clone() })
}

/// The parts of a name in a declaration.
fn declarator_segments(node: Node<'_>) -> Vec<Segment<'_>> {
    let leaves = node.children().filter_map(|child| match child {
        Element::Leaf(leaf) if leaf.is_name() => Some(leaf),
        _ => None,
    });
    leaves.map(|name| Segment { name, indices: Vec::new() }).collect()
}

/// Checks the parameters that were taken from modules outside the design: such
/// a module may have become an instance with other values.
fn static_uses(session: &Session<'_>, world: &World<'_, '_>) {
    let mut uses: Vec<_> = session.static_uses.borrow().iter().copied().collect();
    if uses.is_empty() {
        return;
    }
    uses.sort_by_key(|(_, _, place)| (place.first, place.last));
    let mut instances: HashMap<Place, usize> = HashMap::new();
    for (index, slot) in world.slots.iter().enumerate() {
        let first = instances.entry(slot.module.place()).or_insert(index);
        if slot.parent.is_none() {
            *first = index;
        }
    }
    for (module, id, place) in uses {
        let Some(index) = instances.get(&module) else { continue };
        let slot = &world.slots[*index];
        let name = &world.units[slot.unit].module.name;
        if slot.parent.is_some() {
            let message = format!("`{name}` is a module here and not one instance");
            let help = format!("write the name of an instance, such as `{}`", slot.path);
            session.error_help(place, "unknown-name", message, help);
            continue;
        }
        let outside = session.statics.borrow().get(&module).cloned().flatten();
        let value = outside.map(|module| module.parameters[id.index()].values.clone());
        let parameter = &world.units[slot.unit].module.parameters[id.index()];
        if value.is_some_and(|value| value != parameter.values) {
            let message = format!(
                "the changed value of `{name}.{}` is not known yet where this is calculated",
                parameter.name
            );
            let help = format!("name `{name}` first among the uppermost modules");
            session.error_help(place, "not-constant", message, help);
        }
    }
}

/// Checks that branches without a name exist where another module names them.
fn unnamed_branches(session: &Session<'_>, world: &World<'_, '_>) {
    for unit in &world.units {
        for branch in &unit.module.branches {
            let BranchKind::Remote(instance, RemoteBranch::Unnamed(a, b)) = branch.kind else {
                continue;
            };
            let known = &world.unit(instance).unnamed;
            let reversed = b.map(|b| (b, Some(a)));
            if known.contains_key(&(a, b)) || reversed.is_some_and(|key| known.contains_key(&key)) {
                continue;
            }
            let path = world.path(instance);
            let message = format!("`{path}` uses no branch between these nets");
            session.error(branch.place, "unknown-name", message);
        }
    }
}

/// The modules of all instances.
pub(crate) fn modules(world: &World<'_, '_>) -> Vec<Arc<super::module::Module>> {
    world.units.iter().map(|unit| Arc::new(unit.module.clone())).collect()
}
