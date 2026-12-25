//! Components that are written in another language, and components of this one
//! as parts of those.
//!
//! In the index of a project, a component from outside is a file with only its
//! nodes and parameters. When it is used, its own front end builds it.

use std::collections::HashMap;
use std::fmt::Write as _;
use std::rc::Rc;

use rustscape_ir::{
    Assignment, Constant, ConstantKind, Diagnostic, DomainId, ForeignParameter, ForeignPort, Host,
    Interface, Library, Made, NodeRef, Order,
};
use rustscape_units::Unit;

use super::attributes::{Access, External};
use super::elaborate::{self, Elaborator};
use super::report::{Outcome, Reported};
use super::scope::{Binding, Compiled, CompiledDomain, Member, NodeValue, Nodes, element_names};
use super::session::{Given, GivenValue, Session};
use super::term::{Term, sizes};
use crate::syntax::ast::{Definition, MemberClass};
use crate::syntax::{Profile, parse};
use crate::value::{Array, Value};

/// Domains of the library for the same motion, and what connects them: the
/// first knows positions, the second only speeds.
const CONVERTERS: [(&str, &str, &str); 2] = [
    (
        "foundation.translational.translational",
        "foundation.mechanical.translational.translational",
        "foundation.translational.interface",
    ),
    (
        "foundation.rotational.rotational",
        "foundation.mechanical.rotational.rotational",
        "foundation.rotational.interface",
    ),
];

/// What connects networks of two domains, for messages.
pub(super) fn converter(names: [&str; 2]) -> Option<String> {
    let found = CONVERTERS
        .iter()
        .find(|(position, speed, _)| names.contains(position) && names.contains(speed));
    found.map(|(position, _, converter)| {
        format!(
            "one knows positions, the other only speeds; connect them with `{converter}`, whose \
             port `P` has the domain `{position}`"
        )
    })
}

/// The text that stands for a component from outside, or `None` if this
/// language cannot write its name. What it cannot name is left out.
pub(super) fn stand_in(interface: &Interface) -> Option<String> {
    let short = |section: &str, names: &[&str]| {
        let mut text = format!("component {}\n", interface.name);
        if !names.is_empty() {
            let _ = writeln!(text, "{section}");
            for name in names {
                let _ = writeln!(text, "{name} = 0;");
            }
            text += "end\n";
        }
        text + "end\n"
    };
    let valid = |text: &str| {
        let parsed = parse("", text, Profile::Native);
        parsed.is_valid() && parsed.ast().definition.is_some()
    };
    if interface.name.contains(|c: char| !(c.is_alphanumeric() || c == '_'))
        || !valid(&short("", &[]))
    {
        return None;
    }
    let mut text = format!("component {}\n", interface.name);
    let ports: Vec<&str> = interface.ports.iter().map(|port| port.name.as_str()).collect();
    let parameters: Vec<&str> = interface.parameters.iter().map(|p| p.name.as_str()).collect();
    for (section, names) in [("nodes", ports), ("parameters", parameters)] {
        let simple = |name: &&str| name.chars().all(|c| c.is_alphanumeric() || c == '_');
        let mut names: Vec<&str> = names.into_iter().filter(simple).collect();
        if !valid(&short(section, &names)) {
            names.retain(|name| valid(&short(section, &[name])));
        }
        if !names.is_empty() {
            let _ = writeln!(text, "{section}");
            for name in names {
                let _ = writeln!(text, "{name} = 0;");
            }
            text += "end\n";
        }
    }
    Some(text + "end\n")
}

/// For each element with the last index fastest, its position among those with
/// the first index fastest.
fn order(dims: &[usize]) -> Vec<usize> {
    let count: usize = dims.iter().product();
    let position = |mut index: usize| {
        let mut result = 0;
        for (dimension, size) in dims.iter().enumerate().rev() {
            result += index % size * dims[..dimension].iter().product::<usize>();
            index /= size;
        }
        result
    };
    (0..count).map(position).collect()
}

/// The sizes of an array without those that are one.
fn essential(dims: &[usize]) -> Vec<usize> {
    dims.iter().copied().filter(|size| *size != 1).collect()
}

/// The sizes of an array in this language.
fn own_dims(dims: &[usize]) -> Vec<usize> {
    match dims {
        [] => vec![1, 1],
        [size] => vec![1, *size],
        more => more.to_vec(),
    }
}

