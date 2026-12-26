//! Faults: what goes wrong in a part or a connection of a model.
//!
//! A fault that is chosen becomes a mode chart with the modes `healthy`,
//! `faulty` and, if the fault can end, `ended`. One that is called and also ends
//! by itself has a fourth, `spent`, until its call is withdrawn. A fault that is
//! not chosen is only a note for tools and has no influence on the model.

use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use rustscape_units::{Dimension, Ratio, Unit};

use crate::builder::{Built, ComponentBuilder};
use crate::chart::ChartBuilder;
use crate::diagnostic::{Diagnostic, Origin};
use crate::expr::{Expr, ExprKind};
use crate::graph::{
    BinaryOp, ChildId, ComponentId, DomainId, ExprId, NodeId, NodeRef, Op, ParameterId,
};
use crate::model::{Component, Domain, DomainVariable, Library, Model, Port, Query};

/// How much smaller the flow through an open connection is than a usual one.
const LEAKAGE: f64 = 1e-9;

/// How much smaller the difference across two nodes that touch is than a usual
/// one.
const CONTACT: f64 = 1e-3;

/// The same for what a flow carries along, such as the energy of a gas. Where
/// nodes touch, a flow can be a thousand times as large as usual, and with it
/// what it carries. That has to leave the temperature nearly equal.
const CARRIED: f64 = 1e-6;

/// The names of the modes of a fault, in their order.
pub const FAULT_MODES: [&str; 4] = ["healthy", "faulty", "ended", "spent"];

/// The changes between the [`FAULT_MODES`] of a fault, by their positions. It
/// begins when `begins` holds, and ends when `until` does or its call is
/// `withdrawn`. Only a call can begin a fault again: a time stays reached, and a
/// condition often holds again as soon as the fault is gone. If `until` ends a
/// fault, its call must be withdrawn before another one counts.
#[must_use]
pub fn fault_transitions<C: Clone>(
    begins: &C,
    withdrawn: Option<&C>,
    until: Option<&C>,
) -> Vec<(usize, usize, C)> {
    let mut steps = vec![(0, 1, begins.clone())];
    if let Some(withdrawn) = withdrawn {
        steps.push((1, 2, withdrawn.clone()));
        steps.push((2, 1, begins.clone()));
        if let Some(until) = until {
            steps.push((1, 3, until.clone()));
            steps.push((3, 2, withdrawn.clone()));
        }
    } else if let Some(until) = until {
        steps.push((1, 2, until.clone()));
    }
    steps
}

/// How many of the [`FAULT_MODES`] a fault with these changes has.
#[must_use]
pub fn fault_mode_count<C>(steps: &[(usize, usize, C)]) -> usize {
    steps.iter().map(|(from, to, _)| from.max(to) + 1).max().unwrap_or(1)
}

/// A fault that a component states, whether or not it is chosen.
#[derive(Debug, Clone, PartialEq)]
pub struct StatedFault {
    /// Its name within the component.
    pub name: String,
    /// What it is, in the words of the model file.
    pub description: String,
    /// Its own parameters.
    pub parameters: Vec<FaultParameter>,
    /// Whether it can grow slowly.
    pub grows: bool,
    /// Where it is stated.
    pub origin: Origin,
}

/// A parameter of a fault.
#[derive(Debug, Clone, PartialEq)]
pub struct FaultParameter {
    /// Its name within the fault.
    pub name: String,
    /// Its default as written.
    pub default: String,
    /// What it is.
    pub description: String,
}

/// The faults of one part of a model.
#[derive(Debug, Clone, PartialEq)]
pub struct PartFaults {
    /// The path of the part, empty for the model itself.
    pub path: String,
    /// Its faults in the order of the model file.
    pub faults: Arc<[StatedFault]>,
}

/// When a fault begins.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum FaultStart {
    /// At once, from the state in which the healthy model starts.
    Run,
    /// At a time in seconds.
    Time(f64),
    /// When a condition becomes true, which
    /// [`Model::replace_conditions`] fills in.
    Condition,
    /// When the program sets the input `call` of the fault, until it clears it.
    Call,
}

