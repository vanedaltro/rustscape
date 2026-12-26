//! Builds domains and components from Rust.

use std::collections::HashMap;
use std::sync::Arc;

use rustscape_units::{Dimension, Ratio, Temperature, Unit};

use crate::diagnostic::{Diagnostic, Origin};
use crate::expr::{Expr, ExprKind};
use crate::graph::{
    ChildId, ComponentId, DomainId, ExprId, Graph, NodeId, NodeRef, Op, ParameterId, Shape,
    VariableId,
};
use crate::lower::{Term, commensurate, second};
use crate::model::{
    Action, Assertion, Branch, Child, Component, Connection, DataSource, Domain, DomainData,
    DomainParameter, DomainVariable, EnergyKind, EnergyTerm, Equation, Event, FlowEnd, FlowEnergy,
    Initial, Library, Node, NumberArray, Operator, OperatorInstance, Parameter, ParameterSource,
    Port, Priority, START_AID, Storage, Target, Trigger, Variable, VariableKind,
};
use crate::moment::Operand;
use crate::scene::{Scene, Scenery};

pub(crate) type Built<T> = Result<T, Diagnostic>;

fn parse_unit(library: &Library, text: &str, origin: &Origin) -> Built<Unit> {
    library
        .units
        .parse(text)
        .map_err(|e| Diagnostic::error("invalid-unit", e.to_string()).at(origin, text))
}

/// Whether this is a name, or an element of an array such as `cell(2,3)`.
///
/// A program that writes components can end a name with `#`. No person can
/// write such a name in a model file, and results do not show the variable. The
/// compiler makes names of its own, which have something after the `#`.
fn is_name(name: &str) -> bool {
    let name = name.strip_suffix('#').unwrap_or(name);
    let (name, index) = match name.strip_suffix(')').and_then(|rest| rest.split_once('(')) {
        Some((name, index)) => (name, Some(index)),
        None => (name, None),
    };
    let digits = |part: &str| !part.is_empty() && part.bytes().all(|b| b.is_ascii_digit());
    name.starts_with(|c: char| c.is_alphabetic() || c == '_')
        && name.chars().all(|c| c.is_alphanumeric() || c == '_')
        && index.is_none_or(|index| index.split(',').all(digits))
}

/// Checks a name and that it is new, so hierarchical names stay unambiguous.
pub(crate) fn check_name<'a>(
    name: &str,
    origin: &Origin,
    existing: impl Iterator<Item = (&'a str, &'a Origin)>,
) -> Built<()> {
    if !is_name(name) {
        return Err(Diagnostic::error("invalid-name", format!("`{name}` is not a valid name"))
            .at(origin, "use letters, digits and `_`, not starting with a digit"));
    }
    check_unused(name, origin, existing)
}

fn check_unused<'a>(
    name: &str,
    origin: &Origin,
    mut existing: impl Iterator<Item = (&'a str, &'a Origin)>,
) -> Built<()> {
    if let Some((_, first)) = existing.find(|(other, _)| *other == name) {
        return Err(Diagnostic::error("duplicate-name", format!("`{name}` is declared twice"))
            .at(first, "first declared here")
            .at(origin, "declared again here"));
    }
    Ok(())
}

/// Builds a [`Domain`].
#[derive(Debug)]
pub struct DomainBuilder<'a> {
    library: &'a Library,
    /// Holds the across variables and parameters so that domain equations are
    /// checked like component equations.
    scope: Component,
    defaults: Vec<f64>,
    through: Vec<DomainVariable>,
    /// Positions of flows with a statement about their energy, and its place.
    stated: Vec<(usize, Origin)>,
    reference: Option<String>,
    storage: Option<Storage>,
    data: Vec<DomainData>,
    members: Vec<(String, DomainId)>,
    /// The place given by a front end.
    place: Option<Origin>,
}

impl<'a> DomainBuilder<'a> {
    /// Starts a domain.
    #[must_use]
    #[track_caller]
    pub fn new(library: &'a Library, name: &str) -> Self {
        Self {
            library,
            scope: Component::new(name, Origin::caller()),
            defaults: Vec::new(),
            through: Vec::new(),
            stated: Vec::new(),
            reference: None,
            storage: None,
            data: Vec::new(),
            members: Vec::new(),
            place: None,
        }
    }

    /// Says where in a model file the parts added from now on were written.
    /// The first place is also that of the definition itself. Without this,
    /// they have the place of the call in the Rust file.
    pub fn locate(&mut self, origin: &Origin) {
        if self.place.is_none() {
            self.scope.origin = origin.clone();
        }
        self.place = Some(origin.clone());
    }

    #[track_caller]
    pub(crate) fn here(&self) -> Origin {
        // A closure would hide the caller.
        match &self.place {
            Some(place) => place.clone(),
            None => Origin::caller(),
        }
    }

    fn check_new(&self, name: &str, origin: &Origin) -> Built<()> {
        let through = self.through.iter().map(|v| v.name.as_str());
        let data = self.data.iter().map(|d| d.name.as_str());
        let others = through.chain(data).map(|name| (name, &self.scope.origin));
        check_name(name, origin, names(&self.scope).chain(others))
    }

    /// Adds an across variable. The result is for use in domain equations.
    ///
    /// # Errors
    ///
    /// Fails if the name or unit is invalid.
    #[track_caller]
    pub fn across(&mut self, name: &str, unit: &str, shape: Shape) -> Built<Expr> {
        let origin = self.here();
        self.check_new(name, &origin)?;
        let unit = parse_unit(self.library, unit, &origin)?;
        Ok(declare(&mut self.scope, name, unit, shape, VariableKind::Continuous, origin))
    }

    /// Gives an across variable a value from which the search for a start
    /// begins, a typical size and limits, all in its declared unit.
    ///
    /// # Errors
    ///
    /// Fails if a value is not usable; see [`ComponentBuilder::nominal`] and
    /// [`ComponentBuilder::bounds`].
    pub fn typical(
        &mut self,
        variable: &Expr,
        start: f64,
        nominal: Option<f64>,
        bounds: Option<(f64, f64)>,
    ) -> Built<()> {
        let id = own_variable(&self.scope, variable)?;
        let unit = self.scope.variables[id.index()].unit.clone();
        let value = self.scope.graph.constant(unit.to_si(start, Temperature::Absolute));
        let initial = Some(Initial { value, priority: Priority::None });
        self.scope.variables[id.index()].initial = initial;
        if let Some(nominal) = nominal {
            set_nominal(&mut self.scope, variable, nominal)?;
        }
        bounds.map_or(Ok(()), |bounds| set_bounds(&mut self.scope, variable, bounds))
    }

    /// Adds a through variable.
    ///
    /// # Errors
    ///
    /// Fails if the name or unit is invalid.
    #[track_caller]
    pub fn through(&mut self, name: &str, unit: &str, shape: Shape) -> Built<()> {
        let origin = self.here();
        self.check_new(name, &origin)?;
        let unit = parse_unit(self.library, unit, &origin)?;
        let name = name.to_owned();
        self.through.push(DomainVariable {
            name,
            unit,
            shape,
            nominal: None,
            bounds: None,
            start: None,
            energy: None,
        });
        Ok(())
    }

    /// Gives a through variable a typical size in its declared unit. It has no
    /// influence on a model, only on what a [fault](Library::gap) of a
    /// connection lets pass.
    ///
    /// # Errors
    ///
    /// Fails if there is no such through variable or the size is not positive
    /// and finite.
    #[track_caller]
    pub fn typical_flow(&mut self, through: &str, nominal: f64) -> Built<()> {
        let origin = self.here();
        let name = self.scope.name.clone();
        let index = position(self.through.iter().map(|v| &v.name), through, || {
            format!("domain `{name}` has no through variable")
        });
        let index = index.map_err(|error| error.at(&origin, "used here"))?;
        if !(nominal.is_finite() && nominal > 0.0) {
            let message = "a nominal value must be positive and finite";
            return Err(Diagnostic::error("invalid-nominal", message).at(&origin, "set here"));
        }
        let own = &mut self.through[index as usize];
        own.nominal = Some(own.unit.to_si(nominal, Temperature::Difference));
        Ok(())
    }

    /// Says how the flow of a through variable carries energy, for energy
    /// accounts. This is needed only where its unit does not tell; see
    /// [`FlowEnergy`]. It does not affect a simulation.
    ///
    /// # Errors
    ///
    /// Fails if there is no such through variable. [`DomainBuilder::finish`]
    /// fails if the units of the domain contradict this.
    #[track_caller]
    pub fn carries(&mut self, through: &str, energy: FlowEnergy) -> Built<()> {
        let origin = self.here();
        let name = self.scope.name.clone();
        let index = position(self.through.iter().map(|v| &v.name), through, || {
            format!("domain `{name}` has no through variable")
        });
        let index = index.map_err(|error| error.at(&origin, "used here"))?;
        self.through[index as usize].energy = Some(energy);
        self.stated.push((index as usize, origin));
        Ok(())
    }

