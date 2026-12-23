//! Turns a hierarchy of components into one system of equations.

use std::collections::{BTreeMap, BTreeSet};

use crate::diagnostic::{Diagnostic, Origin};
use crate::graph::{
    BinaryOp, ComponentId, ExprId, Graph, NodeRef, Op, ParameterId, Shape, UnaryOp, VariableId,
};
use crate::model::{
    Assertion, Component, Domain, Equation, Event, Initial, Library, Model, OperatorInstance,
    Parameter, Port, Query, Variable, VariableKind,
};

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

fn join_path(path: &str, name: &str) -> String {
    if path.is_empty() { name.to_owned() } else { format!("{path}.{name}") }
}

impl Library {
    /// Expands a component into a system of equations.
    ///
    /// Connected across variables become one variable, and each connection
    /// point gets a conservation equation for each through variable.
    ///
    /// # Errors
    ///
    /// Reports every network without a reference, every domain parameter with
    /// two sources, and every parameter without a value.
    pub fn flatten(&self, component: ComponentId) -> Result<Model, Vec<Diagnostic>> {
        let mut flat = Flattener::new(self, component);
        flat.connect();
        flat.check_references();
        flat.build()
    }
}

struct Flattener<'a> {
    library: &'a Library,
    instances: Vec<Instance<'a>>,
    slots: Vec<Slot<'a>>,
    /// Slots joined by connections.
    points: Groups,
    errors: Vec<Diagnostic>,
    model: Model,
}

impl<'a> Flattener<'a> {
    fn new(library: &'a Library, root: ComponentId) -> Self {
        let mut flat = Self {
            library,
            instances: Vec::new(),
            slots: Vec::new(),
            points: Groups(Vec::new()),
            errors: Vec::new(),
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
                operators: Vec::new(),
                hosts: library.hosts().to_vec(),
                warnings: Vec::new(),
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

    /// Joins slots that are connected, member by member for bundles.
    fn connect(&mut self) {
        for index in 0..self.instances.len() {
            for connection in &self.instances[index].component.connections {
                let ends = connection.ports.map(|Port { child, node }| {
                    let owner =
                        child.map_or(index, |child| self.instances[index].children[child.index()]);
                    let domain = self.instances[owner].component.nodes[node.node.index()].domain;
                    let members = self.library.domain(domain).members.len();
                    let width = if node.member.is_some() { 1 } else { members.max(1) };
                    (self.slot(owner, node), width)
                });
                for offset in 0..ends[0].1 {
                    self.points.join(ends[0].0 + offset, ends[1].0 + offset);
                }
            }
        }
    }

    /// Finds networks in which no flow can reach a reference.
    fn check_references(&mut self) {
        let mut networks = Groups(self.points.0.clone());
        let mut grounded = Vec::new();
        for (index, instance) in self.instances.iter().enumerate() {
            for branch in &instance.component.branches {
                match (branch.from, branch.to) {
                    (Some(from), Some(to)) => {
                        networks.join(self.slot(index, from), self.slot(index, to));
                    }
                    (Some(at), None) | (None, Some(at)) => grounded.push(self.slot(index, at)),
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
            let names: Vec<&str> = slots.iter().map(|&s| self.slots[s].name.as_str()).collect();
            let mut error = Diagnostic::error(format!(
                "this {} network has no reference: {}",
                domain.name,
                names.join(", ")
            ))
            .help(advice.clone());
            for &slot in slots {
                let Slot { name, origin, .. } = &self.slots[slot];
                error = error.at(origin, format!("node `{name}`"));
            }
            self.errors.push(error);
        }
    }

    fn build(mut self) -> Result<Model, Vec<Diagnostic>> {
        let across = self.across_variables();
        let domain_parameters = self.domain_parameters();
        let maps: Vec<Vec<ExprId>> = (0..self.instances.len())
            .map(|index| self.import(index, &across, &domain_parameters))
            .collect();
        self.set_parameters(&maps);
        self.set_domain_parameters(&maps, &domain_parameters);
        for (index, map) in maps.iter().enumerate() {
            self.copy_behaviour(index, map);
        }
        self.connection_equations(&across, &domain_parameters);
        if self.errors.is_empty() { Ok(self.model) } else { Err(self.errors) }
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
                    nominal: None,
                    bounds: None,
                    initial: None,
                    origin: (*origin).clone(),
                });
            }
        }
        first
    }

