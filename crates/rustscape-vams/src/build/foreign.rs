//! Modules as parts of components in another language, and the reverse.
//!
//! A component of the other language stands in the program as a module without
//! a body, whose text is made here. Its instances become parts of the built
//! component, which are connected to the nets of the design.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::fmt::Write as _;
use std::sync::{Arc, Mutex, PoisonError};

use rustscape_ir::{
    Assignment, ComponentId, Constant, ConstantKind, Diagnostic, DomainId, DomainVariable, Guest,
    Host, Interface, Library, Made, NodeRef, Order, Origin, Shape,
};
use rustscape_units::Unit;

use super::network::{Domains, Kind, disciplines, domains, unit_of};
use super::operator::TYPICAL;
use super::{Conditions, Lowering, overrides};
use crate::model::{
    Design, DisciplineId, Instance, Program, Project, SystemParameter, Value, interface, unit,
    with_stack,
};
use crate::syntax::Place;

/// The name of the text with the modules that stand for other components.
const STAND_INS: &str = "<components>";

/// The domains of the built-in library by the units of potential and flow.
const KNOWN: [(&str, &str, &str); 7] = [
    ("V", "A", "foundation.electrical.electrical"),
    ("A", "Wb", "foundation.magnetic.magnetic"),
    ("K", "W", "foundation.thermal.thermal"),
    ("m/s", "N", "foundation.mechanical.translational.translational"),
    ("rad/s", "N*m", "foundation.mechanical.rotational.rotational"),
    ("m", "N", "foundation.translational.translational"),
    ("rad", "N*m", "foundation.rotational.rotational"),
];

type Found<T> = Result<T, Vec<Diagnostic>>;

/// The modules of a [`Project`] for use as parts in another language, such as
/// Scape. The modules can also have parts in that language: an instance of
/// `\foundation.electrical.elements.resistor ` is a component of its library.
///
/// The disciplines `electrical`, `magnetic`, `thermal`, `kinematic`,
/// `kinematic_v`, `rotational` and `rotational_omega`, and others with the
/// same units, have a domain in the built-in library.
/// [`Modules::discipline`] gives one to further disciplines.
#[derive(Debug)]
pub struct Modules {
    project: Project,
    conditions: Conditions,
    disciplines: BTreeMap<String, String>,
    /// The program for each set of names from outside.
    programs: Mutex<HashMap<Vec<String>, Arc<Prepared>>>,
}

/// A program with modules that stand for components from outside.
#[derive(Debug)]
struct Prepared {
    program: Program,
    outside: HashMap<String, Interface>,
    /// What each line of the text with these modules is about.
    origins: Vec<Origin>,
}

/// What comes from another language in a component.
#[derive(Debug, Default)]
pub(super) struct Outside {
    /// Whether components in another language are in the same model.
    pub composed: bool,
    /// The domains of nets that are connected to something outside.
    pub kinds: HashMap<usize, Kind>,
    /// The nets at the ports of the component.
    pub ports: HashSet<usize>,
    pub parts: Vec<OuterPart>,
}

/// An instance of a component from outside.
#[derive(Debug)]
pub(super) struct OuterPart {
    pub instance: usize,
    pub component: ComponentId,
    pub settings: Vec<(String, f64, Unit)>,
    /// How many equal ones it stands for.
    pub devices: f64,
    /// Its connection points with the nets at them.
    pub nodes: Vec<(NodeRef, usize)>,
}

impl Modules {
    /// The modules of a project.
    #[must_use]
    pub fn new(project: Project) -> Self {
        Self {
            project,
            conditions: Conditions::default(),
            disciplines: BTreeMap::new(),
            programs: Mutex::default(),
        }
    }

    /// Builds the modules for other conditions.
    #[must_use]
    pub fn conditions(mut self, conditions: Conditions) -> Self {
        self.conditions = conditions;
        self
    }

    /// Connects nets of a discipline to a domain of the other language, given
    /// by its qualified name. The domain needs one variable with the unit of
    /// the potential and one with that of the flow.
    #[must_use]
    pub fn discipline(mut self, name: impl Into<String>, domain: impl Into<String>) -> Self {
        self.disciplines.insert(name.into(), domain.into());
        self
    }

