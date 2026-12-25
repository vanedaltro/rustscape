//! Diodes and transistors.
//!
//! Each file has the parameters and equations of one kind of device. The
//! equations are those of the models that SPICE2 and its successors made common,
//! written from the publications that each file names. Voltages, currents and
//! charges in them are those of an n-type device; `s` is -1 for the other type.

mod bipolar;
mod channel;
mod diode;
mod jfet;
mod mosfet;
mod sheet;

use std::collections::BTreeMap;

use rustscape_ir::{Action, BinaryOp, Diagnostic, Expr, NodeRef, Origin};

use crate::deck::{Assignment, Card, Element, Parsed, node_name, value};
use crate::elements::{Options, Part, Plan, Reader, Setting, Start, at_value};
use crate::evaluate::{binary, quantity};
use crate::expression::{Node, Tree, formula};
use crate::token::{Cursor, Kind};
use sheet::Sheet;

/// Which values a parameter may have.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Range {
    Any,
    Positive,
    NotNegative,
}

/// A parameter of a model.
#[derive(Debug)]
struct Parameter {
    /// Its name, then other names for it.
    names: &'static [&'static str],
    unit: &'static str,
    /// The value if the card has none. Without one, the equations ask whether it
    /// was given.
    default: Option<f64>,
    range: Range,
}

const fn any(names: &'static [&'static str], unit: &'static str, default: f64) -> Parameter {
    Parameter { names, unit, default: Some(default), range: Range::Any }
}

const fn positive(names: &'static [&'static str], unit: &'static str, default: f64) -> Parameter {
    Parameter { names, unit, default: Some(default), range: Range::Positive }
}

const fn size(names: &'static [&'static str], unit: &'static str, default: f64) -> Parameter {
    Parameter { names, unit, default: Some(default), range: Range::NotNegative }
}

/// A parameter that means something else if it is absent.
const fn optional(names: &'static [&'static str], unit: &'static str) -> Parameter {
    Parameter { names, unit, default: None, range: Range::Any }
}

/// Names in cards that need no warning, because they are read elsewhere or say
/// nothing about the device.
const SILENT: [&str; 2] = ["level", "tnom"];

/// The size of a device, relative to that of its model.
const AREA: Parameter = positive(&["area"], "1", 1.0);

/// The name of the parameter with the smallest conductance of a junction. No name
/// in a netlist has a blank.
pub(crate) const LEAST: &str = "junction gmin";

/// The names of the parameters that the cards of a type may have, with all of
/// their other names, and `level` and `tnom`.
pub(crate) fn card_names(kind: &str) -> impl Iterator<Item = &'static str> {
    let tables: &[&'static [Parameter]] = match kind {
        "d" => &[&diode::PARAMETERS, &diode::NOISE],
        "npn" | "pnp" => &[&bipolar::PARAMETERS],
        "njf" | "pjf" => &[&jfet::PARAMETERS],
        _ => &[&mosfet::COMMON, &mosfet::FIRST, &mosfet::SECOND, &mosfet::THIRD],
    };
    let names = tables.iter().copied().flatten().flat_map(|own| own.names).copied();
    names.chain(SILENT)
}

/// A device while its definition is made.
struct Device<'d, 'r, 'a> {
    reader: &'d mut Reader<'r, 'a>,
    sheet: Sheet<'r>,
    card: Card,
    options: Options,
    at: Origin,
    sets: Vec<Setting>,
    trees: BTreeMap<&'static str, Tree>,
    nodes: Vec<(&'static str, String)>,
    starts: Vec<Start>,
}

impl<'d, 'r, 'a> Device<'d, 'r, 'a> {
    /// Reads what all devices have after their nodes: the model, the area, flags
    /// and options. `known` are names of options besides the common ones, and
    /// `initial` the number of values that `ic` may have.
    fn begin(
        reader: &'d mut Reader<'r, 'a>,
        element: &Element,
        cursor: &mut Cursor,
        card: Card,
        (kind, known, initial): (&str, &[&str], usize),
    ) -> Parsed<(Self, Vec<Tree>)> {
        let dialect = reader.dialect();
        let mut options = Options { list: Vec::new() };
        let mut start = Vec::new();
        loop {
            cursor.skip();
            if cursor.peek().is_none() {
                break;
            }
            if cursor.at_assignment() && cursor.peek().is_some_and(|own| own.is("ic")) {
                cursor.next += 2;
                while at_value(cursor) && start.len() < initial {
                    start.push(value(cursor, dialect)?);
                    cursor.accept(Kind::Comma);
                }
            } else if cursor.at_assignment() {
                let origin = cursor.place();
                let name = cursor.take().map_or_else(String::new, |own| own.text.clone());
                cursor.next += 1;
                options.list.push(Assignment { name, value: value(cursor, dialect)?, origin });
            } else if cursor.accept_word("off") {
                // Only a hint for the search of other programs.
            } else if known.contains(&"area") && options.get("area").is_none() {
                let origin = cursor.place();
                let value = value(cursor, dialect)?;
                options.list.push(Assignment { name: "area".to_owned(), value, origin });
            } else {
                return Err(cursor.error("unexpected", "expected a name with `=`"));
            }
        }
        let mut allowed = vec!["m", "temp", "dtemp"];
        allowed.extend(known);
        options.only(&allowed, element)?;
        let at = element.origin();
        let sheet = Sheet::new(&reader.maker, kind, &at);
        let (sets, trees, nodes) = (Vec::new(), BTreeMap::new(), Vec::new());
        let starts = Vec::new();
        let mut device = Self { reader, sheet, card, options, at, sets, trees, nodes, starts };
        device.common()?;
        Ok((device, start))
    }