/// A value from outside.
fn value(kind: ConstantKind, dims: &[usize], unit: &Unit, values: &[Constant]) -> Option<Value> {
    let dims = own_dims(dims);
    if kind == ConstantKind::Text {
        let [Constant::Text(text)] = values else { return None };
        return Some(Value::characters(text));
    }
    let numbers: Option<Vec<f64>> = values
        .iter()
        .map(|value| match value {
            Constant::Number(value) => Some(*value),
            Constant::Text(_) => None,
        })
        .collect();
    let numbers = numbers?;
    let order = order(&dims);
    let mut items = vec![0.0; order.len()];
    for (number, position) in numbers.iter().zip(order) {
        items[position] = *number;
    }
    Some(Value::quantity(Array::new(dims, items)?, unit.clone()))
}

/// A value for a parameter from outside, or what is wrong with it: a code, a
/// message and what stands there.
fn constants(
    parameter: &ForeignParameter,
    given: &GivenValue,
) -> Result<Vec<Constant>, (&'static str, String, String)> {
    let name = &parameter.name;
    let Some(known) = &given.known else {
        let message = format!("the value of `{name}` must be known before the run");
        return Err(("not-fixed", message, "depends on another component".to_owned()));
    };
    let found = format!("is {}", known.describe());
    let must_be =
        |what: &str| Err(("type-mismatch", format!("`{name}` must be {what}"), found.clone()));
    if parameter.kind == ConstantKind::Text {
        return match known.as_text() {
            Some(text) if parameter.dims.is_empty() => Ok(vec![Constant::Text(text.into())]),
            _ => must_be("text"),
        };
    }
    let numbers = match known {
        Value::Members(_) => None,
        other => other.to_quantity(),
    };
    let Some(numbers) = numbers else { return must_be("a number") };
    if essential(known.dims()) != essential(&parameter.dims) {
        let sizes = [&own_dims(&parameter.dims), known.dims()].map(sizes);
        let message = format!("`{name}` has size {}, not {}", sizes[0], sizes[1]);
        return Err(("size-mismatch", message, found));
    }
    let own = numbers.measure.unit();
    let fits = parameter.unit.as_ref().is_some_and(|unit| unit.is_commensurate(own));
    let plain = numbers.measure.is_dimensionless() && !fits;
    let unit = match &parameter.unit {
        // As in the other language, a plain number is in the unit of the
        // declaration.
        _ if plain => own,
        Some(unit) if fits => unit,
        Some(unit) => {
            let message = format!("cannot set `{name}` in `{unit}` to a value in `{own}`");
            return Err(("unit-mismatch", message, found));
        }
        None => {
            let message = format!("the declaration of `{name}` has no unit that is known here");
            return Err(("unit-mismatch", message, format!("{found}; write a plain number")));
        }
    };
    let temperature = numbers.measure.temperature();
    let items = numbers.values.items();
    let mut result = Vec::with_capacity(items.len());
    for position in order(known.dims()) {
        let Ok(number) = own.convert(items[position], unit, temperature) else {
            return must_be("a number");
        };
        if parameter.kind == ConstantKind::Whole && number.fract() != 0.0 {
            return must_be("a whole number");
        }
        if !number.is_finite() {
            return must_be("a finite number");
        }
        result.push(Constant::Number(number));
    }
    Ok(result)
}

