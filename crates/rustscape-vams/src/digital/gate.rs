//! Gates of the language.

use rustscape_digital::{Binary, Bits, Op, Source, Strength, Unary};

use super::connect::{Link, STRONG};
use super::convert::Meeting;
use super::{Direction, Elaborator, Type};
use crate::report::{Outcome, Reported};
use crate::syntax::{Kind, Node};

/// The terminals of an instance.
pub(super) fn terminals(instance: Node<'_>) -> Vec<Option<Node<'_>>> {
    instance.all(Kind::Connection).map(|one| one.expressions().next()).collect()
}

impl<'t> Elaborator<'_, 't> {
    /// How many instances an array has, or nothing for a single one.
    pub(super) fn instance_count(
        &mut self,
        scope: usize,
        instance: Node<'t>,
    ) -> Outcome<Option<u32>> {
        let limits = self.instance_range(scope, instance)?;
        Ok(limits.map(|(first, last)| u32::try_from(first.abs_diff(last) + 1).unwrap_or(u32::MAX)))
    }

    /// Leaves one bit of an input on the stack: that of one instance of an
    /// array, or the only one.
    pub(super) fn input_bit(
        &mut self,
        scope: usize,
        node: Node<'t>,
        position: u32,
        count: Option<u32>,
    ) -> Outcome {
        let kind = match self.crossed_terminal(scope, node) {
            Some(bits) => {
                let width = super::emit::position(bits.len());
                let parts = bits.first().map_or_else(Vec::new, |bit| self.parts_of(*bit, width));
                self.out.reads.extend(&parts);
                self.load_parts(parts);
                Type::Bits { width, signed: false }
            }
            None => self.natural(scope, node)?,
        };
        if kind == Type::Real {
            let message = "a gate needs bits, not a real number";
            return Err(self.error(node.place(), "type-mismatch", message));
        }
        let width = kind.width();
        let offset = match count {
            Some(count) if width == count => position,
            _ if width == 1 => 0,
            Some(count) => {
                let message = format!("expected 1 or {count} bits, not {width}");
                return Err(self.error(node.place(), "wrong-size", message));
            }
            None => {
                let message = format!("a gate takes the lowest one of these {width} bits");
                self.warning(node.place(), "wrong-size", &message, "");
                0
            }
        };
        if width > 1 {
            self.push_number(i64::from(offset));
            self.op(Op::Index { signed: true, scale: 1, add: 0, count: None });
            self.op(Op::Extract(1));
        }
        Ok(())
    }

    /// The bit of a net that one instance drives.
    pub(super) fn output_bit(
        &mut self,
        scope: usize,
        node: Option<Node<'t>>,
        instance: Node<'t>,
        position: u32,
        count: Option<u32>,
    ) -> Outcome<u32> {
        let Some(node) = node else {
            let message = "the output is missing";
            return Err(self.error(instance.place(), "wrong-arguments", message));
        };
        let crossed = self.crossed_terminal(scope, node);
        let bits = if crossed.is_some() { crossed } else { self.net_bits(scope, node)? };
        let Some(bits) = bits else {
            let message = "the output needs a net";
            return Err(self.error(node.place(), "invalid-target", message));
        };
        self.only_bits(&bits, false, node.place())?;
        let wanted = count.unwrap_or(1);
        if bits.len() != wanted as usize {
            let message = format!("expected {wanted} bits for the output, not {}", bits.len());
            return Err(self.error(node.place(), "wrong-size", message));
        }
        bits.get(position as usize).copied().ok_or(Reported)
    }

    /// The bits behind the converters of a terminal at analog nets.
    fn crossed_terminal(&self, scope: usize, node: Node<'t>) -> Option<Vec<u32>> {
        self.mixed.as_ref()?.terminals.get(&(scope, node.place())).cloned()
    }

    /// Puts converters between a gate and analog nets.
    pub(super) fn cross_gate(
        &mut self,
        scope: usize,
        (node, instance): (Node<'t>, Node<'t>),
        definition: Option<Node<'t>>,
        links: &mut Vec<Link<'t>>,
    ) -> Outcome {
        let kind = node.leaves().next().map_or("", |leaf| leaf.raw());
        let terminals = terminals(instance);
        let ports = match definition {
            Some(own) => self.primitive_ports(own)?.into_iter().map(str::to_owned).collect(),
            None => port_names(kind, terminals.len()),
        };
        let outputs = match kind {
            "buf" | "not" if definition.is_none() => terminals.len().saturating_sub(1),
            _ => 1,
        };
        let name = instance.name().map_or_else(
            || format!("{kind}{}", instance.place().first),
            |name| name.text().to_owned(),
        );
        for (index, (terminal, port)) in terminals.iter().zip(ports).enumerate() {
            let Some(terminal) = *terminal else { continue };
            let Some(bits) = self.quietly(|own| own.net_bits(scope, terminal)).flatten() else {
                continue;
            };
            let direction = if index < outputs { Direction::Output } else { Direction::Input };
            let lower = format!("{}.{name}.{port}", self.scopes[scope].path);
            let meeting =
                Meeting { outer: scope, instance: name.clone(), port, lower: Some(lower) };
            self.cross_terminal(&meeting, terminal, &bits, direction, links)?;
        }
        Ok(())
    }

    /// Writes the drivers for an instance of a gate.
    pub(super) fn gate(&mut self, scope: usize, node: Node<'t>, instance: Node<'t>) -> Outcome {
        let name = node.leaves().next().map_or("", |leaf| leaf.raw());
        let refused = match name {
            "nmos" | "pmos" | "rnmos" | "rpmos" => Some("7.5"),
            "tran" | "rtran" | "tranif0" | "tranif1" | "rtranif0" | "rtranif1" => Some("7.6"),
            "cmos" | "rcmos" => Some("7.7"),
            _ => None,
        };
        if let Some(clause) = refused {
            let what = format!("the switch `{name}`");
            return Err(self.refuse(node.place(), &what, clause));
        }
        let count = self.instance_count(scope, instance)?;
        let terminals = terminals(instance);
        let (outputs, inputs) = match name {
            "pullup" | "pulldown" => (terminals.len(), 0),
            "buf" | "not" => (terminals.len().saturating_sub(1), 1),
            "bufif0" | "bufif1" | "notif0" | "notif1" => (1, 2),
            _ => (1, terminals.len().saturating_sub(1).max(1)),
        };
        if outputs == 0 || outputs + inputs != terminals.len() {
            let message = format!("`{name}` cannot have {} terminals", terminals.len());
            return Err(self.error(instance.place(), "wrong-arguments", message));
        }
        let switch = name.contains("if");
        let pull = name.starts_with("pull");
        let strength = match node.child(Kind::Strength) {
            // A single strength is enough for what drives only one value.
            Some(own)
                if pull
                    && own
                        .leaves()
                        .filter(|leaf| leaf.is_name() || leaf.raw().ends_with(['0', '1']))
                        .count()
                        == 1 =>
            {
                pull_strength(own)
            }
            Some(own) => self.strengths(Some(own))?,
            None if pull => (Strength::Pull, Strength::Pull),
            None => STRONG,
        };
        let delay = match node.child(Kind::Delay) {
            Some(own) if pull => {
                let message = format!("`{name}` has no delay");
                return Err(self.error(own.place(), "misplaced", message));
            }
            own => self.driver_delay(scope, own, if switch { 3 } else { 2 })?,
        };
        self.origin(instance.place());
        for position in 0..count.unwrap_or(1) {
            let given: Vec<Node<'t>> = terminals[outputs..].iter().copied().flatten().collect();
            if given.len() != inputs {
                let message = "an input is missing";
                return Err(self.error(instance.place(), "wrong-arguments", message));
            }
            let (entry, reads) = self.reads(|own| {
                own.code(|own| {
                    for (index, input) in given.iter().enumerate() {
                        own.input_bit(scope, *input, position, count)?;
                        if index > 0 && !switch {
                            own.op(Op::Binary(joining(name)));
                        }
                    }
                    own.last_step(name, given.len());
                    Ok(())
                })
            })?;
            for output in &terminals[..outputs] {
                let bit = self.output_bit(scope, *output, instance, position, count)?;
                let targets = self.driven_parts(&[bit]);
                let source = if switch {
                    let (active, inverted) = (name.ends_with('1'), name.starts_with("not"));
                    Source::Switch { entry, active, inverted }
                } else {
                    Source::Code(entry)
                };
                self.driver(source, reads.clone(), targets, strength, delay);
            }
        }
        Ok(())
    }

    fn last_step(&mut self, name: &str, inputs: usize) {
        match name {
            "pullup" | "pulldown" => self.push(Bits::from_u64(1, u64::from(name == "pullup"))),
            "not" | "nand" | "nor" | "xnor" => self.op(Op::Unary(Unary::Not)),
            // An input that is off gives an unknown value.
            "buf" | "and" | "or" if inputs == 1 => {
                self.op(Op::Copy);
                self.op(Op::Binary(Binary::And));
            }
            _ => {}
        }
    }
}

