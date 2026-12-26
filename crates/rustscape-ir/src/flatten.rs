//! Turns a hierarchy of components into one system of equations.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::sync::Arc;

use crate::diagnostic::{Diagnostic, Origin};
use crate::fault::{Change, Detours, Gap, GapKind, NodeNames, PartFaults};
use crate::graph::{
    BinaryOp, ChildId, ComponentId, DomainId, ExprId, Graph, NodeId, NodeRef, Op, ParameterId,
    Shape, UnaryOp, VariableId,
};
use crate::message::Message;
use crate::model::{
    Assertion, Component, Domain, EnergyTerm, Equation, Event, FlowEnd, Initial, Library, Model,
    OperatorInstance, Parameter, Port, Priority, Query, ReferenceFlow, StatedFlow, Variable,
    VariableKind,
};
use crate::network::{NetworkData, Tables};
use crate::scene::Scene;

/// Groups of connected items.
struct Groups(Vec<usize>);

impl Groups {
    /// The smallest item in the group.
    fn find(&mut self, mut item: usize) -> usize {
        while self.0[item] != item {
            self.0[item] = self.0[self.0[item]];
            item = self.0[item];
        }
        item
    }

    fn join(&mut self, a: usize, b: usize) {
        let (a, b) = (self.find(a), self.find(b));
        self.0[a.max(b)] = a.min(b);
    }
}

/// One use of a component in the hierarchy.
struct Instance<'a> {
    /// Hierarchical name, empty for the model itself.
    path: String,
    component: &'a Component,
    /// The enclosing instance and the position among its children.
    parent: Option<(usize, usize)>,
    children: Vec<usize>,
    first_variable: usize,
    first_parameter: usize,
    /// First slot of each node.
    slots: Vec<usize>,
}

/// A node of an instance, or one member of a bundled node.
struct Slot<'a> {
    name: String,
    domain: &'a Domain,
    origin: &'a Origin,
}

impl Instance<'_> {
    /// The name for messages.
    fn owner(&self) -> String {
        if self.path.is_empty() { self.component.name.clone() } else { self.path.clone() }
    }
}

/// An error about something of a network that two components set.
fn two_sources((kind, name): (&str, &str), owners: [&str; 2], origins: [&Origin; 2]) -> Diagnostic {
    let [first, second] = owners;
    let message = format!("`{first}` and `{second}` both set {kind} `{name}`");
    Diagnostic::error("conflicting-sources", message)
        .at(origins[0], format!("set by `{first}`"))
        .at(origins[1], format!("set by `{second}`"))
}

fn join_path(path: &str, name: &str) -> String {
    // The variable with the mode of a connection fault has the name of the fault.
    if name.is_empty() {
        return path.to_owned();
    }
    if path.is_empty() { name.to_owned() } else { format!("{path}.{name}") }
}

/// The largest [`Library::size`] of a model, which takes some gigabytes to
/// expand.
const LARGEST: usize = 10_000_000;

impl Library {
    /// How much a component contains with everything inside of it: the number of
    /// parts, declarations and operations. This takes no longer for many equal
    /// parts than for one, so it tells beforehand what [`Library::flatten`]
    /// would need.
    #[must_use]
    pub fn size(&self, component: ComponentId) -> usize {
        self.size_with(component, &mut HashMap::new())
    }

    fn size_with(&self, id: ComponentId, known: &mut HashMap<ComponentId, usize>) -> usize {
        if let Some(size) = known.get(&id) {
            return *size;
        }
        let component = self.component(id);
        let own = [
            1,
            component.nodes.len(),
            component.variables.len(),
            component.parameters.len(),
            component.equations.len(),
            component.graph.len(),
        ];
        let own = own.into_iter().fold(0, usize::saturating_add);
        let parts = component.children.iter();
        let size =
            parts.fold(own, |sum, part| sum.saturating_add(self.size_with(part.component, known)));
        known.insert(id, size);
        size
    }

    /// Expands a component into a system of equations.
    ///
    /// Connected across variables become one variable, and each connection
    /// point gets a conservation equation for each through variable.
    ///
    /// # Errors
    ///
    /// Reports every network without a reference, every domain parameter or
    /// input with two sources, and every parameter without a value. A model that
    /// would fill the memory is refused.
    pub fn flatten(&self, component: ComponentId) -> Result<Model, Vec<Diagnostic>> {
        self.expand(component, &[], false).map(|(model, _)| model)
    }

    /// The domain of the node with a hierarchical name in a component.
    #[must_use]
    pub fn domain_of_node(&self, component: ComponentId, name: &str) -> Option<DomainId> {
        let component = self.component(component);
        if let Some(node) = component.nodes.iter().find(|node| node.name == name) {
            return Some(node.domain);
        }
        component.children.iter().find_map(|child| {
            let rest = name.strip_prefix(child.name.as_str())?.strip_prefix('.')?;
            self.domain_of_node(child.component, rest)
        })
    }