    /// Creates one set of domain parameters for each network. Returns, for
    /// each slot, the first of its parameters.
    fn domain_parameters(&mut self) -> Vec<usize> {
        let mut networks = Groups(self.points.0.clone());
        for instance in &self.instances {
            let component = instance.component;
            if component.blocks_domain_parameters || !component.children.is_empty() {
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
        let mut first = vec![0; self.slots.len()];
        for slot in 0..self.slots.len() {
            let network = networks.find(slot);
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
                    structural: false,
                    origin: (*origin).clone(),
                });
            }
        }
        first
    }

    /// Copies the expressions of an instance, replacing local names.
    fn import(
        &mut self,
        index: usize,
        across: &[usize],
        domain_parameters: &[usize],
    ) -> Vec<ExprId> {
        let instance = &self.instances[index];
        let (variables, slots) = (&self.model.variables, &instance.slots);
        let slot = |at: &NodeRef| slots[at.node.index()] + at.member.unwrap_or(0) as usize;
        self.model.graph.import(&instance.component.graph, |graph, op| {
            let variable = |graph: &mut Graph, id: usize| {
                Some(graph.variable(VariableId::new(id), variables[id].shape))
            };
            let parameter = |graph: &mut Graph, id: usize| {
                Some(graph.insert(Op::Parameter(ParameterId::new(id)), Shape::SCALAR))
            };
            match op {
                Op::Variable(id) => variable(graph, instance.first_variable + id.index()),
                Op::Parameter(id) => parameter(graph, instance.first_parameter + id.index()),
                Op::Across(at, i) => variable(graph, across[slot(at)] + *i as usize),
                Op::DomainParameter(at, i) => {
                    parameter(graph, domain_parameters[slot(at)] + *i as usize)
                }
                _ => None,
            }
        })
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
                        Diagnostic::error(format!("parameter `{}` has no value", target.name))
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
                let owner = if instance.path.is_empty() {
                    instance.component.name.clone()
                } else {
                    instance.path.clone()
                };
                let parameter = &mut self.model.parameters[target];
                if let Some((first, origin)) = sources.get(&target) {
                    self.errors.push(
                        Diagnostic::error(format!(
                            "`{first}` and `{owner}` both set domain parameter `{}`",
                            parameter.name
                        ))
                        .at(origin, format!("set by `{first}`"))
                        .at(&source.origin, format!("set by `{owner}`")),
                    );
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
        self.model.events.extend(component.events.iter().map(|event| {
            let Ok(trigger) =
                event.trigger.try_map(&mut |id| Ok::<_, std::convert::Infallible>(expr(*id)));
            Event {
                trigger,
                otherwise: event.otherwise,
                updates: event.updates.iter().map(|(v, e)| (variable(*v), expr(*e))).collect(),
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
        let charts = component.charts.iter();
        self.model.charts.extend(charts.map(|chart| chart.map(&instance.path, &expr, &variable)));
        self.model.operators.extend(component.operators.iter().map(|instance| {
            let Ok(operator) =
                instance.operator.try_map(|id| Ok::<_, std::convert::Infallible>(expr(*id)));
            let (output, origin) = (variable(instance.output), instance.origin.clone());
            OperatorInstance { operator, output, origin }
        }));
    }

    /// Adds conservation and domain equations for each connection point.
    fn connection_equations(&mut self, across: &[usize], domain_parameters: &[usize]) {
        // For each point and through variable: port names and inward flows.
        let mut flows: BTreeMap<(usize, u32), (BTreeSet<usize>, Vec<ExprId>)> = BTreeMap::new();
        for index in 0..self.instances.len() {
            let instance = &self.instances[index];
            for branch in &instance.component.branches {
                let id = VariableId::new(instance.first_variable + branch.variable.index());
                let graph = &mut self.model.graph;
                let inward = graph.variable(id, self.model.variables[id.index()].shape);
                let outward = graph.unary(UnaryOp::Negate, inward);
                for (end, flow) in [(branch.from, inward), (branch.to, outward)] {
                    let Some(at) = end else { continue };
                    let slot = self.slot(index, at);
                    let point = self.points.find(slot);
                    let (ports, terms) = flows.entry((point, branch.through)).or_default();
                    ports.insert(slot);
                    terms.push(flow);
                }
            }
        }
        for ((point, through), (ports, terms)) in flows {
            let from = ports.into_iter().map(|slot| self.slots[slot].name.clone()).collect();
            let Slot { name, domain, .. } = &self.slots[point];
            let residual = self.model.graph.sum(&terms);
            let reason = format!("conservation of {}", domain.through[through as usize].name);
            let origin = Origin::Generated { reason, from };
            self.model.equations.push(Equation { owner: name.clone(), residual, origin });
        }
        for point in 0..self.slots.len() {
            let Slot { name, domain, .. } = &self.slots[point];
            let empty = domain.equations.is_empty() && domain.assertions.is_empty();
            if self.points.find(point) != point || empty {
                continue;
            }
            let variables = &self.model.variables;
            let map = self.model.graph.import(&domain.graph, |graph, op| match op {
                Op::Variable(id) => {
                    let id = across[point] + id.index();
                    Some(graph.variable(VariableId::new(id), variables[id].shape))
                }
                Op::Parameter(id) => {
                    let id = ParameterId::new(domain_parameters[point] + id.index());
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
