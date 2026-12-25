//! Nodes, branches and what flows through them.

use std::collections::{HashMap, HashSet};
use std::rc::Rc;

use rustscape_ir::{
    Diagnostic, DomainBuilder, DomainId, Expr, ExprId, ExprKind, Library, NodeRef, Port, Shape,
};

use super::frame::Frame;
use super::number::{Num, Truth};
use super::operator::TYPICAL;
use super::survey::{Survey, survey};
use super::{Lowering, short_path};
use crate::model::{
    Access, Branch, BranchKind, Design, DisciplineId, Module, NatureId, RemoteBranch,
};
use crate::report::Outcome;
use crate::syntax::Place;

/// Names in one discipline.
#[derive(Debug, Clone)]
pub(super) struct Kind {
    pub domain: DomainId,
    pub potential: String,
    pub potential_unit: String,
    /// The size and zero of the unit that the program uses for the potential,
    /// in SI units.
    pub potential_scale: (f64, f64),
    pub flow: String,
    pub flow_unit: String,
    /// The size of the unit that the program uses for the flow.
    pub flow_scale: f64,
    /// How large its potential typically is.
    pub size: Option<f64>,
}

pub(super) type Domains = HashMap<DisciplineId, Kind>;

/// A node of the design.
#[derive(Debug, Clone, Default)]
pub(super) struct Wire {
    /// Nothing for the reference node and for nodes without a discipline.
    node: Option<NodeRef>,
    potential: Option<ExprId>,
    /// The names and units of its discipline.
    kind: Option<Kind>,
    /// Whether something can flow into it.
    used: bool,
    /// Where something is said about it.
    place: Option<Place>,
}

/// The flows of the branches of an instance.
#[derive(Debug, Clone, Default)]
pub(super) struct Branches {
    /// The variable for the whole flow of all parallel devices.
    flows: Vec<Option<(Expr, ExprId)>>,
}

/// What a branch does in its slot of the variables.
const MODE: usize = 0;
const FLOW: usize = 1;
const POTENTIAL: usize = 2;

/// What stands before the names of an instance.
pub(super) fn prefix(path: &str) -> String {
    if path.is_empty() { String::new() } else { format!("{path}.") }
}

/// The unit of a nature, if quantities in it need no conversion.
pub(super) fn unit_of(library: &Library, design: &Design, nature: Option<NatureId>) -> String {
    let Some(nature) = nature else { return "1".to_owned() };
    let units = &design.natures[nature].units;
    match library.units.parse(units) {
        #[expect(clippy::float_cmp, reason = "the unit is exactly the one of the system")]
        Ok(unit) if unit.scale() == 1.0 && unit.offset() == 0.0 => units.to_string(),
        _ => "1".to_owned(),
    }
}

/// Makes a domain for every discipline. One without a potential or flow gets
/// one that is not shown.
pub(super) fn domains(library: &mut Library, design: &Design) -> Result<Domains, Diagnostic> {
    let mut result = Domains::new();
    let mut names = HashSet::new();
    let disciplines = design.natures.disciplines().iter().enumerate();
    for (index, discipline) in disciplines {
        let id = DisciplineId(crate::source::to_u32(index));
        let [potential, flow] = [false, true].map(|flow| design.natures.bound(id, flow));
        let mut name: String = discipline
            .name
            .chars()
            .map(|c| if c.is_ascii_alphanumeric() { c } else { '_' })
            .collect();
        if !name.starts_with(|c: char| c.is_ascii_alphabetic()) {
            name.insert(0, 'd');
        }
        while !names.insert(name.clone()) {
            name.push('_');
        }
        let access = |nature: Option<NatureId>, other: &str| {
            let access = nature.map(|nature| design.natures[nature].access.to_string());
            let simple = |c: char| c.is_ascii_alphanumeric() || c == '_';
            access
                .filter(|a| {
                    a.chars().all(simple) && a.starts_with(|c: char| c.is_ascii_alphabetic())
                })
                .unwrap_or_else(|| other.to_owned())
        };
        let first = access(potential, "potential");
        let mut second = access(flow, "flow");
        if first == second {
            second.push('_');
        }
        let units = [potential, flow].map(|nature| unit_of(library, design, nature));
        let nominal = |nature: Option<NatureId>| {
            let size = nature.map(|nature| design.natures[nature].abstol * TYPICAL);
            size.filter(|size| size.is_finite() && *size > 0.0)
        };
        let mut builder = DomainBuilder::new(library, &name);
        let across = builder.across(&first, &units[0], Shape::SCALAR)?;
        let size = nominal(potential);
        builder.typical(&across, 0.0, size, None)?;
        builder.through(&second, &units[1], Shape::SCALAR)?;
        let domain = builder.finish()?;
        let domain = library.add_domain(domain);
        let [potential_unit, flow_unit] = units;
        let kind = Kind {
            domain,
            potential: first,
            potential_unit,
            potential_scale: (1.0, 0.0),
            flow: second,
            flow_unit,
            flow_scale: 1.0,
            size,
        };
        result.insert(id, kind);
    }
    Ok(result)
}

