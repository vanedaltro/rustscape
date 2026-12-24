//! Looks into programs: what they read, how it enters their results, and
//! programs for some of the results only.

use rustscape_ir::{BinaryOp, UnaryOp};

use crate::program::{Operand, Operation, Program, index};

/// How a value depends on chosen symbols.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Default)]
pub(crate) enum Degree {
    /// Not at all.
    #[default]
    None,
    /// As a sum of multiples of them, with factors that do not depend on them.
    Linear,
    /// In another way.
    Other,
}

impl Operation {
    pub(crate) fn operands(&self) -> Vec<Operand> {
        match self {
            Self::Unary(_, a) => vec![*a],
            Self::Binary(_, a, b) => vec![*a, *b],
            Self::Select(c, a, b) => vec![*c, *a, *b],
            Self::Lookup { point, .. } | Self::Inside { point, .. } => point.clone(),
        }
    }

    /// The same operation on other operands.
    fn map(&self, change: impl Fn(Operand) -> Operand) -> Self {
        let all = |point: &[Operand]| point.iter().map(|operand| change(*operand)).collect();
        match self {
            Self::Unary(op, a) => Self::Unary(*op, change(*a)),
            Self::Binary(op, a, b) => Self::Binary(*op, change(*a), change(*b)),
            Self::Select(c, a, b) => Self::Select(change(*c), change(*a), change(*b)),
            Self::Lookup { table, partial, point } => {
                Self::Lookup { table: *table, partial: *partial, point: all(point) }
            }
            Self::Inside { table, point } => Self::Inside { table: *table, point: all(point) },
        }
    }

    fn degree(&self, of: impl Fn(Operand) -> Degree) -> Degree {
        let any = self.operands().into_iter().map(&of).max().unwrap_or_default();
        match self {
            Self::Unary(UnaryOp::Negate, _)
            | Self::Binary(BinaryOp::Add | BinaryOp::Subtract, ..) => any,
            Self::Binary(BinaryOp::Multiply, a, b) => match (of(*a), of(*b)) {
                (Degree::None, other) | (other, Degree::None) => other,
                _ => Degree::Other,
            },
            Self::Binary(BinaryOp::Divide, a, b) if of(*b) == Degree::None => of(*a),
            Self::Select(c, a, b) if of(*c) == Degree::None => of(*a).max(of(*b)),
            _ if any == Degree::None => Degree::None,
            _ => Degree::Other,
        }
    }
}

impl Program {
    /// The operations that some of the results need, in order.
    pub(crate) fn needed(&self, results: &[usize]) -> Vec<u32> {
        let mut pending: Vec<Operand> = results.iter().map(|k| self.results[*k]).collect();
        let mut found = std::collections::BTreeSet::new();
        while let Some(operand) = pending.pop() {
            if let Operand::Work(k) = operand
                && found.insert(k)
            {
                pending.extend(self.operations[k as usize].operands());
            }
        }
        found.into_iter().collect()
    }

    /// Everything but numbers and earlier results that some of the results
    /// depend on. It can occur several times.
    pub(crate) fn reads(&self, results: &[usize]) -> Vec<Operand> {
        let operations = self.needed(results).into_iter();
        let operands = operations.flat_map(|k| self.operations[k as usize].operands());
        let own = results.iter().map(|k| self.results[*k]);
        let outside =
            |operand: &Operand| !matches!(operand, Operand::Work(_) | Operand::Constant(_));
        operands.chain(own).filter(outside).collect()
    }

    /// A program for some of the results.
    pub(crate) fn only(&self, results: &[usize]) -> Self {
        let needed = self.needed(results);
        let change = |operand: Operand| match operand {
            Operand::Work(k) => {
                // Everything that is needed is in the list.
                Operand::Work(index(needed.binary_search(&k).unwrap_or_default()))
            }
            other => other,
        };
        let operations = needed.iter().map(|k| self.operations[*k as usize].map(change)).collect();
        let results = results.iter().map(|k| change(self.results[*k])).collect();
        Self { operations, results }
    }

    /// How a result depends on symbols. `needed` has the operations for it, and
    /// `memory` room for all operations.
    pub(crate) fn degree(
        &self,
        result: usize,
        needed: &[u32],
        own: impl Fn(u32) -> bool,
        memory: &mut [Degree],
    ) -> Degree {
        let of = |operand: Operand, memory: &[Degree]| match operand {
            Operand::Symbol(k) if own(k) => Degree::Linear,
            Operand::Work(k) => memory[k as usize],
            _ => Degree::None,
        };
        for k in needed {
            memory[*k as usize] = self.operations[*k as usize].degree(|o| of(o, memory));
        }
        of(self.results[result], memory)
    }
}

#[cfg(test)]
mod tests {
    use rustscape_ir::{BinaryOp, UnaryOp};

    use super::Degree;
    use crate::program::{Operand, Operation, Program};

    /// `x*p + y`, `x*y` and `sin(p)`.
    fn program() -> Program {
        let (x, y) = (Operand::Symbol(0), Operand::Symbol(1));
        let p = Operand::Parameter(0);
        Program {
            operations: vec![
                Operation::Binary(BinaryOp::Multiply, x, p),
                Operation::Binary(BinaryOp::Multiply, x, y),
                Operation::Unary(UnaryOp::Sin, p),
                Operation::Binary(BinaryOp::Add, Operand::Work(0), y),
            ],
            results: vec![Operand::Work(3), Operand::Work(1), Operand::Work(2)],
        }
    }

    #[test]
    fn a_part_of_a_program_computes_the_same() {
        let part = program().only(&[0]);
        assert_eq!(part.operations.len(), 2);
        assert_eq!(part.results, [Operand::Work(1)]);
        let sum = Operation::Binary(BinaryOp::Add, Operand::Work(0), Operand::Symbol(1));
        assert_eq!(part.operations[1], sum);
    }

    #[test]
    fn products_of_unknowns_are_not_linear() {
        let program = program();
        let degree = |result: usize, own: &[u32]| {
            let mut memory = [Degree::None; 4];
            program.degree(result, &program.needed(&[result]), |k| own.contains(&k), &mut memory)
        };
        assert_eq!(degree(0, &[0, 1]), Degree::Linear);
        assert_eq!(degree(1, &[0, 1]), Degree::Other);
        assert_eq!(degree(1, &[0]), Degree::Linear);
        assert_eq!(degree(2, &[0, 1]), Degree::None);
    }
}
