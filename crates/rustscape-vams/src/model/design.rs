//! The checked design: its instances and the nodes that connect them.

use std::collections::HashMap;
use std::sync::Arc;

use rustscape_ir::Diagnostic;

use super::elaborate::World;
use super::expression::{Body, ExpressionId};
use super::module::{InstanceId, Module, ModuleNode, NodeId, Parameter, VariableId};
use super::nature::{DisciplineId, Domain, Natures};
use super::paramset::{Chosen, hidden};
use super::session::{MIXED_SIGNAL, Session};
use super::system::SystemValues;
use crate::syntax::{Leaf, Place};

/// A complete design, ready to be brought into equations.
#[derive(Debug, Clone)]
pub struct Design {
    /// Natures and disciplines.
    pub natures: Natures,
    /// All instances. Each comes after the one around it.
    pub instances: Vec<Instance>,
    /// The nodes that remain when all connected nets are joined.
    pub nodes: Vec<DesignNode>,
    /// Warnings.
    pub warnings: Vec<Diagnostic>,
}

/// An instance of a module.
#[derive(Debug, Clone)]
pub struct Instance {
    /// Its name after those of all instances around it, separated by points.
    pub path: String,
    /// Its name in the module around it, with an index for one of an array.
    pub name: String,
    /// The instance around it.
    pub parent: Option<InstanceId>,
    /// Its module. Instances with the same parameters share one.
    pub module: Arc<Module>,
    /// For each of [`Module::nodes`] the position in [`Design::nodes`].
    pub nodes: Vec<usize>,
    /// For each of [`Module::ports`] whether something is connected.
    pub connected: Vec<bool>,
    /// The values of `$mfactor` and the like, those of the instances around
    /// it included.
    pub system: SystemValues,
    /// The paramsets through which it was made, that of the instance first.
    pub paramsets: Vec<Paramset>,
    /// Where it is written.
    pub place: Place,
}

/// A paramset with its values for one instance.
#[derive(Debug, Clone)]
pub struct Paramset {
    /// Its name.
    pub name: Arc<str>,
    /// Its parameters, to which the expressions of the body refer.
    pub parameters: Vec<Parameter>,
    /// Its variables, and the statements that calculate them from the
    /// variables of the module after each solution.
    pub body: Body,
    /// New values for output variables of the module.
    pub outputs: Vec<(VariableId, ExpressionId)>,
    /// The output variables of the module that are not shown, since the
    /// paramset has variables with these names.
    pub hidden: Vec<VariableId>,
    /// Where it is declared.
    pub place: Place,
}

/// A node of the design.
#[derive(Debug, Clone, PartialEq)]
pub struct DesignNode {
    /// The path of the uppermost net that belongs to it.
    pub name: String,
    /// The discipline of the uppermost net that has one.
    pub discipline: Option<DisciplineId>,
    /// Whether it is the reference node. All such nodes are the same.
    pub ground: bool,
    /// The smallest tolerance of the potential among all nets.
    pub potential_abstol: Option<f64>,
    /// The smallest tolerance of the flow among all nets.
    pub flow_abstol: Option<f64>,
    /// The potential from which the search for a solution begins.
    pub start: Option<f64>,
}

impl Design {
    /// The instance with a path.
    #[must_use]
    pub fn instance(&self, path: &str) -> Option<&Instance> {
        self.instances.iter().find(|instance| instance.path == path)
    }
}

/// Sets of nets that are connected.
struct Sets {
    parent: Vec<usize>,
    /// The disciplines in each set, by its representative.
    disciplines: Vec<Vec<DisciplineId>>,
}

impl Sets {
    fn find(&mut self, start: usize) -> usize {
        let mut root = start;
        while self.parent[root] != root {
            root = self.parent[root];
        }
        let mut present = start;
        while self.parent[present] != root {
            present = std::mem::replace(&mut self.parent[present], root);
        }
        root
    }

    /// Joins two sets. Returns disciplines that do not fit.
    fn join(
        &mut self,
        a: usize,
        b: usize,
        natures: &Natures,
    ) -> Option<(DisciplineId, DisciplineId)> {
        let (a, b) = (self.find(a), self.find(b));
        if a == b {
            return None;
        }
        // The one that was made first represents both.
        let (a, b) = (a.min(b), a.max(b));
        self.parent[b] = a;
        let more = std::mem::take(&mut self.disciplines[b]);
        let own = &mut self.disciplines[a];
        let mut wrong = None;
        for new in more {
            if !own.contains(&new) {
                let other = own.iter().find(|other| !natures.compatible(**other, new));
                wrong = wrong.or(other.map(|other| (*other, new)));
                own.push(new);
            }
        }
        wrong
    }
}