/// The discipline of each node. A net without one can still be the end of a
/// branch.
pub(super) fn disciplines(design: &Design) -> Vec<Option<DisciplineId>> {
    let mut result: Vec<_> = design.nodes.iter().map(|node| node.discipline).collect();
    for instance in &design.instances {
        for branch in &instance.module.branches {
            for node in std::iter::once(branch.positive).chain(branch.negative) {
                let node = instance.nodes[node.index()];
                result[node] = result[node].or(Some(branch.discipline));
            }
        }
    }
    result
}

impl<'a> Lowering<'a> {
    /// Makes all nodes and the flows of all branches.
    pub(super) fn connect(
        &mut self,
        domains: &Domains,
        paths: &[String],
        wrapped: bool,
    ) -> Outcome<Vec<Rc<Survey>>> {
        let design = self.design;
        let mut known: HashMap<*const Module, Rc<Survey>> = HashMap::new();
        let surveys: Vec<Rc<Survey>> = design
            .instances
            .iter()
            .map(|instance| {
                let module = std::sync::Arc::as_ptr(&instance.module);
                Rc::clone(known.entry(module).or_insert_with(|| Rc::new(survey(&instance.module))))
            })
            .collect();
        for instance in &design.instances {
            if let Some(survey) = known.remove(&std::sync::Arc::as_ptr(&instance.module)) {
                self.check_probes(&instance.module, &survey);
            }
        }
        self.nodes(domains, wrapped)?;
        // Flows that other instances read.
        let mut remote = HashSet::new();
        for (index, survey) in surveys.iter().enumerate() {
            for branch in &survey.flows {
                if let Some((other, branch, _)) = self.remote(index, *branch) {
                    remote.insert((other, branch));
                }
            }
        }
        for (index, survey) in surveys.iter().enumerate() {
            let module = &design.instances[index].module;
            let mut flows = vec![None; module.branches.len()];
            for (number, branch) in module.branches.iter().enumerate() {
                let needed = branch.kind == BranchKind::Own
                    && (survey.contributed.contains(&number)
                        || survey.flows.contains(&number)
                        || remote.contains(&(index, number)));
                if needed {
                    flows[number] = Some(self.flow(domains, (index, number), &paths[index])?);
                }
            }
            self.branches.push(Branches { flows });
        }
        Ok(surveys)
    }

    /// A branch without a contribution measures its potential or its flow, but
    /// not both: one needs an open and the other a closed circuit.
    fn check_probes(&mut self, module: &Module, survey: &Survey) {
        for (number, branch) in module.branches.iter().enumerate() {
            let both = survey.potentials.contains(&number) && survey.flows.contains(&number);
            if !both || branch.kind != BranchKind::Own || survey.contributed.contains(&number) {
                continue;
            }
            let ends = branch_ends(module, branch);
            let message = format!(
                "both the potential and the flow of the branch `{ends}` are read, but nothing \
                 is contributed to it"
            );
            let help = "contribute to the branch, or use two branches in series: one for the \
                flow and one for the potential";
            self.error_help(branch.place, "wrong-access", message, help);
        }
    }