    /// Adds a parameter shared by each network, with its default value.
    ///
    /// # Errors
    ///
    /// Fails if the name or unit is invalid.
    #[track_caller]
    pub fn parameter(&mut self, name: &str, default: f64, unit: &str) -> Built<Expr> {
        let origin = self.here();
        self.check_new(name, &origin)?;
        let unit = parse_unit(self.library, unit, &origin)?;
        self.defaults.push(unit.to_si(default, Temperature::Absolute));
        Ok(declare_parameter(&mut self.scope, name, unit, None, origin))
    }

    /// Adds an array of data shared by each network, for tables that the
    /// components look up. `default` is in SI units.
    ///
    /// # Errors
    ///
    /// Fails if the name or unit is invalid, or the size does not match the
    /// number of values.
    #[track_caller]
    pub fn data(&mut self, name: &str, default: NumberArray, unit: &str) -> Built<()> {
        let origin = self.here();
        self.check_new(name, &origin)?;
        let unit = parse_unit(self.library, unit, &origin)?;
        default.check(&origin)?;
        self.data.push(DomainData { name: name.to_owned(), unit, default });
        Ok(())
    }

    /// Adds an equation that holds at every connection point.
    ///
    /// # Errors
    ///
    /// Fails if the sides cannot be equated.
    pub fn equation(&mut self, left: impl Into<Expr>, right: impl Into<Expr>) -> Built<()> {
        add_equation(&mut self.scope, self.library, &left.into(), &right.into())
    }

    /// Adds a condition that must hold at every connection point; see
    /// [`ComponentBuilder::assert`].
    ///
    /// # Errors
    ///
    /// Fails if the condition is not a single true or false value.
    pub fn assert(
        &mut self,
        condition: impl Into<Expr>,
        message: &str,
        action: Action,
    ) -> Built<()> {
        add_assertion(&mut self.scope, self.library, &condition.into(), message, action, false)
    }

    /// Requires each network to have a path to a reference. `advice` tells
    /// the user how to provide one.
    pub fn require_reference(&mut self, advice: &str) {
        self.reference = Some(advice.to_owned());
    }

    /// Requires that in each network the through variable with a name can reach
    /// a component that stores it, which is one with a branch from the node to
    /// the reference. `advice` tells the user how to provide one.
    ///
    /// # Errors
    ///
    /// Fails if there is no such through variable yet.
    pub fn require_storage(&mut self, through: &str, advice: &str) -> Built<()> {
        let through = position(self.through.iter().map(|v| &v.name), through, || {
            format!("domain `{}` has no through variable", self.scope.name)
        })?;
        self.storage = Some(Storage { through, advice: advice.to_owned() });
        Ok(())
    }

    /// Makes this a bundle and adds a member to it. A bundle in a bundle is
    /// written as members with names such as `cable.shield`.
    ///
    /// # Errors
    ///
    /// Fails if the name is taken or the member is itself a bundle.
    #[track_caller]
    pub fn member(&mut self, name: &str, domain: DomainId) -> Built<()> {
        let origin = self.here();
        let members = self.members.iter().map(|(name, _)| (name.as_str(), &self.scope.origin));
        for part in name.split('.') {
            check_name(part, &origin, std::iter::empty())?;
        }
        check_unused(name, &origin, members)?;
        if !self.library.domain(domain).members.is_empty() {
            return Err(Diagnostic::error("bundle", "a bundle cannot contain another bundle")
                .at(&origin, format!("`{}` is a bundle", self.library.domain(domain).name)));
        }
        self.members.push((name.to_owned(), domain));
        Ok(())
    }

    /// Completes the domain.
    ///
    /// # Errors
    ///
    /// Fails if the equations do not make up exactly for the difference
    /// between across and through variables, or a bundle has variables.
    pub fn finish(self) -> Built<Domain> {
        let Component {
            name,
            graph,
            parameters,
            variables,
            equations,
            assertions,
            queries,
            origin,
            ..
        } = self.scope;
        let across: usize = variables.iter().map(|v| v.shape.count()).sum();
        let through: usize = self.through.iter().map(|v| v.shape.count()).sum();
        let relations: usize = equations.iter().map(|e| graph.shape(e.residual).count()).sum();
        if variables.iter().any(|v| v.name.contains('#')) {
            return Err(Diagnostic::error(
                "unbalanced-domain",
                format!("domain `{name}` may differentiate only its across variables"),
            )
            .at(&origin, "declared here"));
        }
        if self.members.is_empty() {
            if across == 0 || across != through + relations {
                return Err(Diagnostic::error(
                    "unbalanced-domain",
                    format!(
                        "domain `{name}` has {across} across and {through} through variables, \
                     so it needs {} equations but has {relations}",
                        across.saturating_sub(through)
                    ),
                )
                .at(&origin, "declared here")
                .help(
                    "there must be as many across variables as through variables and equations",
                ));
            }
        } else if across + through + relations + parameters.len() + self.data.len() > 0
            || self.reference.is_some()
        {
            return Err(Diagnostic::error(
                "bundle",
                format!(
                    "domain `{name}` is a bundle and cannot have variables, parameters or rules"
                ),
            )
            .at(&origin, "declared here"));
        }
        let across: Vec<DomainVariable> = variables
            .into_iter()
            .map(|v| {
                let start = v.initial.and_then(|initial| graph.as_constant(initial.value));
                let Variable { name, unit, shape, nominal, bounds, .. } = v;
                DomainVariable { name, unit, shape, nominal, bounds, start, energy: None }
            })
            .collect();
        for (index, origin) in &self.stated {
            check_carried(self.library, &self.through, &across, *index)
                .map_err(|error| error.at(origin, "said here"))?;
        }
        let parameters = parameters
            .into_iter()
            .zip(self.defaults)
            .map(|(p, default)| DomainParameter {
                name: p.name,
                unit: p.unit,
                default,
                structural: false,
            })
            .collect();
        Ok(Domain {
            name,
            across,
            through: self.through,
            parameters,
            graph,
            equations,
            assertions,
            queries,
            reference: self.reference,
            storage: self.storage,
            data: self.data,
            members: self.members,
            origin,
        })
    }
}

/// One case of an event clause: what triggers it, and discrete variables with
/// their new values.
pub type Case<'a> = (Trigger<Expr>, &'a [(&'a Expr, Expr)]);

/// Builds a [`Component`].
///
/// Expressions returned by one builder are valid only in that builder.
#[derive(Debug)]
pub struct ComponentBuilder<'a> {
    pub(crate) library: &'a Library,
    pub(crate) component: Component,
    names: HashMap<String, Origin>,
    /// Which clause or chart assigns a variable.
    writers: HashMap<VariableId, Writer>,
    /// The first event of the clause that was added last.
    pub(crate) latest: usize,
    /// Whether names may have other characters than those of Rust programs.
    any_names: bool,
    /// The place given by a front end.
    place: Option<Origin>,
}

/// A component that is being built, without the library it belongs to.
///
/// A program whose objects cannot borrow from each other, such as a binding for
/// another language, keeps this between two calls of a builder.
#[derive(Debug)]
pub struct UnfinishedComponent {
    component: Component,
    names: HashMap<String, Origin>,
    writers: HashMap<VariableId, Writer>,
    latest: usize,
    any_names: bool,
    place: Option<Origin>,
}

impl UnfinishedComponent {
    /// Goes on with the same library, to which more can have been added.
    #[must_use]
    pub fn resume(self, library: &Library) -> ComponentBuilder<'_> {
        let Self { component, names, writers, latest, any_names, place } = self;
        ComponentBuilder { library, component, names, writers, latest, any_names, place }
    }
}

/// The position of the first event of a clause, or of a chart.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Writer {
    Clause(usize),
    Chart(usize),
}

fn names(component: &Component) -> impl Iterator<Item = (&str, &Origin)> {
    let Component { parameters, variables, nodes, children, .. } = component;
    let parameters = parameters.iter().map(|x| (x.name.as_str(), &x.origin));
    let variables = variables.iter().map(|x| (x.name.as_str(), &x.origin));
    let nodes = nodes.iter().map(|x| (x.name.as_str(), &x.origin));
    let children = children.iter().map(|x| (x.name.as_str(), &x.origin));
    parameters.chain(variables).chain(nodes).chain(children)
}

pub(crate) fn declare(
    component: &mut Component,
    name: &str,
    unit: Unit,
    shape: Shape,
    kind: VariableKind,
    origin: Origin,
) -> Expr {
    let id = VariableId::new(component.variables.len());
    component.variables.push(Variable {
        name: name.to_owned(),
        nominal: None,
        bounds: None,
        unit,
        shape,
        kind,
        initial: None,
        origin: origin.clone(),
    });
    Expr::new(ExprKind::Variable(id), origin)
}