    /// Like [`Library::flatten`], with connections that faults change. Also
    /// returns, for the name of each node, the connection point that has its
    /// variables; connected nodes share one.
    ///
    /// # Errors
    ///
    /// Reports what [`Library::flatten`] does, and faults of connections that
    /// do not exist.
    pub fn flatten_with(
        &self,
        component: ComponentId,
        gaps: &[Gap],
    ) -> Result<(Model, NodeNames), Vec<Diagnostic>> {
        self.expand(component, gaps, true)
    }

    fn expand(
        &self,
        component: ComponentId,
        gaps: &[Gap],
        with_nodes: bool,
    ) -> Result<(Model, NodeNames), Vec<Diagnostic>> {
        let size = self.size(component);
        if size > LARGEST {
            let text = format!(
                "a model can have at most {LARGEST} parts, declarations and operations, not {size}"
            );
            let origin = &self.component(component).origin;
            return Err(vec![Diagnostic::error("too-large", text).at(origin, "contains too much")]);
        }
        let mut flat = Flattener::new(self, component);
        flat.insert_gaps(gaps);
        flat.connect();
        flat.check_references();
        flat.check_storage();
        let names = if with_nodes { flat.node_names() } else { NodeNames::new() };
        flat.build().map(|model| (model, names))
    }
}

/// What a name of a component stands for in the model.
enum Place {
    Variable(usize),
    Parameter(usize),
    Data(usize),
}

/// The first variable, domain parameter and shared array of each slot.
struct Firsts {
    across: Vec<usize>,
    parameters: Vec<usize>,
    data: Vec<usize>,
}

struct Flattener<'a> {
    library: &'a Library,
    instances: Vec<Instance<'a>>,
    slots: Vec<Slot<'a>>,
    /// Slots joined by connections.
    points: Groups,
    errors: Vec<Diagnostic>,
    model: Model,
    /// The shared arrays of all networks.
    data: Vec<NetworkData<'a>>,
    detours: Detours,
}

impl<'a> Flattener<'a> {
    fn new(library: &'a Library, root: ComponentId) -> Self {
        let mut flat = Self {
            library,
            instances: Vec::new(),
            slots: Vec::new(),
            points: Groups(Vec::new()),
            errors: Vec::new(),
            data: Vec::new(),
            detours: Detours::default(),
            model: Model {
                name: library.component(root).name.clone(),
                graph: Graph::default(),
                parameters: Vec::new(),
                variables: Vec::new(),
                equations: Vec::new(),
                initial_equations: Vec::new(),
                charts: Vec::new(),
                events: Vec::new(),
                assertions: Vec::new(),
                queries: Vec::new(),
                energies: Vec::new(),
                operators: Vec::new(),
                analog: crate::analog::Analog::default(),
                hosts: library.hosts().to_vec(),
                reference_flows: Vec::new(),
                stated_flows: Vec::new(),
                warnings: Vec::new(),
                scenes: Vec::new(),
                faults: Vec::new(),
            },
        };
        flat.instantiate(root, "", None);
        flat.points = Groups((0..flat.slots.len()).collect());
        flat
    }

    /// Adds an instance and everything inside it, parents first.
    fn instantiate(
        &mut self,
        id: ComponentId,
        path: &str,
        parent: Option<(usize, usize)>,
    ) -> usize {
        let component = self.library.component(id);
        let index = self.instances.len();
        let mut slots = Vec::new();
        for node in &component.nodes {
            slots.push(self.slots.len());
            let domain = self.library.domain(node.domain);
            let name = join_path(path, &node.name);
            let origin = &node.origin;
            if domain.members.is_empty() {
                self.slots.push(Slot { name, domain, origin });
            } else {
                for (member, domain) in &domain.members {
                    let domain = self.library.domain(*domain);
                    self.slots.push(Slot { name: format!("{name}.{member}"), domain, origin });
                }
            }
        }
        let (first_variable, first_parameter) =
            (self.model.variables.len(), self.model.parameters.len());
        for variable in &component.variables {
            let name = join_path(path, &variable.name);
            self.model.variables.push(Variable { name, ..variable.clone() });
        }
        for parameter in &component.parameters {
            let name = join_path(path, &parameter.name);
            self.model.parameters.push(Parameter { name, ..parameter.clone() });
        }
        self.model.warnings.extend(component.warnings.iter().cloned());
        self.model.scenes.extend(component.scenes.iter().map(|own| {
            let place = if own.path.is_empty() { path.into() } else { join_path(path, &own.path) };
            Scene { path: place, scenery: Arc::clone(&own.scenery) }
        }));
        if !component.faults.is_empty() {
            let (path, faults) = (path.to_owned(), Arc::clone(&component.faults));
            self.model.faults.push(PartFaults { path, faults });
        }
        let children = Vec::new();
        self.instances.push(Instance {
            path: path.to_owned(),
            component,
            parent,
            children,
            first_variable,
            first_parameter,
            slots,
        });
        for (position, child) in component.children.iter().enumerate() {
            let path = join_path(path, &child.name);
            let child = self.instantiate(child.component, &path, Some((index, position)));
            self.instances[index].children.push(child);
        }
        index
    }