    fn nodes(&mut self, domains: &Domains, wrapped: bool) -> Outcome {
        let design = self.design;
        let disciplines = disciplines(design);
        let mut places = vec![None; design.nodes.len()];
        for instance in &design.instances {
            for net in &instance.module.nets {
                let node = instance.nodes[net.first.index()];
                places[node] = places[node].or(Some(net.place));
            }
        }
        for (index, node) in design.nodes.iter().enumerate() {
            let outer = self.outside.kinds.get(&index);
            let kind = outer.or_else(|| domains.get(&disciplines[index]?)).cloned();
            let place = places[index];
            let mut wire = Wire { kind, place, used: outer.is_some(), ..Wire::default() };
            // A port exists for others even if the module grounds it.
            let hidden = node.ground && !self.outside.ports.contains(&index);
            if let (Some(kind), false) = (&wire.kind, hidden) {
                let (path, net) = node.name.rsplit_once('.').unwrap_or(("", &node.name));
                // The name of an escaped net can contain points.
                let (path, net) = design
                    .instances
                    .iter()
                    .map(|instance| &instance.path)
                    .filter(|path| {
                        node.name.strip_prefix(path.as_str()).is_some_and(|r| r.starts_with('.'))
                    })
                    .max_by_key(|path| path.len())
                    .map_or((path, net), |path| (path.as_str(), &node.name[path.len() + 1..]));
                let path = prefix(&short_path(design, path, wrapped));
                let name = self.unique(&format!("{path}{}", net.replace('#', "\u{ff03}")));
                let at = place.unwrap_or(Place { first: 0, last: 0 });
                self.locate(at);
                let made = self.c.node(&name, kind.domain);
                let made = self.built(at, made)?;
                let across = self.c.across(made, &kind.potential);
                let across = self.built(at, across)?;
                if let Some(start) = node.start.filter(|start| start.is_finite()) {
                    let kind = kind.clone();
                    self.start(&across, start, &kind, at)?;
                }
                wire.node = Some(made);
                if node.ground {
                    self.c.connect_reference(made);
                } else {
                    let (scale, zero) = kind.potential_scale;
                    let id = Num::Id(self.kept(&across));
                    let id = self.subtract(id, Num::Known(zero));
                    let id = self.divide(id, Num::Known(scale));
                    let id = self.id(id);
                    self.sizes.extend(kind.size.map(|size| (id, size)));
                    wire.potential = Some(id);
                }
            }
            self.wires.push(wire);
        }
        self.outer_parts(wrapped)
    }

    /// Makes the parts that are written in another language.
    fn outer_parts(&mut self, wrapped: bool) -> Outcome {
        for part in &self.outside.parts {
            let instance = &self.design.instances[part.instance];
            self.locate(instance.place);
            let name = short_path(self.design, &instance.path, wrapped);
            let made = self.c.child(&name, part.component);
            let child = self.built(instance.place, made)?;
            for (name, value, unit) in &part.settings {
                let origin = self.present.clone();
                let value = Expr::new(ExprKind::Quantity(*value, unit.clone()), origin);
                let made = self.c.set(child, name, value);
                self.built(instance.place, made)?;
            }
            for (node, index) in &part.nodes {
                let port = Port { child: Some(child), node: *node };
                #[expect(clippy::float_cmp, reason = "one is exact")]
                if part.devices != 1.0 {
                    self.several(port, *index, part.devices, instance.place)?;
                    continue;
                }
                if self.design.nodes[*index].ground {
                    self.c.connect_reference(port);
                } else if let Some(own) = self.wires[*index].node {
                    let made = self.c.connect(own, port);
                    self.built(instance.place, made)?;
                }
            }
        }
        Ok(())
    }