fn declare_parameter(
    component: &mut Component,
    name: &str,
    unit: Unit,
    value: Option<ExprId>,
    origin: Origin,
) -> Expr {
    let id = ParameterId::new(component.parameters.len());
    component.parameters.push(Parameter {
        name: name.to_owned(),
        unit,
        value,
        structural: false,
        origin: origin.clone(),
    });
    Expr::new(ExprKind::Parameter(id), origin)
}

fn add_equation(
    component: &mut Component,
    library: &Library,
    left: &Expr,
    right: &Expr,
) -> Built<()> {
    let residual = component.residual(library, left, right)?;
    let origin = left.origin().clone();
    component.equations.push(Equation { owner: String::new(), residual, origin });
    Ok(())
}

fn add_assertion(
    component: &mut Component,
    library: &Library,
    condition: &Expr,
    message: &str,
    action: Action,
    only_at_start: bool,
) -> Built<()> {
    let term = component.lower(library, condition)?;
    component.condition(&term)?;
    component.reject_previous(&term)?;
    component.assertions.push(Assertion {
        owner: String::new(),
        condition: term.id,
        message: message.to_owned(),
        action,
        only_at_start,
        origin: condition.origin().clone(),
    });
    Ok(())
}

fn add_energy(
    component: &mut Component,
    library: &Library,
    value: &Expr,
    kind: EnergyKind,
) -> Built<()> {
    let term = component.lower(library, value)?;
    let (what, unit) = match kind {
        EnergyKind::Stored => ("the energy that a component stores", "J"),
        EnergyKind::Lost => ("the power that a component loses", "W"),
    };
    let wanted = library.units.parse(unit).map_err(|error| {
        Diagnostic::error("invalid-unit", error.to_string()).at(&term.origin, "used here")
    })?;
    if term.boolean || !component.graph.shape(term.id).is_scalar() {
        let label = if term.boolean { "is true or false" } else { "is an array" };
        let message = format!("{what} must be a single number");
        return Err(Diagnostic::error("type-mismatch", message).at(&term.origin, label));
    }
    if !term.unit.is_commensurate(&wanted) {
        let message = format!("{what} must have a unit like {unit}");
        return Err(Diagnostic::error("unit-mismatch", message)
            .at(&term.origin, format!("has unit {}", term.unit)));
    }
    component.reject_previous(&term)?;
    let parts = component.graph.reachable(&[term.id]);
    if kind == EnergyKind::Stored
        && parts.iter().any(|id| matches!(component.graph.op(*id), Op::Derivative(_)))
    {
        return Err(Diagnostic::error("misplaced", format!("{what} cannot use `der`"))
            .at(&term.origin, "contains a rate of change")
            .help("what is stored depends on the present state, not on how fast it changes"));
    }
    let (owner, origin) = (String::new(), value.origin().clone());
    component.energies.push(EnergyTerm { owner, kind, value: term.id, waves: Vec::new(), origin });
    Ok(())
}

/// Checks what a domain says about the energy of a flow against its units.
fn check_carried(
    library: &Library,
    through: &[DomainVariable],
    across: &[DomainVariable],
    index: usize,
) -> Built<()> {
    let own = &through[index];
    let unit = match own.energy {
        None | Some(FlowEnergy::Nothing) => return Ok(()),
        Some(FlowEnergy::Power | FlowEnergy::Product) => "W",
        Some(FlowEnergy::Rate) => "J",
    };
    let wanted = parse_unit(library, unit, &Origin::caller())?.dimension();
    let problem = |text: String| Diagnostic::error("unit-mismatch", text);
    if own.energy == Some(FlowEnergy::Power) {
        let message = format!("`{}` in {} is not a power", own.name, own.unit);
        return if own.unit.dimension() == wanted { Ok(()) } else { Err(problem(message)) };
    }
    let fits = |other: &&DomainVariable| {
        let product = other.unit.dimension().multiply(&own.unit.dimension());
        product == Some(wanted) && other.shape == own.shape
    };
    let alike =
        |other: &&DomainVariable| other.unit.is_commensurate(&own.unit) && other.shape == own.shape;
    let (partners, flows) =
        (across.iter().filter(fits).count(), through.iter().filter(alike).count());
    if partners == flows {
        return Ok(());
    }
    let what = if unit == "W" { "a power" } else { "an energy" };
    let message = format!("the across variable that makes {what} of `{}` is not clear", own.name);
    Err(problem(message).help(format!(
        "{partners} across variables times a flow in {} give {unit}, for {flows} such flows; there \
         must be one for each, in the same order",
        own.unit
    )))
}

fn own_variable(component: &Component, expr: &Expr) -> Built<VariableId> {
    match expr.kind() {
        ExprKind::Variable(id) if id.index() < component.variables.len() => Ok(*id),
        _ => Err(Diagnostic::error("not-a-variable", "expected a variable of this component")
            .at(expr.origin(), "is something else")),
    }
}

fn set_nominal(component: &mut Component, variable: &Expr, value: f64) -> Built<()> {
    let id = own_variable(component, variable)?;
    if !(value.is_finite() && value > 0.0) {
        let message = "a nominal value must be positive and finite";
        return Err(Diagnostic::error("invalid-nominal", message)
            .at(variable.origin(), format!("is {value}")));
    }
    let variable = &mut component.variables[id.index()];
    variable.nominal = Some(variable.unit.to_si(value, Temperature::Difference));
    Ok(())
}

fn set_bounds(component: &mut Component, variable: &Expr, (lower, upper): (f64, f64)) -> Built<()> {
    let id = own_variable(component, variable)?;
    if lower.partial_cmp(&upper) != Some(std::cmp::Ordering::Less) {
        let message = "the lower bound must be below the upper bound";
        return Err(Diagnostic::error("invalid-bounds", message)
            .at(variable.origin(), format!("bounds are {lower} and {upper}")));
    }
    let variable = &mut component.variables[id.index()];
    let limit = |value| variable.unit.to_si(value, Temperature::Absolute);
    variable.bounds = Some((limit(lower), limit(upper)));
    Ok(())
}

/// How the cases of an event belong together.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Joint {
    /// There is only one.
    Clause,
    /// Only the first that is triggered happens.
    Cases,
    /// All that are triggered happen in order.
    Sequence,
}

impl<'a> ComponentBuilder<'a> {
    /// Starts a component.
    #[must_use]
    #[track_caller]
    pub fn new(library: &'a Library, name: &str) -> Self {
        let component = Component::new(name, Origin::caller());
        Self {
            library,
            component,
            names: HashMap::new(),
            writers: HashMap::new(),
            latest: 0,
            any_names: false,
            place: None,
        }
    }

    /// Lets go of the library for a while.
    #[must_use]
    pub fn suspend(self) -> UnfinishedComponent {
        let Self { library: _, component, names, writers, latest, any_names, place } = self;
        UnfinishedComponent { component, names, writers, latest, any_names, place }
    }

    /// Says where in a model file the parts added from now on were written.
    /// The first place is also that of the definition itself. Without this,
    /// they have the place of the call in the Rust file.
    pub fn locate(&mut self, origin: &Origin) {
        if self.place.is_none() {
            self.component.origin = origin.clone();
        }
        self.place = Some(origin.clone());
    }

    /// Permits names with any characters but space from now on, for front ends
    /// whose names look different, such as `x.I(p,n)`. Such a name must not look
    /// like that of something inside a child. Results leave out names with a
    /// `#`.
    pub fn permit_any_names(&mut self) {
        self.any_names = true;
    }

    #[track_caller]
    pub(crate) fn here(&self) -> Origin {
        // A closure would hide the caller.
        match &self.place {
            Some(place) => place.clone(),
            None => Origin::caller(),
        }
    }

    /// Checks a new name and reserves it.
    pub(crate) fn check_new(&mut self, name: &str, origin: &Origin) -> Built<()> {
        let existing = self.names.get_key_value(name);
        let existing = existing.map(|(name, at)| (name.as_str(), at)).into_iter();
        let strange = |c: char| c.is_whitespace() || c.is_control();
        if self.any_names && !name.is_empty() && !name.contains(strange) {
            check_unused(name, origin, existing)?;
        } else if let Some(own) = self.of_fault(name) {
            check_name(own, origin, std::iter::empty())?;
            check_unused(name, origin, existing)?;
        } else {
            check_name(name, origin, existing)?;
        }
        self.names.insert(name.to_owned(), origin.clone());
        Ok(())
    }

    /// Adds a parameter with a default value.
    ///
    /// # Errors
    ///
    /// Fails if the name or unit is invalid.
    #[track_caller]
    pub fn parameter(&mut self, name: &str, default: f64, unit: &str) -> Built<Expr> {
        let value = Expr::quantity(default, unit);
        self.derived_parameter(name, unit, value)
    }

