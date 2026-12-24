//! Writes programs of a plan as C expressions and statements.

use std::fmt::Write;

use rustscape_ir::{BinaryOp, UnaryOp};
use rustscape_realtime::{Operand, Operation, Program};

use crate::options::Number;

/// Longer expressions are split, so that lines stay readable.
const LONGEST: usize = 72;

/// The C names of what programs read.
#[derive(Debug, Clone, Default)]
pub(crate) struct Names {
    /// The start of all public names.
    pub prefix: String,
    /// The position of each symbol in the list of values.
    pub symbols: Vec<String>,
    pub inputs: Vec<String>,
    pub parameters: Vec<String>,
}

/// An expression in C.
#[derive(Debug, Clone)]
pub(crate) struct Formula {
    pub text: String,
    /// Whether it can be part of any other expression as it is.
    atom: bool,
    /// The same as a condition of C, if it is the result of a comparison.
    truth: Option<String>,
}

impl Formula {
    fn atom(text: impl Into<String>) -> Self {
        Self { text: text.into(), atom: true, truth: None }
    }

    fn compound(text: String) -> Self {
        Self { text, atom: false, truth: None }
    }

    /// The number one or zero for a condition of C.
    fn truth(condition: String) -> Self {
        Self { text: format!("(real)({condition})"), atom: true, truth: Some(condition) }
    }

    /// Whether the number is not zero, as a condition of C.
    fn condition(&self, zero: &str) -> String {
        self.truth.clone().unwrap_or_else(|| format!("{} != {zero}", self.operand()))
    }

    /// The expression as an operand of another one.
    pub fn operand(&self) -> String {
        if self.atom { self.text.clone() } else { format!("({})", self.text) }
    }
}

/// How to write numbers and names.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Style<'a> {
    pub number: Number,
    pub names: &'a Names,
}

impl Style<'_> {
    pub fn literal(&self, value: f64) -> String {
        self.number.literal(value)
    }

    /// Where a symbol or latch lives. Others have no place that can change.
    pub fn place(&self, target: Operand) -> String {
        match target {
            Operand::Symbol(k) => self.symbol(k),
            Operand::Latch(k) => format!("m->latch[{k}]"),
            Operand::Parameter(k) => format!("m->p[{}]", self.names.parameters[k as usize]),
            Operand::Held(k) => format!("m->held[{k}]"),
            Operand::Time => "m->time".to_owned(),
            Operand::Constant(value) => self.literal(value),
            Operand::Work(k) => format!("t{k}"),
        }
    }

    pub fn symbol(&self, position: u32) -> String {
        format!("m->x[{}]", self.names.symbols[position as usize])
    }
}

/// Writes one program, result by result, so that each can have a comment in
/// front of the operations that only it needs.
pub(crate) struct Emitter<'a> {
    style: Style<'a>,
    program: &'a Program,
    /// How often each operation is read.
    uses: Vec<u32>,
    done: Vec<Option<Formula>>,
}

/// The operands of an operation, and whether each must be computed whatever the
/// others are. In C, the branches of `?:` are skipped, and with them the time
/// that they take.
fn operands(operation: &Operation) -> Vec<(Operand, bool)> {
    match operation {
        Operation::Unary(_, a) => vec![(*a, false)],
        Operation::Binary(_, a, b) => vec![(*a, false), (*b, false)],
        Operation::Select(c, a, b) => vec![(*c, false), (*a, true), (*b, true)],
        Operation::Lookup { point, .. } | Operation::Inside { point, .. } => {
            point.iter().map(|x| (*x, false)).collect()
        }
    }
}

/// What an operation reads.
pub(crate) fn inputs(operation: &Operation) -> Vec<Operand> {
    operands(operation).into_iter().map(|(operand, _)| operand).collect()
}

impl<'a> Emitter<'a> {
    /// `wanted` has the results that will be asked for, with repetitions.
    pub fn new(
        style: Style<'a>,
        program: &'a Program,
        wanted: impl IntoIterator<Item = usize>,
    ) -> Self {
        let count = program.operations.len();
        let mut emitter = Self { style, program, uses: vec![0; count], done: vec![None; count] };
        let wanted: Vec<Operand> = wanted.into_iter().map(|k| program.results[k]).collect();
        for k in emitter.needed(&wanted) {
            for (operand, whole) in operands(&program.operations[k]) {
                emitter.count(operand, if whole { 2 } else { 1 });
            }
        }
        for operand in wanted {
            emitter.count(operand, 1);
        }
        emitter
    }