    /// The temperatures, the number of parallel devices and the smallest
    /// conductance.
    fn common(&mut self) -> Parsed<()> {
        let at = self.at.clone();
        let temperature = match (self.options.get("temp"), self.options.get("dtemp")) {
            (Some(own), _) => own,
            (None, Some(above)) => formula("temper + above", &[("above", &above)], &at)?,
            (None, None) => formula("temper", &[], &at)?,
        };
        let nominal = match self.card.get("tnom").or_else(|| self.card.get("t_measured")) {
            Some(own) => own.clone(),
            None => formula("tnom", &[], &at)?,
        };
        let count = self.options.get("m").unwrap_or_else(|| Tree::number(1.0, &at));
        let least = Tree::new(Node::Name(LEAST.to_owned()), at);
        self.set("temp", "1", &temperature)?;
        self.set("tnom", "1", &nominal)?;
        self.set("mult", "1", &count)?;
        self.set("gmin", "S", &least)?;
        self.require("mult", Range::Positive)?;
        let aid = self.sheet.c.start_aid();
        self.sheet.know("aid", aid, "1");
        self.sheet.defines(&[
            ("t", "temp + 273.15"),
            ("tn", "tnom + 273.15"),
            ("ratio", "t/tn"),
            ("rise", "temp - tnom"),
            ("vt", "thermal(t)"),
            // While a start is sought, junctions can conduct much more, so that
            // no node is left alone.
            ("aid", "0.01*aid"),
            ("gmin", "gmin + aid"),
            // Only once, however many devices the element stands for.
            ("least_g", "gmin/mult"),
        ])?;
        let zero = self.sheet.value("t", "1")?;
        let text = "a temperature must be above absolute zero";
        self.check(zero, Range::Positive, "1", text)
    }

    fn set(&mut self, name: &'static str, unit: &'static str, tree: &Tree) -> Parsed<()> {
        self.sheet.parameter(name, unit)?;
        self.sets.push((name, tree.clone(), unit));
        self.trees.insert(name, tree.clone());
        Ok(())
    }

    fn check(&mut self, value: Expr, range: Range, unit: &str, text: &str) -> Parsed<()> {
        let op = match range {
            Range::Any => return Ok(()),
            Range::Positive => BinaryOp::Greater,
            Range::NotNegative => BinaryOp::GreaterEqual,
        };
        let holds = binary(op, value, quantity(0.0, unit, &self.at), &self.at);
        self.sheet.c.assert(holds, text, Action::Error)
    }

    fn require(&mut self, name: &'static str, range: Range) -> Parsed<()> {
        let Some((_, _, unit)) = self.sets.iter().find(|(own, ..)| *own == name) else {
            return Ok(());
        };
        let unit = *unit;
        let value = self.sheet.value(name, unit)?;
        let than = if range == Range::Positive { "greater than" } else { "at least" };
        // The number of devices has another name inside, because `m` is a
        // parameter of diodes too.
        let shown = if name == "mult" { "m" } else { name };
        self.check(value, range, unit, &format!("`{shown}` must be {than} zero"))
    }

