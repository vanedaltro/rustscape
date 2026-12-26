//! Finds the ports through which components exchange power.
//!
//! A flow carries energy in one of three ways, see [`FlowEnergy`]: it is itself
//! a power, or times an across variable, or its rate of change is. To treat all
//! of them as a product of two values, accounts use some values more than the
//! symbols of the model, see [`Extras`].

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::f64::consts::TAU;

use rustscape_compile::{CompiledModel, PhasorKind};
use rustscape_ir::{
    BinaryOp, Component, ComponentId, ExprId, FlowEnergy, Library, Model, Op, Origin, UnaryOp,
    Variable, VariableId,
};
use rustscape_units::{Dimension, Registry};

/// A flow into a component at a port, times the across variable there. Positions
/// behind the symbols of the model are those of [`Extras`].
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
    /// Whether it is a flow of heat, and not of a fluid that carries it.
    pub heat: bool,
}

/// The rate of change of a flow.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Rate {
    pub symbol: usize,
    /// An amplitude `X` stands for a quantity with the rate `dX/dt + j w X`. The
    /// other part of the amplitude, and by what it adds to this rate.
    pub turned: Option<(usize, f64)>,
}

/// Values that accounts need beside those of the symbols. They come behind
/// these: first the number one, then the rates.
#[derive(Debug, Clone, Default)]
pub(crate) struct Extras {
    /// Number of symbols in the model.
    pub symbols: usize,
    pub rates: Vec<Rate>,
    /// Each symbol whose rate of change is another one, and that one.
    pub states: Vec<(usize, usize)>,
    /// Whether anything uses the number one.
    pub direct: bool,
}

impl Extras {
    /// The position of the number one, the partner of a flow that is a power.
    pub fn one(&self) -> usize {
        self.symbols
    }

    /// Whether a flow is the product of two symbols of the model.
    pub fn is_product(&self, flow: &Flow) -> bool {
        flow.through < self.symbols && flow.across < self.symbols
    }

    /// The rate at a position, if there is one.
    pub fn rate_at(&self, position: usize) -> Option<&Rate> {
        self.rates.get(position.checked_sub(self.symbols + 1)?)
    }

    fn rate(&mut self, rate: Rate) -> usize {
        let known = self.rates.iter().position(|own| *own == rate);
        let place = known.unwrap_or_else(|| {
            self.rates.push(rate);
            self.rates.len() - 1
        });
        self.symbols + 1 + place
    }
}

/// The value of a quantity at one moment, of which one part does not alternate.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) struct Moment {
    pub steady: Option<usize>,
    /// The positions of the factors of the sine and the cosine.
    pub wave: Option<[usize; 2]>,
}

/// A flow whose rate of change carries energy. If it jumps between two steps,
/// what passes is the jump times the mean of the across variable.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Swing {
    pub through: Moment,
    pub across: Moment,
    pub outward: bool,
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
    /// Whether it is a flow of heat.
    pub heat: bool,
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
    /// Whether it gives an energy with one of these. Then its rate of change may
    /// be what carries power, but only the domain can tell; see
    /// [`FlowEnergy::Rate`].
    pub is_energy: bool,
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
        if self.is_energy {
            write!(f, ", but an energy; the domain can say `Energy = rate`")?;
        }
        write!(f, " (at {})", self.points.join(", "))
    }
}

/// What flows into a reference.
#[derive(Debug)]
pub(crate) struct Reference {
    pub flows: Vec<Flow>,
    pub crossings: Vec<Crossing>,
    /// Where the first flow was declared.
    pub origin: Origin,
}

impl Reference {
    fn new(origin: Origin) -> Self {
        Self { flows: Vec::new(), crossings: Vec::new(), origin }
    }
}

/// The ports of all components.
#[derive(Debug, Default)]
pub(crate) struct Ports {
    /// The flows of each component, by its path. The outermost has none.
    pub flows: BTreeMap<String, Vec<Flow>>,
    /// The products of a steady part and an amplitude at the same ports.
    pub crossings: BTreeMap<String, Vec<Crossing>>,
    /// Flows that carry energy by their rate of change.
    pub swings: BTreeMap<String, Vec<Swing>>,
    /// Where the first flow of each component was declared.
    pub origins: BTreeMap<String, Origin>,
    /// What flows into references, by the path of the component that is one. A
    /// flow that is itself a power leaves the model there.
    pub references: BTreeMap<String, Reference>,
    /// The components at each connection point that is no reference.
    pub points: BTreeMap<String, BTreeSet<String>>,
    pub extras: Extras,
    pub left_out: Vec<LeftOut>,
}

