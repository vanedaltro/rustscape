//! Turns a device into equations.
//!
//! Each connected terminal has a flow into the device, and each node inside is
//! an unknown whose flows add up to zero. The functions of the library appear
//! in the equations as functions of the host, with the derivatives that the
//! library gives.

use std::collections::{HashMap, HashSet};

use rustscape_ir::{
    ComponentBuilder, ComponentId, Diagnostic, DomainId, Expr, Host, HostId, Library, NodeRef,
    NoiseKind, Origin, Priority, Shape,
};
use rustscape_units::Unit;

use crate::charge::Charge;
use crate::description::{Node, NoiseLaw};
use crate::native::ANALYSES;
use crate::native::callback::Limited;
use crate::native::instance::Part;
use crate::plan::{Function, Plan};

/// The unknown of a group, to be read during a run.
pub const UNKNOWN: &str = "unknown#";
/// The flags of the present analysis.
pub const ANALYSIS: &str = "analyses#";

/// Units of the potential and the flow of a node, with the domain of the
/// library that has them.
const DOMAINS: [(&str, &str, &str); 7] = [
    ("V", "A", "foundation.electrical.electrical"),
    ("A", "Wb", "foundation.magnetic.magnetic"),
    ("K", "W", "foundation.thermal.thermal"),
    ("m/s", "N", "foundation.mechanical.translational.translational"),
    ("rad/s", "N*m", "foundation.mechanical.rotational.rotational"),
    ("m", "N", "foundation.translational.translational"),
    ("rad", "N*m", "foundation.rotational.rotational"),
];

/// Charges are typically this large, as in Verilog-A without a tolerance.
const TYPICAL_CHARGE: f64 = 1e-8;

type Built<T> = Result<T, Diagnostic>;

/// A unit that needs no conversion, or that of a plain number.
fn plain_unit(library: &Library, text: &str) -> String {
    match library.units.parse(text) {
        #[expect(clippy::float_cmp, reason = "the unit is exactly the one of the system")]
        Ok(unit) if !text.is_empty() && unit.scale() == 1.0 && unit.offset() == 0.0 => {
            text.to_owned()
        }
        _ => "1".to_owned(),
    }
}

/// How a terminal is connected.
#[derive(Debug, Clone)]
struct Terminal {
    domain: DomainId,
    across: String,
    through: String,
}

/// The names that a component has already.
#[derive(Default)]
struct Names(HashSet<String>);

impl Names {
    fn add(&mut self, wanted: &str) -> String {
        let simple = |c: char| if c.is_alphanumeric() || c == '_' { c } else { '_' };
        let mut name: String = wanted.chars().map(simple).collect();
        while name.is_empty() || !self.0.insert(name.clone()) {
            name.push('_');
        }
        name
    }
}

fn terminal(node: &Node, host: &mut dyn Host) -> Result<Terminal, Vec<Diagnostic>> {
    let refuse = |text: String| vec![Diagnostic::error("unsupported", text)];
    let wrong = || {
        refuse(format!(
            "the terminal `{}` with the units `{}` and `{}` fits no domain",
            node.name, node.unit, node.residual_unit
        ))
    };
    if node.is_flow {
        return Err(refuse(format!("the terminal `{}` is a flow", node.name)));
    }
    let units = [&node.unit, &node.residual_unit].map(|text| {
        let unit = host.library().units.parse(text).ok();
        #[expect(clippy::float_cmp, reason = "the unit is exactly the one of the system")]
        unit.filter(|unit| unit.scale() == 1.0 && unit.offset() == 0.0)
    });
    let [Some(potential), Some(flow)] = units else { return Err(wrong()) };
    let same = |text: &str, unit: &Unit, host: &mut dyn Host| {
        host.library().units.parse(text).is_ok_and(|other| other.is_commensurate(unit))
    };
    let mut known = DOMAINS.iter();
    let known = known.find(|(a, b, _)| same(a, &potential, host) && same(b, &flow, host));
    let Some((_, _, name)) = known else { return Err(wrong()) };
    let Some(domain) = host.domain(name)? else {
        return Err(refuse(format!("there is no domain `{name}`")));
    };
    let definition = host.library().domain(domain);
    let across = definition
        .across
        .iter()
        .find(|v| v.shape == Shape::SCALAR && v.unit.is_commensurate(&potential));
    let through = definition
        .through
        .iter()
        .find(|v| v.shape == Shape::SCALAR && v.unit.is_commensurate(&flow));
    let (Some(across), Some(through)) = (across, through) else { return Err(wrong()) };
    Ok(Terminal { domain, across: across.name.clone(), through: through.name.clone() })
}