/// When a fault ends.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum FaultEnd {
    /// It stays, or ends with the call that began it.
    Never,
    /// At a time in seconds.
    Time(f64),
    /// When a condition becomes true.
    Condition,
}

/// What goes wrong with a connection.
#[derive(Debug, Clone, PartialEq)]
pub enum GapKind {
    /// The node at this path leaves the nodes that it is connected to.
    Open(String),
    /// The nodes at these paths touch.
    Touch(String, String),
}

/// A connection that a fault changes: a component with two nodes `a` and `b`,
/// made by [`Library::gap`], and where it belongs.
#[derive(Debug, Clone, PartialEq)]
pub struct Gap {
    /// The name of the fault.
    pub name: String,
    /// What it does.
    pub kind: GapKind,
    /// The component that takes the place of the wire.
    pub component: ComponentId,
}

/// A new value of a parameter while a fault is active.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Change {
    /// The parameter.
    pub parameter: ParameterId,
    /// Its value, in which the parameter itself is the healthy one.
    pub value: ExprId,
}

/// How the mode of a connection fault changes.
fn transitions(
    builder: &mut ComponentBuilder<'_>,
    (start, end): (FaultStart, FaultEnd),
) -> Built<Vec<(usize, usize, Expr)>> {
    let reached = |builder: &mut ComponentBuilder<'_>, name: &str, time: f64| {
        let limit = builder.parameter(name, time, "s")?;
        Ok::<_, Diagnostic>(Expr::time().combine(BinaryOp::GreaterEqual, limit))
    };
    let stands_for = |builder: &mut ComponentBuilder<'_>, name: &str| {
        let place = builder.parameter(name, 0.0, "1")?;
        Ok::<_, Diagnostic>(place.combine(BinaryOp::Greater, 0.0))
    };
    let mut withdrawn = None;
    let begins = match start {
        FaultStart::Run => Expr::from(0.0).combine(BinaryOp::Less, 1.0),
        FaultStart::Time(time) => reached(builder, "from", time)?,
        FaultStart::Condition => stands_for(builder, "from#")?,
        FaultStart::Call => {
            let call = builder.input("call", "1", 0.0)?;
            withdrawn = Some(call.combine(BinaryOp::LessEqual, 0.5));
            call.combine(BinaryOp::Greater, 0.5)
        }
    };
    let until = match end {
        FaultEnd::Never => None,
        FaultEnd::Time(time) => Some(reached(builder, "until", time)?),
        FaultEnd::Condition => Some(stands_for(builder, "until#")?),
    };
    Ok(fault_transitions(&begins, withdrawn.as_ref(), until.as_ref()))
}

/// A flow through a connection and the difference that belongs to it.
struct Pair {
    flow: Expr,
    difference: Expr,
    /// The name of the flow without an index, and typical sizes of the flow and
    /// the difference with their units.
    name: String,
    /// Whether it comes with the first flow of its domain.
    carried: bool,
    sizes: (f64, f64),
    units: (Unit, Unit),
}