impl Session<'_> {
    /// Reports messages of another front end.
    fn pass_on(&mut self, messages: Vec<Diagnostic>) {
        for message in messages {
            self.report(message);
        }
    }

    /// Lets another front end build a component.
    pub fn made(&mut self, file: usize, order: &Order) -> Outcome<Made> {
        let index = self.index;
        let outer = index.files[file].outer.as_ref().ok_or(Reported)?;
        match index.guests[outer.guest].make(order, self) {
            Ok(mut made) => {
                self.pass_on(std::mem::take(&mut made.warnings));
                Ok(made)
            }
            Err(mut errors) => {
                // The value may be the reason, so its place is worth knowing.
                for error in &mut errors {
                    for given in &order.parameters {
                        if error.message.contains(&format!("`{}`", given.name)) {
                            let label = (given.origin.clone(), "the value is given here".into());
                            error.labels.push(label);
                        }
                    }
                }
                self.pass_on(errors);
                Err(Reported)
            }
        }
    }

    /// Compiles a component from outside. Also returns the parameters that
    /// were consulted, which are all.
    pub fn outer(&mut self, file: usize, given: &Given) -> (Vec<String>, Outcome<Rc<Compiled>>) {
        let index = self.index;
        let Some(outer) = &index.files[file].outer else { return (Vec::new(), Err(Reported)) };
        let mut consulted: Vec<String> =
            outer.interface.parameters.iter().map(|p| p.name.clone()).collect();
        consulted.sort_unstable();
        let mut order = Order { name: outer.interface.name.clone(), ..Order::default() };
        let mut failed = false;
        for (name, given) in &given.parameters {
            // Names that do not exist are reported by whoever gives a value.
            let found = outer.interface.parameters.iter().find(|other| other.name == *name);
            let Some(parameter) = found else { continue };
            match constants(parameter, given) {
                Ok(values) => order.parameters.push(Assignment {
                    name: name.clone(),
                    dims: parameter.dims.clone(),
                    values,
                    origin: given.origin.clone(),
                }),
                Err((code, message, label)) => {
                    failed = true;
                    let error = Diagnostic::error(code, message).at(&given.origin, label);
                    self.report(error.at(&parameter.origin, "is declared here"));
                }
            }
        }
        if failed {
            return (consulted, Err(Reported));
        }
        for inside in &given.inside {
            order.overrides.push((inside.path.join("."), inside.text.clone()));
        }
        let made = self.made(file, &order);
        let compiled = made.map(|made| Rc::new(self.outer_compiled(file, &made, &consulted)));
        (consulted, compiled)
    }

    /// The members of a component from outside.
    fn outer_compiled(&mut self, file: usize, made: &Made, consulted: &[String]) -> Compiled {
        let mut members = HashMap::new();
        let member = |class, origin: &rustscape_ir::Origin, binding| Member {
            class,
            access: Access::Public,
            external: External::Modify,
            relative: false,
            origin: origin.clone(),
            binding,
            choice: None,
        };
        for (port, nodes) in made.interface.ports.iter().zip(&made.nodes) {
            let nodes: Vec<NodeValue> =
                nodes.iter().filter_map(|node| self.node_value(made, *node)).collect();
            let binding = match (port.width, nodes.as_slice()) {
                (None, [node]) => Binding::Node(node.clone()),
                (Some(width), items) if items.len() == width => {
                    Binding::Nodes(Rc::new(Nodes { dims: vec![1, width], items: nodes }))
                }
                _ => continue,
            };
            let member = member(MemberClass::Nodes, &port.origin, binding);
            members.insert(port.name.clone(), member);
        }
        for parameter in &made.interface.parameters {
            let unit = parameter.unit.clone().unwrap_or_else(Unit::one);
            let known = value(parameter.kind, &parameter.dims, &unit, &parameter.values);
            // Arrays of texts exist only in the other language.
            let Some(known) = known else { continue };
            let binding = Binding::Value(Term::constant(known));
            let member = member(MemberClass::Parameters, &parameter.origin, binding);
            members.insert(parameter.name.clone(), member);
        }
        Compiled { id: made.component, file, members, consulted: consulted.to_vec() }
    }

    fn node_value(&self, made: &Made, node: NodeRef) -> Option<NodeValue> {
        let domain = self.library.component(made.component).nodes[node.node.index()].domain;
        let domain = self.domain_with(domain)?;
        Some(NodeValue { child: None, node: node.node, domain, prefix: String::new() })
    }

    /// The file that defines a name, if there is exactly one, and it is
    /// written in this language.
    fn own_file(&self, name: &str) -> Option<usize> {
        let (_, files) = self.index.names().find(|(other, _)| *other == name)?;
        match files {
            [file] if self.index.files[*file].outer.is_none() => Some(*file),
            _ => None,
        }
    }

    /// The file that stands for a component from outside with this name, if
    /// there is exactly one.
    fn outer_file(&self, name: &str) -> Option<usize> {
        let (_, files) = self.index.names().find(|(other, _)| *other == name)?;
        match files {
            [file] if self.index.files[*file].outer.is_some() => Some(*file),
            _ => None,
        }
    }

    /// A component from outside as a part of one that is from outside, too, such
    /// as a compiled model in a module.
    fn outer_part(&mut self, file: usize, order: &Order) -> Outcome<Made> {
        if let Some(circle) = self.circle(file) {
            let message = format!("a definition contains itself: `{circle}`");
            let error = Diagnostic::error("cyclic-composition", message);
            let origin = self.index.files[file].defined_at();
            return Err(self.report(error.at(&origin, "leads back to the start")));
        }
        self.stack.push(file);
        let made = self.made(file, order);
        self.stack.pop();
        made
    }

    /// The nodes and parameters of a component for another language.
    fn described(&mut self, file: usize, name: &str) -> Outcome<Option<Rc<Interface>>> {
        if let Some(known) = self.described.get(&file) {
            return Ok(Some(Rc::clone(known)));
        }
        let (source, definition) = self.definition(file)?;
        if !matches!(definition, Definition::Component(_)) {
            return Ok(None);
        }
        let origin = source.parse.origin(definition.name().span);
        let (ports, parameters) = elaborate::outside(self, file)?;
        let interface = Interface { name: name.to_owned(), ports, parameters, origin };
        let interface = Rc::new(interface);
        self.described.insert(file, Rc::clone(&interface));
        Ok(Some(interface))
    }

    /// A component of this language as a part of one in another language.
    fn inner_part(&mut self, order: &Order) -> Outcome<Made> {
        let file = self.own_file(&order.name).ok_or(Reported)?;
        let interface = self.described(file, &order.name)?.ok_or(Reported)?;
        if let Some(circle) = self.circle(file) {
            let message = format!("a definition contains itself: `{circle}`");
            let mut error = Diagnostic::error("cyclic-composition", message);
            error = error.at(&interface.origin, "leads back to the start");
            return Err(self.report(error));
        }
        let mut given = Given::default();
        for assignment in &order.parameters {
            let found = interface.parameters.iter().find(|p| p.name == assignment.name);
            let parameter = found.ok_or(Reported)?;
            let unit = parameter.unit.clone().unwrap_or_else(Unit::one);
            let known = value(parameter.kind, &assignment.dims, &unit, &assignment.values);
            let known = known.ok_or(Reported)?;
            let value = GivenValue {
                dims: known.dims().to_vec(),
                unit: known.as_quantity().map(|_| unit),
                known: Some(known),
                any_unit: false,
                origin: assignment.origin.clone(),
            };
            given.parameters.insert(assignment.name.clone(), value);
        }
        let compiled = self.component(file, &given)?;
        let mut settings = Vec::new();
        for (name, given) in &given.parameters {
            let Some(Member { binding: Binding::Value(term), .. }) = compiled.members.get(name)
            else {
                continue;
            };
            // What is not adjustable became part of the component.
            let known = given.known.as_ref().and_then(Value::as_quantity);
            if let (true, Some(known), Some(unit)) = (term.run.is_some(), known, &given.unit) {
                let names = element_names(name, &given.dims).into_iter();
                let values = known.values.items().iter();
                settings.extend(names.zip(values).map(|(n, value)| (n, *value, unit.clone())));
            }
        }
        let point = |node: &NodeValue| NodeRef { node: node.node, member: None };
        let nodes = interface.ports.iter().map(|port| match compiled.members.get(&port.name) {
            Some(Member { binding: Binding::Node(node), .. }) => vec![point(node)],
            Some(Member { binding: Binding::Nodes(nodes), .. }) => {
                nodes.items.iter().map(point).collect()
            }
            _ => Vec::new(),
        });
        Ok(Made {
            component: compiled.id,
            nodes: nodes.collect(),
            interface: Interface::clone(&interface),
            settings,
            warnings: Vec::new(),
        })
    }
}