    /// Adds a parameter whose default value depends on other parameters.
    ///
    /// # Errors
    ///
    /// Fails if the name or unit is invalid, or the default does not fit.
    #[track_caller]
    pub fn derived_parameter(
        &mut self,
        name: &str,
        unit: &str,
        default: impl Into<Expr>,
    ) -> Built<Expr> {
        let origin = self.here();
        self.check_new(name, &origin)?;
        let unit = parse_unit(self.library, unit, &origin)?;
        let value = self.fixed(&default.into(), &unit, &origin)?;
        Ok(declare_parameter(&mut self.component, name, unit, Some(value), origin))
    }

    /// Adds a parameter that decides the shape of the model, such as an array
    /// size. It cannot be changed after compilation.
    ///
    /// # Errors
    ///
    /// Fails if the name or unit is invalid.
    #[track_caller]
    pub fn structural_parameter(&mut self, name: &str, default: f64, unit: &str) -> Built<Expr> {
        let parameter = self.parameter(name, default, unit)?;
        if let Some(last) = self.component.parameters.last_mut() {
            last.structural = true;
        }
        Ok(parameter)
    }

    /// Adds a parameter that every user of the component must set.
    ///
    /// # Errors
    ///
    /// Fails if the name or unit is invalid.
    #[track_caller]
    pub fn required_parameter(&mut self, name: &str, unit: &str) -> Built<Expr> {
        let origin = self.here();
        self.check_new(name, &origin)?;
        let unit = parse_unit(self.library, unit, &origin)?;
        Ok(declare_parameter(&mut self.component, name, unit, None, origin))
    }

    fn fixed(&mut self, value: &Expr, unit: &Unit, origin: &Origin) -> Built<ExprId> {
        let term = self.component.lower_fixed(self.library, value)?;
        self.component.expect_unit("assign between", unit, origin, &term)?;
        self.scalar(&term)?;
        Ok(term.id)
    }

    pub(crate) fn scalar(&self, term: &Term) -> Built<()> {
        let shape = self.component.graph.shape(term.id);
        if shape.is_scalar() {
            return Ok(());
        }
        Err(Diagnostic::error("size-mismatch", "expected a single value")
            .at(&term.origin, format!("is {shape}")))
    }

    /// Adds a scalar variable.
    ///
    /// # Errors
    ///
    /// Fails if the name or unit is invalid.
    #[track_caller]
    pub fn variable(&mut self, name: &str, unit: &str) -> Built<Expr> {
        self.array_variable(name, unit, Shape::SCALAR)
    }

    /// Adds a variable that may be an array.
    ///
    /// # Errors
    ///
    /// Fails if the name or unit is invalid.
    #[track_caller]
    pub fn array_variable(&mut self, name: &str, unit: &str, shape: Shape) -> Built<Expr> {
        let origin = self.here();
        self.check_new(name, &origin)?;
        let unit = parse_unit(self.library, unit, &origin)?;
        Ok(declare(&mut self.component, name, unit, shape, VariableKind::Continuous, origin))
    }

    /// Adds a value that the user of the model supplies while it runs.
    ///
    /// # Errors
    ///
    /// Fails if the name or unit is invalid, or the default does not fit.
    #[track_caller]
    pub fn input(&mut self, name: &str, unit: &str, default: impl Into<Expr>) -> Built<Expr> {
        let origin = self.here();
        self.check_new(name, &origin)?;
        let unit = parse_unit(self.library, unit, &origin)?;
        let kind = VariableKind::Input;
        let variable = declare(&mut self.component, name, unit, Shape::SCALAR, kind, origin);
        self.initial(&variable, default, Priority::High)?;
        Ok(variable)
    }

    /// Adds a variable that changes only at events.
    ///
    /// # Errors
    ///
    /// Fails if the name or unit is invalid, or the initial value does not fit.
    #[track_caller]
    pub fn discrete(&mut self, name: &str, unit: &str, initial: impl Into<Expr>) -> Built<Expr> {
        self.discrete_at(name, unit, &initial.into(), self.here())
    }

    /// Adds a factor that helps to find values to start from: it is always zero,
    /// but if the search for a start fails, the solver tries again with one and
    /// lets it shrink to zero.
    ///
    /// Equations that are hard to solve from far away can use it to add a term
    /// that makes them easy, such as a conductance in parallel with a junction.
    /// It has no name that a user could see.
    #[track_caller]
    pub fn start_aid(&mut self) -> Expr {
        let (id, origin) = (self.component.variables.len(), self.here());
        let (name, kind) = (format!("{START_AID}{id}"), VariableKind::Discrete);
        let zero = self.component.graph.constant(0.0);
        let own = declare(&mut self.component, &name, Unit::one(), Shape::SCALAR, kind, origin);
        self.component.variables[id].initial =
            Some(Initial { value: zero, priority: Priority::High });
        own
    }

    pub(crate) fn discrete_at(
        &mut self,
        name: &str,
        unit: &str,
        initial: &Expr,
        origin: Origin,
    ) -> Built<Expr> {
        self.check_new(name, &origin)?;
        let unit = parse_unit(self.library, unit, &origin)?;
        let kind = VariableKind::Discrete;
        let variable = declare(&mut self.component, name, unit, Shape::SCALAR, kind, origin);
        self.initial(&variable, initial, Priority::High)?;
        Ok(variable)
    }

    /// Adds a discrete variable that the user did not declare, with a name
    /// that contains `#` and the initial value zero.
    pub(crate) fn hidden_discrete(&mut self, name: &str, unit: Unit, origin: &Origin) -> Expr {
        let zero = self.component.graph.constant(0.0);
        let kind = VariableKind::Discrete;
        let variable =
            declare(&mut self.component, name, unit, Shape::SCALAR, kind, origin.clone());
        if let Some(variable) = self.component.variables.last_mut() {
            variable.initial = Some(Initial { value: zero, priority: Priority::High });
        }
        variable
    }

    /// Like [`ComponentBuilder::hidden_discrete`], for a continuous variable.
    pub(crate) fn hidden_continuous(&mut self, name: &str, unit: Unit, origin: &Origin) -> Expr {
        let kind = VariableKind::Continuous;
        declare(&mut self.component, name, unit, Shape::SCALAR, kind, origin.clone())
    }

    pub(crate) fn variable_id(&self, expr: &Expr) -> Built<VariableId> {
        own_variable(&self.component, expr)
    }

    /// Sets the wanted initial value of a variable.
    ///
    /// # Errors
    ///
    /// Fails if the value does not fit the variable.
    pub fn initial(
        &mut self,
        variable: &Expr,
        value: impl Into<Expr>,
        priority: Priority,
    ) -> Built<()> {
        let id = self.variable_id(variable)?;
        let Variable { unit, origin, .. } = self.component.variables[id.index()].clone();
        let value = self.fixed(&value.into(), &unit, &origin)?;
        self.component.variables[id.index()].initial = Some(Initial { value, priority });
        Ok(())
    }

    /// Sets the typical size of a variable, in its declared unit.
    ///
    /// # Errors
    ///
    /// Fails if the value is not positive and finite.
    pub fn nominal(&mut self, variable: &Expr, value: f64) -> Built<()> {
        set_nominal(&mut self.component, variable, value)
    }

    /// Limits the values that a variable may start with, in its declared unit.
    /// Use infinity for a side without a limit.
    ///
    /// # Errors
    ///
    /// Fails if the lower limit is not below the upper one.
    pub fn bounds(&mut self, variable: &Expr, lower: f64, upper: f64) -> Built<()> {
        set_bounds(&mut self.component, variable, (lower, upper))
    }

    /// Adds a connection point.
    ///
    /// # Errors
    ///
    /// Fails if the name is invalid.
    #[track_caller]
    pub fn node(&mut self, name: &str, domain: DomainId) -> Built<NodeRef> {
        let origin = self.here();
        self.check_new(name, &origin)?;
        let node = NodeId::new(self.component.nodes.len());
        self.component.nodes.push(Node { name: name.to_owned(), domain, origin });
        Ok(NodeRef { node, member: None })
    }

    /// Selects one member of a node with a bundled domain.
    ///
    /// # Errors
    ///
    /// Fails if there is no such member.
    #[track_caller]
    pub fn member(&self, node: NodeRef, name: &str) -> Built<NodeRef> {
        self.member_of(&self.component, node.node, name, &self.here())
    }

    fn member_of(
        &self,
        component: &Component,
        node: NodeId,
        name: &str,
        origin: &Origin,
    ) -> Built<NodeRef> {
        let domain = self.library.domain(component.nodes[node.index()].domain);
        let index = position(domain.members.iter().map(|(name, _)| name), name, || {
            format!("domain `{}` has no member", domain.name)
        });
        Ok(NodeRef { node, member: Some(index.map_err(|e| e.at(origin, "used here"))?) })
    }