    /// The program with stand-ins for what the host can supply.
    fn prepared(&self, top: Option<&str>, host: &mut dyn Host) -> Found<Arc<Prepared>> {
        let plain = self.plain();
        let mut outside = Vec::new();
        for name in plain.program.missing(top) {
            if let Some(interface) = host.describe(&name)? {
                outside.push((name, interface));
            }
        }
        if outside.is_empty() {
            return Ok(plain);
        }
        let key = outside.iter().map(|(name, _)| name.clone()).collect();
        Ok(self.program(key, || {
            let (text, origins) = stand_ins(&outside);
            let project = self.project.clone().source_first(STAND_INS, text);
            Prepared { program: project.parse(), outside: outside.into_iter().collect(), origins }
        }))
    }

    /// The program alone.
    fn plain(&self) -> Arc<Prepared> {
        self.program(Vec::new(), || Prepared {
            program: self.project.parse(),
            outside: HashMap::new(),
            origins: Vec::new(),
        })
    }

    fn program(&self, key: Vec<String>, make: impl FnOnce() -> Prepared) -> Arc<Prepared> {
        let mut known = self.programs.lock().unwrap_or_else(PoisonError::into_inner);
        Arc::clone(known.entry(key).or_insert_with(|| Arc::new(make())))
    }

    /// Finds names of disciplines that got a domain but do not exist.
    fn check_disciplines(&self, design: &Design) -> Found<()> {
        let known = |name: &str| design.natures.disciplines().iter().any(|d| *d.name == *name);
        let unknown = self.disciplines.iter().filter(|(name, _)| !known(name));
        let errors: Vec<Diagnostic> = unknown
            .map(|(name, domain)| {
                let message = format!(
                    "there is no discipline `{name}`, which should stand for the domain `{domain}`"
                );
                Diagnostic::error("unknown-discipline", message)
            })
            .collect();
        if errors.is_empty() { Ok(()) } else { Err(errors) }
    }

    /// The domain that a discipline stands for.
    fn domain_name(&self, library: &Library, design: &Design, id: DisciplineId) -> Option<String> {
        let discipline = &design.natures.disciplines()[id.0 as usize];
        if let Some(name) = self.disciplines.get(&*discipline.name) {
            return Some(name.clone());
        }
        let own = [discipline.potential?, discipline.flow?];
        let [potential, flow] =
            own.map(|nature| unit(&library.units, &design.natures[nature].units));
        let (potential, flow) = (potential?, flow?);
        let same = |unit: &Unit, text: &str| {
            library.units.parse(text).is_ok_and(|other| other.is_commensurate(unit))
        };
        let known = KNOWN.iter().find(|(a, b, _)| same(&potential, a) && same(&flow, b));
        known.map(|(_, _, name)| (*name).to_owned())
    }

    /// How a net of a discipline uses the variables of a domain.
    fn kind(
        library: &Library,
        design: &Design,
        discipline: Option<DisciplineId>,
        domain: DomainId,
    ) -> Result<Kind, String> {
        let definition = library.domain(domain);
        let natures = discipline.map(|id| [false, true].map(|flow| design.natures.bound(id, flow)));
        let lists = [&definition.across, &definition.through];
        let mut chosen = Vec::new();
        for (index, list) in lists.into_iter().enumerate() {
            let nature = natures.and_then(|natures| natures[index]);
            let what = ["potential", "flow"][index];
            let units = nature.map(|nature| &design.natures[nature].units);
            let own = units.and_then(|units| unit(&library.units, units));
            let fits = |v: &&DomainVariable| {
                let units = own.as_ref().is_none_or(|own| own.is_commensurate(&v.unit));
                v.shape == Shape::SCALAR && units
            };
            let mut found = list.iter().filter(fits);
            let (Some(variable), other) = (found.next(), found.next()) else {
                let units = units.map_or("", |units| units);
                return Err(format!("has no variable for the {what} in `{units}`"));
            };
            if other.is_some() && own.is_some() {
                return Err(format!("has several variables that could be the {what}"));
            }
            let scale = own.as_ref().map_or((1.0, 0.0), |own| (own.scale(), own.offset()));
            chosen.push((variable, nature, scale));
        }
        let [(across, nature, potential_scale), (through, flow, (flow_scale, _))] = chosen[..]
        else {
            return Err("cannot be used".to_owned());
        };
        // The same text as in the program saves a variable for the flow.
        let text = flow.map(|_| unit_of(library, design, flow));
        let text = text.filter(|text| {
            library.units.parse(text).is_ok_and(|own| own.is_commensurate(&through.unit))
        });
        let size = nature.map(|nature| design.natures[nature].abstol * TYPICAL);
        Ok(Kind {
            domain,
            potential: across.name.clone(),
            potential_unit: Unit::si(across.unit.dimension()).to_string(),
            potential_scale,
            flow: through.name.clone(),
            flow_unit: text.unwrap_or_else(|| Unit::si(through.unit.dimension()).to_string()),
            flow_scale,
            size: size.filter(|size| size.is_finite() && *size > 0.0),
        })
    }
}

