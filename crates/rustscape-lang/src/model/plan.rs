//! The parts of a component in the order in which they are built.
//!
//! Names in source text may be used before they are declared, and one part can
//! need several others first. So parts are planned while expressions are
//! evaluated, and handed to the builder at the end. The position in a list is
//! the identifier that the builder will give out.

use rustscape_ir::{
    ChildId, Component, ComponentBuilder, ComponentId, Diagnostic, DomainId, Expr, ExprKind,
    Library, NodeId, NodeRef, Origin, ParameterId, Port, Priority, VariableId,
};
use rustscape_units::Unit;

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

/// One end of a flow; `None` is the reference.
pub(super) type End = Option<(NodeRef, String)>;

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
    pub equations: Vec<Scalar>,
    pub initial_equations: Vec<Scalar>,
    pub connections: Vec<(Port, Port, Origin)>,
    pub grounds: Vec<(Port, Origin)>,
    /// Inputs of children and where their values come from.
    pub supplies: Vec<(Expr, Expr, Origin)>,
    pub blocks: bool,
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
    ) -> Result<Component, Vec<Diagnostic>> {
        let mut builder = ComponentBuilder::new(library, name);
        builder.locate(origin);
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
    }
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
