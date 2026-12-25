//! Primitives of the program and their tables.

use rustscape_digital::{Bit, Entry, Op, Row, Source, Table};

use super::Elaborator;
use super::connect::STRONG;
use super::gate::terminals;
use super::literal::literal;
use super::select::plain;
use crate::report::Outcome;
use crate::syntax::{Kind, Leaf, Node};

/// The most inputs of a primitive.
const MOST_INPUTS: usize = 64;

const ZERO: u8 = 1;
const ONE: u8 = 2;
const UNKNOWN: u8 = 4;

/// The levels that a sign stands for.
fn levels(sign: char) -> Option<u8> {
    Some(match sign.to_ascii_lowercase() {
        '0' => ZERO,
        '1' => ONE,
        'x' => UNKNOWN,
        '?' => ZERO | ONE | UNKNOWN,
        'b' => ZERO | ONE,
        _ => return None,
    })
}

/// All changes from one set of levels to another.
fn changes(before: u8, after: u8) -> u16 {
    let mut result = 0;
    for from in 0..3 {
        for to in 0..3 {
            if from != to && before >> from & 1 == 1 && after >> to & 1 == 1 {
                result |= 1 << (3 * from + to);
            }
        }
    }
    result
}

/// The changes that a sign stands for.
fn edges(sign: char) -> Option<u16> {
    let any = ZERO | ONE | UNKNOWN;
    Some(match sign.to_ascii_lowercase() {
        'r' => changes(ZERO, ONE),
        'f' => changes(ONE, ZERO),
        'p' => changes(ZERO, ONE | UNKNOWN) | changes(UNKNOWN, ONE),
        'n' => changes(ONE, ZERO | UNKNOWN) | changes(UNKNOWN, ZERO),
        '*' => changes(any, any),
        _ => return None,
    })
}

/// Reads the inputs of a row.
fn entries(signs: &str) -> Option<Vec<Entry>> {
    let mut result = Vec::new();
    let mut signs = signs.chars();
    while let Some(sign) = signs.next() {
        if sign == '(' {
            let (before, after) = (levels(signs.next()?)?, levels(signs.next()?)?);
            result.push(Entry::Edge(changes(before, after)));
            if signs.next()? != ')' {
                return None;
            }
        } else if let Some(level) = levels(sign) {
            result.push(Entry::Level(level));
        } else {
            result.push(Entry::Edge(edges(sign)?));
        }
    }
    Some(result)
}

