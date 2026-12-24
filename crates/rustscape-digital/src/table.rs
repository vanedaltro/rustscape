//! Truth tables of user-defined primitives.

use crate::bits::{Bit, Bits};

/// The table of a primitive with one output.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Table {
    /// The number of inputs.
    pub inputs: u32,
    /// The first output of a primitive with a state, or nothing for one
    /// without.
    pub state: Option<Bit>,
    /// The rows.
    pub rows: Vec<Row>,
}

/// One row of a table.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Row {
    /// What each input has to be, the first one first.
    pub inputs: Vec<Entry>,
    /// The levels that the state has to have, as in [`Entry::Level`].
    pub state: u8,
    /// The output, or nothing if it stays.
    pub output: Option<Bit>,
}

/// What an input has to be.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Entry {
    /// Any of the levels in the set: 1 for zero, 2 for one, 4 for unknown.
    Level(u8),
    /// It has just changed. The bit `3 * before + after` stands for a change,
    /// with 0 for zero, 1 for one and 2 for unknown.
    Edge(u16),
}

fn number(bit: Bit) -> usize {
    match bit {
        Bit::Zero => 0,
        Bit::One => 1,
        Bit::X | Bit::Z => 2,
    }
}

impl Row {
    fn is_edge(&self) -> bool {
        self.inputs.iter().any(|entry| matches!(entry, Entry::Edge(_)))
    }

    /// `changed` is the input that has changed, with its level before.
    fn matches(&self, levels: &[usize], state: usize, changed: Option<(usize, usize)>) -> bool {
        let mut pairs = self.inputs.iter().zip(levels).enumerate();
        self.state >> state & 1 == 1
            && pairs.all(|(index, (entry, level))| match *entry {
                Entry::Level(set) => set >> level & 1 == 1,
                Entry::Edge(set) => changed.is_some_and(|(input, before)| {
                    input == index && set >> (3 * before + level) & 1 == 1
                }),
            })
    }
}

impl Table {
    /// The output after the inputs have changed. The first input is the
    /// highest bit. If several have changed, they do so one after the other.
    #[must_use]
    pub fn output(&self, before: &Bits, after: &Bits, state: Bit) -> Bit {
        let levels = |bits: &Bits| -> Vec<usize> {
            (0..self.inputs).rev().map(|index| number(bits.get(index))).collect()
        };
        let after = levels(after);
        if self.state.is_none() {
            return self.row(&after, 0, None).map_or(Bit::X, |row| row.output.unwrap_or(Bit::X));
        }
        let mut present = levels(before);
        let mut state = state;
        for index in 0..present.len() {
            let old = std::mem::replace(&mut present[index], after[index]);
            if old == after[index] {
                continue;
            }
            state = match self.row(&present, number(state), Some((index, old))) {
                Some(row) => row.output.unwrap_or(state),
                None => Bit::X,
            };
        }
        state
    }

    /// The row that applies. Levels win against edges.
    fn row(&self, levels: &[usize], state: usize, changed: Option<(usize, usize)>) -> Option<&Row> {
        let mut fitting = self.rows.iter().filter(|row| row.matches(levels, state, changed));
        let first = fitting.next()?;
        if !first.is_edge() {
            return Some(first);
        }
        Some(fitting.find(|row| !row.is_edge()).unwrap_or(first))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const RISING: u16 = 1 << 1;
    const ANY: u8 = 7;

    /// A register: clock, data and an asynchronous reset.
    fn register() -> Table {
        let row = |inputs: [Entry; 3], output| Row { inputs: inputs.into(), state: ANY, output };
        let level = Entry::Level;
        Table {
            inputs: 3,
            state: Some(Bit::X),
            rows: vec![
                row([Entry::Edge(RISING), level(1), level(1)], Some(Bit::Zero)),
                row([Entry::Edge(RISING), level(2), level(1)], Some(Bit::One)),
                row([Entry::Edge(0b1_1111_1101), level(ANY), level(1)], None),
                row([level(ANY), Entry::Edge(0x1ff), level(1)], None),
                row([level(ANY), level(ANY), Entry::Edge(0x1ff)], None),
                row([level(ANY), level(ANY), level(2)], Some(Bit::Zero)),
            ],
        }
    }

    #[test]
    fn a_register_takes_its_data_at_the_edge() {
        let table = register();
        let mut state = Bit::X;
        let mut before = Bits::unknown(3);
        for (inputs, expected) in [
            ("000", 'x'),
            ("010", 'x'),
            ("110", '1'),
            ("100", '1'),
            ("000", '1'),
            ("100", '0'),
            ("010", '0'),
            // Clock first, then data: the old data counts.
            ("100", '1'),
            ("101", '0'),
            // The edge of the clock comes with a reset, which wins.
            ("011", '0'),
            ("111", '0'),
            ("x10", '0'),
            ("z10", '0'),
        ] {
            let after = Bits::from_letters(inputs).unwrap();
            state = table.output(&before, &after, state);
            assert_eq!(state.letter(), expected, "{before} to {after}");
            before = after;
        }
    }

    #[test]
    fn inputs_without_a_row_give_x() {
        let row = |a, b, output| Row {
            inputs: vec![Entry::Level(a), Entry::Level(b)],
            state: ANY,
            output: Some(output),
        };
        let and = Table {
            inputs: 2,
            state: None,
            rows: vec![row(1, ANY, Bit::Zero), row(ANY, 1, Bit::Zero), row(2, 2, Bit::One)],
        };
        for (inputs, expected) in [("0z", '0'), ("x0", '0'), ("11", '1'), ("1x", 'x'), ("zz", 'x')]
        {
            let inputs = Bits::from_letters(inputs).unwrap();
            assert_eq!(and.output(&inputs, &inputs, Bit::X).letter(), expected, "{inputs}");
        }
    }
}