/// The names that the Verilog-AMS manual gives to the terminals of gates, or for
/// those with an enable, that rustscape does.
fn port_names(gate: &str, count: usize) -> Vec<String> {
    let numbered =
        |name: &'static str, last: usize| (1..=last).map(move |index| format!("{name}{index}"));
    let last = count.saturating_sub(1);
    match gate {
        "pullup" | "pulldown" => vec!["out".to_owned(); count],
        "buf" | "not" => numbered("out", last).chain(["in".to_owned()]).collect(),
        "bufif0" | "bufif1" | "notif0" | "notif1" => {
            ["out", "in", "enable"].map(str::to_owned).to_vec()
        }
        _ => ["out".to_owned()].into_iter().chain(numbered("in", last)).collect(),
    }
}

fn pull_strength(node: Node<'_>) -> super::connect::Strengths {
    let own = node.leaves().find_map(|leaf| {
        Some(match leaf.raw().strip_suffix(['0', '1'])? {
            "supply" => Strength::Supply,
            "strong" => Strength::Strong,
            "weak" => Strength::Weak,
            "pull" => Strength::Pull,
            _ => return None,
        })
    });
    let own = own.unwrap_or(Strength::Pull);
    (own, own)
}

fn joining(name: &str) -> Binary {
    match name {
        "and" | "nand" => Binary::And,
        "or" | "nor" => Binary::Or,
        _ => Binary::Xor,
    }
}