    /// Reads the parameters of the model card, and warns about all others.
    fn parameters(&mut self, tables: &[&'static [Parameter]]) -> Parsed<()> {
        let all = || tables.iter().copied().flatten();
        let known: Vec<&str> = all().flat_map(|own| own.names).copied().chain(SILENT).collect();
        self.reader.warn_unused(Some(&self.card), &known);
        for Parameter { names, unit, default, range } in all() {
            let found = self.card.parameters.iter().rev();
            let mut found = found.filter(|own| names.contains(&own.name.as_str()));
            let given = found.next().map(|own| own.value.clone());
            let tree = match (given, default) {
                (Some(own), _) => own,
                (None, Some(default)) => Tree::number(*default, &self.at),
                (None, None) => continue,
            };
            self.set(names[0], unit, &tree)?;
            self.require(names[0], *range)?;
        }
        Ok(())
    }

    /// Limits parameters that mean something else if they are absent. They are
    /// checked only if the card has them.
    fn limit(&mut self, names: &[&'static str], range: Range) -> Parsed<()> {
        names.iter().try_for_each(|name| self.require(name, range))
    }

    /// Reads a value of the element itself.
    fn option(&mut self, parameter: &Parameter) -> Parsed<()> {
        let name = parameter.names[0];
        let own = self.options.get(name);
        let own = own.unwrap_or_else(|| Tree::number(parameter.default.unwrap_or(0.0), &self.at));
        self.set(name, parameter.unit, &own)?;
        self.require(name, parameter.range)
    }

    /// Whether the card has this parameter, by any of its names.
    fn given(&self, parameter: &[&str]) -> bool {
        parameter.iter().any(|name| self.card.get(name).is_some())
    }

    /// Whether a parameter exists and is not zero, which decides about the
    /// equations.
    fn has(&mut self, name: &str) -> Parsed<bool> {
        let Some(tree) = self.trees.get(name).cloned() else { return Ok(false) };
        Ok(!self.reader.is_zero(&tree)?)
    }

    /// Adds a pin.
    fn pin(&mut self, name: &'static str, node: &str) -> Parsed<NodeRef> {
        self.nodes.push((name, node.to_owned()));
        self.sheet.c.node(name, self.reader.maker.electrical)
    }

    /// The node behind a resistance, or the pin itself without one. `text` is the
    /// resistance of one device.
    fn behind(
        &mut self,
        (pin, name): (NodeRef, &str),
        (resistance, text): (&str, &str),
    ) -> Parsed<NodeRef> {
        if !self.has(resistance)? {
            return Ok(pin);
        }
        let inner = self.sheet.c.node(name, self.reader.maker.electrical)?;
        let text = format!("({text})/mult");
        self.sheet.resistance(&format!("i_{name}"), (pin, inner), &text)?;
        Ok(inner)
    }

    /// Defines `name` as the current into a charge. The solver sees the charge as
    /// the voltage of a capacitor `size`, so that it knows what is small.
    /// Without a size, there is no charge.
    fn charging(&mut self, name: &str, charge: &str, size: &str) -> Parsed<()> {
        let text = if size.is_empty() {
            "0".to_owned()
        } else {
            format!("({size})*ddt(({charge})/({size}))")
        };
        self.sheet.define(name, &text)
    }

    /// The start of the voltage `variable` in a run that begins without an
    /// operating point: `own`, or what the nodes of the element have.
    fn start(&mut self, variable: &'static str, own: Option<Tree>, nodes: (usize, usize)) {
        self.starts.push(Start { variable, own, nodes: Some(nodes), guess: true });
    }

    fn finish(self) -> Parsed<Plan> {
        let Self { sheet, sets, nodes, starts, .. } = self;
        Ok(Plan {
            part: Part::Made(Box::new(sheet.c.finish()?)),
            nodes,
            sets,
            supplies: Vec::new(),
            starts,
            signal: None,
            switches: false,
        })
    }
}

impl Reader<'_, '_> {
    /// The number that `level` has in a card, which must be one of these.
    fn level(&mut self, card: &Card, known: &[u8]) -> Parsed<u8> {
        let Some(tree) = card.get("level") else { return Ok(1) };
        let level = self.fixed(tree)?;
        let found = known.iter().find(|own| f64::from(**own).to_bits() == level.to_bits());
        found.copied().ok_or_else(|| {
            let text = format!("the level {level} of the model `{}` is not supported", card.name);
            let known: Vec<String> = known.iter().map(ToString::to_string).collect();
            Diagnostic::error("unsupported", text)
                .at(tree.origin(), "here")
                .help(format!("levels that can be used: {}", known.join(", ")))
        })
    }

    /// The nodes of a device and its model. A device can have fewer nodes than
    /// the most if the name of a model comes earlier.
    fn device(
        &mut self,
        cursor: &mut Cursor,
        (least, most): (usize, usize),
        kinds: &[&str],
    ) -> Parsed<(Vec<String>, Card)> {
        let mut nodes = Vec::new();
        while nodes.len() < most {
            cursor.skip();
            let place = cursor.next;
            let model = cursor.peek().and_then(|own| self.card(&own.text, kinds));
            if nodes.len() >= least && model.is_some() {
                break;
            }
            let node = node_name(cursor.name("a node")?);
            cursor.skip();
            if nodes.len() >= least && (cursor.peek().is_none() || cursor.at_assignment()) {
                // The last name is that of the model, even if there is none.
                cursor.next = place;
                break;
            }
            nodes.push(node);
        }
        let card = self.needed_card(cursor, kinds)?;
        Ok((nodes, card))
    }
}
