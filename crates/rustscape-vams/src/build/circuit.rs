//! The parts of netlists in a design.

use std::collections::HashMap;
use std::sync::Arc;

use rustscape_ir::{
    Assignment, Constant, Diagnostic, DomainId, Guest, Host, Interface, Library, Made, Order,
};

use super::Conditions;
use super::foreign::{OuterPart, Outside};
use super::network::Domains;
use crate::model::{Design, Instance, Program, SystemParameter};

/// The discipline of all nets at parts of netlists.
const ELECTRICAL: &str = "electrical";

/// The parameter for the temperature in degrees Celsius that all parts of
/// netlists have.
const TEMPERATURE: &str = "temper";

type Found<T> = Result<T, Vec<Diagnostic>>;

/// A program alone as the host of parts of netlists.
struct Alone<'l> {
    library: &'l mut Library,
    electrical: Option<DomainId>,
}

impl Host for Alone<'_> {
    fn library(&mut self) -> &mut Library {
        self.library
    }

    fn domain(&mut self, name: &str) -> Found<Option<DomainId>> {
        Ok(self.electrical.filter(|_| name == "foundation.electrical.electrical"))
    }

    fn converter(&self, _: [&str; 2]) -> Option<String> {
        None
    }

    fn describe(&mut self, _: &str) -> Found<Option<Interface>> {
        Ok(None)
    }

    fn part(&mut self, order: &Order) -> Found<Made> {
        let message = format!("there is no component `{}`", order.name);
        Err(vec![Diagnostic::error("unknown-name", message)])
    }
}

/// What tells whether two orders give the same component.
fn key(order: &Order) -> String {
    use std::fmt::Write as _;
    let mut key = format!("{:?}{:?}", order.name, order.open);
    for own in &order.parameters {
        let _ = write!(key, "{:?}", own.name);
        for value in &own.values {
            let _ = match value {
                Constant::Number(value) => write!(key, " {:x}", value.to_bits()),
                Constant::Text(text) => write!(key, " {text:?}"),
            };
        }
    }
    key
}

impl Program {
    fn supplier(&self, name: &str) -> Option<&Arc<dyn Guest>> {
        let has = |guest: &&Arc<dyn Guest>| {
            let list = guest.interfaces().unwrap_or_default();
            list.iter().any(|own| own.name.eq_ignore_ascii_case(name))
        };
        self.sources_of().1.circuits.iter().find(has)
    }

    fn circuit_order(&self, own: &Interface, instance: &Instance, conditions: Conditions) -> Order {
        let mut order = self.order(&own.name, instance);
        let known = own.parameters.iter().any(|parameter| parameter.name == TEMPERATURE);
        let given = order.parameters.iter().any(|parameter| parameter.name == TEMPERATURE);
        // The netlist can name a temperature. It counts unless the program is
        // to run at another one than usual.
        if known && !given && conditions != Conditions::default() {
            order.parameters.push(Assignment {
                name: TEMPERATURE.to_owned(),
                dims: Vec::new(),
                values: vec![Constant::Number(conditions.temperature - 273.15)],
                origin: own.origin.clone(),
            });
        }
        order
    }

    /// The parts of netlists in a design, with what was found besides.
    pub(super) fn circuit_parts(
        &self,
        design: &Design,
        host: &mut dyn Host,
        conditions: Conditions,
    ) -> Found<(Vec<OuterPart>, Vec<Diagnostic>)> {
        let mut result = Vec::new();
        let (mut errors, mut warnings) = (Vec::new(), Vec::new());
        let mut known: HashMap<String, Made> = HashMap::new();
        for (index, instance) in design.instances.iter().enumerate() {
            let Some(own) = self.circuits().get(&*instance.module.name) else { continue };
            let order = self.circuit_order(own, instance, conditions);
            let key = key(&order);
            if !known.contains_key(&key) {
                let Some(guest) = self.supplier(&own.name) else { continue };
                match guest.make(&order, host) {
                    Ok(made) => {
                        for own in &made.warnings {
                            if !warnings.contains(own) {
                                warnings.push(own.clone());
                            }
                        }
                        known.insert(key.clone(), made);
                    }
                    Err(found) => {
                        let place = instance.place;
                        let what = format!("`{}` cannot be made", instance.path);
                        errors.extend(found.into_iter().map(|error| {
                            if error.labels.is_empty() {
                                let error = error.at(&self.origin_of(place), "used here");
                                self.with_line(error)
                            } else {
                                error.at(&self.origin_of(place), what.clone())
                            }
                        }));
                        continue;
                    }
                }
            }
            let Some(made) = known.get(&key) else { continue };
            match self.joined(design, index, made) {
                Ok(nodes) => result.push(OuterPart {
                    instance: index,
                    component: made.component,
                    settings: made.settings.clone(),
                    devices: instance.system.get(SystemParameter::Multiplicity),
                    nodes,
                }),
                Err(error) => errors.push(error),
            }
        }
        if errors.is_empty() { Ok((result, warnings)) } else { Err(errors) }
    }

    /// The same for a program that stands alone.
    pub(super) fn with_circuits(
        &self,
        design: &Design,
        domains: &Domains,
        library: &mut Library,
        conditions: Conditions,
    ) -> Found<(Outside, Vec<Diagnostic>)> {
        if self.circuits().is_empty() {
            return Ok((Outside::default(), Vec::new()));
        }
        let kind = design.natures.discipline(ELECTRICAL).and_then(|id| domains.get(&id));
        let mut host = Alone { library, electrical: kind.map(|kind| kind.domain) };
        let (parts, warnings) = self.circuit_parts(design, &mut host, conditions)?;
        let mut outside = Outside { composed: !parts.is_empty(), parts, ..Outside::default() };
        let nets = outside.parts.iter().flat_map(|part| &part.nodes).map(|(_, net)| *net);
        let kinds = nets.filter_map(|net| Some((net, kind?.clone())));
        outside.kinds = kinds.collect();
        Ok((outside, warnings))
    }
}
