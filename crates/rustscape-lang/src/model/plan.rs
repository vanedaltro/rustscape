//! The parts of a component in the order in which they are built.
//!
//! Names in source text may be used before they are declared, and one part can
//! need several others first. So parts are planned while expressions are
//! evaluated, and handed to the builder at the end. The position in a list is
//! the identifier that the builder will give out.

use std::collections::{BTreeMap, HashMap};

use rustscape_ir::{
    Assembly, ChartBuilder, ChildId, Component, ComponentBuilder, ComponentId, Diagnostic,
    DomainId, EnergyKind, Expr, ExprKind, Library, ModeId, NodeId, NodeRef, NumberArray, Operator,
    Origin, ParameterId, Port, Priority, StatedFault, Trigger, VariableId,
};
use rustscape_units::Unit;

use super::equations::Check;
use super::events::Updates;

/// A scalar parameter.
#[derive(Debug)]
pub(super) struct Parameter {
    /// The member it belongs to, by position among the members.
    pub member: usize,
    pub name: String,
    pub unit: Unit,
    pub default: Expr,
    pub origin: Origin,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum VariableClass {
    Continuous,
    Input,
    Discrete,
}

/// A scalar variable, input or output.
#[derive(Debug)]
pub(super) struct Variable {
    pub name: String,
    pub unit: Unit,
    pub class: VariableClass,
    pub initial: Option<(Expr, Priority)>,
    /// Typical size in SI units.
    pub nominal: Option<f64>,
    /// Limits for the start in SI units.
    pub bounds: Option<(f64, f64)>,
    pub origin: Origin,
}

/// A component inside this one.
#[derive(Debug)]
pub(super) struct Child {
    pub name: String,
    pub component: ComponentId,
    pub values: Vec<(String, Expr)>,
    pub targets: Vec<(String, Option<Expr>, Option<Priority>)>,
    /// Typical size and limits of variables, in SI units.
    pub ranges: Vec<(String, [Option<f64>; 3])>,
    pub origin: Origin,
}

/// `left == right` for single values.
#[derive(Debug, Clone)]
pub(super) struct Scalar {
    pub left: Expr,
    pub right: Expr,
    pub unit: Unit,
    pub origin: Origin,
}

/// Branches of `when`: the first whose event happens makes its updates.
#[derive(Debug)]
pub(super) struct Clause {
    pub cases: Vec<(Trigger<Expr>, Updates)>,
    /// Whether the first case comes from initial equations.
    pub led: bool,
    pub origin: Origin,
}

/// A mode of a chart.
#[derive(Debug)]
pub(super) struct Mode {
    pub name: String,
    pub equations: Vec<Scalar>,
    pub entry: Updates,
    pub origin: Origin,
}

/// A transition between modes, which are given by position.
#[derive(Debug)]
pub(super) struct Step {
    pub from: usize,
    pub through: Option<usize>,
    pub to: usize,
    pub condition: Expr,
    pub origin: Origin,
}

#[derive(Debug)]
pub(super) struct Chart {
    /// The variable with the number of the active mode.
    pub active: Expr,
    pub modes: Vec<Mode>,
    /// Modes in which a run may start, with their conditions.
    pub initial: Vec<(usize, Expr, Origin)>,
    pub transitions: Vec<Step>,
    pub origin: Origin,
}

impl Chart {
    pub fn new(active: Expr, origin: Origin) -> Self {
        Self { active, modes: Vec::new(), initial: Vec::new(), transitions: Vec::new(), origin }
    }
}

/// One end of a flow; `None` is the reference.
pub(super) type End = Option<(NodeRef, String)>;

/// An array of data of a domain: name, unit, numbers in SI units and place.
pub(super) type SharedArray = (String, Unit, NumberArray, Origin);

/// A value for the domain parameter with a name at a node.
pub(super) type NetworkValue = (NodeRef, String, Expr, Origin);

#[derive(Debug, Default)]
pub(super) struct Plan {
    pub parameters: Vec<Parameter>,
    pub variables: Vec<Variable>,
    pub nodes: Vec<(String, DomainId, Origin)>,
    pub children: Vec<Child>,
    pub flows: Vec<(Expr, End, End, Origin)>,
    pub network_values: Vec<NetworkValue>,
    /// Arrays that a node gives to its network.
    pub network_data: Vec<(NodeRef, String, NumberArray, Origin)>,
    /// Arrays of networks of which only the size was used, which is that of the
    /// domain.
    pub sized: Vec<Expr>,
    /// Arrays of a domain.
    pub shared: Vec<SharedArray>,
    /// Typical sizes of the flows of a domain in SI units.
    pub flow_sizes: HashMap<String, f64>,
    pub equations: Vec<Scalar>,
    pub initial_equations: Vec<Scalar>,
    pub connections: Vec<(Port, Port, Origin)>,
    pub grounds: Vec<(Port, Origin)>,
    /// Inputs of children and where their values come from.
    pub supplies: Vec<(Expr, Expr, Origin)>,
    /// Operators on the past, with the variables that hold their results.
    pub operators: Vec<(Expr, Operator<Expr>, Origin)>,
    pub events: Vec<Clause>,
    pub charts: Vec<Chart>,
    /// Conditions that must hold, and whether only at the start.
    pub checks: Vec<(Check, bool)>,
    /// What the component says about the energy it stores and loses.
    pub energies: Vec<(Expr, EnergyKind)>,
    /// Parameters with the values that faults give them.
    pub changes: Vec<(Expr, Expr)>,
    /// What tools show of the faults of the component.
    pub faults: Vec<StatedFault>,
    pub blocks: bool,
    /// The nodes of a mechanism with their domains.
    pub ports: BTreeMap<String, (NodeRef, DomainId)>,
    /// The variables for those results of a mechanism that something uses.
    pub results: HashMap<String, Expr>,
}

fn position(length: usize) -> u32 {
    u32::try_from(length).unwrap_or(u32::MAX)
}

impl Plan {
    pub fn parameter(&mut self, parameter: Parameter) -> Expr {
        let id = ParameterId::from_index(position(self.parameters.len()));
        let origin = parameter.origin.clone();
        self.parameters.push(parameter);
        Expr::new(ExprKind::Parameter(id), origin)
    }

