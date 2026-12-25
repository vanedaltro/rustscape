//! Finds the ports through which components exchange power.

use std::collections::{BTreeMap, HashMap};

use rustscape_compile::{CompiledModel, PhasorKind};
use rustscape_ir::{
    BinaryOp, Component, ComponentId, ExprId, Library, Model, Op, Origin, UnaryOp, VariableId,
};
use rustscape_units::{Dimension, Registry};

/// A flow into a component at a port, times the across variable there.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Flow {
    /// Positions of the symbols.
    pub through: usize,
    pub across: usize,
    /// Whether the variable counts the flow out of the component.
    pub outward: bool,
    /// Whether these are parts of amplitudes, whose mean power is half of the
    /// product.
    pub alternates: bool,
    /// If this is the factor of the sine, the positions of those of the cosine,
    /// for the flow and the across variable.
    pub cosines: Option<(usize, usize)>,
}

/// The product of a part that does not alternate and an amplitude, of which one
/// is a flow into a component and the other the across variable there. It is a
/// power that oscillates with the nominal frequency.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Crossing {
    /// Positions of the symbols: of the steady part, and of the factors of the
    /// sine and the cosine.
    pub steady: usize,
    pub wave: [usize; 2],
    pub outward: bool,
}

/// A kind of flow that takes no part in energy accounting, because no across
/// variable makes it a power.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LeftOut {
    /// The name of the domain, if it was looked up; see
    /// [`EnergyMeter::name_domains`](super::EnergyMeter::name_domains).
    pub domain: Option<String>,
    /// The through variable.
    pub through: String,
    /// Its unit.
    pub unit: String,
    /// The across variables of the domain with their units.
    pub across: Vec<(String, String)>,
    /// The connection points where it occurs.
    pub points: Vec<String>,
}

impl std::fmt::Display for LeftOut {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        if let Some(domain) = &self.domain {
            write!(f, "domain `{domain}`: ")?;
        }
        write!(f, "`{}` in {} is not a power", self.through, self.unit)?;
        for (position, (name, unit)) in self.across.iter().enumerate() {
            write!(f, "{} `{name}` in {unit}", if position == 0 { " times" } else { " or" })?;
        }
        write!(f, " (at {})", self.points.join(", "))
    }
}

/// The ports of all components.
#[derive(Debug, Default)]
pub(crate) struct Ports {
    /// The flows of each component, by its path. The outermost has none.
    pub flows: BTreeMap<String, Vec<Flow>>,
    /// The products of a steady part and an amplitude at the same ports.
    pub crossings: BTreeMap<String, Vec<Crossing>>,
    /// Where the first flow of each component was declared.
    pub origins: BTreeMap<String, Origin>,
    pub left_out: Vec<LeftOut>,
}

/// One conservation equation.
pub(crate) struct Balance<'a> {
    point: &'a str,
    pub through: &'a str,
    /// Flow variables and whether they count the flow out of a component.
    pub terms: Vec<(VariableId, bool)>,
}

/// The name that a variable has without phasors, and which part it is of that:
/// 0 for one that does not alternate, else 1 or 2.
pub(crate) fn whole(compiled: &CompiledModel, id: VariableId) -> (&str, u8) {
    match compiled.phasors().and_then(|phasors| phasors.part(id)) {
        None => (compiled.model().variables[id.index()].name.as_str(), 0),
        Some(part) => {
            let place = match part.kind {
                PhasorKind::Real => 1,
                PhasorKind::Imaginary => 2,
                _ => 0,
            };
            (part.name.as_str(), place)
        }
    }
}

/// The path of the component that a variable belongs to.
pub(crate) fn owner(name: &str) -> &str {
    name.rsplit_once('.').map_or("", |(path, _)| path)
}

/// Collects the terms of a sum of flows.
fn terms(model: &Model, id: ExprId, outward: bool, list: &mut Vec<(VariableId, bool)>) {
    match model.graph.op(id) {
        Op::Variable(id) => list.push((*id, outward)),
        Op::Unary(UnaryOp::Negate, a) => terms(model, *a, !outward, list),
        Op::Binary(BinaryOp::Add, a, b) => {
            terms(model, *a, outward, list);
            terms(model, *b, outward, list);
        }
        _ => {}
    }
}

/// The conservation equations and the flows into references, by connection
/// point.
pub(crate) fn balances(model: &Model) -> BTreeMap<&str, Vec<Balance<'_>>> {
    let mut points: BTreeMap<&str, Vec<Balance>> = BTreeMap::new();
    for equation in &model.equations {
        let Origin::Generated { reason, .. } = &equation.origin else { continue };
        let Some(through) = reason.strip_prefix("conservation of ") else { continue };
        let mut list = Vec::new();
        terms(model, equation.residual, false, &mut list);
        let point = equation.owner.as_str();
        points.entry(point).or_default().push(Balance { point, through, terms: list });
    }
    for flow in &model.reference_flows {
        let (point, through) = (flow.point.as_str(), flow.through.as_str());
        points.entry(point).or_default().push(Balance {
            point,
            through,
            terms: flow.terms.clone(),
        });
    }
    points
}