/// Modules without a body that have the ports and parameters of components
/// from outside, each on a line of its own.
fn stand_ins(components: &[(String, Interface)]) -> (String, Vec<Origin>) {
    let mut text = String::new();
    let mut origins = Vec::new();
    for (name, component) in components {
        // An escaped name ends at the space.
        let ports: Vec<String> =
            component.ports.iter().map(|port| format!("\\{} ", port.name)).collect();
        let _ = writeln!(text, "module \\{name} ({});", ports.join(", "));
        origins.push(component.origin.clone());
        for port in &component.ports {
            let range = port.width.map_or(String::new(), |width| format!("[1:{width}] "));
            let _ = writeln!(text, "inout {range}\\{} ;", port.name);
            origins.push(port.origin.clone());
        }
        for parameter in &component.parameters {
            let ty = match parameter.kind {
                ConstantKind::Number => "real",
                ConstantKind::Whole => "integer",
                ConstantKind::Text => "string",
            };
            let mut ranges = String::new();
            for size in &parameter.dims {
                let _ = write!(ranges, "[1:{size}]");
            }
            let values: Vec<String> = parameter.values.iter().map(written).collect();
            let values = if parameter.dims.is_empty() {
                values.concat()
            } else {
                nested(&values, &parameter.dims)
            };
            let _ = writeln!(text, "parameter {ty} \\{} {ranges} = {values};", parameter.name);
            origins.push(parameter.origin.clone());
        }
        text += "endmodule\n";
        origins.push(component.origin.clone());
    }
    (text, origins)
}

/// The elements of an array in the brackets of the program.
fn nested(values: &[String], dims: &[usize]) -> String {
    let Some((first, rest)) = dims.split_first() else { return values.concat() };
    let size = values.len() / (*first).max(1);
    let parts: Vec<String> = values.chunks(size.max(1)).map(|part| nested(part, rest)).collect();
    format!("'{{{}}}", parts.join(", "))
}

fn written(value: &Constant) -> String {
    let value = match value {
        // Numbers in a program are finite.
        Constant::Number(value) if value.is_nan() => Value::Real(0.0),
        Constant::Number(value) if value.fract() == 0.0 && value.abs() < 1e9 => {
            crate::model::whole(*value).map_or(Value::Real(*value), Value::Integer)
        }
        Constant::Number(value) => Value::Real(value.clamp(f64::MIN, f64::MAX)),
        Constant::Text(text) => Value::String(Arc::clone(text)),
    };
    overrides::write(&value)
}

fn value(constant: &Constant) -> Value {
    match constant {
        Constant::Number(value) => Value::Real(*value),
        Constant::Text(text) => Value::String(Arc::clone(text)),
    }
}

impl Program {
    pub(super) fn origin_of(&self, place: Place) -> Origin {
        let tree = self.syntax();
        tree.sources().origin(tree.span(place))
    }

    /// An error at a place of the program.
    pub(super) fn fault(
        &self,
        code: &'static str,
        message: String,
        place: Place,
        label: &str,
    ) -> Diagnostic {
        self.with_line(Diagnostic::error(code, message).at(&self.origin_of(place), label))
    }

    /// What an instance asks of a component in another language.
    pub(super) fn order(&self, name: &str, instance: &Instance) -> Order {
        let given = instance.module.parameters.iter().filter(|parameter| parameter.given);
        let given = given.map(|parameter| Assignment {
            name: parameter.name.to_string(),
            dims: parameter.dimensions.iter().map(|range| range.len()).collect(),
            values: parameter.values.iter().map(crate::model::constant).collect(),
            origin: self.origin_of(instance.place),
        });
        let ports = instance.module.ports.iter().enumerate();
        let open = ports.filter(|(index, _)| !instance.connected.get(*index).unwrap_or(&true));
        Order {
            name: name.to_owned(),
            parameters: given.collect(),
            open: open.map(|(_, port)| port.name.to_string()).collect(),
            ..Order::default()
        }
    }