    /// What is read more than once gets a name.
    fn count(&mut self, operand: Operand, times: u32) {
        if let Operand::Work(k) = operand {
            let uses = &mut self.uses[k as usize];
            *uses = uses.saturating_add(times);
        }
    }

    /// The operations that some operands need and that are not written yet, in
    /// their order.
    fn needed(&self, roots: &[Operand]) -> Vec<usize> {
        let mut seen = std::collections::BTreeSet::new();
        let mut pending: Vec<Operand> = roots.to_vec();
        while let Some(operand) = pending.pop() {
            let Operand::Work(k) = operand else { continue };
            let k = k as usize;
            if self.done[k].is_none() && seen.insert(k) {
                pending.extend(inputs(&self.program.operations[k]));
            }
        }
        seen.into_iter().collect()
    }

    /// Writes the statements that a result needs, and returns an expression for
    /// it.
    pub fn result(&mut self, to: &mut String, position: usize) -> Formula {
        let root = self.program.results[position];
        for k in self.needed(&[root]) {
            let operation = &self.program.operations[k];
            let text = match operation {
                Operation::Lookup { table, partial, point } => {
                    // One hexadecimal digit for each coordinate.
                    let digits = partial.0.iter().enumerate();
                    let orders: u32 =
                        digits.map(|(axis, order)| u32::from(*order) << (4 * axis)).sum();
                    self.point(to, k, point);
                    Formula::atom(format!("lookup(&table_{table}, {orders:#x}u, at{k})"))
                }
                Operation::Inside { table, point } => {
                    self.point(to, k, point);
                    Formula::atom(format!("(real)is_inside(&table_{table}, at{k})"))
                }
                _ => self.expression(operation),
            };
            let kept = if self.uses[k] > 1 || text.text.len() > LONGEST {
                let _ = writeln!(to, "    const real t{k} = {};", text.text);
                Formula::atom(format!("t{k}"))
            } else {
                text
            };
            self.done[k] = Some(kept);
        }
        self.get(root)
    }

    fn point(&self, to: &mut String, k: usize, point: &[Operand]) {
        let point: Vec<String> = point.iter().map(|x| self.get(*x).text).collect();
        let _ = writeln!(to, "    const real at{k}[{}] = {{{}}};", point.len(), point.join(", "));
    }

    fn get(&self, operand: Operand) -> Formula {
        match operand {
            Operand::Work(k) => self.done[k as usize].clone().unwrap_or_else(|| {
                // Operations read only results before them.
                Formula::atom(format!("t{k}"))
            }),
            other => Formula::atom(self.style.place(other)),
        }
    }

    fn expression(&self, operation: &Operation) -> Formula {
        let get = |x: &Operand| self.get(*x);
        let zero = self.style.literal(0.0);
        match operation {
            Operation::Unary(op, a) => {
                let a = get(a);
                match (op, self.style.number.function(*op)) {
                    (_, Some(function)) => Formula::atom(format!("{function}({})", a.text)),
                    (UnaryOp::Negate, _) => Formula::compound(format!("-{}", a.operand())),
                    (UnaryOp::Not, _) => Formula::truth(match &a.truth {
                        Some(condition) => format!("!({condition})"),
                        None => format!("{} == {zero}", a.operand()),
                    }),
                    (UnaryOp::Sign, _) => Formula::atom(format!("sign_of({})", a.text)),
                    // It only marks conditions.
                    _ => a,
                }
            }
            Operation::Binary(op, a, b) => self.binary(*op, &get(a), &get(b)),
            Operation::Select(c, a, b) => Formula::compound(format!(
                "({}) ? {} : {}",
                get(c).condition(&zero),
                get(a).operand(),
                get(b).operand()
            )),
            Operation::Lookup { .. } | Operation::Inside { .. } => Formula::atom("0"),
        }
    }