/// Joins the nets of all instances into nodes and collects the result.
pub(crate) fn connect<'t>(
    session: &Session<'t>,
    world: &World<'_, 't>,
    chosen: Vec<Chosen<'_, 't>>,
) -> Design {
    let mut offsets = Vec::with_capacity(world.slots.len());
    let mut sets = Sets { parent: Vec::new(), disciplines: Vec::new() };
    for slot in &world.slots {
        offsets.push(sets.parent.len());
        let module = &world.units[slot.unit].module;
        for node in &module.nodes {
            if let ModuleNode::Net(net, _) = node {
                sets.parent.push(sets.parent.len());
                sets.disciplines.push(module.nets[net.index()].discipline.into_iter().collect());
            }
        }
    }
    let global = |instance: usize, node: NodeId| {
        let module = &world.units[world.slots[instance].unit].module;
        match module.nodes[node.index()] {
            ModuleNode::Net(..) => offsets[instance] + node.index(),
            ModuleNode::Remote(other, node) => offsets[other.index()] + node.index(),
        }
    };
    for index in 0..world.slots.len() {
        connect_instance(session, world, index, &global, &mut sets);
    }
    join_converted(session, world, &global, &mut sets);
    let (nodes, position) = design_nodes(session, world, &mut sets);
    let instances = instances(world, chosen, &|instance, node| position[global(instance, node)]);
    Design { natures: session.natures().clone(), instances, nodes, warnings: Vec::new() }
}

/// Joins the nets at the ports of an instance.
fn connect_instance(
    session: &Session<'_>,
    world: &World<'_, '_>,
    index: usize,
    global: &impl Fn(usize, NodeId) -> usize,
    sets: &mut Sets,
) {
    let slot = &world.slots[index];
    let (Some(parent), Some((child, position))) = (slot.parent, slot.child) else { return };
    let child = &world.unit(parent).children[child];
    let count = child.range.map_or(1, super::value::Range::len);
    let natures = session.natures();
    let mixed = session.mixed.borrow();
    for link in &child.links {
        let key = (slot.path.clone(), link.port);
        if mixed.as_ref().is_some_and(|info| info.converted.contains(&key)) {
            continue;
        }
        let port = &world.units[slot.unit].module.ports[link.port];
        let width = port.nodes.len();
        if width == 0 {
            continue;
        }
        let outer = if link.nodes.len() == width {
            &link.nodes[..]
        } else if child.range.is_some() && link.nodes.len() == width * count {
            &link.nodes[position * width..(position + 1) * width]
        } else {
            let message = format!(
                "the port `{}` has {width} nets, but {} are connected",
                port.name,
                link.nodes.len()
            );
            session.error(link.place, "wrong-size", message);
            continue;
        };
        for (outer, inner) in outer.iter().zip(&port.nodes) {
            let (a, b) = (global(parent.index(), *outer), global(index, *inner));
            let Some((first, second)) = sets.join(a, b, natures) else { continue };
            let (first, second) = (&natures[first], &natures[second]);
            let discrete = [first, second].iter().any(|d| d.domain == Some(Domain::Discrete));
            let message = format!(
                "the port `{}` connects nets of the disciplines `{}` and `{}`",
                port.name, first.name, second.name
            );
            if discrete {
                session.error_help(link.place, "needs-mixed-signal", message, MIXED_SIGNAL);
            } else {
                let help = "connect nets of the same discipline, or put a module between them \
                    that converts one into the other";
                session.error_help(link.place, "incompatible-disciplines", message, help);
            }
        }
    }
}

/// Joins what the digital side has connected: the analog ends of converters,
/// and analog nets at ports of which other bits have a converter.
fn join_converted(
    session: &Session<'_>,
    world: &World<'_, '_>,
    global: &impl Fn(usize, NodeId) -> usize,
    sets: &mut Sets,
) {
    let mixed = session.mixed.borrow();
    let Some(info) = mixed.as_ref() else { return };
    let natures = session.natures();
    for (a, b) in &info.joins {
        let find = |end: &crate::mixed::End| {
            let instance = world.find(&end.module)?;
            let module = &world.unit(instance).module;
            let node = super::mixed::end_node(&module.nets, &module.nodes, end)?;
            Some(global(instance.index(), node))
        };
        let (Some(first), Some(second)) = (find(a), find(b)) else {
            let message =
                format!("the net `{}.{}` is not part of the analog design", b.module, b.net);
            session.push(rustscape_ir::Diagnostic::error("unknown-name", message));
            continue;
        };
        if let Some((first, second)) = sets.join(first, second, natures) {
            let message = format!(
                "a port connects `{}.{}` and `{}.{}`, whose disciplines `{}` and `{}` do not fit",
                a.module, a.net, b.module, b.net, natures[first].name, natures[second].name
            );
            session.push(rustscape_ir::Diagnostic::error("incompatible-disciplines", message));
        }
    }
}