fn variable_at(index: usize) -> VariableId {
    VariableId::from_index(u32::try_from(index).unwrap_or(u32::MAX))
}

/// The first symbol of each variable; its elements follow.
pub(crate) fn first_symbols(compiled: &CompiledModel) -> Vec<usize> {
    let mut first = vec![0; compiled.model().variables.len()];
    for k in (0..compiled.symbol_count()).rev() {
        let symbol = compiled.symbol_info(compiled.symbol_at(k));
        if symbol.order == 0 && symbol.element == 0 {
            first[symbol.variable.index()] = k;
        }
    }
    first
}

impl Ports {
    pub fn find(compiled: &CompiledModel) -> Self {
        let model = compiled.model();
        let first = first_symbols(compiled);
        let mut across: HashMap<&str, Vec<usize>> = HashMap::new();
        let points = balances(model);
        for index in 0..model.variables.len() {
            let point = owner(whole(compiled, variable_at(index)).0);
            if points.contains_key(point) {
                across.entry(point).or_default().push(index);
            }
        }
        let watt = Registry::standard().parse("W").ok().map(|unit| unit.dimension());
        let mut ports = Self::default();
        for (point, list) in &points {
            let across = across.get(point).map_or(&[][..], Vec::as_slice);
            if compiled.phasors().is_some() {
                ports.add_parts(compiled, &first, list, across, watt);
                continue;
            }
            let all: Vec<&Balance> = list.iter().collect();
            for (position, balance) in list.iter().enumerate() {
                match partner(model, &all, position, across, watt) {
                    Some(partner) => ports.add(compiled, &first, balance, (partner, None)),
                    None => ports.leave_out(model, balance, across, watt),
                }
            }
        }
        ports
    }

    /// Pairs the parts of alternating quantities. Those of a flow go with those
    /// of the same kind; a mean voltage and an alternating current have no mean
    /// power, but one that oscillates.
    fn add_parts(
        &mut self,
        compiled: &CompiledModel,
        first: &[usize],
        balances: &[Balance],
        across: &[usize],
        watt: Option<Dimension>,
    ) {
        let model = compiled.model();
        let name = |index: usize| whole(compiled, variable_at(index));
        let mut flows: Vec<&Balance> = Vec::new();
        for balance in balances {
            if flows.iter().all(|own| own.through != balance.through) {
                flows.push(balance);
            }
        }
        let mut single: Vec<usize> = Vec::new();
        for index in across {
            if single.iter().all(|own| name(*own).0 != name(*index).0) {
                single.push(*index);
            }
        }
        for (position, flow) in flows.iter().enumerate() {
            let Some(partner) = partner(model, &flows, position, &single, watt) else {
                self.leave_out(model, flow, &single, watt);
                continue;
            };
            for balance in balances.iter().filter(|own| own.through == flow.through) {
                let Some((id, _)) = balance.terms.first() else { continue };
                let (whole, place) = (name(partner).0, name(id.index()).1);
                let [steady, sine, cosine] = [0, 1, 2]
                    .map(|place| across.iter().copied().find(|k| name(*k) == (whole, place)));
                self.cross(compiled, first, balance, (steady, sine.zip(cosine)));
                let Some(own) = [steady, sine, cosine][usize::from(place)] else { continue };
                self.add(compiled, first, balance, (own, cosine));
            }
        }
    }

    /// Adds the products of the flows of one kind with across variables of the
    /// other.
    fn cross(
        &mut self,
        compiled: &CompiledModel,
        first: &[usize],
        balance: &Balance,
        (steady, wave): (Option<usize>, Option<(usize, usize)>),
    ) {
        for &(id, outward) in &balance.terms {
            let (name, place) = whole(compiled, id);
            let own = id.index();
            let parts = match (place, steady, wave) {
                (0, _, Some((sine, cosine))) => (own, [sine, cosine]),
                // The parts of a variable follow each other.
                (1, Some(steady), _) => (steady, [own, own + 1]),
                _ => continue,
            };
            let list = self.crossings.entry(owner(name).to_owned()).or_default();
            let count = compiled.model().variables[own].shape.count();
            list.extend((0..count).map(|element| Crossing {
                steady: first[parts.0] + element,
                wave: parts.1.map(|k| first[k] + element),
                outward,
            }));
        }
    }

    /// Adds a flow with its across variable and, for one that alternates, the
    /// part of this that belongs to the cosine.
    fn add(
        &mut self,
        compiled: &CompiledModel,
        first: &[usize],
        balance: &Balance,
        (across, cosine): (usize, Option<usize>),
    ) {
        for &(id, outward) in &balance.terms {
            let variable = &compiled.model().variables[id.index()];
            let (name, place) = whole(compiled, id);
            let path = owner(name);
            if !self.flows.contains_key(path) {
                self.origins.insert(path.to_owned(), variable.origin.clone());
            }
            // The parts of a variable follow each other.
            let next = variable_at(id.index() + 1);
            let own = (place == 1 && next.index() < first.len())
                .then(|| next.index())
                .filter(|_| whole(compiled, next) == (name, 2));
            let flows = self.flows.entry(path.to_owned()).or_default();
            flows.extend((0..variable.shape.count()).map(|element| {
                Flow {
                    through: first[id.index()] + element,
                    across: first[across] + element,
                    outward,
                    alternates: place != 0,
                    cosines: own
                        .zip(cosine)
                        .map(|(own, other)| (first[own] + element, first[other] + element)),
                }
            }));
        }
    }