    /// An across variable at a node.
    ///
    /// # Errors
    ///
    /// Fails if the domain has no such variable.
    #[track_caller]
    pub fn across(&self, node: NodeRef, name: &str) -> Built<Expr> {
        self.component.single(self.library, node)?;
        let domain = self.library.domain(self.library.domain_at(&self.component.nodes, node));
        let index = position(domain.across.iter().map(|v| &v.name), name, || {
            format!("domain `{}` has no across variable", domain.name)
        });
        let origin = self.here();
        let index = index.map_err(|e| e.at(&origin, "used here"))?;
        Ok(Expr::new(ExprKind::Across(node, index), origin))
    }

    /// Adds a variable for a flow that enters at `from` and leaves at `to`.
    /// Without `to`, the flow goes to the reference of the domain.
    ///
    /// # Errors
    ///
    /// Fails if the domain has no such through variable or the nodes differ in
    /// domain.
    #[track_caller]
    pub fn branch(
        &mut self,
        name: &str,
        through: &str,
        from: NodeRef,
        to: Option<NodeRef>,
    ) -> Built<Expr> {
        let origin = self.here();
        self.check_new(name, &origin)?;
        let nodes = &self.component.nodes;
        let id = self.library.domain_at(nodes, from);
        for node in std::iter::once(from).chain(to) {
            self.component.single(self.library, node)?;
            let other = self.library.domain_at(nodes, node);
            if other != id {
                return Err(self.different_domains(
                    &origin,
                    (&self.library.node_name(nodes, from), id),
                    (&self.library.node_name(nodes, node), other),
                ));
            }
        }
        let from = self.flow_end(from, through)?;
        let through = &self.library.domain(id).through[from.through as usize];
        let DomainVariable { unit, shape, .. } = through.clone();
        let kind = VariableKind::Continuous;
        let expr = declare(&mut self.component, name, unit, shape, kind, origin.clone());
        let variable = self.variable_id(&expr)?;
        let to = to.map(|node| FlowEnd { node, ..from });
        self.component.branches.push(Branch { variable, from: Some(from), to, origin });
        Ok(expr)
    }

    /// One end of a flow: a through variable at a node.
    ///
    /// # Errors
    ///
    /// Fails if the domain has no such through variable.
    #[track_caller]
    pub fn flow_end(&self, node: NodeRef, through: &str) -> Built<FlowEnd> {
        let origin = self.here();
        self.component.single(self.library, node)?;
        let domain = self.library.domain(self.library.domain_at(&self.component.nodes, node));
        let index = position(domain.through.iter().map(|v| &v.name), through, || {
            format!("domain `{}` has no through variable", domain.name)
        });
        Ok(FlowEnd { node, through: index.map_err(|e| e.at(&origin, "used here"))? })
    }

    /// Makes an existing variable flow from one end to the other. `None`
    /// stands for the reference of the domain at the other end. The domains
    /// may differ as long as the units fit.
    ///
    /// # Errors
    ///
    /// Fails if the unit or size of the variable does not fit the domains.
    #[track_caller]
    pub fn flow(
        &mut self,
        variable: &Expr,
        from: Option<FlowEnd>,
        to: Option<FlowEnd>,
    ) -> Built<()> {
        let origin = self.here();
        let id = self.variable_id(variable)?;
        let Variable { unit, shape, .. } = self.component.variables[id.index()].clone();
        for end in from.into_iter().chain(to) {
            let domain = self.library.domain_at(&self.component.nodes, end.node);
            let through = &self.library.domain(domain).through[end.through as usize];
            let (left, right) = ((&unit, variable.origin()), (&through.unit, &origin));
            self.component.warnings.extend(commensurate("let flow between", left, right)?);
            if through.shape != shape {
                let text = format!("sizes {shape} and {} do not match", through.shape);
                return Err(Diagnostic::error("size-mismatch", text)
                    .at(variable.origin(), format!("is {shape}"))
                    .at(&origin, format!("`{}` is {}", through.name, through.shape)));
            }
        }
        self.component.branches.push(Branch { variable: id, from, to, origin });
        Ok(())
    }

    fn different_domains(
        &self,
        origin: &Origin,
        (left, left_domain): (&str, DomainId),
        (right, right_domain): (&str, DomainId),
    ) -> Diagnostic {
        let (left_domain, right_domain) =
            (&self.library.domain(left_domain).name, &self.library.domain(right_domain).name);
        Diagnostic::error(
            "domain-mismatch",
            format!("cannot connect `{left}` ({left_domain}) to `{right}` ({right_domain})"),
        )
        .at(origin, "the domains are different")
    }

    /// A parameter of the network at a node.
    ///
    /// # Errors
    ///
    /// Fails if the domain has no such parameter.
    #[track_caller]
    pub fn domain_parameter(&self, node: NodeRef, name: &str) -> Built<Expr> {
        let origin = self.here();
        let index = self.domain_parameter_index(node, name, &origin)?;
        Ok(Expr::new(ExprKind::DomainParameter(node, index), origin))
    }

    fn domain_parameter_index(&self, node: NodeRef, name: &str, origin: &Origin) -> Built<u32> {
        self.component.single(self.library, node)?;
        let domain = self.library.domain(self.library.domain_at(&self.component.nodes, node));
        let index = position(domain.parameters.iter().map(|p| &p.name), name, || {
            format!("domain `{}` has no parameter", domain.name)
        });
        index.map_err(|e| e.at(origin, "used here"))
    }

    /// Sets a parameter for the whole network at a node.
    ///
    /// # Errors
    ///
    /// Fails if the domain has no such parameter or the value does not fit.
    #[track_caller]
    pub fn set_domain_parameter(
        &mut self,
        node: NodeRef,
        name: &str,
        value: impl Into<Expr>,
    ) -> Built<()> {
        let origin = self.here();
        let parameter = self.domain_parameter_index(node, name, &origin)?;
        let domain = self.library.domain(self.library.domain_at(&self.component.nodes, node));
        let unit = &domain.parameters[parameter as usize].unit;
        let value = self.fixed(&value.into(), unit, &origin)?;
        self.component.parameter_sources.push(ParameterSource { node, parameter, value, origin });
        Ok(())
    }

    /// An array of data of the network at a node, for
    /// [`NetworkLookup`](crate::NetworkLookup) or to take elements from.
    ///
    /// # Errors
    ///
    /// Fails if the domain has no such array.
    #[track_caller]
    pub fn domain_data(&self, node: NodeRef, name: &str) -> Built<Expr> {
        let origin = self.here();
        let index = self.domain_data_index(node, name, &origin)?;
        Ok(Expr::new(ExprKind::DomainData(node, index), origin))
    }

    fn domain_data_index(&self, node: NodeRef, name: &str, origin: &Origin) -> Built<u32> {
        self.component.single(self.library, node)?;
        let domain = self.library.domain(self.library.domain_at(&self.component.nodes, node));
        let index = position(domain.data.iter().map(|d| &d.name), name, || {
            format!("domain `{}` has no array", domain.name)
        });
        index.map_err(|e| e.at(origin, "used here"))
    }

    /// Sets an array of data for the whole network at a node. The numbers are
    /// in SI units, and there may be more or fewer than in the domain.
    ///
    /// # Errors
    ///
    /// Fails if the domain has no such array or the size does not match the
    /// number of values.
    #[track_caller]
    pub fn set_domain_data(&mut self, node: NodeRef, name: &str, value: NumberArray) -> Built<()> {
        let origin = self.here();
        let data = self.domain_data_index(node, name, &origin)?;
        value.check(&origin)?;
        self.component.data_sources.push(DataSource { node, data, value, origin });
        Ok(())
    }

    /// Notes that something was built for the size that an array of the domain
    /// has by default, although no expression uses its elements. A network that
    /// gives it another size is then refused, as if one did. `array` comes from
    /// [`domain_data`](Self::domain_data) or [`Expr::within`].
    ///
    /// # Errors
    ///
    /// Fails if `array` cannot be used here.
    pub fn rely_on_size(&mut self, array: &Expr) -> Built<()> {
        let array = self.component.lower(self.library, array)?;
        self.component.graph.element(array.id, 0);
        Ok(())
    }

    /// Keeps the domain parameters of the networks on each node separate.
    pub fn block_domain_parameters(&mut self) {
        self.component.blocks_domain_parameters = true;
    }

    /// Adds the equation `left = right`.
    ///
    /// # Errors
    ///
    /// Fails if the sides cannot be equated.
    pub fn equation(&mut self, left: impl Into<Expr>, right: impl Into<Expr>) -> Built<()> {
        add_equation(&mut self.component, self.library, &left.into(), &right.into())
    }