/// The nodes of the design, and for each net which node it is.
fn design_nodes(
    session: &Session<'_>,
    world: &World<'_, '_>,
    sets: &mut Sets,
) -> (Vec<DesignNode>, Vec<usize>) {
    let natures = session.natures();
    let mut nodes: Vec<DesignNode> = Vec::new();
    let mut by_root: HashMap<usize, usize> = HashMap::new();
    let mut position = vec![0; sets.parent.len()];
    let mut net_index = 0;
    for slot in &world.slots {
        let module = &world.units[slot.unit].module;
        for node in &module.nodes {
            let ModuleNode::Net(net, element) = node else { continue };
            let net = &module.nets[net.index()];
            let element = *element as usize;
            let id = *by_root.entry(sets.find(net_index)).or_insert_with(|| {
                let index = net.range.map_or(String::new(), |r| format!("[{}]", r.index(element)));
                nodes.push(DesignNode {
                    name: format!("{}.{}{index}", slot.path, net.name),
                    discipline: None,
                    ground: false,
                    potential_abstol: None,
                    flow_abstol: None,
                    start: None,
                });
                nodes.len() - 1
            });
            position[net_index] = id;
            net_index += 1;
            let node = &mut nodes[id];
            node.ground |= net.ground;
            node.discipline = node.discipline.or(net.discipline);
            node.start = node.start.or(net.start[element]);
            let Some(discipline) = net.discipline else { continue };
            for (flow, slot) in [(false, &mut node.potential_abstol), (true, &mut node.flow_abstol)]
            {
                if let Some(nature) = natures.bound(discipline, flow) {
                    let abstol = natures[nature].abstol;
                    *slot = Some(slot.map_or(abstol, |other: f64| other.min(abstol)));
                }
            }
        }
    }
    (nodes, position)
}

fn instances<'t>(
    world: &World<'_, 't>,
    mut chosen: Vec<Chosen<'_, 't>>,
    node: &impl Fn(usize, NodeId) -> usize,
) -> Vec<Instance> {
    let modules = super::elaborate::modules(world);
    // Checking the statements of a paramset once for each module is enough.
    let mut known: HashMap<(usize, usize), Vec<Paramset>> = HashMap::new();
    let mut result = Vec::with_capacity(world.slots.len());
    for (index, slot) in world.slots.iter().enumerate() {
        let unit = &world.units[slot.unit];
        let module = &modules[slot.unit];
        let paramsets = slot.chosen.map_or(Vec::new(), |number| {
            let sets = known.entry((number, slot.unit));
            sets.or_insert_with(|| paramsets(&mut chosen[number], unit)).clone()
        });
        result.push(Instance {
            path: slot.path.clone(),
            name: slot.name.clone(),
            parent: slot.parent,
            module: Arc::clone(module),
            nodes: (0..module.nodes.len()).map(|n| node(index, NodeId::new(n))).collect(),
            connected: unit.connected.clone(),
            system: unit.system,
            paramsets,
            place: slot.place,
        });
    }
    result
}

/// Checks what the paramsets of an instance calculate.
fn paramsets<'t>(chosen: &mut Chosen<'_, 't>, module: &super::unit::Unit<'_, 't>) -> Vec<Paramset> {
    let mut result = Vec::new();
    let foreign: HashMap<String, _> = module
        .module
        .body
        .variables
        .iter()
        .enumerate()
        .filter(|(_, variable)| variable.output)
        .map(|(index, variable)| {
            let scalar = variable.dimensions.is_empty();
            (variable.name.to_string(), (VariableId::new(index), variable.ty, scalar))
        })
        .collect();
    for stage in &mut chosen.stages {
        let mut unit = stage.unit.clone();
        unit.foreign.clone_from(&foreign);
        let _ = unit.paramset_statements(&stage.statements);
        let mut outputs = Vec::new();
        for (name, value) in &stage.outputs {
            if let Some((id, ty, true)) = foreign.get(name.text()) {
                outputs.extend(unit.paramset_output(*id, *ty, *value));
            } else {
                let message = format!("the module has no output variable `{}`", name.text());
                unit.error(name.place(), "unknown-name", message);
            }
        }
        result.push(Paramset {
            name: stage.node.name().map_or("", Leaf::text).into(),
            hidden: hidden(&unit, module),
            parameters: unit.module.parameters,
            body: unit.module.body,
            outputs,
            place: stage.node.place(),
        });
    }
    result
}