impl Library {
    /// A component that takes the place of a connection between two nodes of a
    /// domain. Until the fault begins, it is a wire if `open`, and nothing
    /// otherwise. An open wire lets a small flow pass, in proportion to the
    /// difference, so that a part without another reference keeps its place and
    /// the energy of a coil in series has somewhere to go. Nodes that touch have
    /// a small difference, in proportion to the flow. A wire that is whole again
    /// is such a contact too, because the two sides may have moved apart.
    ///
    /// Its parameters `leakage` and `resistance` are those proportions. A
    /// domain with several kinds of flow has one for each, such as
    /// `leakage_Phi`.
    ///
    /// # Errors
    ///
    /// Fails for a domain that does not have one flow for each difference.
    pub fn gap(
        &self,
        domain: DomainId,
        open: bool,
        timing: (FaultStart, FaultEnd),
        origin: &Origin,
    ) -> Result<Component, Diagnostic> {
        let mut builder = ComponentBuilder::new(self, if open { "open" } else { "touch" });
        builder.locate(origin);
        builder.permit_any_names();
        let (a, b) = (builder.node("a", domain)?, builder.node("b", domain)?);
        let members = &self.domain(domain).members;
        let mut pairs = Vec::new();
        let mut equal = Vec::new();
        if members.is_empty() {
            self.pairs(&mut builder, domain, "", [a, b], &mut pairs, &mut equal, origin)?;
        }
        for (position, (name, inner)) in members.iter().enumerate() {
            let member = u32::try_from(position).ok();
            let ends = [a, b].map(|end| NodeRef { member, ..end });
            let prefix = format!("{name}.");
            self.pairs(&mut builder, *inner, &prefix, ends, &mut pairs, &mut equal, origin)?;
        }
        let several = pairs.iter().any(|pair| pair.name != pairs[0].name);
        let mut ratios: HashMap<String, (Expr, Expr)> = HashMap::new();
        for pair in &pairs {
            if ratios.contains_key(&pair.name) {
                continue;
            }
            let named =
                |word: &str| if several { format!("{word}_{}", pair.name) } else { word.into() };
            let unit = |over: &Unit, under: &Unit| {
                let inverse = under.dimension().power(Ratio::new(-1, 1)?)?;
                over.dimension().multiply(&inverse).map(|unit| Unit::si(unit).to_string())
            };
            let (Some(per_flow), Some(per_difference)) =
                (unit(&pair.units.1, &pair.units.0), unit(&pair.units.0, &pair.units.1))
            else {
                return Err(unsuitable(self.domain(domain), origin));
            };
            let (flow, difference) = pair.sizes;
            let contact = if pair.carried { CARRIED } else { CONTACT };
            let mut positive = |name: &str, default: f64, unit: &str| {
                let value = builder.parameter(&named(name), default, unit)?;
                let zero = Expr::quantity(0.0, unit);
                let message = format!("`{}` must be positive", named(name));
                let condition = value.combine(BinaryOp::Greater, zero);
                // Messages show the fault, not this file.
                let condition = Expr::new(condition.kind().clone(), origin.clone());
                builder.assert(&condition, &message, crate::model::Action::Error)?;
                Ok::<_, Diagnostic>(value)
            };
            let resistance = positive("resistance", contact * difference / flow, &per_flow)?;
            let leakage = if open {
                positive("leakage", LEAKAGE * flow / difference, &per_difference)?
            } else {
                resistance.clone()
            };
            ratios.insert(pair.name.clone(), (leakage, resistance));
        }
        let steps = transitions(&mut builder, timing)?;
        let mut chart = ChartBuilder::new();
        chart.locate(origin);
        let names = &FAULT_MODES[..fault_mode_count(&steps)];
        let modes: Vec<_> = names.iter().map(|name| chart.mode(name)).collect();
        let (healthy, faulty) = (modes[0], modes[1]);
        for (pair, (difference, zero)) in pairs.iter().zip(&equal) {
            let (leakage, resistance) = &ratios[&pair.name];
            let contact = resistance.combine(BinaryOp::Multiply, pair.flow.clone());
            let nothing = Expr::new(ExprKind::Quantity(0.0, pair.units.0.clone()), origin.clone());
            if open {
                chart.equation(healthy, difference.clone(), zero.clone());
                let leak = leakage.combine(BinaryOp::Multiply, pair.difference.clone());
                chart.equation(faulty, pair.flow.clone(), leak);
            } else {
                chart.equation(healthy, pair.flow.clone(), nothing.clone());
                chart.equation(faulty, pair.difference.clone(), contact.clone());
            }
            for ended in &modes[2..] {
                if open {
                    chart.equation(*ended, pair.difference.clone(), contact.clone());
                } else {
                    chart.equation(*ended, pair.flow.clone(), nothing.clone());
                }
            }
        }
        for (from, to, condition) in steps {
            chart.transition(modes[from], modes[to], condition);
        }
        let active = builder.hidden_discrete("", Unit::one(), origin);
        builder.chart_for(&active, &chart)?;
        Self::gap_energy(&mut builder, &pairs, origin)?;
        builder.finish()
    }