    /// Connects one part that stands for several equal ones: the net has the
    /// flows of all of them, and the potential of each.
    fn several(&mut self, port: Port, index: usize, devices: f64, place: Place) -> Outcome {
        let Some(kind) = self.wires[index].kind.clone() else { return Ok(()) };
        let name = self.fresh("node");
        let made = self.c.node(&name, kind.domain);
        let own = self.built(place, made)?;
        let made = self.c.connect(own, port);
        self.built(place, made)?;
        let outer = self.wires[index].node;
        let across = |own: &mut Self, node| {
            let made = own.c.across(node, &kind.potential);
            own.built(place, made)
        };
        let inner = across(self, own)?;
        let potential = match outer.filter(|_| !self.design.nodes[index].ground) {
            Some(node) => across(self, node)?,
            None => self.with_unit(Num::Known(0.0), &kind.potential_unit),
        };
        // One flow leaves the net, and a part of it goes on to the device.
        let mut flows = Vec::new();
        for _ in 0..2 {
            let name = self.fresh("flow");
            let made = self.c.variable(&name, &kind.flow_unit);
            flows.push(self.built(place, made)?);
        }
        let (one, all) = (&flows[0], &flows[1]);
        let id = self.kept(one);
        let sum = self.multiply(Num::Id(id), Num::Known(devices));
        let sum = self.with_unit(sum, &kind.flow_unit);
        for (a, b) in [(&inner, &potential), (all, &sum)] {
            let made = self.c.equation(a, b);
            self.built(place, made)?;
        }
        let made = self.c.flow_end(own, &kind.flow);
        let end = self.built(place, made)?;
        let made = self.c.flow(one, None, Some(end));
        self.built(place, made)?;
        if let Some(node) = outer {
            let made = self.c.flow_end(node, &kind.flow);
            let end = self.built(place, made)?;
            let made = self.c.flow(all, Some(end), None);
            self.built(place, made)?;
        }
        Ok(())
    }

    /// The connection point of a node.
    pub(super) fn node_of(&self, index: usize) -> Option<NodeRef> {
        self.wires[index].node
    }

    /// Begins the search for a solution at a potential.
    fn start(&mut self, across: &Expr, start: f64, kind: &Kind, place: Place) -> Outcome {
        // Only own variables have starting values, so there is one that equals
        // the potential.
        let unit = kind.potential_unit.as_str();
        let (scale, zero) = kind.potential_scale;
        let start = start * scale + zero;
        let name = self.fresh("start");
        let made = self.c.variable(&name, unit);
        let own = self.built(place, made)?;
        let made = self.c.equation(&own, across);
        self.built(place, made)?;
        let start = if unit == "1" { Expr::from(start) } else { Expr::quantity(start, unit) };
        let made = self.c.hint(&own, start);
        self.built(place, made)
    }

    /// Makes the variable for the flow of a branch.
    fn flow(
        &mut self,
        domains: &Domains,
        (index, number): (usize, usize),
        path: &str,
    ) -> Outcome<(Expr, ExprId)> {
        let design = self.design;
        let instance = &design.instances[index];
        let module = &instance.module;
        let branch = &module.branches[number];
        self.locate(branch.place);
        let ends = [Some(branch.positive), branch.negative];
        let ends = ends.map(|end| end.map(|end| instance.nodes[end.index()]));
        let kind = domains.get(&branch.discipline);
        let (access, unit) =
            kind.map_or(("flow", "1"), |kind| (kind.flow.as_str(), kind.flow_unit.as_str()));
        let inside = branch_ends(module, branch);
        let name = self.unique(&format!("{}{access}({inside})", prefix(path)));
        let made = self.c.variable(&name, unit);
        let flow = self.built(branch.place, made)?;
        let tolerance = ends.iter().flatten().filter_map(|end| design.nodes[*end].flow_abstol);
        let size = tolerance.fold(f64::INFINITY, f64::min) * TYPICAL;
        if size.is_finite() && size > 0.0 {
            let made = self.c.nominal(&flow, size);
            self.built(branch.place, made)?;
            let id = self.kept(&flow);
            self.sizes.insert(id, size);
        }
        let mut variable = flow.clone();
        // Ends whose flow has another unit, since one of the disciplines gives
        // no meaning to it, get a variable of their own.
        let mut flows = Vec::new();
        for end in ends {
            let Some(end) = end else {
                flows.push(None);
                continue;
            };
            self.wires[end].used = true;
            let Some((node, kind)) = self.wires[end].node.zip(self.wires[end].kind.clone()) else {
                flows.push(None);
                continue;
            };
            let made = self.c.flow_end(node, &kind.flow);
            flows.push(Some((self.built(branch.place, made)?, kind.flow_unit, kind.flow_scale)));
        }
        let place = branch.place;
        #[expect(clippy::float_cmp, reason = "the unit is exactly the one of the system")]
        let same = |end: &Option<(_, String, f64)>| {
            end.as_ref().is_none_or(|(_, other, scale)| other == unit && *scale == 1.0)
        };
        if flows.iter().all(same) {
            let mut flows = flows.into_iter().map(|end| end.map(|(end, ..)| end));
            let (from, to) = (flows.next().flatten(), flows.next().flatten());
            if from.is_some() || to.is_some() {
                let made = self.c.flow(&variable, from, to);
                self.built(place, made)?;
            }
        } else {
            for (side, end) in flows.into_iter().enumerate() {
                let Some((end, other, scale)) = end else { continue };
                variable = flow.clone();
                if !same(&Some((end, other.clone(), scale))) {
                    let name = self.fresh("flow");
                    let made = self.c.variable(&name, &other);
                    variable = self.built(place, made)?;
                    let ids = [&variable, &flow].map(|v| self.kept(v));
                    let own = self.multiply(Num::Id(ids[1]), Num::Known(scale));
                    let [a, b] = [Num::Id(ids[0]), own].map(|value| self.plain(value));
                    let made = self.c.equation(&a, &b);
                    self.built(place, made)?;
                }
                let (from, to) = if side == 0 { (Some(end), None) } else { (None, Some(end)) };
                let made = self.c.flow(&variable, from, to);
                self.built(place, made)?;
            }
        }
        let id = self.kept(&flow);
        Ok((flow, id))
    }