    /// Adds an equation that holds only at the start.
    ///
    /// # Errors
    ///
    /// Fails if the sides cannot be equated.
    pub fn initial_equation(&mut self, left: impl Into<Expr>, right: impl Into<Expr>) -> Built<()> {
        let left = left.into();
        let residual = self.component.residual(self.library, &left, &right.into())?;
        let origin = left.origin().clone();
        self.component.initial_equations.push(Equation { owner: String::new(), residual, origin });
        Ok(())
    }

    /// Requires a condition to hold at the start and during the whole run.
    /// `message` tells the user what is wrong if it does not.
    ///
    /// A condition that depends only on parameters is checked before anything
    /// is computed. Otherwise the moment of a violation is located like that of
    /// an event.
    ///
    /// # Errors
    ///
    /// Fails if the condition is not a single true or false value.
    pub fn assert(
        &mut self,
        condition: impl Into<Expr>,
        message: &str,
        action: Action,
    ) -> Built<()> {
        add_assertion(&mut self.component, self.library, &condition.into(), message, action, false)
    }

    /// Requires a condition to hold for the values a run starts from.
    ///
    /// # Errors
    ///
    /// Fails if the condition is not a single true or false value.
    pub fn assert_at_start(
        &mut self,
        condition: impl Into<Expr>,
        message: &str,
        action: Action,
    ) -> Built<()> {
        add_assertion(&mut self.component, self.library, &condition.into(), message, action, true)
    }

    /// Says that the component stores an energy, such as `0.5*C*v^2`. If this
    /// is called several times, it stores the sum. Only changes matter, so a
    /// constant more or less makes no difference.
    ///
    /// This does not affect a simulation. Energy accounts use it where the
    /// equations do not tell what is stored. A component that says what it
    /// stores also has to say with [`ComponentBuilder::loses`] what it loses,
    /// so that both can be compared with the equations: what enters at the ports
    /// is the increase of what is stored plus what is lost.
    ///
    /// # Errors
    ///
    /// Fails if the value is not a single energy or contains a derivative.
    pub fn stores(&mut self, energy: impl Into<Expr>) -> Built<()> {
        add_energy(&mut self.component, self.library, &energy.into(), EnergyKind::Stored)
    }

    /// Says that the component loses a power, such as `R*i^2`. See
    /// [`ComponentBuilder::stores`]. A negative power is one that it receives
    /// in another way than through its ports. Heat that leaves through a thermal
    /// port is a part of the loss; accounts show it apart.
    ///
    /// The power may contain derivatives of any variable, also of inputs: they
    /// are taken from the finished steps, and the solver does not see them.
    ///
    /// # Errors
    ///
    /// Fails if the value is not a single power.
    pub fn loses(&mut self, power: impl Into<Expr>) -> Built<()> {
        add_energy(&mut self.component, self.library, &power.into(), EnergyKind::Lost)
    }

    /// Assigns discrete variables when `condition` becomes true.
    ///
    /// # Errors
    ///
    /// Fails if a value does not fit, or a target is not discrete or is
    /// assigned by another clause.
    #[track_caller]
    pub fn when(&mut self, condition: impl Into<Expr>, updates: &[(&Expr, Expr)]) -> Built<()> {
        let trigger = Trigger::BecomesTrue(condition.into());
        self.whole_clause(&[(trigger, updates)], &self.here(), Joint::Clause)
    }

    /// Assigns discrete variables at the start of the simulation, once all
    /// variables have their initial values.
    ///
    /// # Errors
    ///
    /// Fails like [`ComponentBuilder::when`].
    #[track_caller]
    pub fn when_started(&mut self, updates: &[(&Expr, Expr)]) -> Built<()> {
        self.whole_clause(&[(Trigger::Start, updates)], &self.here(), Joint::Clause)
    }

    /// Adds an event clause with several cases. Of the cases that are
    /// triggered at the same moment, only the first makes its assignments.
    ///
    /// # Errors
    ///
    /// Fails like [`ComponentBuilder::when`].
    #[track_caller]
    pub fn clause(&mut self, cases: &[Case]) -> Built<()> {
        self.whole_clause(cases, &self.here(), Joint::Cases)
    }

    /// Like [`ComponentBuilder::clause`], but the first case, which happens at the
    /// start, belongs to the initial equations: it gives discrete variables the
    /// values that they have from the start. What it makes true did not become
    /// true, so that no event follows from it.
    ///
    /// # Errors
    ///
    /// Fails like [`ComponentBuilder::when`], and if the first case can happen
    /// later.
    #[track_caller]
    pub fn clause_from_start(&mut self, cases: &[Case]) -> Built<()> {
        let caller = self.here();
        if !matches!(cases.first(), Some((Trigger::Start, _))) {
            let text = "the first case of this clause must happen at the start";
            return Err(Diagnostic::error("not-an-event", text).at(&caller, "defined here"));
        }
        self.whole_clause(cases, &caller, Joint::Cases)?;
        self.component.events[self.latest].initial = true;
        Ok(())
    }

    /// Adds all cases of a clause or, if one of them is wrong, none.
    pub(crate) fn whole_clause(
        &mut self,
        cases: &[Case],
        caller: &Origin,
        joint: Joint,
    ) -> Built<()> {
        let first = self.component.events.len();
        self.latest = first;
        let mut add = || {
            for (position, (trigger, updates)) in cases.iter().enumerate() {
                let operands = trigger.operands();
                let own =
                    operands.first().filter(|_| joint != Joint::Clause).map(|c| c.origin().clone());
                let origin = own.unwrap_or_else(|| caller.clone());
                let joint = if position > 0 { joint } else { Joint::Clause };
                self.event(trigger, updates, joint, origin)?;
            }
            let events = self.component.events[first..].iter();
            let targets = events.flat_map(|event| event.updates.iter().map(|(id, _)| *id));
            self.claim(targets.collect(), Writer::Clause(first))
        };
        let added = add();
        if added.is_err() {
            self.component.events.truncate(first);
        }
        added
    }

    /// Notes who assigns variables. Fails if an independent part of the
    /// component assigns one of them.
    pub(crate) fn claim(&mut self, targets: Vec<VariableId>, writer: Writer) -> Built<()> {
        if targets.iter().any(|id| self.writers.get(id).is_some_and(|other| *other != writer)) {
            self.check_writers()?;
        }
        self.writers.extend(targets.into_iter().map(|id| (id, writer)));
        Ok(())
    }

    fn event(
        &mut self,
        trigger: &Trigger<Expr>,
        updates: &[(&Expr, Expr)],
        joint: Joint,
        origin: Origin,
    ) -> Built<()> {
        let mut kinds = trigger.operand_kinds().into_iter();
        let mut size = None;
        let trigger = trigger.try_map(&mut |operand| {
            let term = self.component.lower(self.library, operand)?;
            self.component.reject_previous(&term)?;
            let kind = kinds.next().unwrap_or(Operand::Condition);
            if kind == Operand::Condition {
                self.component.condition(&term)?;
                return Ok(term.id);
            }
            self.number(operand)?;
            let (unit, at) = match (kind, &size) {
                (Operand::Time, _) => (second(), &origin),
                (Operand::SizeLimit, Some((unit, at))) => (Unit::clone(unit), at),
                _ => (term.unit.clone(), &origin),
            };
            self.component.expect_unit("use in this event", &unit, at, &term)?;
            if kind == Operand::Size {
                size = Some((term.unit, term.origin));
            }
            Ok(term.id)
        })?;
        let updates = self.updates(updates.iter().map(|(t, v)| (*t, v)), &origin)?;
        let (otherwise, then) = (joint == Joint::Cases, joint == Joint::Sequence);
        let messages = Vec::new();
        let (stop, initial) = (None, false);
        let event = Event { trigger, otherwise, then, stop, initial, updates, messages, origin };
        self.component.events.push(event);
        Ok(())
    }