    fn slot(&self, instance: usize, at: NodeRef) -> usize {
        self.instances[instance].slots[at.node.index()] + at.member.unwrap_or(0) as usize
    }

    /// The first slot of a port and how many it covers.
    fn port(&self, index: usize, Port { child, node }: Port) -> (usize, usize) {
        let owner = child.map_or(index, |child| self.instances[index].children[child.index()]);
        let domain = self.instances[owner].component.nodes[node.node.index()].domain;
        let members = self.library.domain(domain).members.len();
        let width = if node.member.is_some() { 1 } else { members.max(1) };
        // An open connection leads to the other side of the gap.
        let moved = self.detours.moved.get(&(owner, node.node.index()));
        let slot = match moved.filter(|_| child.is_some()) {
            Some(first) => first + node.member.unwrap_or(0) as usize,
            None => self.slot(owner, node),
        };
        (slot, width)
    }

    /// The instance and position of a node with a hierarchical name.
    fn node_at(&self, name: &str) -> Option<(usize, usize)> {
        self.instances.iter().enumerate().find_map(|(index, own)| {
            let rest = match own.path.as_str() {
                "" => name,
                path => name.strip_prefix(path)?.strip_prefix('.')?,
            };
            Some((index, own.component.nodes.iter().position(|node| node.name == rest)?))
        })
    }

    /// Puts the components that stand for changed connections into the model.
    fn insert_gaps(&mut self, gaps: &[Gap]) {
        for gap in gaps {
            let origin = self.library.component(gap.component).origin.clone();
            let error = |message: String, label: &str| {
                Diagnostic::error("fault-place", message).at(&origin, label)
            };
            let ends: Vec<&String> = match &gap.kind {
                GapKind::Open(node) => vec![node],
                GapKind::Touch(a, b) => vec![a, b],
            };
            let mut places = Vec::new();
            for name in ends {
                match self.node_at(name) {
                    Some(place) => places.push(place),
                    None => self.errors.push(error(
                        format!("there is no node `{name}`"),
                        "names a node that the model does not have",
                    )),
                }
            }
            if let (GapKind::Open(node), [(index, position)]) = (&gap.kind, places.as_slice()) {
                let parent = self.instances[*index].parent;
                let used = parent.is_some_and(|(parent, child)| {
                    let component = self.instances[parent].component;
                    crate::fault::uses(component, ChildId::new(child), NodeId::new(*position))
                });
                if !used {
                    let help = "name the node of the part whose wire opens";
                    let message = format!("no wire leads to the node `{node}`");
                    self.errors.push(error(message, "has nothing to open").help(help));
                    continue;
                }
            }
            let instance = self.instantiate(gap.component, &gap.name, None);
            let slots = self.instances[instance].slots.clone();
            self.points.0.extend(self.points.0.len()..self.slots.len());
            let width = self.slots.len() - slots[1];
            for ((index, position), first) in places.iter().zip(&slots) {
                let slot = self.instances[*index].slots[*position];
                (0..width).for_each(|offset| self.points.join(first + offset, slot + offset));
            }
            match places.as_slice() {
                [place] => {
                    self.detours.moved.insert(*place, slots[1]);
                }
                _ => {
                    self.detours.apart.insert(instance);
                }
            }
        }
    }

    /// The connection point of each node.
    fn node_names(&mut self) -> NodeNames {
        (0..self.slots.len())
            .map(|slot| {
                let point = self.points.find(slot);
                (self.slots[slot].name.clone(), self.slots[point].name.clone())
            })
            .collect()
    }

    /// Connection points that are a reference, with the instance and the place that say so.
    fn grounded_points(&mut self) -> BTreeMap<usize, (usize, &'a Origin)> {
        let mut points = BTreeMap::new();
        for index in 0..self.instances.len() {
            for (port, origin) in &self.instances[index].component.grounds {
                let (first, width) = self.port(index, *port);
                for slot in first..first + width {
                    points.entry(self.points.find(slot)).or_insert((index, origin));
                }
            }
        }
        points
    }

    /// Joins slots that are connected, member by member for bundles.
    fn connect(&mut self) {
        for index in 0..self.instances.len() {
            for connection in &self.instances[index].component.connections {
                let ends = connection.ports.map(|port| self.port(index, port));
                for offset in 0..ends[0].1 {
                    self.points.join(ends[0].0 + offset, ends[1].0 + offset);
                }
            }
        }
    }