impl<'t> Elaborator<'_, 't> {
    /// The names of the ports, the output first.
    pub(super) fn primitive_ports(&self, node: Node<'t>) -> Outcome<Vec<&'t str>> {
        let mut ports: Vec<&'t str> = Vec::new();
        let mut directions = std::collections::HashMap::new();
        let mut listed = node.child(Kind::Port).is_none();
        for part in node.nodes() {
            match part.kind() {
                Kind::Port => ports.extend(part.name().map(Leaf::text)),
                Kind::PortDeclaration => {
                    for name in part.all(Kind::Declarator).filter_map(Node::name) {
                        directions.insert(name.text(), part.has("output"));
                        if listed {
                            ports.push(name.text());
                        }
                    }
                }
                Kind::Table => listed = false,
                _ => {}
            }
        }
        let fits = ports.iter().enumerate().all(|(index, port)| {
            directions.get(port).is_some_and(|output| *output == (index == 0))
        });
        if !fits || !(2..=MOST_INPUTS + 1).contains(&ports.len()) || directions.len() != ports.len()
        {
            let message = format!(
                "a primitive has one output, which comes first, and up to {MOST_INPUTS} inputs"
            );
            return Err(self.error(node.place(), "wrong-arguments", message));
        }
        Ok(ports)
    }

    /// The table of a primitive.
    pub(super) fn table(&self, node: Node<'t>) -> Outcome<Table> {
        let ports = self.primitive_ports(node)?;
        let table = node
            .child(Kind::Table)
            .ok_or_else(|| self.error(node.place(), "unexpected", "the primitive has no table"))?;
        let register = node.nodes().any(|part| {
            matches!(part.kind(), Kind::VariableDeclaration | Kind::PortDeclaration)
                && part.has("reg")
        });
        let state = if register { Some(self.first_state(node)?) } else { None };
        let mut rows = Vec::new();
        let mut signs = String::new();
        let mut first = None;
        for leaf in table.leaves() {
            match leaf.raw() {
                "table" | "endtable" => {}
                ";" => {
                    let row = Self::row(&signs, ports.len() - 1, register);
                    rows.push(row.ok_or_else(|| {
                        let place = first.map_or(table.place(), Leaf::place);
                        let message = "the row does not fit the primitive";
                        let help = if register {
                            "write a sign for each input, `:`, the state, `:`, and 0, 1, x or -"
                        } else {
                            "write a sign for each input, `:`, and 0, 1 or x"
                        };
                        self.error_help(place, "invalid-format", message, help)
                    })?);
                    signs.clear();
                    first = None;
                }
                sign => {
                    first = first.or(Some(leaf));
                    signs += sign;
                }
            }
        }
        if rows.is_empty() || !signs.is_empty() {
            let message = "the table has no complete row";
            return Err(self.error(table.place(), "unexpected", message));
        }
        Ok(Table { inputs: super::emit::position(ports.len() - 1), state, rows })
    }

    fn row(signs: &str, inputs: usize, register: bool) -> Option<Row> {
        let parts: Vec<&str> = signs.split(':').collect();
        let (own, state, output) = match (&parts[..], register) {
            ([own, output], false) => (own, ZERO | ONE | UNKNOWN, output),
            ([own, state, output], true) => {
                let mut state = state.chars();
                let level = levels(state.next()?)?;
                (own, state.next().is_none().then_some(level)?, output)
            }
            _ => return None,
        };
        let own = entries(own)?;
        let edges = own.iter().filter(|entry| matches!(entry, Entry::Edge(_))).count();
        if own.len() != inputs || edges > usize::from(register) {
            return None;
        }
        let output = match *output {
            "0" => Some(Bit::Zero),
            "1" => Some(Bit::One),
            "x" | "X" => Some(Bit::X),
            "-" if register => None,
            _ => return None,
        };
        Some(Row { inputs: own, state, output })
    }

    /// The value from `initial` in a primitive.
    fn first_state(&self, node: Node<'t>) -> Outcome<Bit> {
        // `initial q = 0;` or `output reg q = 0`
        let mut declared =
            node.all(Kind::PortDeclaration).flat_map(|own| own.all(Kind::Declarator));
        let declared = declared.find_map(|own| own.expressions().next());
        let (initial, value) = match (node.child(Kind::Initial), declared) {
            (Some(initial), _) => {
                let assignment = initial.child(Kind::Assignment);
                (initial, assignment.and_then(|own| own.expressions().nth(1)))
            }
            (None, Some(value)) => (value, Some(value)),
            (None, None) => return Ok(Bit::X),
        };
        let value = value.map(plain);
        let value = value.filter(|value| value.kind() == Kind::Number);
        let bits = value.and_then(|value| literal(value).ok()).map(|own| own.value);
        match bits {
            Some(rustscape_digital::Value::Bits(bits)) if bits.get(0) != Bit::Z => Ok(bits.get(0)),
            _ => {
                let message = "the first state must be 0, 1 or x";
                Err(self.error(initial.place(), "invalid-value", message))
            }
        }
    }

    /// Writes the drivers for an instance.
    pub(super) fn primitive(
        &mut self,
        scope: usize,
        node: Node<'t>,
        instance: Node<'t>,
        definition: Node<'t>,
    ) -> Outcome {
        let table = if let Some(table) = self.tables.get(&definition.place()) {
            *table
        } else {
            let own = self.table(definition)?;
            self.out.program.tables.push(own);
            let number = super::emit::position(self.out.program.tables.len() - 1);
            self.tables.insert(definition.place(), number);
            number
        };
        let inputs = self.out.program.tables[table as usize].inputs;
        let terminals = terminals(instance);
        self.check_count(instance, terminals.len(), inputs as usize + 1)?;
        let count = self.instance_count(scope, instance)?;
        let strength =
            node.child(Kind::Strength).map_or(Ok(STRONG), |own| self.strengths(Some(own)))?;
        let delay = node.child(Kind::Delay).or(node.child(Kind::ParameterValues));
        let delay = self.driver_delay(scope, delay, 2)?;
        self.origin(instance.place());
        for position in 0..count.unwrap_or(1) {
            let (entry, reads) = self.reads(|own| {
                own.code(|own| {
                    for input in &terminals[1..] {
                        match input {
                            Some(input) => own.input_bit(scope, *input, position, count)?,
                            None => own.push(rustscape_digital::Bits::unknown(1)),
                        }
                    }
                    if inputs > 1 {
                        own.op(Op::Concat(inputs));
                    }
                    Ok(())
                })
            })?;
            let bit = self.output_bit(scope, terminals[0], instance, position, count)?;
            let targets = self.driven_parts(&[bit]);
            self.driver(Source::Table { entry, table }, reads, targets, strength, delay);
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_signs() {
        // The bit 3 * before + after stands for a change.
        assert_eq!(edges('r'), Some(1 << 1));
        assert_eq!(edges('f'), Some(1 << 3));
        assert_eq!(edges('p'), Some(1 << 1 | 1 << 2 | 1 << 7));
        assert_eq!(edges('n'), Some(1 << 3 | 1 << 5 | 1 << 6));
        assert_eq!(edges('*'), Some(0b0_1110_1110));
        assert_eq!(
            entries("0(?1)b"),
            Some(vec![Entry::Level(1), Entry::Edge(1 << 1 | 1 << 7), Entry::Level(3)])
        );
        for signs in ["(01", "(0)", "z", "(rf)"] {
            assert_eq!(entries(signs), None, "{signs}");
        }
    }
}