/// Mistakes are in the reports of the session, so the lists of errors are
/// empty.
impl Host for Session<'_> {
    fn library(&mut self) -> &mut Library {
        &mut self.library
    }

    fn domain(&mut self, name: &str) -> Result<Option<DomainId>, Vec<Diagnostic>> {
        let Some(file) = self.own_file(name) else { return Ok(None) };
        let is_domain =
            matches!(self.index.files[file].ast.definition, Some(Definition::Domain(_)));
        if !is_domain {
            return Ok(None);
        }
        let domain: Outcome<Rc<CompiledDomain>> = Session::domain(self, file);
        domain.map(|domain| Some(domain.id)).map_err(|Reported| Vec::new())
    }

    fn converter(&self, domains: [&str; 2]) -> Option<String> {
        converter(domains)
    }

    fn describe(&mut self, name: &str) -> Result<Option<Interface>, Vec<Diagnostic>> {
        if let Some(file) = self.outer_file(name) {
            let outer = self.index.files[file].outer.as_ref();
            return Ok(outer.map(|outer| outer.interface.clone()));
        }
        let Some(file) = self.own_file(name) else { return Ok(None) };
        let described = self.described(file, name).map_err(|Reported| Vec::new())?;
        Ok(described.map(|interface| Interface::clone(&interface)))
    }

    fn part(&mut self, order: &Order) -> Result<Made, Vec<Diagnostic>> {
        let made = match self.outer_file(&order.name) {
            Some(file) => self.outer_part(file, order),
            None => self.inner_part(order),
        };
        made.map_err(|Reported| Vec::new())
    }
}