/// The units of the unknown of a group and of what flows into it.
fn units(plan: &Plan, library: &Library) -> Vec<[String; 2]> {
    let nodes = &plan.model.description.nodes;
    let of = |group: &crate::plan::Group| {
        let node = &nodes[group.nodes[0]];
        [&node.unit, &node.residual_unit].map(|unit| plain_unit(library, unit))
    };
    plan.groups.iter().map(of).collect()
}

/// Declares the functions of a device.
fn declare(
    plan: &Plan,
    units: &[[String; 2]],
    library: &mut Library,
) -> Built<HashMap<Function, HostId>> {
    let mut ids: HashMap<Function, HostId> = HashMap::new();
    let unit_of_part = |part: Part, row: usize| match part {
        Part::Resistive => format!("({})", units[row][1]),
        Part::Reactive => format!("({})*s", units[row][1]),
    };
    for (name, function) in &plan.functions {
        let unknowns = plan.arguments(*function);
        // The number of the device, the analysis, and the time if it is read.
        let mut arguments = vec!["1", "1"];
        if plan.model.description.reads_time {
            arguments.push("s");
        }
        let first = arguments.len();
        arguments.extend(unknowns.iter().map(|k| units[*k][0].as_str()));
        let mut partials = vec![None; arguments.len()];
        let result = match *function {
            Function::Residual(part, row) => {
                for (partial, column) in partials[first..].iter_mut().zip(&unknowns) {
                    *partial = ids.get(&Function::Slope(part, row, *column)).copied();
                }
                unit_of_part(part, row)
            }
            Function::Slope(part, row, column) => {
                format!("{}/({})", unit_of_part(part, row), units[column][0])
            }
            Function::NoisePower(k) => {
                let row = noise_unit(plan, units, k);
                format!("({row})^2*s")
            }
            Function::NoiseExponent(_) => "1".to_owned(),
            Function::StepBound | Function::DelayTime(_) => "s".to_owned(),
            Function::Shown(k) => {
                plain_unit(library, &plan.model.description.results[plan.shown[k]].unit)
            }
        };
        let name = format!("{}.{name}", plan.key);
        let id = library.add_host_function(&name, &arguments, &result, &partials)?;
        ids.insert(*function, id);
    }
    Ok(ids)
}

/// The unit of the flow that a source of noise makes.
fn noise_unit<'u>(plan: &Plan, units: &'u [[String; 2]], source: usize) -> &'u str {
    let noise = &plan.model.description.noise[source];
    let ends = [noise.from, noise.to].into_iter().flatten();
    ends.filter_map(|node| plan.of_node[node]).map(|k| units[k][1].as_str()).next().unwrap_or("1")
}

/// Everything that is needed while the equations are made.
struct Builder<'a, 'l> {
    plan: &'a Plan,
    c: ComponentBuilder<'l>,
    units: &'a [[String; 2]],
    functions: &'a HashMap<Function, HostId>,
    /// The number of the device, the analysis and the time.
    common: Vec<Expr>,
    unknowns: Vec<Expr>,
    /// The units of the results that are shown.
    shown: Vec<String>,
    names: Names,
}

/// The names by which a device is known from outside.
pub struct Outside<'a> {
    pub name: &'a str,
    pub origin: &'a Origin,
    /// For each terminal.
    pub ports: &'a [String],
    /// Of parameters, which nothing else may have.
    pub parameters: Vec<String>,
}

/// Adds the component of a device to the library of the host. Returns it with
/// the points of the connected terminals.
pub fn build(
    plan: &Plan,
    outside: &Outside<'_>,
    host: &mut dyn Host,
) -> Result<(ComponentId, Vec<NodeRef>), Vec<Diagnostic>> {
    let connected = &plan.model.description.nodes[..plan.settings.terminals];
    let mut terminals = Vec::new();
    for node in connected {
        terminals.push(terminal(node, host)?);
    }
    let library = host.library();
    let units = units(plan, library);
    let one = |error| vec![error];
    let results = &plan.model.description.results;
    let shown = plan.shown.iter().map(|k| plain_unit(library, &results[*k].unit)).collect();
    let functions = declare(plan, &units, library).map_err(one)?;
    let mut c = ComponentBuilder::new(library, outside.name);
    c.locate(outside.origin);
    c.permit_any_names();
    // A terminal that is not connected is a node inside with this name.
    let names =
        outside.ports[..terminals.len()].iter().cloned().chain(outside.parameters.iter().cloned());
    let mut builder = Builder {
        plan,
        c,
        units: &units,
        functions: &functions,
        common: Vec::new(),
        unknowns: Vec::new(),
        shown,
        names: Names(names.collect()),
    };
    let nodes = builder.whole(&terminals, outside.ports).map_err(one)?;
    let component = builder.c.finish().map_err(one)?;
    Ok((library.add(component), nodes))
}