    /// Finds networks in which no flow can reach a reference.
    fn check_references(&mut self) {
        let mut networks = Groups(self.points.0.clone());
        let mut grounded: Vec<usize> = self.grounded_points().into_keys().collect();
        for (index, instance) in self.instances.iter().enumerate() {
            if self.detours.apart.contains(&index) {
                continue;
            }
            for branch in &instance.component.branches {
                match (branch.from, branch.to) {
                    (Some(from), Some(to)) => {
                        networks.join(self.slot(index, from.node), self.slot(index, to.node));
                    }
                    (Some(at), None) | (None, Some(at)) => {
                        grounded.push(self.slot(index, at.node));
                    }
                    (None, None) => {}
                }
            }
        }
        let grounded: BTreeSet<usize> =
            grounded.into_iter().map(|slot| networks.find(slot)).collect();
        let mut floating: BTreeMap<usize, Vec<usize>> = BTreeMap::new();
        for slot in 0..self.slots.len() {
            let network = networks.find(slot);
            if !grounded.contains(&network) {
                floating.entry(network).or_default().push(slot);
            }
        }
        for slots in floating.values() {
            let domain = self.slots[slots[0]].domain;
            let Some(advice) = &domain.reference else { continue };
            let error = self.incomplete("reference", advice, slots, |text| {
                Diagnostic::error("no-reference", text)
            });
            self.errors.push(error);
        }
    }

    /// An error about a network that lacks something.
    fn incomplete(
        &self,
        what: &str,
        advice: &str,
        slots: &[usize],
        error: fn(String) -> Diagnostic,
    ) -> Diagnostic {
        let domain = &self.slots[slots[0]].domain.name;
        let names: Vec<&str> = slots.iter().map(|&s| self.slots[s].name.as_str()).collect();
        let message = format!("this {domain} network has no {what}: {}", names.join(", "));
        slots
            .iter()
            .map(|slot| &self.slots[*slot])
            .fold(error(message).help(advice), |error, Slot { name, origin, .. }| {
                error.at(origin, format!("node `{name}`"))
            })
    }

    /// Finds networks in which nothing can store what flows.
    fn check_storage(&mut self) {
        let mut networks = Groups(self.points.0.clone());
        let mut stored: Vec<usize> = self.grounded_points().into_keys().collect();
        for (index, instance) in self.instances.iter().enumerate() {
            if self.detours.apart.contains(&index) {
                continue;
            }
            for branch in &instance.component.branches {
                // Only branches of the flow that is stored count.
                let end = |end: Option<FlowEnd>| {
                    let end = end?;
                    let slot = self.slot(index, end.node);
                    let storage = self.slots[slot].domain.storage.as_ref()?;
                    (storage.through == end.through).then_some(slot)
                };
                match (end(branch.from), end(branch.to)) {
                    (Some(from), Some(to)) => networks.join(from, to),
                    (Some(at), None) | (None, Some(at)) => stored.push(at),
                    (None, None) => {}
                }
            }
        }
        let stored: BTreeSet<usize> = stored.into_iter().map(|slot| networks.find(slot)).collect();
        let mut without: BTreeMap<usize, Vec<usize>> = BTreeMap::new();
        for (slot, entry) in self.slots.iter().enumerate() {
            let network = networks.find(slot);
            if entry.domain.storage.is_some() && !stored.contains(&network) {
                without.entry(network).or_default().push(slot);
            }
        }
        for slots in without.values() {
            let Some(storage) = &self.slots[slots[0]].domain.storage else { continue };
            let error = self.incomplete("volume", &storage.advice, slots, |text| {
                Diagnostic::error("no-volume", text)
            });
            self.errors.push(error);
        }
    }

    /// Creates the arrays of each network with their defaults. Returns, for
    /// each slot, the first of its arrays.
    fn network_data(&mut self, networks: &[usize]) -> Vec<usize> {
        let mut first = vec![0; self.slots.len()];
        for slot in 0..self.slots.len() {
            let network = networks[slot];
            if network < slot {
                first[slot] = first[network];
                continue;
            }
            first[slot] = self.data.len();
            let Slot { name, domain, .. } = &self.slots[slot];
            self.data.extend(domain.data.iter().map(|data| NetworkData {
                name: format!("{name}.{}", data.name),
                declared: data,
                value: &data.default,
                origin: &domain.origin,
                source: None,
            }));
        }
        first
    }

    /// Applies the arrays that components give to their networks.
    fn set_network_data(&mut self, first: &[usize]) {
        for (index, instance) in self.instances.iter().enumerate() {
            for source in &instance.component.data_sources {
                let target = first[self.slot(index, source.node)] + source.data as usize;
                let owner = instance.owner();
                let data = &mut self.data[target];
                if let Some(first) = &data.source {
                    let set = ("domain data", data.name.as_str());
                    let origins = [data.origin, &source.origin];
                    self.errors.push(two_sources(set, [first, &owner], origins));
                    continue;
                }
                data.value = &source.value;
                data.origin = &source.origin;
                data.source = Some(owner);
            }
        }
    }