    /// Checks assignments made at one moment.
    pub(crate) fn updates<'e>(
        &mut self,
        list: impl Iterator<Item = (&'e Expr, &'e Expr)>,
        origin: &Origin,
    ) -> Built<Vec<(VariableId, ExprId)>> {
        let mut updates = Vec::new();
        for (target, value) in list {
            let id = self.variable_id(target)?;
            let variable = self.component.variables[id.index()].clone();
            if variable.kind != VariableKind::Discrete {
                return Err(Diagnostic::error(
                    "not-discrete",
                    format!(
                        "`{}` cannot be assigned at an event because it is not discrete",
                        variable.name
                    ),
                )
                .at(&variable.origin, "declared here"));
            }
            if self.component.charts.iter().any(|chart| chart.active == id) {
                return Err(Diagnostic::error(
                    "not-assignable",
                    format!(
                        "`{}` cannot be assigned because it is the active mode of a chart",
                        variable.name
                    ),
                )
                .at(&variable.origin, "declared here"));
            }
            if updates.iter().any(|(other, _)| *other == id) {
                return Err(Diagnostic::error(
                    "assigned-twice",
                    format!("`{}` is assigned twice", variable.name),
                )
                .at(origin, "in this event"));
            }
            let value = self.component.lower(self.library, value)?;
            let (unit, at) = (&variable.unit, &variable.origin);
            self.component.expect_unit("assign between", unit, at, &value)?;
            self.scalar(&value)?;
            updates.push((id, value.id));
        }
        Ok(updates)
    }

    /// Adds an operator that remembers the past and a variable for its result.
    ///
    /// # Errors
    ///
    /// Fails if the name is invalid or an operand does not fit.
    #[track_caller]
    pub fn operator(&mut self, name: &str, operator: &Operator<Expr>) -> Built<Expr> {
        let origin = self.here();
        self.check_new(name, &origin)?;
        let (checked, unit) = self.check_operator(operator, &origin)?;
        let kind = VariableKind::Continuous;
        let output = declare(&mut self.component, name, unit, Shape::SCALAR, kind, origin.clone());
        self.add_operator(&checked, &output, origin)?;
        Ok(output)
    }

    /// Like [`ComponentBuilder::operator`], but gives the result to a variable
    /// that was declared before. The operator determines it, so it needs no
    /// equation.
    ///
    /// # Errors
    ///
    /// Fails if `output` is no continuous scalar variable of the component, or
    /// an operand or the unit of the result does not fit.
    #[track_caller]
    pub fn operator_for(&mut self, output: &Expr, operator: &Operator<Expr>) -> Built<()> {
        let origin = self.here();
        let (checked, unit) = self.check_operator(operator, &origin)?;
        let variable = &self.component.variables[self.variable_id(output)?.index()];
        let fits = variable.kind == VariableKind::Continuous && variable.shape == Shape::SCALAR;
        if !fits || !variable.unit.is_commensurate(&unit) {
            let message = format!("`{}` cannot hold the result of an operator", variable.name);
            return Err(Diagnostic::error("type-mismatch", message)
                .at(&origin, format!("needs a continuous variable with unit {unit}")));
        }
        self.add_operator(&checked, output, origin)
    }

    fn check_operator(
        &mut self,
        operator: &Operator<Expr>,
        origin: &Origin,
    ) -> Built<(Operator<Term>, Unit)> {
        let checked = operator.try_map(|expr| {
            let term = self.component.lower(self.library, expr)?;
            self.component.reject_previous(&term)?;
            self.scalar(&term)?;
            Ok(term)
        })?;
        let unit = self.operator_unit(&checked, origin)?;
        self.fixed_operands(&checked)?;
        Ok((checked, unit))
    }

    fn add_operator(
        &mut self,
        operator: &Operator<Term>,
        output: &Expr,
        origin: Origin,
    ) -> Built<()> {
        let operator = operator.try_map(|term| Ok::<_, Diagnostic>(term.id))?;
        let id = self.variable_id(output)?;
        self.component.operators.push(OperatorInstance { operator, output: id, origin });
        Ok(())
    }

    /// A delay whose operands were checked and that is its own maximum.
    pub(crate) fn unchecked_delay(
        &mut self,
        name: &str,
        input: &Expr,
        delay: &Expr,
        origin: Origin,
    ) -> Built<Expr> {
        let input = self.number(input)?;
        let unit = input.unit.clone();
        let (delay, maximum) = (self.number(delay)?, Some(self.number(delay)?));
        let output = self.hidden_continuous(name, unit, &origin);
        let operator = Operator::Delay { input, delay, maximum, history: None };
        self.add_operator(&operator, &output, origin)?;
        Ok(output)
    }

    /// Checks that limits on the past are known beforehand.
    fn fixed_operands(&self, operator: &Operator<Term>) -> Built<()> {
        match operator {
            Operator::Delay { delay, maximum, history, .. } => {
                if let Some(maximum) = maximum {
                    self.parametric("the maximum of a delay", maximum, false)?;
                } else {
                    self.parametric("a delay without a maximum", delay, false)
                        .map_err(|error| error.help("declare the longest delay as its maximum"))?;
                }
                history.as_ref().map_or(Ok(()), |history| {
                    self.parametric("the history of a delay", history, true)
                })
            }
            Operator::MovingIntegral { window, .. } => {
                self.parametric("the window of an integral", window, false)
            }
            _ => Ok(()),
        }
    }

    /// Checks the operands of an operator and returns the unit of its result.
    fn operator_unit(&mut self, operator: &Operator<Term>, origin: &Origin) -> Built<Unit> {
        let scaled = |unit: &Unit, seconds: i64| -> Built<Unit> {
            Ratio::new(seconds, 1)
                .and_then(|power| second().power(power))
                .and_then(|time| unit.dimension().multiply(&time.dimension()))
                .map(Unit::si)
                .ok_or_else(|| {
                    Diagnostic::error("unit-too-large", "the unit is too large").at(origin, "here")
                })
        };
        let component = &mut self.component;
        let mut expect = |unit: &Unit, term: &Term| {
            component.expect_unit("use in this operator", unit, origin, term)
        };
        Ok(match operator {
            Operator::Integral { input, initial, reset } => {
                let unit = scaled(&input.unit, 1)?;
                expect(&input.unit, input)?;
                expect(&unit, initial)?;
                if let Some(reset) = reset {
                    component.condition(reset)?;
                }
                unit
            }
            Operator::Delay { input, delay, maximum, history } => {
                for value in std::iter::once(input).chain(history) {
                    expect(&input.unit, value)?;
                }
                for time in std::iter::once(delay).chain(maximum) {
                    expect(&second(), time)?;
                }
                input.unit.clone()
            }
            Operator::MovingIntegral { input, window } => {
                expect(&input.unit, input)?;
                expect(&second(), window)?;
                scaled(&input.unit, 1)?
            }
            Operator::Transition { input, delay, rise, fall } => {
                expect(&input.unit, input)?;
                for time in [delay, rise, fall] {
                    expect(&second(), time)?;
                }
                input.unit.clone()
            }
            Operator::Slew { input, rise, fall } => {
                expect(&input.unit, input)?;
                let rate = scaled(&input.unit, -1)?;
                expect(&rate, rise)?;
                expect(&rate, fall)?;
                input.unit.clone()
            }
            Operator::LastCrossing { input, .. } => {
                expect(&input.unit, input)?;
                second()
            }
            Operator::Laplace { input, numerator, denominator } => {
                expect(&input.unit, input)?;
                let mut gain = Dimension::NONE;
                for (terms, sign) in [(numerator, Ratio::ONE), (denominator, Ratio::MINUS_ONE)] {
                    let Some(first) = terms.first() else {
                        return Err(Diagnostic::error(
                            "argument-count",
                            "a transfer function needs coefficients",
                        )
                        .at(origin, "here"));
                    };
                    for (power, term) in (0..).zip(terms) {
                        expect(&scaled(&first.unit, power)?, term)?;
                    }
                    gain = first
                        .unit
                        .dimension()
                        .power(sign)
                        .and_then(|unit| gain.multiply(&unit))
                        .ok_or_else(|| {
                            Diagnostic::error("unit-too-large", "the unit is too large")
                                .at(origin, "here")
                        })?;
                }
                let unit = input.unit.dimension().multiply(&gain);
                Unit::si(unit.ok_or_else(|| {
                    Diagnostic::error("unit-too-large", "the unit is too large").at(origin, "here")
                })?)
            }
        })
    }

    /// Adds another component inside this one.
    ///
    /// # Errors
    ///
    /// Fails if the name is invalid.
    #[track_caller]
    pub fn child(&mut self, name: &str, component: ComponentId) -> Built<ChildId> {
        let origin = self.here();
        self.check_new(name, &origin)?;
        let id = ChildId::new(self.component.children.len());
        let (name, bindings, targets) = (name.to_owned(), Vec::new(), Vec::new());
        self.component.children.push(Child { name, component, bindings, targets, origin });
        Ok(id)
    }

    /// Sets a parameter of a child.
    ///
    /// # Errors
    ///
    /// Fails if there is no such parameter or the value does not fit.
    #[track_caller]
    pub fn set(&mut self, child: ChildId, name: &str, value: impl Into<Expr>) -> Built<()> {
        let origin = self.here();
        let definition = self.library.component(self.component.children[child.index()].component);
        let index = position(definition.parameters.iter().map(|p| &p.name), name, || {
            format!("component `{}` has no parameter", definition.name)
        });
        let index = index.map_err(|e| e.at(&origin, "set here"))?;
        let parameter = &definition.parameters[index as usize];
        let value = self.fixed(&value.into(), &parameter.unit, &parameter.origin)?;
        let id = ParameterId::new(index as usize);
        let bindings = &mut self.component.children[child.index()].bindings;
        bindings.retain(|(other, _)| *other != id);
        bindings.push((id, value));
        Ok(())
    }

    /// Asks for another initial value of a child's variable. `None` keeps the
    /// value or the priority that the child itself declares.
    ///
    /// # Errors
    ///
    /// Fails if there is no such variable or the value does not fit.
    #[track_caller]
    pub fn target(
        &mut self,
        child: ChildId,
        name: &str,
        value: Option<Expr>,
        priority: Option<Priority>,
    ) -> Built<()> {
        let origin = self.here();
        let definition = self.library.component(self.component.children[child.index()].component);
        let index = position(definition.variables.iter().map(|v| &v.name), name, || {
            format!("component `{}` has no variable", definition.name)
        });
        let index = index.map_err(|e| e.at(&origin, "set here"))?;
        let Variable { unit, origin: declared, .. } = &definition.variables[index as usize];
        let value = value.map(|value| self.fixed(&value, unit, declared)).transpose()?;
        let variable = VariableId::new(index as usize);
        let target = Target { value, priority, ..Target::new(variable) };
        self.component.children[child.index()].targets.push(target);
        Ok(())
    }

    /// Changes the typical size of a child's variable and the limits of its
    /// start, in SI units. `None` keeps what the child itself declares.
    ///
    /// # Errors
    ///
    /// Fails if there is no such variable, the typical size is not positive and
    /// finite, or the lower limit is not below the upper one.
    #[track_caller]
    pub fn target_range(
        &mut self,
        child: ChildId,
        name: &str,
        nominal: Option<f64>,
        lower: Option<f64>,
        upper: Option<f64>,
    ) -> Built<()> {
        let origin = self.here();
        let definition = self.library.component(self.component.children[child.index()].component);
        let index = position(definition.variables.iter().map(|v| &v.name), name, || {
            format!("component `{}` has no variable", definition.name)
        });
        let index = index.map_err(|e| e.at(&origin, "set here"))? as usize;
        if nominal.is_some_and(|value| !(value.is_finite() && value > 0.0)) {
            let message = "a nominal value must be positive and finite";
            return Err(Diagnostic::error("invalid-nominal", message).at(&origin, "set here"));
        }
        let own = definition.variables[index].bounds;
        let low = lower.or(own.map(|own| own.0)).unwrap_or(f64::NEG_INFINITY);
        let high = upper.or(own.map(|own| own.1)).unwrap_or(f64::INFINITY);
        if low.partial_cmp(&high) != Some(std::cmp::Ordering::Less) {
            let message = "the lower bound must be below the upper bound";
            return Err(Diagnostic::error("invalid-bounds", message)
                .at(&origin, format!("bounds are {low} and {high} in SI units")));
        }
        let target = Target { nominal, lower, upper, ..Target::new(VariableId::new(index)) };
        self.component.children[child.index()].targets.push(target);
        Ok(())
    }

    /// A node of a child, written `node` or `node.member`.
    ///
    /// # Errors
    ///
    /// Fails if there is no such node or member.
    #[track_caller]
    pub fn port(&self, child: ChildId, path: &str) -> Built<Port> {
        let origin = self.here();
        let definition = self.library.component(self.component.children[child.index()].component);
        let (name, member) = path.split_once('.').map_or((path, None), |(a, b)| (a, Some(b)));
        let node = definition.node(name).ok_or_else(|| {
            Diagnostic::error(
                "unknown-name",
                format!("component `{}` has no node `{name}`", definition.name),
            )
            .at(&origin, "used here")
        })?;
        let node = match member {
            Some(member) => self.member_of(definition, node, member, &origin)?,
            None => NodeRef { node, member: None },
        };
        Ok(Port { child: Some(child), node })
    }

    /// Connects two ports.
    ///
    /// # Errors
    ///
    /// Fails if their domains are different.
    #[track_caller]
    pub fn connect(&mut self, a: impl Into<Port>, b: impl Into<Port>) -> Built<()> {
        let origin = self.here();
        let ports = [a.into(), b.into()];
        let [left, right] = ports.map(|port| self.describe(port));
        if left.1 != right.1 {
            return Err(self.different_domains(&origin, (&left.0, left.1), (&right.0, right.1)));
        }
        self.component.connections.push(Connection { ports, origin });
        Ok(())
    }

    /// Connects a port to the reference of its domain: all its across
    /// variables become zero.
    #[track_caller]
    pub fn connect_reference(&mut self, port: impl Into<Port>) {
        let origin = self.here();
        self.component.grounds.push((port.into(), origin));
    }

    /// Supplies an input of a child with a value, instead of the user.
    ///
    /// # Errors
    ///
    /// Fails if the target is not an input of a child or the value does not
    /// fit.
    pub fn supply(&mut self, input: &Expr, value: impl Into<Expr>) -> Built<()> {
        let term = self.component.lower(self.library, input)?;
        let is_input = |op: &Op| {
            let variable = self.component.child_variable(self.library, op);
            variable.is_some_and(|variable| variable.kind == VariableKind::Input)
        };
        if !is_input(self.component.graph.op(term.id)) {
            return Err(Diagnostic::error("not-a-variable", "expected an input of a child")
                .at(input.origin(), "is something else"));
        }
        add_equation(&mut self.component, self.library, input, &value.into())?;
        self.component.supplied.push((term.id, input.origin().clone()));
        Ok(())
    }

    fn describe(&self, port: Port) -> (String, DomainId) {
        let Some(child) = port.child else {
            let nodes = &self.component.nodes;
            let name = self.library.node_name(nodes, port.node);
            return (name, self.library.domain_at(nodes, port.node));
        };
        let child = &self.component.children[child.index()];
        let nodes = &self.library.component(child.component).nodes;
        let name = format!("{}.{}", child.name, self.library.node_name(nodes, port.node));
        (name, self.library.domain_at(nodes, port.node))
    }

    /// Adds an expression that is used many times, so that it is checked only
    /// once. The result stands for it in this component.
    ///
    /// # Errors
    ///
    /// Fails if the expression is not valid.
    pub fn keep(&mut self, expr: &Expr) -> Built<Expr> {
        let Term { id, unit, boolean, origin } = self.component.lower(self.library, expr)?;
        Ok(Expr::new(ExprKind::Kept(id, unit, boolean), origin))
    }

    /// Says how the component can be drawn. The variables that the scenery
    /// needs must have their names here.
    pub fn draw_with(&mut self, scenery: Arc<dyn Scenery>) {
        self.component.scenes.push(Scene { path: String::new(), scenery });
    }

    /// Completes the component.
    ///
    /// # Errors
    ///
    /// Fails if a composite blocks domain parameters, which only its parts can
    /// do.
    pub fn finish(self) -> Built<Component> {
        let component = self.component;
        if component.blocks_domain_parameters && !component.children.is_empty() {
            return Err(Diagnostic::error(
                "misplaced-attribute",
                format!(
                    "`{}` contains other components, so it cannot block domain parameters itself",
                    component.name
                ),
            )
            .at(&component.origin, "declared here")
            .help("block them in the component between the two networks"));
        }
        let term = |kind| component.energies.iter().find(|term| term.kind == kind);
        let (term, said, missing, unit) = match (term(EnergyKind::Stored), term(EnergyKind::Lost)) {
            (Some(term), None) => (term, "stores", "loses", "W"),
            (None, Some(term)) => (term, "loses", "stores", "J"),
            _ => return Ok(component),
        };
        let message =
            format!("`{}` says what it {said}, but not what it {missing}", component.name);
        Err(Diagnostic::error("incomplete-energy", message)
            .at(&term.origin, format!("this is what it {said}"))
            .help(format!(
                "only both together can be compared with the equations; if it {missing} nothing, \
                 say 0 {unit}"
            )))
    }

    /// The expressions added so far.
    #[must_use]
    pub fn graph(&self) -> &Graph {
        &self.component.graph
    }

    /// The expressions, for a front end that adds its own without the checks of
    /// units and kinds. [`ExprKind::Kept`] makes them usable everywhere else.
    pub fn graph_mut(&mut self) -> &mut Graph {
        &mut self.component.graph
    }
}

fn position<'n>(
    names: impl Iterator<Item = &'n String>,
    wanted: &str,
    problem: impl Fn() -> String,
) -> Built<u32> {
    let names: Vec<&String> = names.collect();
    let index = names.iter().position(|name| *name == wanted);
    index.and_then(|index| u32::try_from(index).ok()).ok_or_else(|| {
        let list: Vec<&str> = names.iter().map(|name| name.as_str()).collect();
        let error = Diagnostic::error("unknown-name", format!("{} `{wanted}`", problem()));
        if list.is_empty() { error } else { error.help(format!("it has: {}", list.join(", "))) }
    })
}
