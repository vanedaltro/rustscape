//! What modules look like for other languages.

use std::collections::{BTreeSet, HashMap};

use rustscape_ir::{Constant, ConstantKind, ForeignParameter, ForeignPort, Interface};
use rustscape_units::{Registry, Unit};

use super::module::{Module, Parameter};
use super::structure::{Request, build};
use super::system::SystemValues;
use super::value::{Type, Value};
use super::{Program, with_stack};
use crate::syntax::{Kind, Leaf, Node, SyntaxTree};

/// Words for units that the standard files use, and what they are elsewhere.
const WORDS: [(&str, &str); 6] =
    [("rads", "rad"), ("coul", "C"), ("turn", "1"), ("turns", "1"), ("Ohms", "Ohm"), ("mho", "S")];

/// Reads a unit in the way in which programs write it.
pub(crate) fn unit(units: &Registry, text: &str) -> Option<Unit> {
    if text.trim().is_empty() {
        return None;
    }
    let mut result = String::new();
    for part in text.split_inclusive(|c: char| !c.is_alphanumeric()) {
        let word = part.trim_end_matches(|c: char| !c.is_alphanumeric());
        let known = WORDS.iter().find(|(other, _)| *other == word);
        result += known.map_or(word, |(_, word)| word);
        result += &part[word.len()..];
    }
    units.parse(result.trim()).ok()
}

pub(crate) fn constant(value: &Value) -> Constant {
    match value {
        Value::Integer(value) => Constant::Number(f64::from(*value)),
        Value::Real(value) => Constant::Number(*value),
        Value::String(text) => Constant::Text(text.clone()),
    }
}

/// What a module looks like with the values that it has.
pub(crate) fn interface(tree: &SyntaxTree, units: &Registry, module: &Module) -> Interface {
    let origin = |place| tree.sources().origin(tree.span(place));
    let port = |port: &super::Port| ForeignPort {
        name: port.name.to_string(),
        width: port.bus.then_some(port.nodes.len()),
        origin: origin(port.place),
    };
    let parameter = |parameter: &Parameter| ForeignParameter {
        name: parameter.name.to_string(),
        kind: match parameter.ty {
            Type::Integer => ConstantKind::Whole,
            Type::Real => ConstantKind::Number,
            Type::String => ConstantKind::Text,
        },
        dims: parameter.dimensions.iter().map(|range| range.len()).collect(),
        unit: parameter.units.as_ref().and_then(|text| unit(units, text)),
        values: parameter.values.iter().map(constant).collect(),
        origin: origin(parameter.place),
    };
    // What a generate block declares belongs to it alone.
    let own = |parameter: &&Parameter| !parameter.local && !parameter.name.contains('.');
    Interface {
        name: module.name.to_string(),
        ports: module.ports.iter().map(port).collect(),
        parameters: module.parameters.iter().filter(own).map(parameter).collect(),
        origin: origin(module.place),
    }
}

impl Program {
    /// All modules with the default values of their parameters. Mistakes are
    /// not reported: they are when a module is used or checked.
    pub(crate) fn interfaces(&self) -> Vec<Interface> {
        with_stack(|| {
            let units = Registry::standard();
            let session = self.session();
            let modules = session.library.modules.iter();
            let modules =
                modules.filter(|node| !node.has("connectmodule") && node.name().is_some());
            let described = modules.map(|node| {
                let request = Request {
                    node: *node,
                    path: node.name().map_or("", Leaf::text).to_owned(),
                    given: Vec::new(),
                    connected: None,
                    system: SystemValues::default(),
                    instantiated: false,
                    above: std::rc::Rc::default(),
                };
                interface(&self.tree, &units, &build(&session, &request).module)
            });
            described.collect()
        })
    }

    /// The names of modules that the program uses but does not have: those
    /// that a module needs, or all of them.
    pub(crate) fn missing(&self, top: Option<&str>) -> BTreeSet<String> {
        let mut known: HashMap<&str, Vec<Node<'_>>> = HashMap::new();
        for node in self.tree.root().nodes() {
            if self.parts.has(&self.tree, node) {
                continue;
            }
            if matches!(node.kind(), Kind::Module | Kind::Paramset | Kind::Primitive)
                && let Some(name) = node.name()
            {
                known.entry(name.text()).or_default().push(node);
            }
        }
        let mut waiting: Vec<&str> = match top {
            Some(top) => vec![top],
            None => known.keys().copied().collect(),
        };
        let mut seen: BTreeSet<&str> = waiting.iter().copied().collect();
        let mut missing = BTreeSet::new();
        while let Some(name) = waiting.pop() {
            let Some(definitions) = known.get(name) else {
                if !self.parts.provides(name) {
                    missing.insert(name.to_owned());
                }
                continue;
            };
            let mut nodes = definitions.clone();
            while let Some(node) = nodes.pop() {
                let used = match node.kind() {
                    Kind::Instantiation => node.name(),
                    Kind::Paramset => node.leaves().filter(|leaf| leaf.is_name()).nth(1),
                    _ => None,
                };
                waiting.extend(used.map(Leaf::text).filter(|name| seen.insert(name)));
                nodes.extend(node.nodes());
            }
        }
        if let Some(top) = top {
            missing.remove(top);
        }
        missing
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_the_units_of_the_standard_files() {
        let units = Registry::standard();
        let same = |text: &str, other: &str| {
            let found = unit(&units, text).unwrap_or_else(|| panic!("{text}"));
            assert!(found.is_commensurate(&units.parse(other).unwrap()), "{text}");
        };
        same("rads/s^2", "rad/s^2");
        same("A*turn", "A");
        same("coul", "C");
        same("N*m", "N*m");
        assert_eq!(unit(&units, ""), None);
        assert_eq!(unit(&units, "nonsense"), None);
    }
}