    fn build(mut self) -> Result<Model, Vec<Diagnostic>> {
        let across = self.across_variables();
        let networks = self.networks();
        let parameters = self.domain_parameters(&networks);
        let data = self.network_data(&networks);
        let first = Firsts { across, parameters, data };
        self.set_network_data(&first.data);
        let mut tables = Tables::default();
        let maps: Vec<Vec<ExprId>> = (0..self.instances.len())
            .map(|index| self.import(index, &first, &mut tables))
            .collect();
        self.errors.append(&mut tables.errors);
        self.set_parameters(&maps);
        self.set_domain_parameters(&maps, &first.parameters);
        for (index, map) in maps.iter().enumerate() {
            self.copy_behaviour(index, map);
        }
        self.set_targets(&maps);
        self.supply_inputs(&first);
        self.connection_equations(&first);
        let changes = self.changes(&maps);
        self.errors.extend(self.model.apply_changes(&changes).err());
        if self.errors.is_empty() { Ok(self.model) } else { Err(self.errors) }
    }

    /// The changes of parameters that chosen faults make, in terms of the model.
    fn changes(&self, maps: &[Vec<ExprId>]) -> Vec<Change> {
        let own = |(instance, map): (&Instance<'_>, &Vec<ExprId>)| {
            let first = instance.first_parameter;
            let changed = instance.component.changes.iter().map(|change| Change {
                parameter: ParameterId::new(first + change.parameter.index()),
                value: map[change.value.index()],
            });
            changed.collect::<Vec<_>>()
        };
        self.instances.iter().zip(maps).flat_map(own).collect()
    }

    /// Creates the across variables of each connection point. Returns, for
    /// each slot, the first of its variables.
    fn across_variables(&mut self) -> Vec<usize> {
        let mut first = vec![0; self.slots.len()];
        for slot in 0..self.slots.len() {
            let point = self.points.find(slot);
            if point < slot {
                first[slot] = first[point];
                continue;
            }
            first[slot] = self.model.variables.len();
            let Slot { name, domain, origin } = &self.slots[slot];
            for across in &domain.across {
                self.model.variables.push(Variable {
                    name: format!("{name}.{}", across.name),
                    unit: across.unit.clone(),
                    shape: across.shape,
                    kind: VariableKind::Continuous,
                    nominal: across.nominal,
                    bounds: across.bounds,
                    initial: across.start.map(|start| Initial {
                        value: self.model.graph.constant(start),
                        priority: Priority::None,
                    }),
                    origin: (*origin).clone(),
                });
            }
        }
        first
    }

    /// The slots that share the parameters of their domain. The result is the
    /// first slot of the network of each.
    fn networks(&self) -> Vec<usize> {
        let mut networks = Groups(self.points.0.clone());
        for (index, instance) in self.instances.iter().enumerate() {
            let component = instance.component;
            let apart = self.detours.apart.contains(&index);
            if apart || component.blocks_domain_parameters || !component.children.is_empty() {
                continue;
            }
            let slots: Vec<usize> = (0..component.nodes.len())
                .flat_map(|node| {
                    let domain = self.library.domain(component.nodes[node].domain);
                    let start = instance.slots[node];
                    start..start + domain.members.len().max(1)
                })
                .collect();
            for (i, &a) in slots.iter().enumerate() {
                let same = |b: &&usize| std::ptr::eq(self.slots[a].domain, self.slots[**b].domain);
                if let Some(&b) = slots[i + 1..].iter().find(same) {
                    networks.join(a, b);
                }
            }
        }
        (0..self.slots.len()).map(|slot| networks.find(slot)).collect()
    }

    /// Creates one set of domain parameters for each network. Returns, for
    /// each slot, the first of its parameters.
    fn domain_parameters(&mut self, networks: &[usize]) -> Vec<usize> {
        let mut first = vec![0; self.slots.len()];
        for slot in 0..self.slots.len() {
            let network = networks[slot];
            if network < slot {
                first[slot] = first[network];
                continue;
            }
            first[slot] = self.model.parameters.len();
            let Slot { name, domain, origin } = &self.slots[slot];
            for parameter in &domain.parameters {
                let value = Some(self.model.graph.constant(parameter.default));
                self.model.parameters.push(Parameter {
                    name: format!("{name}.{}", parameter.name),
                    unit: parameter.unit.clone(),
                    value,
                    structural: parameter.structural,
                    origin: (*origin).clone(),
                });
            }
        }
        first
    }

    /// Finds what a name in an instance stands for.
    fn place(&self, index: usize, op: &Op, first: &Firsts) -> Option<Place> {
        let instance = &self.instances[index];
        Some(match op {
            Op::Variable(id) => Place::Variable(instance.first_variable + id.index()),
            Op::Parameter(id) => Place::Parameter(instance.first_parameter + id.index()),
            Op::Across(at, i) => Place::Variable(first.across[self.slot(index, *at)] + *i as usize),
            Op::DomainParameter(at, i) => {
                Place::Parameter(first.parameters[self.slot(index, *at)] + *i as usize)
            }
            Op::DomainData(at, i) => Place::Data(first.data[self.slot(index, *at)] + *i as usize),
            Op::Member(child, inner) => {
                return self.place(instance.children[child.index()], inner, first);
            }
            _ => return None,
        })
    }