    fn leave_out(
        &mut self,
        model: &Model,
        balance: &Balance,
        across: &[usize],
        watt: Option<Dimension>,
    ) {
        let Some((id, _)) = balance.terms.first() else { return };
        let own = model.variables[id.index()].unit.dimension();
        let power = |k: &&usize| {
            let other = model.variables[**k].unit.dimension();
            other.multiply(&own) == watt
        };
        let short = |name: &str| name.rsplit('.').next().unwrap_or_default().to_owned();
        let entry = LeftOut {
            domain: None,
            through: balance.through.to_owned(),
            unit: model.variables[id.index()].unit.to_string(),
            across: across
                .iter()
                .filter(|k| !power(k))
                .map(|k| (short(&model.variables[*k].name), model.variables[*k].unit.to_string()))
                .collect(),
            points: Vec::new(),
        };
        let same = |other: &&mut LeftOut| {
            (&other.through, &other.unit, &other.across)
                == (&entry.through, &entry.unit, &entry.across)
        };
        let point = balance.point.to_owned();
        match self.left_out.iter_mut().find(same) {
            Some(known) => known.points.push(point),
            None => self.left_out.push(LeftOut { points: vec![point], ..entry }),
        }
    }

    /// Looks up the domains of the flows that were left out. Entries of
    /// different domains with equal variables are separated.
    pub fn name_domains(&mut self, library: &Library, root: ComponentId) {
        let mut domains = HashMap::new();
        collect_domains(library, library.component(root), "", &mut domains);
        let mut named: Vec<LeftOut> = Vec::new();
        for entry in std::mem::take(&mut self.left_out) {
            for point in entry.points {
                let domain = domains.get(&point).cloned();
                let same = |other: &&mut LeftOut| {
                    (&other.domain, &other.through, &other.unit, &other.across)
                        == (&domain, &entry.through, &entry.unit, &entry.across)
                };
                if let Some(known) = named.iter_mut().find(same) {
                    known.points.push(point);
                    continue;
                }
                let (through, unit) = (entry.through.clone(), entry.unit.clone());
                let across = entry.across.clone();
                named.push(LeftOut { domain, through, unit, across, points: vec![point] });
            }
        }
        self.left_out = named;
    }
}

/// The names of the domains at all nodes, by the name of the node.
fn collect_domains(
    library: &Library,
    component: &Component,
    path: &str,
    domains: &mut HashMap<String, String>,
) {
    let join =
        |name: &str| if path.is_empty() { name.to_owned() } else { format!("{path}.{name}") };
    for node in &component.nodes {
        let domain = library.domain(node.domain);
        let name = join(&node.name);
        for (member, id) in &domain.members {
            domains.insert(format!("{name}.{member}"), library.domain(*id).name.clone());
        }
        domains.insert(name, domain.name.clone());
    }
    for child in &component.children {
        let path = join(&child.name);
        collect_domains(library, library.component(child.component), &path, domains);
    }
}

/// The across variable whose product with a flow is a power. If a domain has
/// several such pairs, they belong together in their order, which is known only
/// if all of them are present.
///
/// Where a fluid has a flow that is itself a power, that one carries all energy
/// already. A mass flow times a specific energy would count a part of it again.
/// Other pairs count: a warm wire has a flow of heat and still an electrical power.
fn partner(
    model: &Model,
    balances: &[&Balance],
    position: usize,
    across: &[usize],
    watt: Option<Dimension>,
) -> Option<usize> {
    let flow =
        |balance: &Balance| balance.terms.first().map(|(id, _)| &model.variables[id.index()]);
    let own = flow(balances[position])?;
    let moves_matter = ["kg/s", "mol/s"].iter().any(|unit| {
        let unit = Registry::standard().parse(unit);
        unit.is_ok_and(|unit| unit.dimension() == own.unit.dimension())
    });
    let power = |other: &rustscape_ir::Variable| Some(other.unit.dimension()) == watt;
    if moves_matter && balances.iter().copied().filter_map(flow).any(power) {
        return None;
    }
    let like_own = |other: &rustscape_ir::Variable| {
        other.unit.is_commensurate(&own.unit) && other.shape == own.shape
    };
    let flows: Vec<usize> =
        (0..balances.len()).filter(|k| flow(balances[*k]).is_some_and(like_own)).collect();
    let across: Vec<usize> = across
        .iter()
        .copied()
        .filter(|k| {
            let other = &model.variables[*k];
            let product = other.unit.dimension().multiply(&own.unit.dimension());
            product == watt && other.shape == own.shape
        })
        .collect();
    let place = flows.iter().position(|k| *k == position)?;
    (flows.len() == across.len()).then(|| across[place])
}