    /// Potentials that nothing decides are zero.
    pub(super) fn float(&mut self) {
        for index in 0..self.wires.len() {
            let wire = self.wires[index].clone();
            let (Some(node), false) = (wire.node, wire.used) else { continue };
            let place = wire.place.unwrap_or(Place { first: 0, last: 0 });
            self.locate(place);
            self.c.connect_reference(node);
            // A pin that a device can do without.
            let open = |part: &super::foreign::OuterPart| {
                self.design.instances[part.instance].nodes.contains(&index)
            };
            if self.outside.parts.iter().any(open) {
                continue;
            }
            let name = &self.design.nodes[index].name;
            let message = format!("nothing decides the potential of `{name}`, so it is zero");
            let help = "connect the net, or contribute to a branch that ends there";
            self.warning(place, "floating-node", &message, help);
        }
    }

    // --- Reading

    /// The branch of another instance that a branch of an instance stands for,
    /// and whether it has the opposite direction.
    fn remote(&self, index: usize, branch: usize) -> Option<(usize, usize, bool)> {
        let kind = self.design.instances[index].module.branches[branch].kind;
        let BranchKind::Remote(other, which) = kind else { return None };
        let other = other.index();
        let branches = &self.design.instances[other].module.branches;
        match which {
            RemoteBranch::Named(id) => Some((other, id.index(), false)),
            RemoteBranch::Unnamed(positive, negative) => {
                let find = |ends: (_, _)| {
                    branches.iter().position(|b| {
                        let own = b.name.is_none() && b.kind == BranchKind::Own;
                        own && (Some(b.positive), b.negative) == ends
                    })
                };
                find((Some(positive), negative))
                    .map(|k| (other, k, false))
                    .or_else(|| find((negative, Some(positive))).map(|k| (other, k, true)))
            }
            RemoteBranch::Port(_) => None,
        }
    }

