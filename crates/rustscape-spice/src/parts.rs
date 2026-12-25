//! Devices of model cards as components, to use them without an element.
//!
//! Annex E of the manual of Verilog-AMS lets modules use a `.model` like a
//! module of its own, and gives names to the terminals and parameters that have
//! none in a netlist. A device is made as the only element of a subcircuit.

use std::collections::BTreeMap;

use rustscape_ir::{Diagnostic, DomainId, Library, Origin};

use crate::deck::{Assignment, Card, Element, Parsed, Scope};
use crate::expression::Tree;
use crate::text::Statement;
use crate::token::tokenize;
use crate::{Interface, Netlist, Options, Subcircuit, semiconductors, translate};

/// How a device is written as an element.
struct Device {
    /// The types of the model cards.
    kinds: &'static [&'static str],
    letter: char,
    pins: &'static [&'static str],
    /// How many of the pins may be left out at the end.
    optional: usize,
    /// Parameters of the element with their defaults, if they have one.
    parameters: &'static [(&'static str, Option<f64>)],
}

const AREA: &[(&str, Option<f64>)] = &[("area", Some(1.0))];

const DEVICES: [Device; 8] = [
    Device { kinds: &["d"], letter: 'd', pins: &["a", "c"], optional: 0, parameters: AREA },
    Device {
        kinds: &["npn", "pnp"],
        letter: 'q',
        pins: &["c", "b", "e", "s"],
        optional: 1,
        parameters: AREA,
    },
    Device {
        kinds: &["njf", "pjf"],
        letter: 'j',
        pins: &["d", "g", "s"],
        optional: 0,
        parameters: AREA,
    },
    Device {
        kinds: &["nmos", "pmos"],
        letter: 'm',
        pins: &["d", "g", "s", "b"],
        optional: 0,
        parameters: &[
            ("w", Some(1e-4)),
            ("l", Some(1e-4)),
            ("ad", Some(0.0)),
            ("as", Some(0.0)),
            ("pd", Some(0.0)),
            ("ps", Some(0.0)),
            ("nrd", Some(0.0)),
            ("nrs", Some(0.0)),
        ],
    },
    Device {
        kinds: &["r", "res"],
        letter: 'r',
        pins: &["p", "n"],
        optional: 0,
        parameters: &[("r", None), ("l", None), ("w", None)],
    },
    Device {
        kinds: &["c", "cap"],
        letter: 'c',
        pins: &["p", "n"],
        optional: 0,
        parameters: &[("c", None), ("l", None), ("w", None)],
    },
    Device {
        kinds: &["l", "ind"],
        letter: 'l',
        pins: &["p", "n"],
        optional: 0,
        parameters: &[("l", None)],
    },
    Device {
        kinds: &["sw", "vswitch"],
        letter: 's',
        pins: &["p", "n", "ps", "ns"],
        optional: 0,
        parameters: &[],
    },
];

/// The devices that can be used without a model card: all of its parameters
/// belong to the device. The types are those for `type` 1 and -1.
const PRIMITIVES: [(&str, [&str; 2]); 4] = [
    ("diode", ["d", "d"]),
    ("bjt", ["npn", "pnp"]),
    ("mosfet", ["nmos", "pmos"]),
    ("jfet", ["njf", "pjf"]),
];

/// The parameter with the temperature.
const TEMPERATURE: &str = "temper";

fn device(kind: &str) -> Option<&'static Device> {
    DEVICES.iter().find(|own| own.kinds.contains(&kind))
}

fn unknown(what: &str, name: &str) -> Vec<Diagnostic> {
    vec![Diagnostic::error("unknown-name", format!("there is no {what} `{name}`"))]
}

/// The devices `diode`, `bjt`, `mosfet` and `jfet`, whose parameters are those
/// of an element and of its model card. For the last three, `type` is 1 for an
/// n-type device and -1 for the other one. Defaults of the card are not told:
/// what is not given means the same as in a card.
#[must_use]
pub fn primitives() -> Vec<Interface> {
    let origin = Origin::caller();
    let interface = |(name, kinds): &(&str, [&str; 2])| {
        let own = device(kinds[0])?;
        let mut parameters: Vec<(String, Option<f64>)> =
            own.parameters.iter().map(|(name, value)| ((*name).to_owned(), *value)).collect();
        if kinds[0] != kinds[1] {
            parameters.push(("type".to_owned(), Some(1.0)));
        }
        for name in semiconductors::card_names(kinds[0]) {
            if !parameters.iter().any(|(other, _)| other == name) {
                parameters.push((name.to_owned(), None));
            }
        }
        parameters.push((TEMPERATURE.to_owned(), Some(27.0)));
        Some(Interface {
            name: (*name).to_owned(),
            ident: (*name).to_owned(),
            pins: own.pins.iter().map(|pin| (*pin).to_owned()).collect(),
            parameters,
            origin: origin.clone(),
        })
    };
    PRIMITIVES.iter().filter_map(interface).collect()
}