    /// States the power that is lost between the nodes, as far as the flows
    /// carry power.
    fn gap_energy(
        builder: &mut ComponentBuilder<'_>,
        pairs: &[Pair],
        origin: &Origin,
    ) -> Built<()> {
        let watt = power();
        let carries = |pair: &&Pair| {
            pair.units.0.dimension().multiply(&pair.units.1.dimension()) == Some(watt)
        };
        let terms = pairs.iter().filter(carries).map(|pair| {
            let product = pair.flow.combine(BinaryOp::Multiply, pair.difference.clone());
            Expr::new(product.kind().clone(), origin.clone())
        });
        let Some(lost) = terms.reduce(|sum, term| {
            let sum = sum.combine(BinaryOp::Add, term);
            Expr::new(sum.kind().clone(), origin.clone())
        }) else {
            return Ok(());
        };
        builder.stores(Expr::quantity(0.0, "J"))?;
        builder.loses(lost)
    }

    /// Adds the flows between two nodes of a domain, and for each what is equal
    /// if they are connected.
    #[allow(clippy::too_many_arguments)] // They are one step of the same loop.
    fn pairs(
        &self,
        builder: &mut ComponentBuilder<'_>,
        id: DomainId,
        prefix: &str,
        [a, b]: [NodeRef; 2],
        pairs: &mut Vec<Pair>,
        equal: &mut Vec<(Expr, Expr)>,
        origin: &Origin,
    ) -> Built<()> {
        let domain = self.domain(id);
        let differentiated = differentiated(domain);
        let all = 0..domain.across.len();
        let (states, mut free): (Vec<usize>, Vec<usize>) =
            all.partition(|index| differentiated.contains(index));
        let flows = &domain.through;
        let scalar = |v: &DomainVariable| v.shape.is_scalar();
        let plain = domain.across.iter().chain(flows).all(scalar);
        // A position with an equation for its speed leaves one of both free.
        if !plain || states.len() != domain.equations.len() || free.len() != flows.len() {
            return Err(unsuitable(domain, origin));
        }
        let watt = Some(power());
        let node = |kind| Expr::new(kind, origin.clone());
        let across = |end, index: usize| {
            node(ExprKind::Across(end, u32::try_from(index).unwrap_or(u32::MAX)))
        };
        let base = |flow: &DomainVariable| {
            flow.name.split_once('(').map_or(&*flow.name, |(base, _)| base).to_owned()
        };
        for flow in flows {
            let product = |index: &usize| {
                domain.across[*index].unit.dimension().multiply(&flow.unit.dimension()) == watt
            };
            let index = free.remove(free.iter().position(product).unwrap_or(0));
            let other = &domain.across[index];
            let name = format!("{prefix}{}", flow.name);
            let variable = builder.variable(&name, &flow.unit.to_string())?;
            let (from, to) = (builder.flow_end(a, &flow.name)?, builder.flow_end(b, &flow.name)?);
            builder.flow(&variable, Some(from), Some(to))?;
            let difference =
                node(ExprKind::Binary(BinaryOp::Subtract, across(a, index), across(b, index)));
            pairs.push(Pair {
                flow: variable,
                difference,
                name: base(flow),
                carried: base(flow) != base(&flows[0]),
                sizes: (flow.nominal.unwrap_or(1.0), other.nominal.unwrap_or(1.0)),
                units: (flow.unit.clone(), other.unit.clone()),
            });
            // Equal positions are equal speeds, but not the other way round.
            let same = states.iter().copied().find(|state| {
                let state = domain.across[*state].unit.dimension();
                let per_second = rustscape_units::Base::Second;
                let rate =
                    Ratio::new(-1, 1).and_then(|ratio| Dimension::base(per_second).power(ratio));
                rate.and_then(|rate| state.multiply(&rate)) == Some(other.unit.dimension())
            });
            let same = same.unwrap_or(index);
            equal.push((across(a, same), across(b, same)));
        }
        Ok(())
    }
}