impl Builder<'_, '_> {
    fn whole(&mut self, terminals: &[Terminal], ports: &[String]) -> Built<Vec<NodeRef>> {
        let number = self.c.structural_parameter(&self.plan.key, 0.0, "1")?;
        let analysis = self.analysis()?;
        self.common = vec![number, analysis];
        if self.plan.model.description.reads_time {
            self.common.push(Expr::time());
        }
        let mut nodes = Vec::new();
        for (terminal, port) in terminals.iter().zip(ports) {
            nodes.push(self.c.node(port, terminal.domain)?);
        }
        let potential = |own: &Self, k: usize| own.c.across(nodes[k], &terminals[k].across);
        for (k, group) in self.plan.groups.iter().enumerate() {
            let unknown = if let Some(first) = group.terminals.first() {
                potential(self, *first)?
            } else {
                let name = &self.plan.model.description.nodes[group.nodes[0]].name;
                let name = self.names.add(name);
                self.c.variable(&name, &self.units[k][0])?
            };
            // It can be read under this name, whatever it is.
            let same = self.c.variable(&format!("{UNKNOWN}{k}"), &self.units[k][0])?;
            self.c.equation(&same, &unknown)?;
            self.unknowns.push(unknown);
        }
        let mut totals = self.totals()?;
        for (k, group) in self.plan.groups.iter().enumerate() {
            let is_delayed = self.plan.delays.iter().any(|delay| delay.output == k);
            let total = totals[k].take();
            let mut others = group.terminals.iter().copied();
            let Some(first) = others.next() else {
                if !is_delayed {
                    let nothing = Expr::quantity(0.0, &self.units[k][1]);
                    self.c.equation(total.unwrap_or_else(|| nothing.clone()), nothing)?;
                }
                continue;
            };
            let flow = self.flow(&ports[first], &terminals[first], nodes[first], None)?;
            let nothing = || Expr::quantity(0.0, &self.units[k][1]);
            self.c.equation(flow, total.unwrap_or_else(nothing))?;
            // The model makes these one node.
            for other in others {
                self.flow(&ports[other], &terminals[other], nodes[other], Some(nodes[first]))?;
                self.c.equation(potential(self, other)?, potential(self, first)?)?;
            }
        }
        for &k in &self.plan.grounded {
            self.flow(&ports[k], &terminals[k], nodes[k], None)?;
            let unit = &self.plan.model.description.nodes[k].unit;
            self.c.equation(potential(self, k)?, Expr::quantity(0.0, unit))?;
        }
        self.delays()?;
        self.limits()?;
        self.results()?;
        Ok(nodes)
    }

    /// The flow through a terminal.
    fn flow(
        &mut self,
        port: &str,
        terminal: &Terminal,
        from: NodeRef,
        to: Option<NodeRef>,
    ) -> Built<Expr> {
        let name = self.names.add(&format!("{}_{port}", terminal.through));
        self.c.branch(&name, &terminal.through, from, to)
    }

    /// The flags of the present analysis as one number.
    fn analysis(&mut self) -> Built<Expr> {
        let mut sum = Expr::from(0.0);
        for (name, flag) in ANALYSES {
            sum = sum + self.c.analysis(&[name]).select(f64::from(flag), 0.0);
        }
        let shown = self.c.variable(ANALYSIS, "1")?;
        self.c.equation(&shown, &sum)?;
        Ok(sum)
    }

    fn call(&self, function: Function) -> Option<Expr> {
        let id = self.functions.get(&function)?;
        let unknowns = self.plan.arguments(function).into_iter();
        let unknowns = unknowns.map(|k| self.unknowns[k].clone());
        Some(Expr::call(*id, self.common.iter().cloned().chain(unknowns).collect()))
    }