    /// The connection points of a part with the nets at them.
    pub(super) fn joined(
        &self,
        design: &Design,
        index: usize,
        made: &Made,
    ) -> Result<Vec<(NodeRef, usize)>, Diagnostic> {
        let instance = &design.instances[index];
        let mut result = Vec::new();
        for (number, port) in instance.module.ports.iter().enumerate() {
            let found = made.interface.ports.iter().position(|other| *other.name == *port.name);
            let nodes = found.map_or(&[][..], |found| made.nodes[found].as_slice());
            if nodes.len() != port.nodes.len() {
                if !instance.connected.get(number).copied().unwrap_or(true) {
                    continue;
                }
                let message = format!(
                    "with these parameters, the port `{}` of `{}` has {} connection points, not {}",
                    port.name,
                    instance.path,
                    nodes.len(),
                    port.nodes.len()
                );
                return Err(self.fault("wrong-size", message, instance.place, "here"));
            }
            let outer = port.nodes.iter().map(|node| instance.nodes[node.index()]);
            result.extend(nodes.iter().copied().zip(outer));
        }
        Ok(result)
    }
}

impl Prepared {
    /// Replaces places in the text of the stand-ins by those that they stand
    /// for.
    fn translated(&self, mut message: Diagnostic) -> Diagnostic {
        for (index, (origin, _)) in message.labels.iter_mut().enumerate() {
            let Origin::Source { file, line, .. } = &origin else { continue };
            if **file != *STAND_INS {
                continue;
            }
            if let Some(real) = self.origins.get((*line as usize).saturating_sub(1)) {
                *origin = real.clone();
                if index == 0 {
                    message.excerpt = None;
                }
            }
        }
        message
    }

    fn all_translated(&self, messages: Vec<Diagnostic>) -> Vec<Diagnostic> {
        messages.into_iter().map(|message| self.translated(message)).collect()
    }

    /// The parts from outside, made by the host.
    fn parts(&self, design: &Design, host: &mut dyn Host) -> Found<Vec<OuterPart>> {
        let mut result = Vec::new();
        let program = &self.program;
        let mut errors = Vec::new();
        for (index, instance) in design.instances.iter().enumerate() {
            let Some(described) = self.outside.get(&*instance.module.name) else { continue };
            #[expect(clippy::float_cmp, reason = "one is exact")]
            if instance.system.get(SystemParameter::Multiplicity) != 1.0 {
                let message = format!(
                    "`{}` is written in another language and cannot stand for several devices",
                    instance.path
                );
                errors.push(program.fault(
                    "unsupported",
                    message,
                    instance.place,
                    "has `$mfactor`",
                ));
                continue;
            }
            let order = program.order(&described.name, instance);
            match host.part(&order) {
                Ok(made) => match program.joined(design, index, &made) {
                    Ok(nodes) => result.push(OuterPart {
                        instance: index,
                        component: made.component,
                        settings: made.settings,
                        devices: 1.0,
                        nodes,
                    }),
                    Err(error) => errors.push(error),
                },
                Err(found) => errors.extend(found),
            }
        }
        if errors.is_empty() { Ok(result) } else { Err(errors) }
    }