    /// Copies the expressions of an instance, replacing local names.
    fn import(&mut self, index: usize, first: &Firsts, tables: &mut Tables) -> Vec<ExprId> {
        let mut graph = std::mem::take(&mut self.model.graph);
        let variables = &self.model.variables;
        let source = &self.instances[index].component.graph;
        // The numbers themselves are needed only outside tables.
        let direct = crate::network::used_outside_tables(source);
        let map = graph.import(source, |graph, op, done| {
            if let Op::NetworkLookup(interpolation, extrapolation, data, point) = op {
                let place = |id: &ExprId| match self.place(index, source.op(*id), first)? {
                    Place::Data(id) => Some(id),
                    _ => None,
                };
                let data = data.iter().map(place).collect::<Option<Vec<usize>>>()?;
                let point = point.iter().map(|id| done[id.index()]).collect();
                let methods = (*interpolation, *extrapolation);
                return Some(tables.look_up(graph, &self.data, data, methods, point));
            }
            Some(match self.place(index, op, first)? {
                Place::Variable(id) => graph.variable(VariableId::new(id), variables[id].shape),
                Place::Parameter(id) => graph.parameter(ParameterId::new(id)),
                Place::Data(id) if direct.contains_key(op) => {
                    tables.elements(graph, &self.data[id], direct[op])
                }
                Place::Data(_) => graph.constant(0.0),
            })
        });
        self.model.graph = graph;
        map
    }

    /// Applies the initial values that parents want for variables of children.
    /// A target without a value of its own starts from zero.
    fn set_targets(&mut self, maps: &[Vec<ExprId>]) {
        for (index, instance) in self.instances.iter().enumerate() {
            for (child, place) in instance.component.children.iter().zip(&instance.children) {
                let first = self.instances[*place].first_variable;
                for target in &child.targets {
                    let variable = &mut self.model.variables[first + target.variable.index()];
                    variable.nominal = target.nominal.or(variable.nominal);
                    if target.lower.is_some() || target.upper.is_some() {
                        let own = variable.bounds.unwrap_or((f64::NEG_INFINITY, f64::INFINITY));
                        let limits = (target.lower.unwrap_or(own.0), target.upper.unwrap_or(own.1));
                        variable.bounds = Some(limits);
                    }
                    if target.value.is_none() && target.priority.is_none() {
                        continue;
                    }
                    let own = variable.initial;
                    let own_value = own.map(|initial| initial.value);
                    let value = target.value.map(|value| maps[index][value.index()]).or(own_value);
                    let value = value.unwrap_or_else(|| self.model.graph.constant(0.0));
                    let own_priority = own.map_or(Priority::None, |initial| initial.priority);
                    let priority = target.priority.unwrap_or(own_priority);
                    self.model.variables[first + target.variable.index()].initial =
                        Some(Initial { value, priority });
                }
            }
        }
    }

    /// Turns the inputs that a parent supplies into unknowns. The parent has
    /// the equations.
    fn supply_inputs(&mut self, first: &Firsts) {
        let mut sources: BTreeMap<usize, &Origin> = BTreeMap::new();
        for index in 0..self.instances.len() {
            let component = self.instances[index].component;
            for (atom, origin) in &component.supplied {
                let place = self.place(index, component.graph.op(*atom), first);
                let Some(Place::Variable(id)) = place else { continue };
                let variable = &mut self.model.variables[id];
                variable.kind = VariableKind::Continuous;
                variable.initial = None;
                if let Some(other) = sources.insert(id, origin) {
                    let message = format!("input `{}` has two sources", variable.name);
                    self.errors.push(
                        Diagnostic::error("conflicting-sources", message)
                            .at(other, "one is connected here")
                            .at(origin, "another one here"),
                    );
                }
            }
        }
    }

    /// Makes the across variables of each reference zero.
    fn reference_equations(
        &mut self,
        grounded: &BTreeMap<usize, (usize, &Origin)>,
        across: &[usize],
    ) {
        for (point, (_, origin)) in grounded {
            let Slot { name, domain, .. } = &self.slots[*point];
            for id in across[*point]..across[*point] + domain.across.len() {
                let shape = self.model.variables[id].shape;
                let value = self.model.graph.variable(VariableId::new(id), shape);
                let zero = self.model.graph.constant(0.0);
                let residual = self.model.graph.binary(BinaryOp::Subtract, value, zero);
                let origin = (*origin).clone();
                self.model.equations.push(Equation { owner: name.clone(), residual, origin });
            }
        }
    }