    pub fn variable(&mut self, variable: Variable) -> Expr {
        let id = VariableId::from_index(position(self.variables.len()));
        let origin = variable.origin.clone();
        self.variables.push(variable);
        Expr::new(ExprKind::Variable(id), origin)
    }

    pub fn node(&mut self, name: String, domain: DomainId, origin: Origin) -> NodeId {
        self.nodes.push((name, domain, origin));
        NodeId::from_index(position(self.nodes.len() - 1))
    }

    pub fn child(&mut self, child: Child) -> ChildId {
        self.children.push(child);
        ChildId::from_index(position(self.children.len() - 1))
    }

    /// Builds the component. `fixed` tells for each parameter whether its
    /// value decided what was planned.
    ///
    /// All parts are tried, so that one mistake does not hide others.
    pub fn build(
        &self,
        library: &Library,
        name: &str,
        origin: &Origin,
        fixed: impl Fn(usize) -> bool,
        mechanism: Option<&dyn Assembly>,
    ) -> Result<Component, Vec<Diagnostic>> {
        let mut builder = ComponentBuilder::new(library, name);
        builder.locate(origin);
        if mechanism.is_some() {
            builder.permit_any_names();
        }
        builder.state_faults(self.faults.clone());
        let mut errors = Vec::new();
        let mut check = |result: Result<(), Diagnostic>| errors.extend(result.err());
        let mut variables = Vec::new();
        for parameter in &self.parameters {
            builder.locate(&parameter.origin);
            let Parameter { name, unit, default, .. } = parameter;
            check(builder.derived_parameter(name, &unit.to_string(), default).map(drop));
        }
        for variable in &self.variables {
            let declared = declare(&mut builder, variable);
            let id = VariableId::from_index(position(variables.len()));
            variables.push(Expr::new(ExprKind::Variable(id), variable.origin.clone()));
            check(declared);
        }
        for (name, domain, origin) in &self.nodes {
            builder.locate(origin);
            check(builder.node(name, *domain).map(drop));
        }
        for child in &self.children {
            builder.locate(&child.origin);
            check(add_child(&mut builder, child));
        }
        // What follows refers to the parts by number, so all must be there.
        if !errors.is_empty() {
            return Err(errors);
        }
        self.relate(&mut builder, &mut errors);
        if let Some(mechanism) = mechanism {
            errors.extend(mechanism.write(&mut builder, library, &self.ports, &self.results).err());
        }
        if self.blocks {
            builder.block_domain_parameters();
        }
        if !errors.is_empty() {
            return Err(errors);
        }
        let mut component = builder.finish().map_err(|error| vec![error])?;
        for (built, planned) in component.parameters.iter_mut().zip(&self.parameters) {
            built.structural = fixed(planned.member);
        }
        Ok(component)
    }

    /// Adds what relates the declared parts to each other.
    fn relate(&self, builder: &mut ComponentBuilder<'_>, errors: &mut Vec<Diagnostic>) {
        let mut check = |result: Result<(), Diagnostic>| errors.extend(result.err());
        for (variable, from, to, origin) in &self.flows {
            builder.locate(origin);
            check(flow(builder, variable, from, to));
        }
        for (node, name, value, origin) in &self.network_values {
            builder.locate(origin);
            check(builder.set_domain_parameter(*node, name, value));
        }
        for (node, name, value, origin) in &self.network_data {
            builder.locate(origin);
            check(builder.set_domain_data(*node, name, value.clone()));
        }
        for array in &self.sized {
            builder.locate(array.origin());
            check(builder.rely_on_size(array));
        }
        for Scalar { left, right, .. } in &self.equations {
            check(builder.equation(left, right));
        }
        for Scalar { left, right, .. } in &self.initial_equations {
            check(builder.initial_equation(left, right));
        }
        for (left, right, origin) in &self.connections {
            builder.locate(origin);
            check(builder.connect(*left, *right));
        }
        for (port, origin) in &self.grounds {
            builder.locate(origin);
            builder.connect_reference(*port);
        }
        for (input, value, origin) in &self.supplies {
            let input = Expr::new(input.kind().clone(), origin.clone());
            check(builder.supply(&input, value));
        }
        for (parameter, value) in &self.changes {
            check(builder.change_parameter(parameter, value));
        }
        self.relate_events(builder, errors);
    }