    /// What flows into each group.
    fn totals(&mut self) -> Built<Vec<Option<Expr>>> {
        let count = self.plan.groups.len();
        let mut totals: Vec<Option<Expr>> =
            (0..count).map(|row| self.call(Function::Residual(Part::Resistive, row))).collect();
        let add = |total: &mut Option<Expr>, more: Expr| {
            *total = Some(match total.take() {
                Some(total) => total + more,
                None => more,
            });
        };
        let mut rates = Vec::with_capacity(count);
        for row in 0..count {
            let charge = self.call(Function::Residual(Part::Reactive, row));
            rates.push(charge.map(|charge| self.rate(row, &charge)).transpose()?);
        }
        for (row, charge) in self.plan.charges.iter().enumerate() {
            match charge {
                Charge::None => {}
                Charge::Own => {
                    if let Some(rate) = rates[row].clone() {
                        add(&mut totals[row], rate);
                    }
                }
                Charge::Sum(parts) => {
                    for (other, factor) in parts {
                        if let Some(rate) = rates[*other].clone() {
                            add(&mut totals[row], rate * *factor);
                        }
                    }
                }
            }
        }
        for (k, source) in self.plan.model.description.noise.iter().enumerate() {
            let ends = [source.from, source.to].map(|node| self.plan.of_node[node?]);
            if ends[0] == ends[1] {
                continue;
            }
            let noise = self.noise(k)?;
            if let Some(from) = ends[0] {
                add(&mut totals[from], noise.clone());
            }
            if let Some(to) = ends[1] {
                add(&mut totals[to], -noise);
            }
        }
        Ok(totals)
    }

    /// The derivative of a charge, which starts at zero unless something else
    /// asks for more.
    fn rate(&mut self, row: usize, charge: &Expr) -> Built<Expr> {
        let unit = &self.units[row][1];
        let store = self.c.variable(&format!("charge#{row}"), &format!("({unit})*s"))?;
        self.c.nominal(&store, TYPICAL_CHARGE)?;
        self.c.equation(&store, charge)?;
        let rate = self.c.variable(&format!("rate#{row}"), unit)?;
        self.c.equation(&rate, store.der())?;
        self.c.initial(&rate, Expr::quantity(0.0, unit), Priority::Low)?;
        Ok(store.der())
    }

    fn noise(&mut self, k: usize) -> Built<Expr> {
        let source = &self.plan.model.description.noise[k];
        let missing = || Diagnostic::error("internal", "a function of noise is missing");
        let power = self.call(Function::NoisePower(k)).ok_or_else(missing)?;
        let kind = if source.law == NoiseLaw::Flicker {
            let exponent = self.call(Function::NoiseExponent(k)).ok_or_else(missing)?;
            NoiseKind::Flicker(power, exponent)
        } else {
            NoiseKind::White(power)
        };
        let unit = noise_unit(self.plan, self.units, k);
        self.c.noise(&format!("noise#{k}"), unit, &source.name, &kind)
    }

    fn delays(&mut self) -> Built<()> {
        for (k, delay) in self.plan.delays.iter().enumerate() {
            let Some(time) = self.call(Function::DelayTime(k)) else { continue };
            let longest = delay.longest.map(|time| Expr::quantity(time, "s"));
            let input = self.unknowns[delay.input].clone();
            let name = format!("delay#{k}");
            let output = self.c.absolute_delay(&name, &input, &time, longest.as_ref())?;
            self.c.equation(&self.unknowns[delay.output], output)?;
        }
        Ok(())
    }

    fn limits(&mut self) -> Built<()> {
        if let Some(longest) = self.call(Function::StepBound) {
            self.c.bound_step(longest)?;
        }
        for limit in &self.plan.limits {
            let unit = &self.units[limit.plus][0];
            let mut voltage = self.unknowns[limit.plus].clone();
            if let Some(minus) = limit.minus {
                if self.units[minus][0] != *unit {
                    continue;
                }
                voltage = voltage - &self.unknowns[minus];
            }
            if limit.negative {
                voltage = -voltage;
            }
            let number = |value: f64| Expr::quantity(value, unit);
            match limit.how {
                Limited::Junction(_, thermal, critical) => {
                    self.c.limit_junction(&voltage, &number(thermal), &number(critical))?;
                }
                Limited::Gate(_, threshold) if unit == "V" => {
                    self.c.limit_gate(&voltage, &number(threshold))?;
                }
                Limited::Gate(..) | Limited::Other => {}
            }
        }
        Ok(())
    }

    fn results(&mut self) -> Built<()> {
        for (k, position) in self.plan.shown.iter().enumerate() {
            let result = &self.plan.model.description.results[*position];
            let Some(value) = self.call(Function::Shown(k)) else { continue };
            let name = self.names.add(&result.name);
            let shown = self.c.variable(&name, &self.shown[k])?;
            self.c.equation(shown, value)?;
        }
        Ok(())
    }
}