    /// Fills in parameter values from the parent, or else the default.
    fn set_parameters(&mut self, maps: &[Vec<ExprId>]) {
        for (index, instance) in self.instances.iter().enumerate() {
            for (position, parameter) in instance.component.parameters.iter().enumerate() {
                let bound = instance.parent.and_then(|(parent, child)| {
                    let child = &self.instances[parent].component.children[child];
                    let (_, value) =
                        child.bindings.iter().find(|(id, _)| id.index() == position)?;
                    Some(maps[parent][value.index()])
                });
                let value = bound.or_else(|| parameter.value.map(|v| maps[index][v.index()]));
                let target = &mut self.model.parameters[instance.first_parameter + position];
                target.value = value;
                if value.is_none() {
                    self.errors.push(
                        Diagnostic::error(
                            "no-value",
                            format!("parameter `{}` has no value", target.name),
                        )
                        .at(&parameter.origin, "has no default"),
                    );
                }
            }
        }
    }

    fn set_domain_parameters(&mut self, maps: &[Vec<ExprId>], domain_parameters: &[usize]) {
        let mut sources: BTreeMap<usize, (String, &Origin)> = BTreeMap::new();
        for (index, instance) in self.instances.iter().enumerate() {
            for source in &instance.component.parameter_sources {
                let target =
                    domain_parameters[self.slot(index, source.node)] + source.parameter as usize;
                let owner = instance.owner();
                let parameter = &mut self.model.parameters[target];
                if let Some((first, origin)) = sources.get(&target) {
                    let set = ("domain parameter", parameter.name.as_str());
                    let origins = [*origin, &source.origin];
                    self.errors.push(two_sources(set, [first, &owner], origins));
                    continue;
                }
                parameter.value = Some(maps[index][source.value.index()]);
                sources.insert(target, (owner, &source.origin));
            }
        }
    }

    /// Copies equations, events, operators and initial values of an instance.
    fn copy_behaviour(&mut self, index: usize, map: &[ExprId]) {
        let instance = &self.instances[index];
        let component = instance.component;
        let expr = |id: ExprId| map[id.index()];
        let variable = |id: VariableId| VariableId::new(instance.first_variable + id.index());
        let equation = |equation: &Equation| Equation {
            owner: instance.path.clone(),
            residual: expr(equation.residual),
            origin: equation.origin.clone(),
        };
        for (position, source) in component.variables.iter().enumerate() {
            self.model.variables[instance.first_variable + position].initial =
                source.initial.map(|i| Initial { value: expr(i.value), ..i });
        }
        self.model.equations.extend(component.equations.iter().map(equation));
        self.model.initial_equations.extend(component.initial_equations.iter().map(equation));
        let message = |message: &Message| {
            let Ok(message) = message.try_map(|id| Ok::<_, std::convert::Infallible>(expr(*id)));
            message.placed(&instance.path)
        };
        self.model.events.extend(component.events.iter().map(|event| {
            let Ok(trigger) =
                event.trigger.try_map(&mut |id| Ok::<_, std::convert::Infallible>(expr(*id)));
            Event {
                trigger,
                otherwise: event.otherwise,
                then: event.then,
                stop: event.stop,
                initial: event.initial,
                updates: event.updates.iter().map(|(v, e)| (variable(*v), expr(*e))).collect(),
                messages: event.messages.iter().map(message).collect(),
                origin: event.origin.clone(),
            }
        }));
        copy_checks(
            &mut self.model,
            &component.assertions,
            &component.queries,
            &instance.path,
            map,
        );
        self.model.energies.extend(component.energies.iter().map(|term| EnergyTerm {
            owner: instance.path.clone(),
            value: expr(term.value),
            ..term.clone()
        }));
        let charts = component.charts.iter();
        self.model.charts.extend(charts.map(|chart| chart.map(&instance.path, &expr, &variable)));
        self.model.operators.extend(component.operators.iter().map(|instance| {
            let Ok(operator) =
                instance.operator.try_map(|id| Ok::<_, std::convert::Infallible>(expr(*id)));
            let (output, origin) = (variable(instance.output), instance.origin.clone());
            OperatorInstance { operator, output, origin }
        }));
        self.model.analog.extend(component.analog.map(&instance.path, &expr, &variable));
    }

    /// Notes what domains say about the energy of flows, given by point and
    /// through variable.
    fn state_flows(&mut self, used: &BTreeSet<(usize, u32)>) {
        for (point, through) in used {
            let Slot { name, domain, .. } = &self.slots[*point];
            let flow = &domain.through[*through as usize];
            let Some(energy) = flow.energy else { continue };
            let (point, through) = (name.clone(), flow.name.clone());
            self.model.stated_flows.push(StatedFlow { point, through, energy });
        }
    }