    /// The domains of the nets that something outside is connected to.
    fn kinds(
        &self,
        modules: &Modules,
        design: &Design,
        outside: &mut Outside,
        host: &mut dyn Host,
    ) -> Found<()> {
        let disciplines = disciplines(design);
        // Which domain, and for messages where it comes from.
        let mut wanted: BTreeMap<usize, (DomainId, Place, String)> = BTreeMap::new();
        let mut errors = Vec::new();
        for part in &outside.parts {
            let instance = &design.instances[part.instance];
            let place = instance.place;
            for (node, index) in &part.nodes {
                let component = host.library().component(part.component);
                let port = &component.nodes[node.node.index()];
                let (domain, name) = (port.domain, format!("{}.{}", instance.path, port.name));
                if !host.library().domain(domain).members.is_empty() {
                    let message =
                        format!("the port `{name}` bundles several nodes, which no net can do");
                    errors.push(self.program.fault(
                        "unsupported",
                        message,
                        place,
                        "is connected here",
                    ));
                    continue;
                }
                let first = wanted.entry(*index).or_insert((domain, place, name.clone()));
                if first.0 != domain {
                    let (a, b) = (first.0, domain);
                    let names = [a, b].map(|id| host.library().domain(id).name.clone());
                    let message = format!(
                        "`{}` has the domain `{}`, but `{name}` has `{}`",
                        first.2, names[0], names[1]
                    );
                    let error =
                        self.program.fault("domain-mismatch", message, place, "is connected here");
                    errors.push(advised(error, [&names[0], &names[1]], host));
                }
            }
        }
        let mut nets: Vec<usize> = outside.ports.iter().copied().collect();
        nets.extend(wanted.keys());
        nets.sort_unstable();
        nets.dedup();
        for index in nets {
            let found = wanted.get(&index);
            match self.net_kind(modules, design, (index, disciplines[index]), found, host) {
                Ok(kind) => {
                    outside.kinds.extend(kind.map(|kind| (index, kind)));
                }
                Err(found) => errors.extend(found),
            }
        }
        if errors.is_empty() { Ok(()) } else { Err(errors) }
    }

    /// The kind of a net that something outside is connected to; nothing if
    /// nothing says what it is.
    fn net_kind(
        &self,
        modules: &Modules,
        design: &Design,
        (index, discipline): (usize, Option<DisciplineId>),
        found: Option<&(DomainId, Place, String)>,
        host: &mut dyn Host,
    ) -> Found<Option<Kind>> {
        let place = net_place(design, index);
        let net = &design.nodes[index].name;
        let Some(id) = discipline else {
            let Some((domain, ..)) = found else {
                let message = format!("the net `{net}` at a port has no discipline");
                let error =
                    self.program.fault("no-domain", message, place, "is connected from outside");
                return Err(vec![error.help("declare it, such as `electrical p, n;`")]);
            };
            let kind = Modules::kind(host.library(), design, None, *domain);
            return Ok(kind.ok());
        };
        let name = &design.natures.disciplines()[id.0 as usize].name;
        let Some(domain_name) = modules.domain_name(host.library(), design, id) else {
            let message = format!("the discipline `{name}` of `{net}` has no matching domain");
            let error =
                self.program.fault("no-domain", message, place, "is connected from outside");
            let help = "domains have a potential and a flow, as `electrical` has; for a discipline \
                of your own, name the domain with `Modules::discipline` or `--discipline`";
            return Err(vec![error.help(help)]);
        };
        let Some(domain) = host.domain(&domain_name)? else {
            let message = format!("there is no domain `{domain_name}` for the discipline `{name}`");
            return Err(vec![self.program.fault(
                "no-domain",
                message,
                place,
                "is connected from outside",
            )]);
        };
        if let Some((other, at, port)) = found
            && *other != domain
        {
            let other = host.library().domain(*other).name.clone();
            let message = format!(
                "`{port}` has the domain `{other}`, but the discipline `{name}` of `{net}` stands \
                 for `{domain_name}`"
            );
            let error = self
                .program
                .fault("domain-mismatch", message, *at, "is connected here")
                .at(&self.program.origin_of(place), "the net is declared here");
            return Err(vec![advised(error, [&other, &domain_name], host)]);
        }
        Modules::kind(host.library(), design, Some(id), domain).map(Some).map_err(|why| {
            let message = format!("the domain `{domain_name}` for the discipline `{name}` {why}");
            vec![self.program.fault("no-domain", message, place, "is connected from outside")]
        })
    }
}

/// Where a net is declared.
fn net_place(design: &Design, index: usize) -> Place {
    let mut nets = design.instances.iter().flat_map(|instance| {
        instance.module.nets.iter().map(move |net| {
            let first = net.first.index();
            let count = net.range.map_or(1, crate::model::Range::len);
            (&instance.nodes[first..first + count], net.place)
        })
    });
    let found = nets.find(|(nodes, _)| nodes.contains(&index));
    found.map_or(Place { first: 0, last: 0 }, |(_, place)| place)
}