impl Elaborator<'_, '_> {
    /// What other languages see of the component whose sections have been
    /// collected.
    pub fn outside(&mut self) -> Outcome<(Vec<ForeignPort>, Vec<ForeignParameter>)> {
        let (mut ports, mut parameters) = (Vec::new(), Vec::new());
        let mut failed = false;
        for id in 0..self.entries.len() {
            let entry = &self.entries[id];
            let (name, class) = (entry.name.to_owned(), entry.class);
            let public = entry.attributes.access == Access::Public;
            let span = entry.declarations[0].span;
            let source = &self.session.index.files[self.layers[entry.layer]];
            if class == MemberClass::Inputs {
                let message = format!("the input `{name}` cannot be supplied from this language");
                let error = source.error("unsupported", span, message, "is a signal");
                let help = "put the component into another one that supplies its inputs";
                self.report(error.help(help));
                failed = true;
                continue;
            }
            if !public || !matches!(class, MemberClass::Nodes | MemberClass::Parameters) {
                continue;
            }
            let origin = source.parse.origin(span);
            match self.entry(id) {
                Err(Reported) => failed = true,
                Ok(Binding::Node(_)) => ports.push(ForeignPort { name, width: None, origin }),
                Ok(Binding::Nodes(nodes)) => {
                    ports.push(ForeignPort { name, width: Some(nodes.items.len()), origin });
                }
                Ok(Binding::Value(Term { known: Some(known), .. })) if !known.is_empty() => {
                    parameters.extend(foreign_parameter(name, &known, origin));
                }
                Ok(_) => {}
            }
        }
        if failed { Err(Reported) } else { Ok((ports, parameters)) }
    }
}

/// A parameter with its default value for another language.
fn foreign_parameter(
    name: String,
    value: &Value,
    origin: rustscape_ir::Origin,
) -> Option<ForeignParameter> {
    let single = value.is_scalar() || value.as_text().is_some();
    let dims = match essential(value.dims()).len() {
        _ if single => Vec::new(),
        1 => vec![value.len()],
        _ => value.dims().to_vec(),
    };
    if let Some(text) = value.as_text() {
        let (kind, values) = (ConstantKind::Text, vec![Constant::Text(text.into())]);
        return Some(ForeignParameter { name, kind, dims, unit: None, values, origin });
    }
    let quantity = value.to_quantity()?;
    let (kind, unit) = match value {
        Value::Real(_) => {
            (ConstantKind::Number, Some(Unit::si(quantity.measure.unit().dimension())))
        }
        _ => (ConstantKind::Whole, None),
    };
    let numbers = quantity.to_si();
    let values = order(&own_dims(&dims)).into_iter();
    let values = values.map(|position| Constant::Number(numbers.items()[position])).collect();
    Some(ForeignParameter { name, kind, dims, unit, values, origin })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn changes_the_order_of_elements() {
        // Rows (a b c) and (d e f): by columns a d b e c f.
        let columns = ["a", "d", "b", "e", "c", "f"];
        let rows: Vec<&str> = order(&[2, 3]).into_iter().map(|at| columns[at]).collect();
        assert_eq!(rows, ["a", "b", "c", "d", "e", "f"]);
        assert_eq!(order(&[1, 4]), [0, 1, 2, 3]);
        assert_eq!(order(&[4, 1]), [0, 1, 2, 3]);
    }
}
