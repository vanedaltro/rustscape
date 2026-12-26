//! Mechanisms as parts of models in other languages.

use rustscape_ir::{
    Component, Constant, ConstantKind, Diagnostic, DomainId, ForeignParameter, ForeignPort, Guest,
    Host, Interface, Made, NodeRef, Order,
};

use crate::equations::Domains;
use crate::joint::Motion;
use crate::mechanism::{JointId, Mechanism, invalid};

/// The domains that ports have, with the names that the built-in library gives
/// them.
const ROTATIONAL: &str = "foundation.mechanical.rotational.rotational";
const TRANSLATIONAL: &str = "foundation.mechanical.translational.translational";

/// Mechanisms that models can use as components.
///
/// A mechanism has the nodes of its ports, and for each joint with one motion a
/// parameter for its position at the start: `elbow_start` in rad or m.
#[derive(Debug, Clone, Default)]
pub struct Mechanisms {
    list: Vec<Mechanism>,
}

impl Mechanisms {
    /// No mechanisms.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Adds a mechanism.
    #[must_use]
    pub fn with(mut self, mechanism: Mechanism) -> Self {
        self.list.push(mechanism);
        self
    }

    fn find(&self, name: &str) -> Option<&Mechanism> {
        self.list.iter().find(|own| own.name == name)
    }
}

/// The parameters of a mechanism, with their joints.
fn starts(own: &Mechanism) -> Vec<(JointId, ForeignParameter)> {
    let mut found = Vec::new();
    for (index, connection) in own.joints.iter().enumerate() {
        let unit = match connection.joint.kind.motions()[..] {
            [Motion::Turn(_)] => "rad",
            [motion] if motion.shifts() => "m",
            _ => continue,
        };
        let value = connection.joint.position.as_ref().and_then(|list| list.first().copied());
        found.push((
            JointId(index),
            ForeignParameter {
                name: format!("{}_start", connection.name),
                kind: ConstantKind::Number,
                dims: Vec::new(),
                unit: rustscape_ir::Library::new().units.parse(unit).ok(),
                values: vec![Constant::Number(value.unwrap_or(0.0))],
                origin: connection.origin.clone(),
            },
        ));
    }
    found
}

fn interface(own: &Mechanism) -> Interface {
    let ports = own.ports.iter().map(|port| ForeignPort {
        name: port.name.clone(),
        width: None,
        origin: port.origin.clone(),
    });
    Interface {
        name: own.name.clone(),
        ports: ports.collect(),
        parameters: starts(own).into_iter().map(|(_, parameter)| parameter).collect(),
        origin: own.origin.clone(),
    }
}

fn domain(host: &mut dyn Host, name: &str) -> Result<DomainId, Vec<Diagnostic>> {
    host.domain(name)?.ok_or_else(|| {
        let text = format!("a mechanism needs the domain `{name}`");
        vec![Diagnostic::error("unknown-name", text)]
    })
}

type Built = (Component, Vec<NodeRef>, Vec<Diagnostic>);

fn component(own: &Mechanism, host: &mut dyn Host) -> Result<Built, Vec<Diagnostic>> {
    let assembled = own.assemble()?;
    let domains = Domains {
        rotational: domain(host, ROTATIONAL)?,
        translational: domain(host, TRANSLATIONAL)?,
    };
    let built = assembled.with_nodes(host.library(), domains).map_err(|error| vec![error])?;
    let (mut component, nodes) = built;
    // The host shows them, and would find them a second time in the component.
    let warnings = std::mem::take(&mut component.warnings);
    Ok((component, nodes, warnings))
}

impl Guest for Mechanisms {
    fn interfaces(&self) -> Result<Vec<Interface>, Vec<Diagnostic>> {
        let earlier = |k: usize| self.list[..k].iter().find(|own| own.name == self.list[k].name);
        let twice = (0..self.list.len()).filter_map(|k| earlier(k).map(|first| (k, first)));
        let twice: Vec<_> = twice
            .map(|(k, first)| {
                let text = format!("there are two mechanisms with the name `{}`", first.name);
                Diagnostic::error("duplicate-name", text)
                    .at(&self.list[k].origin, "this is the second")
                    .at(&first.origin, "this is the first")
            })
            .collect();
        if !twice.is_empty() {
            return Err(twice);
        }
        Ok(self.list.iter().map(interface).collect())
    }

    fn make(&self, order: &Order, host: &mut dyn Host) -> Result<Made, Vec<Diagnostic>> {
        let own = self.find(&order.name).ok_or_else(|| {
            let text = format!("there is no mechanism `{}`", order.name);
            vec![Diagnostic::error("unknown-name", text)]
        })?;
        let mut own = own.clone();
        if let Some((name, _)) = order.overrides.first() {
            let text = format!("`{name}` of a mechanism cannot be set from outside");
            return Err(vec![invalid(&text, &own.origin)]);
        }
        for (joint, parameter) in starts(&own) {
            let given = order.parameters.iter().find(|given| given.name == parameter.name);
            if let Some(Constant::Number(value)) = given.and_then(|given| given.values.first())
                && let Some(joint) = own.joint_mut(joint)
            {
                joint.position = Some(vec![*value]);
            }
        }
        let (component, nodes, warnings) = component(&own, host)?;
        let nodes = nodes.into_iter().map(|node| vec![node]).collect();
        let component = host.library().add(component);
        let interface = interface(&own);
        Ok(Made { component, nodes, interface, settings: Vec::new(), warnings })
    }

    fn check(&self, host: &mut dyn Host) -> Vec<Diagnostic> {
        let messages =
            |own| component(own, host).map_or_else(|errors| errors, |(_, _, notes)| notes);
        self.list.iter().flat_map(messages).collect()
    }

    fn with_line(&self, message: Diagnostic) -> Diagnostic {
        message
    }
}