/// Makes one of the [`primitives`] as a component. `values` has the parameters
/// that are given, and `open` the pins that nothing is connected to; a substrate
/// among them is at node 0.
///
/// # Errors
///
/// Fails if there is no such device, or with all mistakes in the values.
pub fn primitive(
    library: &mut Library,
    electrical: DomainId,
    name: &str,
    values: &BTreeMap<String, f64>,
    open: &[String],
) -> Result<Subcircuit, Vec<Diagnostic>> {
    let found = PRIMITIVES.iter().find(|(own, _)| own.eq_ignore_ascii_case(name));
    let Some((name, kinds)) = found else { return Err(unknown("device", name)) };
    let Some(own) = device(kinds[0]) else { return Err(unknown("device", name)) };
    let polarity = values.get("type").copied().unwrap_or(1.0);
    let kind = match polarity {
        value if value.to_bits() == 1.0_f64.to_bits() => kinds[0],
        value if value.to_bits() == (-1.0_f64).to_bits() => kinds[1],
        value => {
            let text = format!("the `type` of `{name}` must be 1 or -1, and is {value}");
            return Err(vec![Diagnostic::error("invalid-value", text)]);
        }
    };
    // The card has the name of the device, which messages show.
    let mut netlist = Netlist::parse(name, "", &Options::default())?;
    let origin = netlist.deck.scopes[0].origin.clone();
    let element = |name: &str| own.parameters.iter().any(|(own, _)| *own == name);
    let card = values
        .iter()
        .filter(|(name, _)| !element(name) && !matches!(name.as_str(), "type" | TEMPERATURE));
    let parameters = card.map(|(name, value)| Assignment {
        name: name.clone(),
        value: Tree::number(*value, &origin),
        origin: origin.clone(),
    });
    let card = Card {
        name: (*name).to_owned(),
        kind: kind.to_owned(),
        parameters: parameters.collect(),
        origin: origin.clone(),
    };
    netlist.deck.scopes[0].models.insert((*name).to_owned(), card);
    let own = values.iter().filter(|(name, _)| element(name) || *name == TEMPERATURE);
    let own = own.map(|(name, value)| (name.clone(), *value)).collect();
    let made = netlist.device(library, electrical, name, &own, open);
    made.map_err(|mut list| {
        // There is no text that a place could be in.
        for own in &mut list {
            own.labels.clear();
        }
        list
    })
}

impl Netlist {
    /// What the devices of the models outside of subcircuits need from whoever
    /// uses them, in alphabetical order. The names of pins and parameters are
    /// those of Annex E of the manual of Verilog-AMS. Models without one, such as
    /// that of a switch with a controlling current, are left out.
    #[must_use]
    pub fn models(&self) -> Vec<Interface> {
        let mut idents = translate::names();
        let temperature = self.interface_temperature();
        let circuit = &self.deck.scopes[0];
        let interface = |card: &Card| {
            let own = device(&card.kind)?;
            let mut parameters: Vec<(String, Option<f64>)> =
                own.parameters.iter().map(|(name, value)| ((*name).to_owned(), *value)).collect();
            parameters.push((TEMPERATURE.to_owned(), temperature));
            Some(Interface {
                name: card.name.clone(),
                ident: idents.make(&card.name),
                pins: own.pins.iter().map(|pin| (*pin).to_owned()).collect(),
                parameters,
                origin: card.origin.clone(),
            })
        };
        circuit.models.values().filter_map(interface).collect()
    }

    /// Makes the device of a model as a component, as
    /// [`subcircuit`](Self::subcircuit) does with a subcircuit. `values` has only
    /// parameters that are given, and `open` the pins that nothing is connected
    /// to; a substrate among them is at node 0.
    ///
    /// # Errors
    ///
    /// Fails if there is no such model, or with all mistakes in it.
    pub fn device(
        &self,
        library: &mut Library,
        electrical: DomainId,
        name: &str,
        values: &BTreeMap<String, f64>,
        open: &[String],
    ) -> Result<Subcircuit, Vec<Diagnostic>> {
        let name = name.to_ascii_lowercase();
        let card = self.deck.scopes[0].models.get(&name);
        let Some((card, own)) = card.and_then(|card| Some((card, device(&card.kind)?))) else {
            return Err(unknown("model", &name));
        };
        let least = own.pins.len() - own.optional;
        let used = own.pins.iter().enumerate();
        let used = used.filter(|(at, pin)| *at < least || !open.iter().any(|own| own == *pin));
        let pins: Vec<&str> = used.map(|(_, pin)| *pin).collect();
        let given = |name: &str| values.contains_key(name);
        let formals: Vec<&str> =
            own.parameters.iter().map(|(name, _)| *name).filter(|name| given(name)).collect();
        let mut netlist = self.clone();
        let scope = scope(card, own.letter, &pins, &formals);
        let mut key = name.clone();
        while netlist.deck.scopes[0].inner.contains_key(&key) {
            key.push(' ');
        }
        let index = netlist.deck.scopes.len();
        let scope = scope.map_err(|error| vec![error])?;
        netlist.deck.scopes.push(scope);
        netlist.deck.scopes[0].inner.insert(key.clone(), index);
        netlist.subcircuit(library, electrical, &key, values)
    }
}