/// Adds what the host knows about connecting two domains.
fn advised(error: Diagnostic, names: [&str; 2], host: &dyn Host) -> Diagnostic {
    match host.converter(names) {
        Some(help) => error.help(help),
        None => error,
    }
}

/// Builds the component of a design.
fn component(
    program: &Program,
    design: &Design,
    (domains, outside): (&Domains, &Outside),
    library: &Library,
    conditions: Conditions,
) -> Found<(rustscape_ir::Component, Vec<Vec<NodeRef>>, Vec<Diagnostic>)> {
    let top = &design.instances[0];
    let name = &*top.module.name;
    let mut lowering = Lowering::new(program, design, library, name, conditions, outside);
    lowering.reports.extend(design.warnings.iter().cloned());
    let done = lowering.everything(domains, false);
    let port = |port: &crate::model::Port| {
        let nets = port.nodes.iter().map(|node| top.nodes[node.index()]);
        nets.filter_map(|net| lowering.node_of(net)).collect()
    };
    let nodes = top.module.ports.iter().map(port).collect();
    let Lowering { c, mut reports, .. } = lowering;
    let component = done.and_then(|()| c.finish().map_err(|error| reports.push(error)));
    let failed = reports.has_errors();
    let messages = reports.into_list();
    match component {
        Ok(component) if !failed => Ok((component, nodes, messages)),
        _ => Err(messages),
    }
}

impl Guest for Modules {
    fn interfaces(&self) -> Found<Vec<Interface>> {
        let plain = self.plain();
        let mistakes = plain.program.syntax_messages();
        if mistakes.iter().any(|m| m.severity == rustscape_ir::Severity::Error) {
            return Err(mistakes);
        }
        Ok(plain.program.interfaces())
    }

    fn make(&self, order: &Order, host: &mut dyn Host) -> Found<Made> {
        let conditions = self.conditions;
        super::check_conditions(conditions)?;
        let prepared = self.prepared(Some(&order.name), host)?;
        let texts: Vec<(&str, &str)> =
            order.overrides.iter().map(|(name, text)| (name.as_str(), text.as_str())).collect();
        let texts = overrides::read(&texts).map_err(|error| vec![error])?;
        let (inside, own): (Vec<_>, Vec<_>) =
            texts.into_iter().partition(|(name, _)| name.contains('.'));
        let given = order.parameters.iter().map(|given| {
            (given.name.as_str(), given.values.iter().map(value).collect::<Vec<Value>>())
        });
        let given: Vec<_> = given.chain(own).collect();
        let design = prepared.program.design_with(&[&order.name], &given, &inside);
        let mut design = design.map_err(|errors| prepared.all_translated(errors))?;
        design.warnings = prepared.all_translated(std::mem::take(&mut design.warnings));
        self.check_disciplines(&design)?;
        let mut parts = prepared.parts(&design, host)?;
        let (netlists, found) = prepared.program.circuit_parts(&design, host, conditions)?;
        parts.extend(netlists);
        design.warnings.extend(found);
        let design = design;
        let top = &design.instances[0];
        let composed = !order.whole || !parts.is_empty();
        let mut outside = Outside { composed, parts, ..Outside::default() };
        if !order.whole {
            let nets = top.module.ports.iter().flat_map(|port| &port.nodes);
            outside.ports = nets.map(|node| top.nodes[node.index()]).collect();
        }
        prepared.kinds(self, &design, &mut outside, host)?;
        let tree = prepared.program.syntax();
        let interface = interface(tree, &host.library().units, &top.module);
        let domains = domains(host.library(), &design).map_err(|error| vec![error])?;
        let library: &Library = host.library();
        let built = with_stack(|| {
            component(&prepared.program, &design, (&domains, &outside), library, conditions)
        });
        let (component, nodes, warnings) = built.map_err(|e| prepared.all_translated(e))?;
        let component = host.library().add(component);
        Ok(Made { component, nodes, interface, settings: Vec::new(), warnings })
    }

    fn check(&self, host: &mut dyn Host) -> Vec<Diagnostic> {
        match self.prepared(None, host) {
            Ok(prepared) => prepared.all_translated(prepared.program.check()),
            Err(errors) => errors,
        }
    }

    fn with_line(&self, message: Diagnostic) -> Diagnostic {
        self.plain().program.with_line(message)
    }
}