    /// Adds operators on the past, events, charts and assertions.
    fn relate_events(&self, builder: &mut ComponentBuilder<'_>, errors: &mut Vec<Diagnostic>) {
        let mut check = |result: Result<(), Diagnostic>| errors.extend(result.err());
        for (output, operator, origin) in &self.operators {
            builder.locate(origin);
            check(builder.operator_for(output, operator));
        }
        for Clause { cases, origin, led } in &self.events {
            builder.locate(origin);
            let updates: Vec<Vec<(&Expr, Expr)>> = cases
                .iter()
                .map(|(_, updates)| updates.iter().map(|(to, new)| (to, new.clone())).collect())
                .collect();
            let cases = cases.iter().zip(&updates);
            let cases: Vec<_> =
                cases.map(|((trigger, _), list)| (trigger.clone(), list.as_slice())).collect();
            check(if *led { builder.clause_from_start(&cases) } else { builder.clause(&cases) });
        }
        for chart in &self.charts {
            builder.locate(&chart.origin);
            check(builder.chart_for(&chart.active, &describe(chart)));
        }
        for (Check { condition, message, action }, at_start) in &self.checks {
            check(if *at_start {
                builder.assert_at_start(condition, message, *action)
            } else {
                builder.assert(condition, message, *action)
            });
        }
        for (value, kind) in &self.energies {
            check(match kind {
                EnergyKind::Stored => builder.stores(value),
                EnergyKind::Lost => builder.loses(value),
            });
        }
    }
}

fn describe(chart: &Chart) -> ChartBuilder {
    let mut builder = ChartBuilder::new();
    let id = |mode: usize| ModeId::from_index(position(mode));
    for mode in &chart.modes {
        builder.locate(&mode.origin);
        let id = builder.mode(&mode.name);
        for Scalar { left, right, origin, .. } in &mode.equations {
            builder.locate(origin);
            builder.equation(id, left, right);
        }
        for (target, value) in &mode.entry {
            builder.locate(target.origin());
            builder.on_entry(id, target, value);
        }
    }
    for (mode, condition, origin) in &chart.initial {
        builder.locate(origin);
        builder.initial(id(*mode), condition);
    }
    for Step { from, through, to, condition, origin } in &chart.transitions {
        builder.locate(origin);
        match through {
            Some(through) => {
                builder.transition_through(id(*from), id(*through), id(*to), condition);
            }
            None => builder.transition(id(*from), id(*to), condition),
        }
    }
    builder
}

fn declare(builder: &mut ComponentBuilder<'_>, variable: &Variable) -> Result<(), Diagnostic> {
    builder.locate(&variable.origin);
    let (name, unit) = (&variable.name, variable.unit.to_string());
    let zero = || {
        let kind = ExprKind::Quantity(0.0, variable.unit.clone());
        Expr::new(kind, variable.origin.clone())
    };
    let start = || variable.initial.as_ref().map_or_else(zero, |(value, _)| value.clone());
    let declared = match variable.class {
        VariableClass::Input => builder.input(name, &unit, start())?,
        VariableClass::Discrete => builder.discrete(name, &unit, start())?,
        VariableClass::Continuous => {
            let declared = builder.variable(name, &unit)?;
            if let Some((value, priority)) = &variable.initial {
                builder.initial(&declared, value, *priority)?;
            }
            declared
        }
    };
    if let Some(nominal) = variable.nominal {
        builder.nominal(&declared, nominal / variable.unit.scale())?;
    }
    if let Some((low, high)) = variable.bounds {
        let shown = |value| variable.unit.from_si(value, rustscape_units::Temperature::Absolute);
        builder.bounds(&declared, shown(low), shown(high))?;
    }
    Ok(())
}

fn add_child(builder: &mut ComponentBuilder<'_>, child: &Child) -> Result<(), Diagnostic> {
    let id = builder.child(&child.name, child.component)?;
    for (name, value) in &child.values {
        builder.set(id, name, value)?;
    }
    for (name, value, priority) in &child.targets {
        builder.target(id, name, value.clone(), *priority)?;
    }
    for (name, [nominal, lower, upper]) in &child.ranges {
        builder.target_range(id, name, *nominal, *lower, *upper)?;
    }
    Ok(())
}

fn flow(
    builder: &mut ComponentBuilder<'_>,
    variable: &Expr,
    from: &End,
    to: &End,
) -> Result<(), Diagnostic> {
    let end = |builder: &ComponentBuilder<'_>, end: &End| {
        end.as_ref().map(|(node, through)| builder.flow_end(*node, through)).transpose()
    };
    let (from, to) = (end(builder, from)?, end(builder, to)?);
    builder.flow(variable, from, to)
}