/// One conservation equation.
pub(crate) struct Balance<'a> {
    point: &'a str,
    pub through: &'a str,
    /// Flow variables and whether they count the flow out of a component.
    pub terms: Vec<(VariableId, bool)>,
    /// For a reference, the component that is one.
    reference: Option<&'a str>,
}

/// What the energy of a flow consists of.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Carried {
    /// The flow itself, which is heat or not.
    Power { heat: bool },
    /// The product with this across variable.
    Product(usize),
    /// The product of the rate of change and this across variable.
    Rate(usize),
    /// Nothing, or what another flow has already.
    Nothing,
    /// Not known.
    LeftOut,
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
        points.entry(point).or_default().push(Balance {
            point,
            through,
            terms: list,
            reference: None,
        });
    }
    for flow in &model.reference_flows {
        let (point, through) = (flow.point.as_str(), flow.through.as_str());
        points.entry(point).or_default().push(Balance {
            point,
            through,
            terms: flow.terms.clone(),
            reference: Some(flow.component.as_str()),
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

/// What does not change while the ports are searched.
struct Search<'m> {
    compiled: &'m CompiledModel,
    model: &'m Model,
    first: Vec<usize>,
    watt: Option<Dimension>,
    joule: Option<Dimension>,
    /// What domains say, by point and through variable.
    stated: HashMap<(&'m str, &'m str), FlowEnergy>,
}

impl<'m> Search<'m> {
    fn new(compiled: &'m CompiledModel) -> Self {
        let model = compiled.model();
        let dimension =
            |unit: &str| Registry::standard().parse(unit).ok().map(|unit| unit.dimension());
        let stated = model.stated_flows.iter();
        Self {
            compiled,
            model,
            first: first_symbols(compiled),
            watt: dimension("W"),
            joule: dimension("J"),
            stated: stated
                .map(|own| ((own.point.as_str(), own.through.as_str()), own.energy))
                .collect(),
        }
    }

    /// The name of a variable without phasors, and which part of that it is.
    fn name(&self, index: usize) -> (&'m str, u8) {
        whole(self.compiled, variable_at(index))
    }

    fn unit(&self, index: usize) -> Dimension {
        self.model.variables[index].unit.dimension()
    }

    fn flow(&self, balance: &Balance) -> Option<&'m Variable> {
        balance.terms.first().map(|(id, _)| &self.model.variables[id.index()])
    }

    fn is_power(&self, balance: &Balance) -> bool {
        self.flow(balance).is_some_and(|own| Some(own.unit.dimension()) == self.watt)
    }

    /// Finds out how one of the flows at a point carries energy.
    ///
    /// A flow in watts is itself a power. If the across variables of the domain
    /// have no unit, their product with the flow is one as well, and then this
    /// counts, as in a network that is scaled to rated voltages. Reactive and
    /// apparent power also have the dimension of a power, but carry no energy.
    ///
    /// Where a fluid has a flow that is itself a power, that one carries all
    /// energy already. A mass flow times a specific energy would count a part of
    /// it again. Other pairs count: a warm wire has a flow of heat and still an
    /// electrical power.
    fn carried(&self, balances: &[&Balance], position: usize, across: &[usize]) -> Carried {
        let own = balances[position];
        let Some(flow) = self.flow(own) else { return Carried::LeftOut };
        let moves_matter = |balance: &&Balance| {
            self.flow(balance).is_some_and(|flow| {
                ["kg/s", "mol/s"].iter().any(|unit| {
                    let unit = Registry::standard().parse(unit);
                    unit.is_ok_and(|unit| unit.dimension() == flow.unit.dimension())
                })
            })
        };
        let matter = balances.iter().any(moves_matter);
        let partner = |wanted| self.partner(balances, position, across, wanted);
        match self.stated.get(&(own.point, own.through)) {
            Some(FlowEnergy::Power) => return Carried::Power { heat: !matter },
            Some(FlowEnergy::Product) => {
                return partner(self.watt).map_or(Carried::LeftOut, Carried::Product);
            }
            Some(FlowEnergy::Rate) => {
                return partner(self.joule).map_or(Carried::LeftOut, Carried::Rate);
            }
            Some(FlowEnergy::Nothing) => return Carried::Nothing,
            _ => {}
        }
        if self.is_power(own) {
            let plain = across.iter().all(|k| self.model.variables[*k].unit.dimension().is_none());
            if plain && let Some(partner) = partner(self.watt) {
                return Carried::Product(partner);
            }
            let unit = flow.unit.to_string();
            let apparent = ["var", "VA"].iter().any(|name| unit.ends_with(name));
            return if apparent { Carried::LeftOut } else { Carried::Power { heat: !matter } };
        }
        if moves_matter(&own) && balances.iter().any(|other| self.is_power(other)) {
            return Carried::Nothing;
        }
        partner(self.watt).map_or(Carried::LeftOut, Carried::Product)
    }

    /// The across variable whose product with a flow has a dimension. If a domain
    /// has several such pairs, they belong together in their order, which is
    /// known only if all of them are present.
    fn partner(
        &self,
        balances: &[&Balance],
        position: usize,
        across: &[usize],
        wanted: Option<Dimension>,
    ) -> Option<usize> {
        let own = self.flow(balances[position])?;
        let like_own =
            |other: &Variable| other.unit.is_commensurate(&own.unit) && other.shape == own.shape;
        let flows = (0..balances.len()).filter(|k| self.flow(balances[*k]).is_some_and(like_own));
        let flows: Vec<usize> = flows.collect();
        let fits = |k: &usize| {
            let product = self.unit(*k).multiply(&own.unit.dimension());
            product == wanted && self.model.variables[*k].shape == own.shape
        };
        let across: Vec<usize> = across.iter().copied().filter(fits).collect();
        let place = flows.iter().position(|k| *k == position)?;
        (flows.len() == across.len()).then(|| across[place])
    }
}

/// The across variable of a flow, as the variables of its parts.
#[derive(Clone, Copy)]
enum Partner {
    /// The flow is itself the power.
    One { heat: bool },
    Parts {
        steady: Option<usize>,
        wave: Option<[usize; 2]>,
        /// Whether the rate of the flow counts.
        rate: bool,
    },
}

impl Ports {
    pub fn find(compiled: &CompiledModel) -> Self {
        let search = Search::new(compiled);
        let mut across: HashMap<&str, Vec<usize>> = HashMap::new();
        let points = balances(search.model);
        for index in 0..search.model.variables.len() {
            let point = owner(search.name(index).0);
            if points.contains_key(point) {
                across.entry(point).or_default().push(index);
            }
        }
        let mut ports = Self::default();
        ports.extras.symbols = compiled.symbol_count();
        for (point, list) in &points {
            let across = across.get(point).map_or(&[][..], Vec::as_slice);
            ports.add_point(&search, list, across);
        }
        ports
    }

    /// Adds the flows at one point. The parts of alternating quantities go with
    /// those of the same kind; a mean voltage and an alternating current have no
    /// mean power, but one that oscillates.
    fn add_point(&mut self, search: &Search, balances: &[Balance], across: &[usize]) {
        let mut flows: Vec<&Balance> = Vec::new();
        for balance in balances {
            if flows.iter().all(|own| own.through != balance.through) {
                flows.push(balance);
            }
        }
        let mut single: Vec<usize> = Vec::new();
        for index in across {
            if single.iter().all(|own| search.name(*own).0 != search.name(*index).0) {
                single.push(*index);
            }
        }
        for (position, flow) in flows.iter().enumerate() {
            let parts = |partner: usize, rate: bool| {
                let whole = search.name(partner).0;
                let [steady, sine, cosine] = [0, 1, 2].map(|place| {
                    across.iter().copied().find(|k| search.name(*k) == (whole, place))
                });
                let wave = sine.zip(cosine).map(|(sine, cosine)| [sine, cosine]);
                Partner::Parts { steady, wave, rate }
            };
            let partner = match search.carried(&flows, position, &single) {
                Carried::Power { heat } => Partner::One { heat },
                Carried::Product(partner) => parts(partner, false),
                Carried::Rate(partner) => parts(partner, true),
                Carried::Nothing => continue,
                Carried::LeftOut => {
                    self.leave_out(search, flow, &single);
                    continue;
                }
            };
            for balance in balances.iter().filter(|own| own.through == flow.through) {
                for &term in &balance.terms {
                    self.add(search, balance, term, partner);
                }
            }
        }
    }

    /// Adds one flow with its across variable: the products of parts of the same
    /// kind, and those of different kinds.
    fn add(
        &mut self,
        search: &Search,
        balance: &Balance,
        (id, outward): (VariableId, bool),
        partner: Partner,
    ) {
        let (own, (name, place)) = (id.index(), search.name(id.index()));
        let variable = &search.model.variables[own];
        let path = owner(name);
        // The parts of a variable follow each other.
        let next = place == 1 && own + 1 < search.first.len() && search.name(own + 1) == (name, 2);
        let origin = &variable.origin;
        for element in 0..variable.shape.count() {
            let at = |index: usize| search.first[index] + element;
            let speed = search.compiled.phasors().map_or(0.0, |own| TAU * own.frequency());
            let mut through = |index: usize, turned: Option<(usize, f64)>, rate: bool| {
                let turned = turned.map(|(other, sign)| (at(other), sign * speed));
                let rate = rate.then(|| self.extras.rate(Rate { symbol: at(index), turned }));
                rate.unwrap_or_else(|| at(index))
            };
            // The flow and, for the factor of a sine, that of the cosine.
            let rate = matches!(partner, Partner::Parts { rate: true, .. });
            let flow = match place {
                0 => through(own, None, rate),
                1 => through(own, next.then_some((own + 1, -1.0)), rate),
                _ => through(own, own.checked_sub(1).map(|other| (other, 1.0)), rate),
            };
            let cosine = next.then(|| through(own + 1, Some((own, 1.0)), rate));
            let wave = cosine.map(|cosine| [flow, cosine]);
            let (heat, steady, other) = match partner {
                Partner::One { heat } => {
                    self.extras.direct = true;
                    (heat, Some(self.extras.one()), None)
                }
                Partner::Parts { steady, wave, .. } => {
                    (false, steady.map(at), wave.map(|own| own.map(at)))
                }
            };
            let mut crossing = None;
            if place == 0 {
                crossing = other.map(|wave| Crossing { steady: flow, wave, outward, heat });
            } else if let (Some(steady), Some(wave)) = (steady, wave) {
                crossing = Some(Crossing { steady, wave, outward, heat });
            }
            let across = match place {
                0 => steady,
                1 => other.map(|own| own[0]),
                _ => other.map(|own| own[1]),
            };
            let made = across.map(|across| Flow {
                through: flow,
                across,
                outward,
                alternates: place != 0,
                cosines: cosine.zip(other).map(|(own, other)| (own, other[1])),
                heat,
            });
            if let (Some(component), Partner::One { .. }) = (balance.reference, partner) {
                // What leaves a component enters the reference.
                let entry = self.references.entry(component.to_owned());
                let list = entry.or_insert_with(|| Reference::new(origin.clone()));
                list.flows.extend(made.map(|flow| Flow { outward: !outward, ..flow }));
                let crossing = crossing.map(|own| Crossing { outward: !outward, ..own });
                list.crossings.extend(crossing);
            }
            if made.is_none() && crossing.is_none() {
                continue;
            }
            if balance.reference.is_none() {
                let point = self.points.entry(balance.point.to_owned()).or_default();
                point.insert(path.to_owned());
            }
            self.origins.entry(path.to_owned()).or_insert_with(|| origin.clone());
            self.flows.entry(path.to_owned()).or_default().extend(made);
            if let Some(crossing) = crossing {
                self.crossings.entry(path.to_owned()).or_default().push(crossing);
            }
            if let Partner::Parts { steady, wave, rate: true } = partner
                && place != 2
            {
                let across = Moment { steady: steady.map(at), wave: wave.map(|own| own.map(at)) };
                let through = if place == 0 {
                    Moment { steady: Some(at(own)), wave: None }
                } else {
                    Moment { steady: None, wave: next.then(|| [at(own), at(own + 1)]) }
                };
                let swings = self.swings.entry(path.to_owned()).or_default();
                swings.push(Swing { through, across, outward });
            }
        }
    }

    fn leave_out(&mut self, search: &Search, balance: &Balance, across: &[usize]) {
        let Some(flow) = search.flow(balance) else { return };
        let gives = |k: &usize, wanted| search.unit(*k).multiply(&flow.unit.dimension()) == wanted;
        let short = |name: &str| name.rsplit('.').next().unwrap_or_default().to_owned();
        let named = |k: &usize| {
            let own = &search.model.variables[*k];
            (short(&own.name), own.unit.to_string())
        };
        let entry = LeftOut {
            domain: None,
            through: balance.through.to_owned(),
            unit: flow.unit.to_string(),
            across: across.iter().filter(|k| !gives(k, search.watt)).map(named).collect(),
            points: Vec::new(),
            is_energy: across.iter().any(|k| gives(k, search.joule)),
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
                let (across, is_energy) = (entry.across.clone(), entry.is_energy);
                let points = vec![point];
                named.push(LeftOut { domain, through, unit, across, points, is_energy });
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