/// The dimension of a power.
fn power() -> Dimension {
    let units = rustscape_units::Registry::standard();
    units.parse("W").map_or_else(|_| Unit::one().dimension(), |unit| unit.dimension())
}

/// The across variables whose derivatives occur in the equations of a domain.
fn differentiated(domain: &Domain) -> HashSet<usize> {
    let roots: Vec<ExprId> = domain.equations.iter().map(|equation| equation.residual).collect();
    let graph = &domain.graph;
    let reached = graph.reachable(&roots).into_iter();
    reached
        .filter_map(|id| match graph.op(id) {
            Op::Derivative(atom) => match graph.op(*atom) {
                Op::Variable(id) => Some(id.index()),
                _ => None,
            },
            _ => None,
        })
        .collect()
}

fn unsuitable(domain: &Domain, origin: &Origin) -> Diagnostic {
    let message = format!("a connection of the domain `{}` cannot have a fault", domain.name);
    Diagnostic::error("fault-domain", message)
        .at(origin, "chosen here")
        .help("its nodes need one flow for each value that is equal at connected nodes")
}

impl ComponentBuilder<'_> {
    /// Notes the faults of the component for tools. They have no influence on
    /// the model, but parameters and variables that are declared later can have
    /// the name of one in front, as in `open.from`.
    pub fn state_faults(&mut self, faults: Vec<StatedFault>) {
        self.component.faults = faults.into();
    }

    /// What follows the name of a fault in a name such as `open.from`.
    pub(crate) fn of_fault<'n>(&self, name: &'n str) -> Option<&'n str> {
        let (fault, own) = name.split_once('.')?;
        self.component.faults.iter().any(|stated| stated.name == fault).then_some(own)
    }

    /// Gives a parameter another value wherever the model uses it, also in
    /// other parameters and in parts that get their values from it. In `value`,
    /// the parameter itself is the one without the change. Initial values stay
    /// as they are.
    ///
    /// # Errors
    ///
    /// Fails if the parameter is none of this component or has another unit.
    pub fn change_parameter(&mut self, parameter: &Expr, value: &Expr) -> Built<()> {
        let ExprKind::Parameter(id) = parameter.kind() else {
            return Err(Diagnostic::error("type-mismatch", "only a parameter can be changed")
                .at(parameter.origin(), "is something else"));
        };
        let place = self.component.lower(self.library, parameter)?;
        let value = self.component.lower(self.library, value)?;
        let (unit, declared) = (&place.unit, &place.origin);
        self.component.expect_unit("assign between", unit, declared, &value)?;
        self.scalar(&value)?;
        let value = value.id;
        self.component.changes.push(Change { parameter: *id, value });
        Ok(())
    }
}

/// What the flattened model of a component with [`Gap`]s needs to know.
#[derive(Debug, Default)]
pub(crate) struct Detours {
    /// Where the connections of a parent lead instead of the node of a child:
    /// the instance and node of the child, and the first slot on the other side.
    pub moved: HashMap<(usize, usize), usize>,
    /// Instances between nodes that are not connected without the fault.
    pub apart: HashSet<usize>,
}

/// The names of all nodes of a model, and which connection point each is.
pub type NodeNames = HashMap<String, String>;

/// Whether a list of ports contains a node of a child.
pub(crate) fn uses(component: &Component, child: ChildId, node: NodeId) -> bool {
    let is = |port: &Port| port.child == Some(child) && port.node.node == node;
    let mut connected = component.connections.iter().flat_map(|c| &c.ports);
    connected.any(is) || component.grounds.iter().any(|(port, _)| is(port))
}

/// Finds what stands for each parameter that depends on changed ones.
struct Changes<'m> {
    model: &'m mut Model,
    changed: HashMap<ParameterId, ExprId>,
    affected: HashSet<ParameterId>,
    /// The values now, also as the change of a parameter sees them: for it, the
    /// parameter itself and what follows from it are healthy.
    done: HashMap<Seen, ExprId>,
    busy: Vec<Seen>,
}

/// A parameter, and the one whose change is computed from it, if any.
type Seen = (ParameterId, Option<ParameterId>);