    fn binary(&self, op: BinaryOp, a: &Formula, b: &Formula) -> Formula {
        let suffix = self.style.number.suffix();
        let zero = self.style.literal(0.0);
        let call = |name: &str| Formula::atom(format!("{name}({}, {})", a.text, b.text));
        let (a_text, b_text) = (a.operand(), b.operand());
        let infix = |sign: &str| Formula::compound(format!("{a_text} {sign} {b_text}"));
        let truth = |sign: &str| Formula::truth(format!("{a_text} {sign} {b_text}"));
        // Functions, because `&&` and `||` would skip the second operand.
        let logic = |name: &str| {
            Formula::truth(format!("{name}({}, {})", a.condition(&zero), b.condition(&zero)))
        };
        match op {
            BinaryOp::Add => infix("+"),
            BinaryOp::Subtract => infix("-"),
            BinaryOp::Multiply => infix("*"),
            BinaryOp::Divide => infix("/"),
            BinaryOp::Power => call(&format!("pow{suffix}")),
            BinaryOp::Atan2 => call(&format!("atan2{suffix}")),
            BinaryOp::Minimum => call("smaller"),
            BinaryOp::Maximum => call("larger"),
            BinaryOp::Modulo => call("modulo"),
            BinaryOp::Less => truth("<"),
            BinaryOp::LessEqual => truth("<="),
            BinaryOp::Greater => truth(">"),
            BinaryOp::GreaterEqual => truth(">="),
            BinaryOp::Equal => truth("=="),
            BinaryOp::NotEqual => truth("!="),
            BinaryOp::And => logic("both"),
            BinaryOp::Or => logic("either"),
        }
    }
}

/// Formula for a comment. It must not end the comment or start another one.
pub(crate) fn comment(text: &str) -> String {
    let words: Vec<&str> = text.split_whitespace().collect();
    let mut text = words.join(" ");
    // Replacing once can leave a new pair, as in `**//`.
    for (bad, good) in [("*/", "* /"), ("/*", "/ *"), ("??", "? ?"), ("@", "(at)")] {
        while text.contains(bad) {
            text = text.replace(bad, good);
        }
    }
    // Compilers warn of invisible characters.
    let shown = |c: char| c.is_ascii_graphic() || c == ' ' || c.is_alphanumeric();
    text.chars().map(|c| if shown(c) { c } else { '?' }).collect()
}

#[cfg(test)]
mod tests {
    use rustscape_ir::{BinaryOp, UnaryOp};
    use rustscape_realtime::{Operand, Operation, Program};

    use super::{Emitter, Names, Style, comment};
    use crate::options::Number;

    #[test]
    fn comments_stay_closed() {
        assert_eq!(comment("a */ b /* c\n d"), "a * / b / * c d");
        for text in ["**//", "*/*/", "/*/", "????/"] {
            let clean = comment(text);
            assert!(!clean.contains("*/") && !clean.contains("/*") && !clean.contains("??"));
        }
    }

    /// Branches are computed before the choice, and what is read twice has a
    /// name.
    #[test]
    fn nothing_is_skipped_or_repeated() {
        let work = Operand::Work;
        let program = Program {
            operations: vec![
                Operation::Unary(UnaryOp::Exp, Operand::Time),
                Operation::Binary(BinaryOp::Greater, Operand::Time, Operand::Constant(1.0)),
                Operation::Select(work(1), work(0), Operand::Constant(-2.0)),
                Operation::Binary(BinaryOp::Add, Operand::Latch(0), Operand::Held(1)),
                Operation::Binary(BinaryOp::Multiply, work(3), work(3)),
            ],
            results: vec![work(2), work(4)],
        };
        let names = Names::default();
        let style = Style { number: Number::Single, names: &names };
        let mut emitter = Emitter::new(style, &program, [0, 1]);
        let mut text = String::new();
        let first = emitter.result(&mut text, 0);
        assert_eq!(text, "    const real t0 = expf(m->time);\n");
        assert_eq!(first.text, "(m->time > 1.0f) ? t0 : (-2.0f)");
        text.clear();
        assert_eq!(emitter.result(&mut text, 1).text, "t3 * t3");
        assert_eq!(text, "    const real t3 = m->latch[0] + m->held[1];\n");
    }
}