    /// The flow into an instance through a port.
    fn port_flow(&mut self, index: usize, port: usize, place: Place) -> Outcome<Num> {
        let design = self.design;
        let instance = &design.instances[index];
        let ports = &instance.module.ports;
        let Some(node) = ports[port].nodes.first().map(|node| instance.nodes[node.index()]) else {
            return Ok(Num::Known(0.0));
        };
        let others = ports.iter().enumerate().filter(|(other, _)| *other != port);
        let shared = others.flat_map(|(_, port)| &port.nodes);
        if shared.into_iter().any(|other| instance.nodes[other.index()] == node) {
            let name = &ports[port].name;
            let message = format!(
                "the port `{name}` is connected to another port of `{}`, so its flow is not known",
                instance.path
            );
            let help = "read the flow of a branch in series with the port instead";
            return Err(self.error_help(place, "unsupported", message, help));
        }
        // Whatever flows from the node into branches of the instance and all
        // below it has come through the port.
        let mut inside = vec![false; design.instances.len()];
        let mut sum = Num::Known(0.0);
        for (k, other) in design.instances.iter().enumerate() {
            inside[k] = k == index || other.parent.is_some_and(|parent| inside[parent.index()]);
            if !inside[k] {
                continue;
            }
            if self.outside.parts.iter().any(|p| p.instance == k) && other.nodes.contains(&node) {
                let message = format!(
                    "the flow through the port goes into `{}`, which is written in another \
                     language",
                    other.path
                );
                let help = "read the flow of a branch in series with the port instead";
                return Err(self.error_help(place, "unsupported", message, help));
            }
            for number in 0..other.module.branches.len() {
                let Some((_, flow)) = self.branches[k].flows[number] else { continue };
                let branch = &other.module.branches[number];
                if other.nodes[branch.positive.index()] == node {
                    sum = self.add(sum, Num::Id(flow));
                }
                if branch.negative.is_some_and(|end| other.nodes[end.index()] == node) {
                    sum = self.subtract(sum, Num::Id(flow));
                }
            }
        }
        let devices = instance.system.get(crate::model::SystemParameter::Multiplicity);
        Ok(self.divide(sum, Num::Known(devices)))
    }

    fn branch_flow(&mut self, index: usize, branch: usize) -> Num {
        let Some((_, id)) = self.branches[index].flows[branch] else { return Num::Known(0.0) };
        let system = &self.design.instances[index].system;
        let devices = system.get(crate::model::SystemParameter::Multiplicity);
        self.divide(Num::Id(id), Num::Known(devices))
    }

    fn potential(&self, node: usize) -> Num {
        self.wires[node].potential.map_or(Num::Known(0.0), Num::Id)
    }

    fn difference(&mut self, branch: usize) -> Num {
        let instance = self.instance_now();
        let branch = &instance.module.branches[branch];
        let positive = self.potential(instance.nodes[branch.positive.index()]);
        let negative =
            branch.negative.map_or(Num::Known(0.0), |n| self.potential(instance.nodes[n.index()]));
        self.subtract(positive, negative)
    }

    /// The potential or flow of a branch.
    pub(super) fn probe(&mut self, access: Access, place: Place) -> Outcome<Num> {
        let number = access.branch.index();
        let index = self.own.index;
        let value = if access.flow {
            match self.module().branches[number].kind {
                BranchKind::Own => self.branch_flow(index, number),
                BranchKind::Port(port) => self.port_flow(index, port as usize, place)?,
                BranchKind::Remote(other, RemoteBranch::Port(port)) => {
                    self.port_flow(other.index(), port as usize, place)?
                }
                BranchKind::Remote(..) => match self.remote(index, number) {
                    Some((other, branch, turned)) => {
                        let flow = self.branch_flow(other, branch);
                        if turned { self.subtract(Num::Known(0.0), flow) } else { flow }
                    }
                    None => Num::Known(0.0),
                },
            }
        } else {
            self.difference(number)
        };
        Ok(if access.reversed { self.subtract(Num::Known(0.0), value) } else { value })
    }

    // --- Contributing

    /// The slots of the branches of a module, which follow its variables, and
    /// that for the longest step.
    pub(super) fn branch_slots(&self) -> Vec<Rc<Vec<Num>>> {
        let zero = Num::Known(0.0);
        let branches = self.module().branches.iter().map(|_| Rc::new(vec![zero; 3]));
        branches
            .chain(std::iter::once(Rc::new(vec![Num::Known(super::finish::NO_LIMIT)])))
            .collect()
    }