impl Changes<'_> {
    fn parameters_in(&self, root: ExprId) -> Vec<ParameterId> {
        let graph = &self.model.graph;
        let used = graph.reachable(&[root]).into_iter().filter_map(|id| match graph.op(id) {
            Op::Parameter(id) => Some(*id),
            _ => None,
        });
        used.collect()
    }

    /// The expression for a parameter, without the change of `healthy`.
    fn value(
        &mut self,
        id: ParameterId,
        healthy: Option<ParameterId>,
    ) -> Result<ExprId, Diagnostic> {
        if let Some(known) = self.done.get(&(id, healthy)) {
            return Ok(*known);
        }
        let changed = self.changed.get(&id).copied().filter(|_| healthy != Some(id));
        let source = changed.or(self.model.parameters[id.index()].value);
        let own = self.model.graph.parameter(id);
        let Some(source) = source else { return Ok(own) };
        if changed.is_none() && !self.depends(source) {
            return Ok(own);
        }
        if self.busy.contains(&(id, healthy)) || self.busy.len() > 1000 {
            let name_of = |(id, _): &Seen| self.model.parameters[id.index()].name.clone();
            let mut names: Vec<String> = self.busy.iter().map(name_of).collect();
            names.dedup();
            let message =
                format!("faults change parameters in a circle: `{}`", names.join("` -> `"));
            let origin = self.model.parameters[id.index()].origin.clone();
            return Err(Diagnostic::error("cyclic-value", message).at(&origin, "declared here"));
        }
        self.busy.push((id, healthy));
        let healthy_inside = if changed.is_some() { Some(id) } else { healthy };
        let mut new = HashMap::new();
        for other in self.parameters_in(source) {
            if self.affected.contains(&other) {
                new.insert(other, self.value(other, healthy_inside)?);
            }
        }
        self.busy.pop();
        let value = replaced(self.model, source, &new, &mut HashMap::new());
        self.done.insert((id, healthy), value);
        Ok(value)
    }

    fn depends(&self, root: ExprId) -> bool {
        self.parameters_in(root).iter().any(|id| self.affected.contains(id))
    }
}

/// An expression with other values for some parameters.
fn replaced(
    model: &mut Model,
    root: ExprId,
    new: &HashMap<ParameterId, ExprId>,
    known: &mut HashMap<ExprId, ExprId>,
) -> ExprId {
    model.graph.rewrite_again(root, known, |_, op| match op {
        Op::Parameter(id) => new.get(id).copied(),
        _ => None,
    })
}

impl Model {
    /// Applies the changes of parameters that active faults make.
    pub(crate) fn apply_changes(&mut self, list: &[Change]) -> Result<(), Diagnostic> {
        if list.is_empty() {
            return Ok(());
        }
        let changed: HashMap<ParameterId, ExprId> =
            list.iter().map(|change| (change.parameter, change.value)).collect();
        let affected = changed.keys().copied().collect();
        let (done, busy) = (HashMap::new(), Vec::new());
        let mut all = Changes { model: self, changed, affected, done, busy };
        loop {
            let before = all.affected.len();
            for index in 0..all.model.parameters.len() {
                let id = ParameterId::new(index);
                let value = all.model.parameters[index].value;
                if value.is_some_and(|value| all.depends(value)) {
                    all.affected.insert(id);
                }
            }
            if all.affected.len() == before {
                break;
            }
        }
        let mut order: Vec<ParameterId> = all.affected.iter().copied().collect();
        order.sort_unstable();
        let mut new = HashMap::new();
        for id in order {
            new.insert(id, all.value(id, None)?);
            // Its place in the equations is taken by its definition, so that
            // another value would have no effect after compilation.
            all.model.parameters[id.index()].structural |= !all.changed.contains_key(&id);
        }
        self.replace_running(&new);
        Ok(())
    }