/// A subcircuit with one element.
fn scope(card: &Card, letter: char, pins: &[&str], formals: &[&str]) -> Parsed<Scope> {
    use std::fmt::Write as _;
    let at = &card.origin;
    let mut text = format!("{letter}1 {} {}", pins.join(" "), card.name);
    for name in formals {
        let _ = write!(text, " {name}={{{name}}}");
    }
    let statement = Statement::standing_for(at, &text);
    let tokens = tokenize(&statement);
    crate::token::check_closed(&statement, &tokens)?;
    let mut scope = Scope::new(&card.name, at.clone(), Some(0));
    scope.pins = pins.iter().map(|pin| ((*pin).to_owned(), at.clone())).collect();
    let formal = |name: &&str| Assignment {
        name: (*name).to_owned(),
        value: Tree::number(1.0, at),
        origin: at.clone(),
    };
    scope.formals = formals.iter().map(formal).collect();
    let name = format!("{letter}1");
    scope.elements.push(Element { name, statement: statement.into(), tokens: tokens.into() });
    Ok(scope)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::electrical;

    #[test]
    fn models_have_the_names_of_annex_e() {
        let text = "models\n.model Q2N1 NPN BF=80\n.model m1 nmos level=1\n.model s1 csw it=1\n";
        let netlist = Netlist::parse("m.cir", text, &Options::default()).unwrap();
        let all = netlist.models();
        let names: Vec<&str> = all.iter().map(|own| own.name.as_str()).collect();
        assert_eq!(names, ["m1", "q2n1"]);
        assert_eq!(all[0].pins, ["d", "g", "s", "b"]);
        assert_eq!(all[0].parameters[0].0, "w");
        assert_eq!(all[1].pins, ["c", "b", "e", "s"]);
        assert_eq!(all[1].parameters[0].0, "area");
    }

    #[test]
    fn an_open_substrate_is_no_pin() {
        let text = "models\n.model q npn cjs=1p\n";
        let netlist = Netlist::parse("m.cir", text, &Options::default()).unwrap();
        let mut library = Library::new();
        let domain = electrical(&mut library);
        let mut pins = |open: &[String]| {
            let values = BTreeMap::from([("area".to_owned(), 2.0)]);
            let made = netlist.device(&mut library, domain, "Q", &values, open).unwrap();
            let component = library.component(made.component);
            assert!(component.parameters.iter().any(|own| own.name == "area"));
            let names = component.nodes.iter().map(|node| node.name.clone());
            names.take_while(|name| name != "gnd").collect::<Vec<_>>()
        };
        assert_eq!(pins(&[])[..4], ["c", "b", "e", "s"]);
        assert!(!pins(&["s".to_owned()]).contains(&"s".to_owned()));
    }

    #[test]
    fn every_primitive_can_be_made() {
        let mut library = Library::new();
        let domain = electrical(&mut library);
        for own in primitives() {
            for polarity in [1.0, -1.0] {
                let mut values = BTreeMap::from([("rs".to_owned(), 2.0)]);
                if own.parameters.iter().any(|(name, _)| name == "type") {
                    values.insert("type".to_owned(), polarity);
                }
                if own.name == "bjt" {
                    values.remove("rs");
                }
                let made = primitive(&mut library, domain, &own.name, &values, &[]);
                assert!(made.is_ok_and(|made| made.warnings.is_empty()), "{}", own.name);
            }
        }
        let wrong = BTreeMap::from([("type".to_owned(), 0.5)]);
        let error = primitive(&mut library, domain, "bjt", &wrong, &[]).unwrap_err();
        assert_eq!(error[0].code.as_deref(), Some("invalid-value"));
        // Messages name what the program wrote, and no place that nobody has.
        let wrong = BTreeMap::from([("level".to_owned(), 54.0)]);
        let error = primitive(&mut library, domain, "MOSFET", &wrong, &[]).unwrap_err();
        assert!(error[0].message.contains("`mosfet`"), "{}", error[0]);
        assert!(error[0].labels.is_empty(), "{}", error[0]);
    }
}