    /// `<+`: adds to what the branch has. A change from flow to potential or
    /// back drops what was there.
    pub(super) fn contribute(&mut self, frame: &mut Frame<'a>, access: Access, value: Num) {
        let value = if access.reversed { self.subtract(Num::Known(0.0), value) } else { value };
        let slot = frame.body.variables.len() + access.branch.index();
        let old = Rc::clone(&frame.env[slot]);
        let is_potential = self.truth(old[MODE]);
        let (kept, own, other) = if access.flow {
            (self.not(is_potential), FLOW, POTENTIAL)
        } else {
            (is_potential, POTENTIAL, FLOW)
        };
        let before = self.select(kept, old[own], Num::Known(0.0));
        let list = Rc::make_mut(&mut frame.env[slot]);
        list[MODE] = Num::Known(f64::from(!access.flow));
        list[other] = Num::Known(0.0);
        list[own] = self.add(before, value);
    }

    /// `: ... ==`: the branch has whatever makes both sides equal.
    pub(super) fn contribute_indirectly(
        &mut self,
        target: Access,
        (left, right): (Num, Num),
        place: Place,
    ) -> Outcome {
        if self.here() != Truth::YES {
            let message = "an indirect contribution must not depend on the simulation";
            return Err(self.error(place, "misplaced-operator", message));
        }
        self.own.indirect.push((target.branch.index(), left, right));
        Ok(())
    }

    /// The equations of all branches of the instance.
    pub(super) fn equations(&mut self, frame: &Frame<'a>) -> Outcome {
        let module = self.module();
        for (number, branch) in module.branches.iter().enumerate() {
            let Some((_, id)) = self.branches[self.own.index].flows[number] else { continue };
            self.locate(branch.place);
            let found = self.own.indirect.iter().filter(|(k, ..)| *k == number);
            let found: Vec<(Num, Num)> = found.map(|(_, left, right)| (*left, *right)).collect();
            if let Some((left, right)) = found.first() {
                if found.len() > 1 {
                    let message = "the branch has more than one indirect contribution";
                    return Err(self.error(branch.place, "conflicting-contributions", message));
                }
                self.equal(*left, *right, branch.place)?;
                continue;
            }
            let potential = self.difference(number);
            if !self.own.survey.contributed.contains(&number) {
                // It only measures its flow.
                self.equal(potential, Num::Known(0.0), branch.place)?;
                continue;
            }
            let slot = Rc::clone(&frame.env[frame.body.variables.len() + number]);
            let devices = Num::Known(self.multiplicity());
            let mode = self.truth(slot[MODE]);
            let given = self.multiply(slot[FLOW], devices);
            match mode {
                Truth::Known(true) => self.equal(potential, slot[POTENTIAL], branch.place)?,
                Truth::Known(false) => self.equal(Num::Id(id), given, branch.place)?,
                Truth::Id(condition) => {
                    let condition = self.calm_condition(condition);
                    let sides = [potential, slot[POTENTIAL], Num::Id(id), given];
                    let [a, b, c, d] = sides.map(|side| self.plain(side));
                    let equations = self.c.either(condition, (&a, &b), (&c, &d));
                    self.built(branch.place, equations)?;
                }
            }
        }
        Ok(())
    }

    fn equal(&mut self, left: Num, right: Num, place: Place) -> Outcome {
        let (left, right) = (self.plain(left), self.plain(right));
        let made = self.c.equation(&left, &right);
        self.built(place, made)
    }
}

/// The name of a branch, or those of its ends.
fn branch_ends(module: &Module, branch: &Branch) -> String {
    if let Some(name) = &branch.name {
        return name.replace('#', "\u{ff03}");
    }
    let ends = std::iter::once(branch.positive).chain(branch.negative);
    let names: Vec<String> = ends.map(|end| node_name(module, end)).collect();
    names.join(",")
}

/// The name of a node within its module.
fn node_name(module: &Module, node: crate::model::NodeId) -> String {
    use crate::model::ModuleNode;
    let ModuleNode::Net(net, element) = module.nodes[node.index()] else {
        return format!("n{}", node.index());
    };
    let net = &module.nets[net.index()];
    let index = net.range.map_or(String::new(), |r| format!("[{}]", r.index(element as usize)));
    format!("{}{index}", net.name.replace('#', "\u{ff03}"))
}