    /// Replaces parameters in everything that holds during a run.
    fn replace_running(&mut self, new: &HashMap<ParameterId, ExprId>) {
        let mut known = HashMap::new();
        let mut events = std::mem::take(&mut self.events);
        let mut operators = std::mem::take(&mut self.operators);
        {
            let mut place = |id: &mut ExprId| *id = replaced(self, *id, new, &mut known);
            for event in &mut events {
                let Ok(trigger) = event.trigger.try_map(&mut |id| {
                    let mut id = *id;
                    place(&mut id);
                    Ok::<_, std::convert::Infallible>(id)
                });
                event.trigger = trigger;
                event.updates.iter_mut().for_each(|(_, value)| place(value));
                for message in &mut event.messages {
                    let Ok(changed) = message.try_map(|id| {
                        let mut id = *id;
                        place(&mut id);
                        Ok::<_, std::convert::Infallible>(id)
                    });
                    *message = changed;
                }
            }
            for own in &mut operators {
                let Ok(operator) = own.operator.try_map(|id| {
                    let mut id = *id;
                    place(&mut id);
                    Ok::<_, std::convert::Infallible>(id)
                });
                own.operator = operator;
            }
        }
        self.events = events;
        self.operators = operators;
        let (mut equations, mut charts) =
            (std::mem::take(&mut self.equations), std::mem::take(&mut self.charts));
        let mut assertions = std::mem::take(&mut self.assertions);
        let mut queries = std::mem::take(&mut self.queries);
        let mut energies = std::mem::take(&mut self.energies);
        let mut place = |id: &mut ExprId| *id = replaced(self, *id, new, &mut known);
        for equation in &mut equations {
            place(&mut equation.residual);
        }
        for chart in &mut charts {
            for mode in &mut chart.modes {
                mode.equations.iter_mut().for_each(|equation| place(&mut equation.residual));
                mode.entry.iter_mut().for_each(|(_, value)| place(value));
            }
            chart.transitions.iter_mut().for_each(|step| place(&mut step.condition));
        }
        assertions
            .iter_mut()
            .filter(|assertion| !assertion.only_at_start)
            .for_each(|assertion| place(&mut assertion.condition));
        for Query { lookup, .. } in &mut queries {
            place(lookup);
        }
        for term in &mut energies {
            place(&mut term.value);
            term.waves.iter_mut().for_each(&mut place);
        }
        self.equations = equations;
        self.charts = charts;
        self.assertions = assertions;
        self.queries = queries;
        self.energies = energies;
    }

    /// Fills in the conditions of faults that begin or end with one. Each has
    /// the name of the hidden parameter that stood for it, such as
    /// `lamp.open.from#`, and uses the variables and parameters of this model.
    ///
    /// # Errors
    ///
    /// Fails if units do not fit or something is no condition.
    pub fn replace_conditions(
        &mut self,
        library: &Library,
        conditions: &[(String, Expr)],
    ) -> Result<(), Diagnostic> {
        let mut new = HashMap::new();
        for (name, condition) in conditions {
            let Some(id) = self.parameter(name) else { continue };
            // Names and units of the model, for the checks of a component.
            let mut scope = Component::new(&self.name, condition.origin().clone());
            scope.variables = std::mem::take(&mut self.variables);
            scope.parameters = std::mem::take(&mut self.parameters);
            scope.graph = std::mem::take(&mut self.graph);
            let found = scope
                .lower(library, condition)
                .and_then(|term| scope.condition(&term).map(|()| term.id));
            self.variables = scope.variables;
            self.parameters = scope.parameters;
            self.graph = scope.graph;
            self.warnings.extend(scope.warnings);
            new.insert(id, found?);
        }
        let mut charts = std::mem::take(&mut self.charts);
        for step in charts.iter_mut().flat_map(|chart| &mut chart.transitions) {
            let is_place = |graph: &crate::graph::Graph, op: &Op| match op {
                Op::Binary(BinaryOp::Greater, place, _) => match graph.op(*place) {
                    Op::Parameter(id) => new.get(id).copied(),
                    _ => None,
                },
                _ => None,
            };
            let known = &mut HashMap::new();
            step.condition =
                self.graph.rewrite_again(step.condition, known, |graph, op| is_place(graph, op));
        }
        self.charts = charts;
        Ok(())
    }
}