    /// Adds conservation and domain equations for each connection point.
    fn connection_equations(&mut self, first: &Firsts) {
        let grounded = self.grounded_points();
        // For each point and through variable: port names and inward flows.
        let mut flows: BTreeMap<(usize, u32), (BTreeSet<usize>, Vec<ExprId>)> = BTreeMap::new();
        let mut returned: BTreeMap<(usize, u32), Vec<(VariableId, bool)>> = BTreeMap::new();
        for index in 0..self.instances.len() {
            let instance = &self.instances[index];
            for branch in &instance.component.branches {
                let id = VariableId::new(instance.first_variable + branch.variable.index());
                let graph = &mut self.model.graph;
                let inward = graph.variable(id, self.model.variables[id.index()].shape);
                let outward = graph.unary(UnaryOp::Negate, inward);
                for (end, flow, leaves) in
                    [(branch.from, inward, false), (branch.to, outward, true)]
                {
                    let Some(at) = end else { continue };
                    let slot = self.slot(index, at.node);
                    let point = self.points.find(slot);
                    // Any flow may leave through a reference.
                    if grounded.contains_key(&point) {
                        returned.entry((point, at.through)).or_default().push((id, leaves));
                        continue;
                    }
                    let (ports, terms) = flows.entry((point, at.through)).or_default();
                    ports.insert(slot);
                    terms.push(flow);
                }
            }
        }
        let used: BTreeSet<(usize, u32)> = flows.keys().chain(returned.keys()).copied().collect();
        self.state_flows(&used);
        for ((point, through), (ports, terms)) in flows {
            let from = ports.into_iter().map(|slot| self.slots[slot].name.clone()).collect();
            let Slot { name, domain, .. } = &self.slots[point];
            let residual = self.model.graph.sum(&terms);
            let reason = format!("conservation of {}", domain.through[through as usize].name);
            let origin = Origin::Generated { reason, from };
            self.model.equations.push(Equation { owner: name.clone(), residual, origin });
        }
        self.model.reference_flows = returned
            .into_iter()
            .map(|((point, through), terms)| {
                let Slot { name, domain, .. } = &self.slots[point];
                let through = domain.through[through as usize].name.clone();
                let component = self.instances[grounded[&point].0].path.clone();
                ReferenceFlow { point: name.clone(), through, terms, component }
            })
            .collect();
        self.reference_equations(&grounded, &first.across);
        for point in 0..self.slots.len() {
            let Slot { name, domain, .. } = &self.slots[point];
            let empty = domain.equations.is_empty() && domain.assertions.is_empty();
            if self.points.find(point) != point || empty || grounded.contains_key(&point) {
                continue;
            }
            let variables = &self.model.variables;
            let map = self.model.graph.import(&domain.graph, |graph, op, _| match op {
                Op::Variable(id) => {
                    let id = first.across[point] + id.index();
                    Some(graph.variable(VariableId::new(id), variables[id].shape))
                }
                Op::Parameter(id) => {
                    let id = ParameterId::new(first.parameters[point] + id.index());
                    Some(graph.insert(Op::Parameter(id), Shape::SCALAR))
                }
                _ => None,
            });
            for equation in &domain.equations {
                let residual = map[equation.residual.index()];
                let origin = equation.origin.clone();
                self.model.equations.push(Equation { owner: name.clone(), residual, origin });
            }
            copy_checks(&mut self.model, &domain.assertions, &domain.queries, name, &map);
        }
    }
}

/// Copies assertions and queries of a component or connection point.
fn copy_checks(
    model: &mut Model,
    assertions: &[Assertion],
    queries: &[Query],
    owner: &str,
    map: &[ExprId],
) {
    model.assertions.extend(assertions.iter().map(|assertion| Assertion {
        owner: owner.to_owned(),
        condition: map[assertion.condition.index()],
        ..assertion.clone()
    }));
    model.queries.extend(queries.iter().map(|query| Query {
        owner: owner.to_owned(),
        lookup: map[query.lookup.index()],
        ..query.clone()
    }));
}

impl Model {
    /// Number of scalar equations minus the number of scalar unknowns. Zero
    /// for a well-posed model.
    #[must_use]
    pub fn balance(&self) -> isize {
        let equations: usize =
            self.equations.iter().map(|e| self.graph.shape(e.residual).count()).sum();
        let known = |v: &&Variable| v.kind == VariableKind::Continuous;
        let unknowns: usize = self.variables.iter().filter(known).map(|v| v.shape.count()).sum();
        let charts: usize = self
            .charts
            .iter()
            .filter_map(|chart| chart.modes.first())
            .flat_map(|mode| &mode.equations)
            .map(|e| self.graph.shape(e.residual).count())
            .sum();
        (equations + charts + self.operators.len()).wrapping_sub(unknowns).cast_signed()
    }

    /// Finds a variable by its hierarchical name.
    #[must_use]
    pub fn variable(&self, name: &str) -> Option<VariableId> {
        self.variables.iter().position(|v| v.name == name).map(VariableId::new)
    }

    /// Finds a parameter by its hierarchical name.
    #[must_use]
    pub fn parameter(&self, name: &str) -> Option<ParameterId> {
        self.parameters.iter().position(|p| p.name == name).map(ParameterId::new)
    }

    /// The two sides of an equation written as `left = right`, or the residual
    /// and nothing for a generated sum.
    pub(crate) fn sides(&self, equation: &Equation) -> (ExprId, Option<ExprId>) {
        match self.graph.op(equation.residual) {
            Op::Binary(BinaryOp::Subtract, left, right) => (*left, Some(*right)),
            _ => (equation.residual, None),
        }
    }
}
